use axum::{
    extract::{Extension, Query, State},
    http::{header, HeaderMap, StatusCode},
    middleware,
    response::{IntoResponse, Json, Redirect, Response},
    routing::get,
    Router,
};
use cookie::{Cookie, SameSite};
use jsonwebtoken::{encode, DecodingKey, EncodingKey, Header};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;
use uuid::Uuid;

use crate::config::Config;
use crate::models::{SessionClaims, SseTicketClaims, SseTicketResponse};
use crate::state::{AppState, JwtValidator, OidcMetadata, OidcStates, SessionKeys};

/// Lifetime of an SSE ticket in seconds.
const SSE_TICKET_TTL_SECS: u64 = 60;
/// Purpose marker carried by SSE tickets.
const SSE_TICKET_PURPOSE: &str = "sse";

// ── OIDC Auth code flow ─────────────────────────────────────

async fn auth_login(
    State(config): State<Config>,
    State(oidc_metadata): State<Option<OidcMetadata>>,
    State(oidc_states): State<OidcStates>,
) -> Result<Redirect, Response> {
    let meta = oidc_metadata
        .as_ref()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "OIDC not configured").into_response())?;
    // Generamos un solo valor `state` (UUID aleatorio) que sirve como:
    // 1. Clave de búsqueda en el mapa de estados
    // 2. Protección CSRF (PocketID lo devuelve sin cambios)
    // 3. Parámetro estándar OIDC (todos los proveedores lo soportan)
    let state = Uuid::new_v4().to_string();
    oidc_states
        .lock()
        .await
        .insert(state.clone(), (state.clone(), Instant::now()));
    let auth_url = format!(
        "{}?response_type=code&client_id={}&redirect_uri={}&scope=openid+profile+email&state={}",
        meta.authorization_endpoint,
        url_encode(config.oidc_client_id()),
        url_encode(config.oidc_redirect_url()),
        state,
    );
    Ok(Redirect::to(&auth_url))
}

/// Construye la cookie de sesión `session`.
///
/// Seam puro extraído de `auth_callback` (change `backend-hardening`). Cuando
/// `secure` es `true` la cookie lleva el flag `Secure` (el navegador solo la
/// envía por HTTPS); con `false` se omite, para desarrollo local servido por
/// HTTP plano. La política la decide el llamante a partir de
/// `Config::allow_insecure_cookies()`.
fn build_session_cookie(token: String, max_age_secs: i64, secure: bool) -> Cookie<'static> {
    Cookie::build(("session", token))
        .path("/")
        .http_only(true)
        .secure(secure)
        .same_site(SameSite::Lax)
        .max_age(cookie::time::Duration::new(max_age_secs, 0))
        .build()
}

async fn auth_callback(
    State(config): State<Config>,
    State(keys): State<Arc<SessionKeys>>,
    State(oidc_metadata): State<Option<OidcMetadata>>,
    State(oidc_states): State<OidcStates>,
    State(jwt_validator): State<JwtValidator>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Response, Response> {
    let meta = oidc_metadata
        .as_ref()
        .ok_or_else(|| (StatusCode::SERVICE_UNAVAILABLE, "OIDC not configured").into_response())?;
    let code = params
        .get("code")
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing code").into_response())?;
    // `state` es el parámetro estándar OIDC que PocketID devuelve sin cambios.
    // Lo usamos como clave para recuperar el CSRF almacenado, eliminando
    // el parámetro personalizado `state_id` que PocketID no conoce.
    let state = params
        .get("state")
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing state").into_response())?;
    let stored = oidc_states
        .lock()
        .await
        .remove(state)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Invalid state").into_response())?;
    // El valor almacenado es (csrf, timestamp). Verificamos que coincida.
    let _stored_csrf = stored.0;
    if _stored_csrf != *state {
        return Err((StatusCode::BAD_REQUEST, "CSRF mismatch").into_response());
    }

    // Exchange authorization code for tokens
    let client = crate::state::http_client();
    let token_params = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", config.oidc_redirect_url()),
        ("client_id", config.oidc_client_id()),
        ("client_secret", config.oidc_client_secret()),
    ];
    let token_resp = client
        .post(&meta.token_endpoint)
        .form(&token_params)
        .send()
        .await
        .map_err(|e| {
            tracing::error!("Token request failed: {}", e);
            (StatusCode::BAD_REQUEST, "Token request failed").into_response()
        })?;
    let token_body: serde_json::Value = token_resp
        .json()
        .await
        .map_err(|_| (StatusCode::BAD_REQUEST, "Invalid token response").into_response())?;

    // Extract the access_token (validated against JWKS like oxinbox does)
    let access_token = token_body["access_token"]
        .as_str()
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "No access_token in response").into_response())?;

    // Validate token against JWKS (PocketID style via JwtValidator)
    let jwt_claims = jwt_validator
        .validate_token(access_token)
        .await
        .map_err(|e| {
            tracing::error!("Token validation failed: {}", e);
            (StatusCode::UNAUTHORIZED, "Invalid token").into_response()
        })?;

    let sub = jwt_claims.sub.clone();
    let email = jwt_claims.email.unwrap_or_default();
    // Try to fetch UserInfo for a readable display name
    let name = {
        // Try to fetch UserInfo endpoint for display name
        let userinfo_resp = client
            .get(&meta.userinfo_endpoint)
            .bearer_auth(access_token)
            .send()
            .await
            .ok();
        if let Some(resp) = userinfo_resp {
            if let Ok(userinfo) = resp.json::<serde_json::Value>().await {
                if let Some(display) = userinfo["preferred_username"]
                    .as_str()
                    .or(userinfo["name"].as_str())
                    .or(userinfo["nickname"].as_str())
                    .or(userinfo["email"].as_str())
                {
                    display.to_string()
                } else {
                    sub.clone()
                }
            } else {
                jwt_claims
                    .name
                    .clone()
                    .or(jwt_claims.preferred_username.clone())
                    .or(Some(email.clone()))
                    .unwrap_or(sub.clone())
            }
        } else {
            jwt_claims
                .name
                .clone()
                .or(jwt_claims.preferred_username.clone())
                .or(Some(email.clone()))
                .unwrap_or(sub.clone())
        }
    };

    // Create session token (signed JWT cookie)
    let now = jiff::Timestamp::now().as_second() as usize;
    let max_duration_secs = (config.session_max_duration_hours() * 3600) as usize;
    let key = session_encoding_key(&keys)?;
    let session_token = encode(
        &Header::default(),
        &SessionClaims {
            sub,
            name,
            email,
            iat: now,
            last_active: now,
            exp: now + max_duration_secs,
            purpose: None,
        },
        key,
    )
    .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "Session creation failed").into_response())?;

    // `Secure` por defecto (solo HTTPS); opt-out explícito para desarrollo
    // local por HTTP vía `ALLOW_INSECURE_COOKIES=1`.
    let cookie = build_session_cookie(
        session_token,
        max_duration_secs as i64,
        !config.allow_insecure_cookies(),
    );
    Ok(Response::builder()
        .status(302)
        .header(header::LOCATION, "/")
        .header(header::SET_COOKIE, cookie.to_string())
        .body(axum::body::Body::empty())
        .unwrap())
}

async fn auth_me(
    headers: HeaderMap,
    State(config): State<Config>,
    State(keys): State<Arc<SessionKeys>>,
) -> Response {
    let idle_timeout_secs = config.session_idle_timeout_minutes() * 60;
    let max_duration_secs = config.session_max_duration_hours() * 3600;
    let extract = |token: &str| -> Result<serde_json::Value, Box<Response>> {
        let key = keys
            .decoding
            .as_ref()
            .ok_or_else(|| Box::new(unauthorized_json(false, "Invalid session token")))?;
        let data =
            jsonwebtoken::decode::<SessionClaims>(token, key, &jsonwebtoken::Validation::default())
                .map_err(|_| Box::new(unauthorized_json(false, "Invalid session token")))?;

        let claims = data.claims;
        let now = jiff::Timestamp::now().as_second() as usize;

        // Check idle timeout
        let idle_elapsed = now.saturating_sub(claims.last_active);
        if idle_elapsed > idle_timeout_secs as usize {
            return Err(Box::new(unauthorized_json(
                true,
                "Session expired: inactivity timeout. Please log in again.",
            )));
        }

        // Check max session duration
        let session_elapsed = now.saturating_sub(claims.iat);
        if session_elapsed > max_duration_secs as usize {
            return Err(Box::new(unauthorized_json(
                true,
                "Session expired: maximum duration reached. Please log in again.",
            )));
        }

        let idle_remaining =
            (idle_timeout_secs as usize).saturating_sub(now.saturating_sub(claims.last_active));
        let session_remaining =
            (max_duration_secs as usize).saturating_sub(now.saturating_sub(claims.iat));
        Ok(json!({
            "authenticated": true,
            "user": {
                "sub": claims.sub,
                "name": claims.name,
                "email": claims.email
            },
            "session": {
                "exp": claims.exp,
                "iat": claims.iat,
                "last_active": claims.last_active,
                "idle_timeout_secs": idle_timeout_secs,
                "max_duration_secs": max_duration_secs,
                "idle_remaining_secs": idle_remaining,
                "session_remaining_secs": session_remaining
            }
        }))
    };

    // Check session cookie first
    if let Some(cookie_str) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie_str.split("; ") {
            if let Some(value) = part.strip_prefix("session=") {
                match extract(value) {
                    Ok(resp) => return Json(resp).into_response(),
                    Err(resp) => return *resp,
                }
            }
        }
    }
    // Then check Authorization header
    if let Some(token) = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
    {
        match extract(token) {
            Ok(resp) => return Json(resp).into_response(),
            Err(resp) => return *resp,
        }
    }
    Json(json!({"authenticated": false})).into_response()
}

async fn auth_logout() -> Response {
    let cookie = Cookie::build(("session", ""))
        .path("/")
        .http_only(true)
        .max_age(cookie::time::Duration::new(0, 0))
        .build();
    Response::builder()
        .status(302)
        .header(header::LOCATION, "/")
        .header(header::SET_COOKIE, cookie.to_string())
        .body(axum::body::Body::empty())
        .unwrap()
}

// ── Middleware ──────────────────────────────────────────────

/// Track recently logged session expirations to avoid duplicate logs
/// from concurrent SSE / REST connections when idle timeout fires.
/// Entries older than 10 seconds are cleaned up on each access.
fn session_expiry_log() -> &'static Mutex<HashMap<String, Instant>> {
    static LOG: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    LOG.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Helper: build a JSON 401 response for session expiry / auth failure.
fn unauthorized_json(session_expired: bool, detail: &str) -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [("content-type", "application/json")],
        json!({
            "error": detail,
            "session_expired": session_expired,
        })
        .to_string(),
    )
        .into_response()
}

/// Extract the raw `token` query parameter.
///
/// The value is returned as-is: it is a base64url JWT, so it does not require
/// URL-decoding. Empty values are returned as `Some("")` and rejected later by
/// ticket validation.
fn query_token(query: Option<&str>) -> Option<&str> {
    query?.split('&').find_map(|part| {
        let mut parts = part.splitn(2, '=');
        if parts.next()? == "token" {
            parts.next()
        } else {
            None
        }
    })
}

/// Construye la clave de firma HMAC a partir del secreto de sesión.
///
/// Devuelve `None` si el secreto está vacío o solo espacios. Es el **único**
/// punto de producción que invoca `EncodingKey::from_secret`.
pub(crate) fn hmac_encoding_key(secret: &str) -> Option<EncodingKey> {
    if secret.trim().is_empty() {
        return None;
    }
    EncodingKey::from_secret(secret.as_ref()).ok()
}

/// Construye la clave de validación HMAC a partir del secreto de sesión.
///
/// Devuelve `None` si el secreto está vacío o solo espacios. Es el **único**
/// punto de producción que invoca `DecodingKey::from_secret`.
pub(crate) fn hmac_decoding_key(secret: &str) -> Option<DecodingKey> {
    if secret.trim().is_empty() {
        return None;
    }
    DecodingKey::from_secret(secret.as_ref()).ok()
}

/// Extrae la clave de firma para emitir una sesión o un ticket.
///
/// Punto único donde se materializa el fallo en cerrado de la emisión: con
/// `SessionKeys` sin clave de codificación (secreto ausente, vacío o en blanco)
/// devuelve un `500` con cuerpo `"Session creation failed"`.
fn session_encoding_key(keys: &SessionKeys) -> Result<&EncodingKey, Response> {
    keys.encoding.as_ref().ok_or_else(|| {
        (StatusCode::INTERNAL_SERVER_ERROR, "Session creation failed").into_response()
    })
}

/// Issue an ephemeral SSE ticket for `sub`, signed with the session key.
fn issue_sse_ticket(sub: &str, key: &EncodingKey) -> Result<String, jsonwebtoken::errors::Error> {
    let now = jiff::Timestamp::now().as_second() as usize;
    let claims = SseTicketClaims {
        sub: sub.to_string(),
        purpose: SSE_TICKET_PURPOSE.to_string(),
        iat: now,
        exp: now + SSE_TICKET_TTL_SECS as usize,
    };
    encode(&Header::default(), &claims, key)
}

/// Validate an SSE ticket: signature, expiry and `purpose = "sse"`.
fn validate_sse_ticket(token: &str, key: &DecodingKey) -> Result<SseTicketClaims, Response> {
    // Tickets are short-lived: enforce `exp` strictly (no clock-skew leeway)
    // and require the registered claims we rely on, instead of inheriting
    // whatever `jsonwebtoken` defaults to.
    let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::HS256);
    validation.leeway = 0;
    validation.validate_exp = true;
    validation.set_required_spec_claims(&["exp", "sub"]);
    let data = jsonwebtoken::decode::<SseTicketClaims>(token, key, &validation)
        .map_err(|_| unauthorized_json(false, "Invalid SSE ticket"))?;

    if data.claims.purpose != SSE_TICKET_PURPOSE {
        return Err(unauthorized_json(false, "Invalid SSE ticket"));
    }

    Ok(data.claims)
}

pub async fn auth_middleware(
    headers: HeaderMap,
    mut req: axum::extract::Request,
    next: middleware::Next,
) -> Result<Response, Response> {
    let path = req.uri().path().to_string();

    // Public endpoints: auth routes, login, health
    // But /api/auth/sse-token requires auth (returns an SSE ticket)
    if (path.starts_with("/api/auth/") && path != "/api/auth/sse-token") || path == "/api/health" {
        return Ok(next.run(req).await);
    }
    // Non-API routes (frontend assets) pass through
    if !path.starts_with("/api/") {
        return Ok(next.run(req).await);
    }

    // Extract the cached session keys and config from request extensions
    let session_keys = req
        .extensions()
        .get::<Arc<SessionKeys>>()
        .cloned()
        .ok_or_else(|| {
            (StatusCode::INTERNAL_SERVER_ERROR, "Session keys not found").into_response()
        })?;
    let config =
        req.extensions().get::<Config>().cloned().ok_or_else(|| {
            (StatusCode::INTERNAL_SERVER_ERROR, "Config not found").into_response()
        })?;

    let idle_timeout_secs = config.session_idle_timeout_minutes() * 60;
    let max_duration_secs = config.session_max_duration_hours() * 3600;

    // Helper: validate token AND check session expiry
    let validate = |token: &str| -> Result<SessionClaims, Box<Response>> {
        let key = session_keys
            .decoding
            .as_ref()
            .ok_or_else(|| Box::new(unauthorized_json(false, "Invalid session token")))?;
        let data =
            jsonwebtoken::decode::<SessionClaims>(token, key, &jsonwebtoken::Validation::default())
                .map_err(|_| Box::new(unauthorized_json(false, "Invalid session token")))?;

        let claims = data.claims;

        // SSE tickets (and any other purpose-scoped token) MUST NOT be
        // accepted as a session token.
        if claims.purpose.is_some() {
            return Err(Box::new(unauthorized_json(false, "Invalid session token")));
        }

        let now = jiff::Timestamp::now().as_second() as usize;

        // Check max session duration (since login)
        let session_elapsed = now.saturating_sub(claims.iat);
        if session_elapsed > max_duration_secs as usize {
            let mut log_cache = session_expiry_log().lock().unwrap();
            let dedup_key = format!("maxdur:{}", claims.sub);
            let should_log = log_cache
                .get(&dedup_key)
                .map(|t| t.elapsed() > std::time::Duration::from_secs(5))
                .unwrap_or(true);
            if should_log {
                tracing::info!(
                    "Session expired (max duration): user={}, elapsed={}s > max={}s",
                    claims.sub,
                    session_elapsed,
                    max_duration_secs
                );
                log_cache.insert(dedup_key, Instant::now());
            }
            log_cache.retain(|_, t| t.elapsed() < std::time::Duration::from_secs(10));
            return Err(Box::new(unauthorized_json(
                true,
                "Session expired: maximum duration reached. Please log in again.",
            )));
        }

        // Check idle timeout
        let idle_elapsed = now.saturating_sub(claims.last_active);
        if idle_elapsed > idle_timeout_secs as usize {
            // Dedup: only log once per user within a 5-second window
            // to avoid flooding logs from concurrent SSE connections.
            let mut log_cache = session_expiry_log().lock().unwrap();
            let dedup_key = format!("idle:{}", claims.sub);
            let should_log = log_cache
                .get(&dedup_key)
                .map(|t| t.elapsed() > std::time::Duration::from_secs(5))
                .unwrap_or(true);
            if should_log {
                tracing::info!(
                    "Session expired (idle timeout): user={}, idle={}s > timeout={}s",
                    claims.sub,
                    idle_elapsed,
                    idle_timeout_secs
                );
                log_cache.insert(dedup_key, Instant::now());
            }
            // Cleanup stale entries (>10s old)
            log_cache.retain(|_, t| t.elapsed() < std::time::Duration::from_secs(10));
            return Err(Box::new(unauthorized_json(
                true,
                "Session expired: inactivity timeout. Please log in again.",
            )));
        }

        Ok(claims)
    };

    // 1. Session cookie or 2. Authorization Bearer header.
    let session_token = 'token: {
        if let Some(cookie_str) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
            for part in cookie_str.split("; ") {
                if let Some(value) = part.strip_prefix("session=") {
                    break 'token Some(value.to_string());
                }
            }
        }
        if let Some(token) = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
        {
            break 'token Some(token.to_string());
        }
        None::<String>
    };

    // 3. SSE tickets are accepted ONLY as the `token` query parameter on
    //    `/api/stream`. Session tokens sent by query are rejected.
    //
    //    On `/api/stream`, a valid ticket takes precedence over an invalid
    //    session cookie/Bearer so that a stale cookie does not block the
    //    stream. If the ticket is also invalid, the original session error is
    //    returned (preserving `session_expired` when applicable).
    let claims = if path == "/api/stream" {
        match session_token.as_deref().map(&validate) {
            Some(Ok(claims)) => Some(claims),
            Some(Err(session_err)) => match query_token(req.uri().query()) {
                Some(ticket) => match session_keys.decoding.as_ref() {
                    Some(key) => match validate_sse_ticket(ticket, key) {
                        Ok(_) => None,
                        Err(_) => return Err(*session_err),
                    },
                    None => return Err(*session_err),
                },
                None => return Err(*session_err),
            },
            None => {
                let ticket = query_token(req.uri().query())
                    .ok_or_else(|| unauthorized_json(false, "Not authenticated"))?;
                let key = session_keys
                    .decoding
                    .as_ref()
                    .ok_or_else(|| unauthorized_json(false, "Invalid SSE ticket"))?;
                validate_sse_ticket(ticket, key)?;
                None
            }
        }
    } else if let Some(token) = session_token {
        Some(validate(&token).map_err(|e| *e)?)
    } else {
        return Err(unauthorized_json(false, "Not authenticated"));
    };

    // SSE ticket auth has no session claims to expose or refresh.
    let Some(claims) = claims else {
        return Ok(next.run(req).await);
    };

    // Expose the validated session claims to downstream handlers.
    req.extensions_mut().insert(claims.clone());

    // Run the request
    tracing::info!("🔒 auth_middleware: ejecutando handler para {}", path);
    let mut response = next.run(req).await;

    // SSE responses must not have their headers modified
    // to avoid buffering the stream (Axum buffers when middleware
    // touches headers on streaming responses)
    let is_sse = response
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.starts_with("text/event-stream"))
        .unwrap_or(false);

    tracing::info!(
        "🔒 auth_middleware: is_sse={}, content-type={:?}",
        is_sse,
        response.headers().get(axum::http::header::CONTENT_TYPE)
    );

    if is_sse {
        tracing::info!("🔒 auth_middleware: SSE detectado, retornando sin modificar headers");
        return Ok(response);
    }

    // WebSocket upgrade — no modificar headers (101 Switching Protocols)
    if response.status() == StatusCode::SWITCHING_PROTOCOLS {
        tracing::info!(
            "🔒 auth_middleware: WebSocket upgrade detectado, retornando sin modificar headers"
        );
        return Ok(response);
    }

    // Sliding session: if more than half the idle timeout has elapsed,
    // refresh the session cookie with a new `last_active` timestamp.
    let now = jiff::Timestamp::now().as_second() as usize;
    let sliding_threshold = (idle_timeout_secs as usize) / 2;
    if now.saturating_sub(claims.last_active) > sliding_threshold {
        let remaining_secs =
            (max_duration_secs as i64).saturating_sub(now.saturating_sub(claims.iat) as i64);
        // Defensivo: el middleware valida antes y con secreto vacío responde 401.
        let key = session_keys.encoding.as_ref().ok_or_else(|| {
            (StatusCode::INTERNAL_SERVER_ERROR, "Session refresh failed").into_response()
        })?;
        let new_token = encode(
            &Header::default(),
            &SessionClaims {
                last_active: now,
                ..claims
            },
            key,
        )
        .map_err(|_| {
            (StatusCode::INTERNAL_SERVER_ERROR, "Session refresh failed").into_response()
        })?;

        let cookie = Cookie::build(("session", new_token))
            .path("/")
            .http_only(true)
            .secure(!config.allow_insecure_cookies())
            .same_site(SameSite::Lax)
            .max_age(cookie::time::Duration::new(remaining_secs.max(0), 0))
            .build();

        response
            .headers_mut()
            .insert(header::SET_COOKIE, cookie.to_string().parse().unwrap());
    }

    Ok(response)
}

// ── Frontend static file handler ───────────────────────────

/// Resuelve de forma segura un `request_path` contra `root`.
///
/// Devuelve `Some(path)` **canónico** solo cuando el fichero resuelto existe,
/// es un fichero regular y queda **dentro** de `root` (tras canonicalizar, lo
/// que neutraliza segmentos `..`, rutas absolutas y enlaces simbólicos). En
/// cualquier otro caso devuelve `None`, de modo que el llamante pueda aplicar
/// el *fallback* SPA.
///
/// Los intentos percent-encoded (p. ej. `%2e%2e`) hoy no se decodifican: se
/// tratan como nombres literales de fichero, por lo que no existen en disco y
/// `canonicalize` falla, devolviendo `None` sin riesgo. Además, aunque en el
/// futuro se decodificaran, seguirían siendo seguros: tras `canonicalize` la
/// comprobación de prefijo (`canon.starts_with(&root_canon)`) descartaría
/// cualquier ruta que escapara de `root` (defensa en profundidad).
fn safe_static_path(root: &Path, request_path: &str) -> Option<PathBuf> {
    // Un byte NUL no es una ruta válida y podría truncar rutas en algunas APIs.
    if request_path.contains('\0') {
        return None;
    }

    let root_canon = root.canonicalize().ok()?;
    let candidate = root_canon.join(request_path.trim_start_matches('/'));
    let canon = candidate.canonicalize().ok()?;

    if canon.starts_with(&root_canon) && canon.is_file() {
        Some(canon)
    } else {
        None
    }
}

/// Devuelve el `content-type` asociado a la extensión de `path`.
fn content_type_for(path: &Path) -> &'static str {
    match path.extension().and_then(|ext| ext.to_str()).unwrap_or("") {
        "html" => "text/html",
        "css" => "text/css",
        "js" => "application/javascript",
        "json" => "application/json",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    }
}

/// Construye una `Response` con `status`, `content-type` y cuerpo dados.
///
/// Los headers son literales estáticos válidos, así que la construcción no
/// debería fallar; si lo hiciera, se degrada a un 500 en lugar de hacer panic.
fn static_response(status: StatusCode, content_type: &str, content: Vec<u8>) -> Response {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .body(axum::body::Body::from(content))
        .unwrap_or_else(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to build response",
            )
                .into_response()
        })
}

/// Sirve un fichero estático desde `root`, confinado a ese directorio.
///
/// Si `request_path` resuelve a un fichero válido dentro de `root`, se sirve con
/// su `content-type`. En caso contrario (ruta inexistente, directorio, intento
/// de *traversal* o ruta `api/`), se aplica el *fallback* SPA sirviendo
/// `root/index.html`; si este tampoco existe, se responde `404`.
async fn serve_static(root: &Path, request_path: &str) -> Response {
    let trimmed = request_path.trim_start_matches('/');
    // Se preserva el comportamiento previo: raíz vacía o rutas `api/` sirven
    // directamente el índice, sin intentar resolverlas en disco.
    let force_index = trimmed.is_empty() || trimmed.starts_with("api/");

    if !force_index {
        if let Some(file) = safe_static_path(root, request_path) {
            if let Ok(content) = tokio::fs::read(&file).await {
                return static_response(StatusCode::OK, content_type_for(&file), content);
            }
        }
    }

    match tokio::fs::read(root.join("index.html")).await {
        Ok(html) => static_response(StatusCode::OK, "text/html", html),
        Err(_) => (StatusCode::NOT_FOUND, "Frontend not built").into_response(),
    }
}

/// Handler `.fallback` del router: sirve el frontend desde `dist/`.
pub async fn frontend_handler(req: axum::extract::Request) -> impl IntoResponse {
    serve_static(Path::new("dist"), req.uri().path()).await
}

// ── Helpers ─────────────────────────────────────────────────

fn url_encode(s: &str) -> String {
    s.replace(' ', "%20")
        .replace('&', "%26")
        .replace('=', "%3D")
        .replace('?', "%3F")
}

// ── Routes ─────────────────────────────────────────────────

/// Issue an ephemeral SSE ticket for the authenticated session.
///
/// This handler is protected by the auth middleware (unlike other auth
/// routes), which validates the session and inserts its `SessionClaims` and
/// the signing secret into the request extensions.
async fn sse_token_h(
    Extension(claims): Extension<SessionClaims>,
    Extension(keys): Extension<Arc<SessionKeys>>,
) -> Response {
    let Some(encoding) = keys.encoding.as_ref() else {
        // Defensivo: el middleware valida antes y con secreto vacío responde 401.
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": "Failed to issue SSE ticket"})),
        )
            .into_response();
    };
    match issue_sse_ticket(&claims.sub, encoding) {
        Ok(token) => (
            StatusCode::OK,
            [(header::CACHE_CONTROL, "no-store")],
            Json(SseTicketResponse {
                token,
                expires_in: SSE_TICKET_TTL_SECS,
            }),
        )
            .into_response(),
        Err(e) => {
            // Defensivo: el middleware valida antes y con secreto vacío responde 401.
            tracing::error!("Failed to issue SSE ticket: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": "Failed to issue SSE ticket"})),
            )
                .into_response()
        }
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/auth/login", get(auth_login))
        .route("/api/auth/callback", get(auth_callback))
        .route("/api/auth/me", get(auth_me))
        .route("/api/auth/logout", get(auth_logout))
        .route("/api/auth/sse-token", get(sse_token_h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::Timestamp;

    // ── Cookie de sesión: flag Secure (change backend-hardening) ──

    /// RED (backend-hardening 1.2): con `secure = true` la cookie de sesión DEBE
    /// llevar el flag `Secure`. Hoy `build_session_cookie` lo ignora (comportamiento
    /// actual sin `Secure`), así que la aserción falla hasta aplicar el GREEN.
    #[test]
    fn build_session_cookie_secure_true_sets_secure_flag() {
        let cookie = build_session_cookie("token".into(), 3600, true);
        assert_eq!(
            cookie.secure(),
            Some(true),
            "cookie de sesión con secure=true debe incluir el flag Secure: {cookie}"
        );
    }

    /// Contrapartida (verde ya hoy): con `secure = false` la cookie NO debe llevar
    /// `Secure` (opt-out para desarrollo local por HTTP plano). Además el seam no
    /// debe cambiar las demás propiedades respecto del comportamiento actual.
    #[test]
    fn build_session_cookie_secure_false_omits_secure_flag() {
        let cookie = build_session_cookie("token".into(), 3600, false);
        assert!(
            !cookie.secure().unwrap_or(false),
            "cookie de sesión con secure=false no debe incluir Secure: {cookie}"
        );
        assert_eq!(cookie.name(), "session");
        assert_eq!(cookie.path(), Some("/"));
        assert_eq!(cookie.http_only(), Some(true));
        assert_eq!(cookie.same_site(), Some(SameSite::Lax));
    }

    // ── url_encode ───────────────────────────────────────────

    #[test]
    fn test_url_encode_spaces() {
        assert_eq!(url_encode("hello world"), "hello%20world");
    }

    #[test]
    fn test_url_encode_ampersand() {
        assert_eq!(url_encode("a&b"), "a%26b");
    }

    #[test]
    fn test_url_encode_equals() {
        assert_eq!(url_encode("key=value"), "key%3Dvalue");
    }

    #[test]
    fn test_url_encode_question_mark() {
        assert_eq!(url_encode("?query"), "%3Fquery");
    }

    #[test]
    fn test_url_encode_no_change() {
        assert_eq!(url_encode("simple"), "simple");
    }

    #[test]
    fn test_url_encode_empty() {
        assert_eq!(url_encode(""), "");
    }

    #[test]
    fn test_url_encode_mixed() {
        assert_eq!(url_encode("a b&c=d?e"), "a%20b%26c%3Dd%3Fe");
    }

    // ── SessionClaims helpers ────────────────────────────────

    fn make_claims(exp_offset_seconds: i64) -> SessionClaims {
        let now = Timestamp::now().as_second();
        SessionClaims {
            sub: "test_user".into(),
            name: "Test User".into(),
            email: "test@example.com".into(),
            iat: now as usize,
            last_active: now as usize,
            exp: (now + exp_offset_seconds) as usize,
            purpose: None,
        }
    }

    // ── Session token roundtrip ──────────────────────────────

    #[test]
    fn test_session_token_roundtrip() {
        let claims = make_claims(3600);
        let secret = "test_secret_key_12345";
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("should create token");
        assert!(!token.is_empty());

        let decoded = jsonwebtoken::decode::<SessionClaims>(
            &token,
            &jsonwebtoken::DecodingKey::from_secret(secret.as_ref()).expect("test key"),
            &jsonwebtoken::Validation::default(),
        )
        .expect("should verify");
        assert_eq!(decoded.claims.sub, "test_user");
        assert_eq!(decoded.claims.name, "Test User");
        assert_eq!(decoded.claims.email, "test@example.com");
        assert_eq!(decoded.claims.iat, claims.iat);
        assert_eq!(decoded.claims.last_active, claims.last_active);
    }

    #[test]
    fn test_session_token_invalid_secret() {
        let claims = make_claims(3600);
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret("correct_secret".as_ref()).expect("test key"),
        )
        .expect("should create token");
        let result = jsonwebtoken::decode::<SessionClaims>(
            &token,
            &jsonwebtoken::DecodingKey::from_secret("wrong_secret".as_ref()).expect("test key"),
            &jsonwebtoken::Validation::default(),
        );
        assert!(result.is_err());
    }

    #[test]
    fn test_session_token_expired() {
        let claims = SessionClaims {
            exp: (jiff::Timestamp::now().as_second() - 3600) as usize,
            ..make_claims(3600)
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret("secret".as_ref()).expect("test key"),
        )
        .expect("should create token");
        let result = jsonwebtoken::decode::<SessionClaims>(
            &token,
            &jsonwebtoken::DecodingKey::from_secret("secret".as_ref()).expect("test key"),
            &jsonwebtoken::Validation::default(),
        );
        assert!(result.is_err());
    }

    #[test]
    fn test_session_claims_sub_name_email() {
        let claims = SessionClaims {
            sub: "abc-123".into(),
            name: "John Doe".into(),
            email: "john@example.com".into(),
            iat: jiff::Timestamp::now().as_second() as usize,
            last_active: jiff::Timestamp::now().as_second() as usize,
            exp: (jiff::Timestamp::now().as_second() + 3600) as usize,
            purpose: None,
        };
        let secret = "my_secret";
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("should create token");

        let decoded = jsonwebtoken::decode::<SessionClaims>(
            &token,
            &jsonwebtoken::DecodingKey::from_secret(secret.as_ref()).expect("test key"),
            &jsonwebtoken::Validation::default(),
        )
        .expect("should verify");

        assert_eq!(decoded.claims.sub, "abc-123");
        assert_eq!(decoded.claims.name, "John Doe");
        assert_eq!(decoded.claims.email, "john@example.com");
        assert!(decoded.claims.exp > (jiff::Timestamp::now().as_second() as usize));
    }

    #[test]
    fn test_empty_secret_key_is_rejected() {
        assert!(EncodingKey::from_secret("".as_ref()).is_err());
        assert!(jsonwebtoken::DecodingKey::from_secret("".as_ref()).is_err());
    }

    // ── auth_me extract ──────────────────────────────────────

    #[test]
    fn test_auth_me_extract_from_cookie_header() {
        let secret = "test_secret_for_me_handler";
        let claims = make_claims(3600);
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("should create token");

        let extract = |t: &str| -> Option<serde_json::Value> {
            jsonwebtoken::decode::<SessionClaims>(
                t,
                &jsonwebtoken::DecodingKey::from_secret(secret.as_ref()).expect("test key"),
                &jsonwebtoken::Validation::default(),
            )
            .ok()
            .map(|d| {
                json!({
                    "authenticated": true,
                    "user": { "sub": d.claims.sub, "name": d.claims.name, "email": d.claims.email }
                })
            })
        };

        let result = extract(&token);
        assert!(result.is_some());
        let resp = result.unwrap();
        assert_eq!(resp["authenticated"], true);
        assert_eq!(resp["user"]["sub"], "test_user");
        assert_eq!(resp["user"]["name"], "Test User");
        assert_eq!(resp["user"]["email"], "test@example.com");
    }

    #[test]
    fn test_auth_me_extract_invalid_token_returns_none() {
        let secret = "secret";
        let extract = |t: &str| -> Option<serde_json::Value> {
            jsonwebtoken::decode::<SessionClaims>(
                t,
                &jsonwebtoken::DecodingKey::from_secret(secret.as_ref()).expect("test key"),
                &jsonwebtoken::Validation::default(),
            )
            .ok()
            .map(|d| {
                json!({
                    "authenticated": true,
                    "user": { "sub": d.claims.sub, "name": d.claims.name, "email": d.claims.email }
                })
            })
        };

        assert!(extract("invalid.token.here").is_none());
        assert!(extract("").is_none());
        assert!(extract("not-a-jwt").is_none());
    }

    #[test]
    fn test_auth_me_extract_expired_token() {
        let secret = "expired_secret_test";
        let claims = SessionClaims {
            exp: (jiff::Timestamp::now().as_second() - 3600) as usize,
            ..make_claims(3600)
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("should create token");

        let extract = |t: &str| -> Option<serde_json::Value> {
            jsonwebtoken::decode::<SessionClaims>(
                t,
                &jsonwebtoken::DecodingKey::from_secret(secret.as_ref()).expect("test key"),
                &jsonwebtoken::Validation::default(),
            )
            .ok()
            .map(|d| {
                json!({
                    "authenticated": true,
                    "user": { "sub": d.claims.sub, "name": d.claims.name, "email": d.claims.email }
                })
            })
        };

        assert!(extract(&token).is_none());
    }

    #[test]
    fn test_auth_me_different_secret_returns_none() {
        let claims = make_claims(3600);
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret("signing_secret".as_ref()).expect("test key"),
        )
        .expect("should create token");

        let extract = |t: &str| -> Option<serde_json::Value> {
            jsonwebtoken::decode::<SessionClaims>(
                t,
                &jsonwebtoken::DecodingKey::from_secret("different_secret".as_ref())
                    .expect("test key"),
                &jsonwebtoken::Validation::default(),
            )
            .ok()
            .map(|d| {
                json!({
                    "authenticated": true,
                    "user": { "sub": d.claims.sub, "name": d.claims.name, "email": d.claims.email }
                })
            })
        };

        assert!(extract(&token).is_none());
    }

    // ── auth_me session expiry enforcement ──────────────────

    #[test]
    fn test_auth_me_active_session_returns_authenticated() {
        let secret = "test_secret";
        let now = jiff::Timestamp::now().as_second() as usize;
        let claims = SessionClaims {
            sub: "user".into(),
            name: "U".into(),
            email: "u@u.com".into(),
            iat: now - 60,        // 1 minute ago
            last_active: now - 5, // 5 seconds ago
            exp: now + 3600,      // 1 hour from now
            purpose: None,
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("should create token");

        let idle_timeout_secs: u64 = 30 * 60; // 30 min
        let max_duration_secs: u64 = 24 * 3600; // 24 h

        let extract = |t: &str| -> Result<serde_json::Value, Box<crate::auth::Response>> {
            let data = jsonwebtoken::decode::<SessionClaims>(
                t,
                &jsonwebtoken::DecodingKey::from_secret(secret.as_ref()).expect("test key"),
                &jsonwebtoken::Validation::default(),
            )
            .map_err(|_| {
                Box::new(crate::auth::unauthorized_json(
                    false,
                    "Invalid session token",
                ))
            })?;
            let c = data.claims;
            let now = jiff::Timestamp::now().as_second() as usize;

            let idle_elapsed = now.saturating_sub(c.last_active);
            if idle_elapsed > idle_timeout_secs as usize {
                return Err(Box::new(crate::auth::unauthorized_json(
                    true,
                    "Session expired: inactivity timeout. Please log in again.",
                )));
            }

            let session_elapsed = now.saturating_sub(c.iat);
            if session_elapsed > max_duration_secs as usize {
                return Err(Box::new(crate::auth::unauthorized_json(
                    true,
                    "Session expired: maximum duration reached. Please log in again.",
                )));
            }

            Ok(json!({
                "authenticated": true,
                "user": { "sub": c.sub, "name": c.name, "email": c.email },
                "session": {
                    "idle_remaining_secs": (idle_timeout_secs as usize).saturating_sub(now - c.last_active),
                    "session_remaining_secs": (max_duration_secs as usize).saturating_sub(now - c.iat),
                }
            }))
        };

        let result = extract(&token);
        assert!(result.is_ok());
        let resp = result.unwrap();
        assert_eq!(resp["authenticated"], true);
        assert_eq!(resp["user"]["sub"], "user");
        assert!(resp["session"]["idle_remaining_secs"].as_u64().unwrap() > 0);
        assert!(resp["session"]["session_remaining_secs"].as_u64().unwrap() > 0);
    }

    /// RED (saturating-expiry #262): un token con `iat`/`last_active` en el
    /// futuro NO debe provocar underflow (panic) al calcular los restantes.
    /// Hoy la resta entre `now` y `claims.last_active` (usize) underflowa en builds
    /// debug → `attempt to subtract with overflow`.
    #[tokio::test]
    async fn test_auth_me_future_timestamps_does_not_panic() {
        let secret = "test_secret";
        let now = jiff::Timestamp::now().as_second() as usize;
        let claims = SessionClaims {
            sub: "user".into(),
            name: "U".into(),
            email: "u@u.com".into(),
            iat: now + 600,         // 10 minutes in the future
            last_active: now + 600, // 10 minutes in the future
            exp: now + 600,         // 10 minutes in the future
            purpose: None,
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("should create token");

        let config = Config {
            oidc_client_secret: Some(secret.to_string()),
            session_idle_timeout_minutes: Some(30),
            session_max_duration_hours: Some(24),
            ..Default::default()
        };
        let state = crate::test_support::test_app_state(config, crate::db::test_pool());

        let app = Router::new()
            .route("/api/auth/me", get(auth_me))
            .with_state(state);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/auth/me")
                    .header("cookie", format!("session={}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["authenticated"], true);
        assert!(json["session"]["idle_remaining_secs"].as_u64().unwrap() > 0);
        assert!(json["session"]["session_remaining_secs"].as_u64().unwrap() > 0);
    }

    #[test]
    fn test_auth_me_idle_timeout_rejected() {
        let secret = "test_secret";
        let now = jiff::Timestamp::now().as_second() as usize;
        let claims = SessionClaims {
            sub: "user".into(),
            name: "U".into(),
            email: "u@u.com".into(),
            iat: now - 3600,         // 1 hour ago
            last_active: now - 1861, // > 30 min idle (31 min + 1s buffer)
            exp: now + 3600,
            purpose: None,
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("should create token");

        let idle_timeout_secs: u64 = 30 * 60; // 30 min
        let max_duration_secs: u64 = 24 * 3600; // 24 h

        let extract = |t: &str| -> Result<serde_json::Value, Box<crate::auth::Response>> {
            let data = jsonwebtoken::decode::<SessionClaims>(
                t,
                &jsonwebtoken::DecodingKey::from_secret(secret.as_ref()).expect("test key"),
                &jsonwebtoken::Validation::default(),
            )
            .map_err(|_| {
                Box::new(crate::auth::unauthorized_json(
                    false,
                    "Invalid session token",
                ))
            })?;
            let c = data.claims;
            let now = jiff::Timestamp::now().as_second() as usize;

            let idle_elapsed = now.saturating_sub(c.last_active);
            if idle_elapsed > idle_timeout_secs as usize {
                return Err(Box::new(crate::auth::unauthorized_json(
                    true,
                    "Session expired: inactivity timeout. Please log in again.",
                )));
            }

            let session_elapsed = now.saturating_sub(c.iat);
            if session_elapsed > max_duration_secs as usize {
                return Err(Box::new(crate::auth::unauthorized_json(
                    true,
                    "Session expired: maximum duration reached. Please log in again.",
                )));
            }

            Ok(json!({"authenticated": true}))
        };

        let result = extract(&token);
        assert!(result.is_err());
        let resp = result.unwrap_err();
        assert_eq!(resp.status(), axum::http::StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn test_auth_me_max_duration_rejected() {
        let secret = "test_secret";
        let now = jiff::Timestamp::now().as_second() as usize;
        let claims = SessionClaims {
            sub: "user".into(),
            name: "U".into(),
            email: "u@u.com".into(),
            iat: now - 25 * 3600,  // 25 hours ago (> 24h max)
            last_active: now - 10, // 10 seconds ago (within idle)
            exp: now + 3600,
            purpose: None,
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("should create token");

        let idle_timeout_secs: u64 = 30 * 60; // 30 min
        let max_duration_secs: u64 = 24 * 3600; // 24 h

        let extract = |t: &str| -> Result<serde_json::Value, Box<crate::auth::Response>> {
            let data = jsonwebtoken::decode::<SessionClaims>(
                t,
                &jsonwebtoken::DecodingKey::from_secret(secret.as_ref()).expect("test key"),
                &jsonwebtoken::Validation::default(),
            )
            .map_err(|_| {
                Box::new(crate::auth::unauthorized_json(
                    false,
                    "Invalid session token",
                ))
            })?;
            let c = data.claims;
            let now = jiff::Timestamp::now().as_second() as usize;

            let idle_elapsed = now.saturating_sub(c.last_active);
            if idle_elapsed > idle_timeout_secs as usize {
                return Err(Box::new(crate::auth::unauthorized_json(
                    true,
                    "Session expired: inactivity timeout. Please log in again.",
                )));
            }

            let session_elapsed = now.saturating_sub(c.iat);
            if session_elapsed > max_duration_secs as usize {
                return Err(Box::new(crate::auth::unauthorized_json(
                    true,
                    "Session expired: maximum duration reached. Please log in again.",
                )));
            }

            Ok(json!({"authenticated": true}))
        };

        let result = extract(&token);
        assert!(result.is_err());
        let resp = result.unwrap_err();
        assert_eq!(resp.status(), axum::http::StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn test_auth_me_invalid_token_returns_unauthenticated() {
        let secret = "test_secret";
        let idle_timeout_secs: u64 = 30 * 60;
        let max_duration_secs: u64 = 24 * 3600;

        let extract = |t: &str| -> Result<serde_json::Value, Box<crate::auth::Response>> {
            let data = jsonwebtoken::decode::<SessionClaims>(
                t,
                &jsonwebtoken::DecodingKey::from_secret(secret.as_ref()).expect("test key"),
                &jsonwebtoken::Validation::default(),
            )
            .map_err(|_| {
                Box::new(crate::auth::unauthorized_json(
                    false,
                    "Invalid session token",
                ))
            })?;
            let c = data.claims;
            let now = jiff::Timestamp::now().as_second() as usize;

            let idle_elapsed = now.saturating_sub(c.last_active);
            if idle_elapsed > idle_timeout_secs as usize {
                return Err(Box::new(crate::auth::unauthorized_json(
                    true,
                    "Session expired: inactivity timeout. Please log in again.",
                )));
            }

            let session_elapsed = now.saturating_sub(c.iat);
            if session_elapsed > max_duration_secs as usize {
                return Err(Box::new(crate::auth::unauthorized_json(
                    true,
                    "Session expired: maximum duration reached. Please log in again.",
                )));
            }

            Ok(json!({"authenticated": true}))
        };

        assert!(extract("invalid.token.here").is_err());
        assert!(extract("").is_err());
        assert!(extract("not-a-jwt").is_err());
    }

    // ── Cookie parsing ───────────────────────────────────────

    #[test]
    fn test_cookie_value_extraction() {
        let cookie_str = "session=eyJhbGciOiJIUzI1NiJ9.test-token; path=/; HttpOnly";
        let found = cookie_str
            .split("; ")
            .find_map(|part| part.strip_prefix("session="));
        assert_eq!(found, Some("eyJhbGciOiJIUzI1NiJ9.test-token"));
    }

    #[test]
    fn test_cookie_value_missing() {
        let cookie_str = "other=value; path=/";
        let found = cookie_str
            .split("; ")
            .find_map(|part| part.strip_prefix("session="));
        assert!(found.is_none());
    }

    #[test]
    fn test_cookie_value_empty() {
        let cookie_str = "session=; path=/";
        let found = cookie_str
            .split("; ")
            .find_map(|part| part.strip_prefix("session="));
        assert_eq!(found, Some(""));
    }

    // ── Logout ───────────────────────────────────────────────

    #[test]
    fn test_logout_clears_cookie() {
        let cookie = Cookie::build(("session", ""))
            .path("/")
            .http_only(true)
            .max_age(cookie::time::Duration::new(0, 0))
            .build();
        let cookie_str = cookie.to_string();
        assert!(cookie_str.contains("session="));
        assert!(cookie_str.contains("Max-Age=0"));
    }

    // ── Session token with special chars ─────────────────────

    #[test]
    fn test_session_token_roundtrip_with_special_chars() {
        let now = jiff::Timestamp::now().as_second() as usize;
        let claims = SessionClaims {
            sub: "user|with|pipes".into(),
            name: "José María".into(),
            email: "test+alias@example.com".into(),
            iat: now,
            last_active: now,
            exp: (jiff::Timestamp::now().as_second() + 3600) as usize,
            purpose: None,
        };
        let secret = "s3cr3t_k3y!@#$%";
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("should create token");

        let decoded = jsonwebtoken::decode::<SessionClaims>(
            &token,
            &jsonwebtoken::DecodingKey::from_secret(secret.as_ref()).expect("test key"),
            &jsonwebtoken::Validation::default(),
        )
        .expect("should verify");

        assert_eq!(decoded.claims.sub, "user|with|pipes");
        assert_eq!(decoded.claims.name, "José María");
        assert_eq!(decoded.claims.email, "test+alias@example.com");
        assert_eq!(decoded.claims.iat, now);
        assert_eq!(decoded.claims.last_active, now);
    }

    // ── Session expiry validation ────────────────────────────

    #[test]
    fn test_session_idle_timeout_rejection() {
        let idle_timeout_secs: u64 = 30;
        let now = jiff::Timestamp::now().as_second() as usize;
        let claims = SessionClaims {
            sub: "user".into(),
            name: "U".into(),
            email: "u@u.com".into(),
            iat: now - 3600,
            last_active: now - 31,
            exp: now + 3600,
            purpose: None,
        };
        let secret = "test_secret";
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("should create token");

        let decoded = jsonwebtoken::decode::<SessionClaims>(
            &token,
            &jsonwebtoken::DecodingKey::from_secret(secret.as_ref()).expect("test key"),
            &jsonwebtoken::Validation::default(),
        )
        .expect("should verify");

        let idle_elapsed = jiff::Timestamp::now().as_second() as usize - decoded.claims.last_active;
        assert!(
            idle_elapsed > idle_timeout_secs as usize,
            "idle_elapsed={} should exceed timeout={}",
            idle_elapsed,
            idle_timeout_secs
        );
    }

    #[test]
    fn test_session_max_duration_rejection() {
        let max_duration_secs: u64 = 3600;
        let now = jiff::Timestamp::now().as_second() as usize;
        let claims = SessionClaims {
            sub: "user".into(),
            name: "U".into(),
            email: "u@u.com".into(),
            iat: now - 3601,
            last_active: now - 10,
            exp: now + 3600,
            purpose: None,
        };
        let secret = "test_secret";
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("should create token");

        let decoded = jsonwebtoken::decode::<SessionClaims>(
            &token,
            &jsonwebtoken::DecodingKey::from_secret(secret.as_ref()).expect("test key"),
            &jsonwebtoken::Validation::default(),
        )
        .expect("should verify");

        let session_elapsed = jiff::Timestamp::now().as_second() as usize - decoded.claims.iat;
        assert!(
            session_elapsed > max_duration_secs as usize,
            "session_elapsed={} should exceed max={}",
            session_elapsed,
            max_duration_secs
        );
    }

    #[test]
    fn test_session_iat_and_last_active_present() {
        let now = jiff::Timestamp::now().as_second() as usize;
        let claims = SessionClaims {
            sub: "user".into(),
            name: "U".into(),
            email: "u@u.com".into(),
            iat: now,
            last_active: now,
            exp: now + 3600,
            purpose: None,
        };
        assert_eq!(claims.iat, now);
        assert_eq!(claims.last_active, now);
        assert!(claims.exp > now);
    }

    #[test]
    fn test_session_sliding_window_refresh_updates_last_active() {
        let now = jiff::Timestamp::now().as_second() as usize;
        let original = SessionClaims {
            sub: "user".into(),
            name: "U".into(),
            email: "u@u.com".into(),
            iat: now - 1800,
            last_active: now - 120,
            exp: now + 3600,
            purpose: None,
        };

        let refreshed = SessionClaims {
            last_active: now,
            ..original.clone()
        };

        assert_eq!(refreshed.sub, original.sub);
        assert_eq!(refreshed.iat, original.iat);
        assert_eq!(refreshed.exp, original.exp);
        assert_eq!(refreshed.last_active, now);
        assert!(refreshed.last_active > original.last_active);
    }

    #[test]
    fn test_session_iat_never_changes_on_refresh() {
        let now = jiff::Timestamp::now().as_second() as usize;
        let original = SessionClaims {
            sub: "user".into(),
            name: "U".into(),
            email: "u@u.com".into(),
            iat: now - 7200,
            last_active: now - 60,
            exp: now + 3600,
            purpose: None,
        };

        let mut claims = original.clone();
        for _ in 0..5 {
            claims = SessionClaims {
                last_active: jiff::Timestamp::now().as_second() as usize,
                ..claims
            };
            assert_eq!(claims.iat, original.iat);
        }
    }

    // ── Auth middleware SSE sliding session tests ────────────

    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    /// Helper: create a session token whose `last_active` is past the
    /// sliding threshold so that the middleware will attempt a refresh.
    fn make_session_token_for_sliding(secret: &str, idle_timeout_minutes: u64) -> (String, String) {
        let now = jiff::Timestamp::now().as_second() as usize;
        let sliding_threshold = (idle_timeout_minutes * 60 / 2) as usize;
        let claims = SessionClaims {
            sub: "sse_test_user".into(),
            name: "SSE Test".into(),
            email: "sse@test.com".into(),
            iat: now - 3600,                          // 1 hour ago
            last_active: now - sliding_threshold - 5, // past sliding threshold
            exp: now + 3600,                          // valid 1 more hour
            purpose: None,
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("should create session token");
        (token, secret.to_string())
    }

    // ── SSE test: middleware must NOT add Set-Cookie ──────────

    async fn sse_handler() -> Response {
        Response::builder()
            .status(200)
            .header("content-type", "text/event-stream")
            .body(Body::from("data: test\n\n"))
            .unwrap()
    }

    #[tokio::test]
    async fn test_middleware_does_not_modify_sse_headers() {
        let idle_timeout_minutes = 1u64;
        let secret = "test_sse_secret_12345";
        let config = crate::config::Config {
            session_idle_timeout_minutes: Some(idle_timeout_minutes),
            session_max_duration_hours: Some(24),
            ..Default::default()
        };

        let (token, secret) = make_session_token_for_sliding(secret, idle_timeout_minutes);
        let session_keys = Arc::new(SessionKeys {
            encoding: hmac_encoding_key(&secret),
            decoding: hmac_decoding_key(&secret),
        });
        let config_clone = config.clone();

        let app = Router::new()
            .route("/api/updates", axum::routing::get(sse_handler))
            .layer(axum::middleware::from_fn(
                move |headers: HeaderMap,
                      mut req: axum::extract::Request,
                      next: middleware::Next| {
                    let s = session_keys.clone();
                    let c = config_clone.clone();
                    async move {
                        req.extensions_mut().insert(s);
                        req.extensions_mut().insert(c);
                        auth_middleware(headers, req, next).await
                    }
                },
            ));

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/updates")
                    .header("cookie", format!("session={}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        // SSE responses MUST NOT have the Set-Cookie header
        assert!(
            !response.headers().contains_key(header::SET_COOKIE),
            "SSE response should not contain Set-Cookie header, but it did"
        );
        assert_eq!(response.headers()["content-type"], "text/event-stream");
        assert_eq!(response.status(), StatusCode::OK);
    }

    // ── WebSocket test: middleware must NOT add Set-Cookie ────

    async fn websocket_upgrade_handler() -> Response {
        Response::builder()
            .status(StatusCode::SWITCHING_PROTOCOLS)
            .header("upgrade", "websocket")
            .header("connection", "upgrade")
            .header("sec-websocket-accept", "dGhlIHNhbXBsZSBub25jZQ==")
            .body(Body::empty())
            .unwrap()
    }

    #[tokio::test]
    async fn test_middleware_does_not_modify_websocket_response() {
        let idle_timeout_minutes = 1u64;
        let secret = "test_ws_secret_12345";
        let config = crate::config::Config {
            session_idle_timeout_minutes: Some(idle_timeout_minutes),
            session_max_duration_hours: Some(24),
            ..Default::default()
        };

        let (token, secret) = make_session_token_for_sliding(secret, idle_timeout_minutes);
        let session_keys = Arc::new(SessionKeys {
            encoding: hmac_encoding_key(&secret),
            decoding: hmac_decoding_key(&secret),
        });
        let config_clone = config.clone();

        let app = Router::new()
            .route("/api/ws", axum::routing::get(websocket_upgrade_handler))
            .layer(axum::middleware::from_fn(
                move |headers: HeaderMap,
                      mut req: axum::extract::Request,
                      next: middleware::Next| {
                    let s = session_keys.clone();
                    let c = config_clone.clone();
                    async move {
                        req.extensions_mut().insert(s);
                        req.extensions_mut().insert(c);
                        auth_middleware(headers, req, next).await
                    }
                },
            ));

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/ws")
                    .header("cookie", format!("session={}", token))
                    .header("upgrade", "websocket")
                    .header("connection", "upgrade")
                    .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
                    .header("sec-websocket-version", "13")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        // WebSocket upgrade responses MUST NOT have the Set-Cookie header
        assert!(
            !response.headers().contains_key(header::SET_COOKIE),
            "WebSocket upgrade response should not contain Set-Cookie header, but it did"
        );
        assert_eq!(response.status(), StatusCode::SWITCHING_PROTOCOLS);
    }

    // ── Non-SSE test: middleware MUST add Set-Cookie ─────────

    async fn json_handler() -> Response {
        Response::builder()
            .status(200)
            .header("content-type", "application/json")
            .body(Body::from(r#"{"containers":[]}"#))
            .unwrap()
    }

    #[tokio::test]
    async fn test_middleware_does_modify_non_sse_headers() {
        let idle_timeout_minutes = 1u64;
        let secret = "test_json_secret_12345";
        let config = crate::config::Config {
            session_idle_timeout_minutes: Some(idle_timeout_minutes),
            session_max_duration_hours: Some(24),
            ..Default::default()
        };

        let (token, secret) = make_session_token_for_sliding(secret, idle_timeout_minutes);
        let session_keys = Arc::new(SessionKeys {
            encoding: hmac_encoding_key(&secret),
            decoding: hmac_decoding_key(&secret),
        });
        let config_clone = config.clone();

        let app = Router::new()
            .route("/api/containers", axum::routing::get(json_handler))
            .layer(axum::middleware::from_fn(
                move |headers: HeaderMap,
                      mut req: axum::extract::Request,
                      next: middleware::Next| {
                    let s = session_keys.clone();
                    let c = config_clone.clone();
                    async move {
                        req.extensions_mut().insert(s);
                        req.extensions_mut().insert(c);
                        auth_middleware(headers, req, next).await
                    }
                },
            ));

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/containers")
                    .header("cookie", format!("session={}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        // Non-SSE responses SHOULD have the Set-Cookie header
        assert!(
            response.headers().contains_key(header::SET_COOKIE),
            "Non-SSE response should contain Set-Cookie header, but it did not"
        );
        assert_eq!(response.headers()["content-type"], "application/json");
        assert_eq!(response.status(), StatusCode::OK);
    }

    // ── Future timestamps: no sliding refresh ────────────────
    //
    // Scenario: "Timestamps futuros no disparan el refresco deslizante".
    // Con `last_active` en el futuro, `now.saturating_sub(last_active) == 0`
    // no supera el umbral, así que el middleware NO debe refrescar la cookie.

    #[tokio::test]
    async fn test_middleware_future_timestamps_no_sliding_refresh() {
        let idle_timeout_minutes = 1u64;
        let secret = "test_future_secret_12345";
        let config = crate::config::Config {
            session_idle_timeout_minutes: Some(idle_timeout_minutes),
            session_max_duration_hours: Some(24),
            ..Default::default()
        };

        // `iat`, `last_active` y `exp` diez minutos en el futuro.
        let future = jiff::Timestamp::now().as_second() as usize + 600;
        let claims = SessionClaims {
            sub: "future_test_user".into(),
            name: "Future Test".into(),
            email: "future@test.com".into(),
            iat: future,
            last_active: future,
            exp: future,
            purpose: None,
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("should create session token");

        let session_keys = Arc::new(SessionKeys {
            encoding: hmac_encoding_key(secret),
            decoding: hmac_decoding_key(secret),
        });
        let config_clone = config.clone();

        let app = Router::new()
            .route("/api/containers", axum::routing::get(json_handler))
            .layer(axum::middleware::from_fn(
                move |headers: HeaderMap,
                      mut req: axum::extract::Request,
                      next: middleware::Next| {
                    let s = session_keys.clone();
                    let c = config_clone.clone();
                    async move {
                        req.extensions_mut().insert(s);
                        req.extensions_mut().insert(c);
                        auth_middleware(headers, req, next).await
                    }
                },
            ));

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/containers")
                    .header("cookie", format!("session={}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        // No se refresca la cookie: `now.saturating_sub(last_active) == 0`
        // no supera el umbral deslizante.
        assert!(
            !response.headers().contains_key(header::SET_COOKIE),
            "Future timestamps should not trigger a sliding refresh (no Set-Cookie), but it did"
        );
        assert_eq!(response.status(), StatusCode::OK);
    }

    // ── Servido de estáticos (endurecimiento path traversal) ─
    //
    // `frontend_handler` es un envoltorio fino sobre `serve_static`; aquí se
    // ejercita la lógica resolviendo contra un `root` temporal, que es
    // equivalente a `dist/` en producción.

    const INDEX_MARKER: &str = "<html>SPA_INDEX_MARKER</html>";
    const ASSET_BODY: &str = "console.log('asset-marker');";
    const OUTSIDE_SECRET: &str = "OUTSIDE_SECRET_MARKER";

    /// Crea `root/` con `index.html` y `assets/app.js`, más un fichero
    /// `outside.txt` situado **fuera** de `root` (no debe ser servible).
    fn static_fixture() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().join("root");
        std::fs::create_dir_all(root.join("assets")).expect("mkdir assets");
        std::fs::write(root.join("index.html"), INDEX_MARKER).expect("write index");
        std::fs::write(root.join("assets/app.js"), ASSET_BODY).expect("write asset");
        std::fs::write(dir.path().join("outside.txt"), OUTSIDE_SECRET).expect("write outside");
        (dir, root)
    }

    async fn body_string(resp: Response) -> String {
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .expect("read body");
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[test]
    fn safe_static_path_allows_file_inside_root() {
        let (_dir, root) = static_fixture();
        let resolved = safe_static_path(&root, "/assets/app.js");
        assert!(
            resolved.is_some(),
            "un asset dentro de root debe resolverse"
        );
        assert!(resolved
            .expect("resolved")
            .starts_with(root.canonicalize().expect("canonicalize root")));
    }

    #[test]
    fn safe_static_path_rejects_parent_traversal() {
        let (_dir, root) = static_fixture();
        assert!(safe_static_path(&root, "/../outside.txt").is_none());
    }

    #[test]
    fn safe_static_path_rejects_deep_parent_traversal() {
        let (_dir, root) = static_fixture();
        assert!(safe_static_path(&root, "/../../etc/passwd").is_none());
    }

    #[test]
    fn safe_static_path_rejects_absolute_path() {
        let (_dir, root) = static_fixture();
        assert!(safe_static_path(&root, "/etc/passwd").is_none());
    }

    #[test]
    fn safe_static_path_rejects_percent_encoded_traversal() {
        let (_dir, root) = static_fixture();
        assert!(safe_static_path(&root, "/%2e%2e/%2e%2e/etc/passwd").is_none());
    }

    #[test]
    fn safe_static_path_rejects_nul_byte() {
        let (_dir, root) = static_fixture();
        assert!(safe_static_path(&root, "\0").is_none());
    }

    #[test]
    fn safe_static_path_rejects_directory_root() {
        // `/` resuelve al propio directorio raíz: no es un fichero, así que se
        // devuelve `None` y el handler cae al fallback SPA (`index.html`).
        let (_dir, root) = static_fixture();
        assert!(safe_static_path(&root, "/").is_none());
    }

    #[test]
    fn safe_static_path_rejects_unknown_client_route() {
        let (_dir, root) = static_fixture();
        assert!(safe_static_path(&root, "/dashboard").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn safe_static_path_rejects_symlink_escaping_root() {
        // Un symlink *dentro* de `root` que apunta a un fichero externo no debe
        // servirse: `canonicalize` resuelve el enlace a su destino real y la
        // comprobación de prefijo detecta que queda fuera de `root`.
        use std::os::unix::fs::symlink;

        let (dir, root) = static_fixture();
        symlink(dir.path().join("outside.txt"), root.join("link_out.txt")).expect("symlink");
        assert!(safe_static_path(&root, "/link_out.txt").is_none());
    }

    #[test]
    fn safe_static_path_rejects_sibling_prefix_directory() {
        // Un directorio hermano cuyo nombre comparte el prefijo (`dist-evil`
        // frente a `dist`) no debe confundirse con `root`: la comprobación de
        // prefijo es por componente de ruta, no por prefijo textual.
        let dir = tempfile::tempdir().expect("tempdir");
        let dist = dir.path().join("dist");
        let evil = dir.path().join("dist-evil");
        std::fs::create_dir_all(&dist).expect("mkdir dist");
        std::fs::create_dir_all(&evil).expect("mkdir dist-evil");
        std::fs::write(evil.join("secret.txt"), OUTSIDE_SECRET).expect("write secret");
        assert!(safe_static_path(&dist, "/../dist-evil/secret.txt").is_none());
    }

    #[tokio::test]
    async fn serve_static_serves_existing_asset() {
        let (_dir, root) = static_fixture();
        let resp = serve_static(&root, "/assets/app.js").await;
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers()[header::CONTENT_TYPE],
            "application/javascript"
        );
        assert!(body_string(resp).await.contains(ASSET_BODY));
    }

    #[tokio::test]
    async fn serve_static_traversal_falls_back_to_spa_index() {
        let (_dir, root) = static_fixture();
        let resp = serve_static(&root, "/../outside.txt").await;
        // No se sirve el fichero externo: cae al fallback SPA.
        let body = body_string(resp).await;
        assert!(
            !body.contains(OUTSIDE_SECRET),
            "no debe filtrarse el contenido de un fichero fuera de root"
        );
        assert!(body.contains(INDEX_MARKER), "debe servir el fallback SPA");
    }

    #[tokio::test]
    async fn serve_static_client_route_falls_back_to_spa_index() {
        let (_dir, root) = static_fixture();
        let resp = serve_static(&root, "/dashboard").await;
        assert_eq!(resp.status(), StatusCode::OK);
        assert!(body_string(resp).await.contains(INDEX_MARKER));
    }

    #[tokio::test]
    async fn serve_static_root_serves_spa_index() {
        let (_dir, root) = static_fixture();
        let resp = serve_static(&root, "/").await;
        assert_eq!(resp.status(), StatusCode::OK);
        assert!(body_string(resp).await.contains(INDEX_MARKER));
    }

    #[tokio::test]
    async fn serve_static_missing_index_returns_404() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().join("empty");
        std::fs::create_dir_all(&root).expect("mkdir root");
        let resp = serve_static(&root, "/dashboard").await;
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    // ── SSE ticket auth (change sse-token-auth) ──────────────

    fn sse_ticket_config() -> Config {
        Config {
            session_idle_timeout_minutes: Some(30),
            session_max_duration_hours: Some(24),
            ..Default::default()
        }
    }

    fn make_sse_session_token(secret: &str, sub: &str) -> String {
        let now = jiff::Timestamp::now().as_second() as usize;
        let claims = SessionClaims {
            sub: sub.into(),
            name: "SSE User".into(),
            email: "sse@example.com".into(),
            iat: now,
            last_active: now,
            exp: now + 3600,
            purpose: None,
        };
        encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("session token")
    }

    fn make_sse_ticket_with_purpose(
        secret: &str,
        sub: &str,
        purpose: &str,
        exp_offset_secs: i64,
    ) -> String {
        let now = jiff::Timestamp::now().as_second();
        let claims = SseTicketClaims {
            sub: sub.into(),
            purpose: purpose.into(),
            iat: now as usize,
            exp: (now + exp_offset_secs) as usize,
        };
        encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("sse ticket")
    }

    fn make_sse_ticket(secret: &str, sub: &str, exp_offset_secs: i64) -> String {
        make_sse_ticket_with_purpose(secret, sub, "sse", exp_offset_secs)
    }

    fn make_sse_session_token_expired(secret: &str) -> String {
        let now = jiff::Timestamp::now().as_second() as usize;
        let claims = SessionClaims {
            sub: "expired-user".into(),
            name: "Expired User".into(),
            email: "expired@example.com".into(),
            iat: now - 7200,
            last_active: now - 3600, // > 30 min idle timeout
            exp: now + 3600,
            purpose: None,
        };
        encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("expired session token")
    }

    fn sse_ticket_test_app(secret: &str, config: Config) -> Router {
        let session_keys = Arc::new(SessionKeys {
            encoding: hmac_encoding_key(secret),
            decoding: hmac_decoding_key(secret),
        });
        let config_clone = config.clone();
        Router::new()
            .route("/api/auth/sse-token", get(sse_token_h))
            .route("/api/stream", get(sse_handler))
            .route("/api/containers", get(json_handler))
            .layer(axum::middleware::from_fn(
                move |headers: HeaderMap,
                      mut req: axum::extract::Request,
                      next: middleware::Next| {
                    let s = session_keys.clone();
                    let c = config_clone.clone();
                    async move {
                        req.extensions_mut().insert(s);
                        req.extensions_mut().insert(c);
                        auth_middleware(headers, req, next).await
                    }
                },
            ))
    }

    #[tokio::test]
    async fn test_sse_token_emission_with_session() {
        let secret = "sse_ticket_emission_secret";
        let session_token = make_sse_session_token(secret, "user-1");
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/auth/sse-token")
                    .header("cookie", format!("session={}", session_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");

        let body = body_string(response).await;
        let json: serde_json::Value = serde_json::from_str(&body).expect("json body");
        assert_eq!(json["expires_in"], 60);
        let ticket = json["token"].as_str().expect("token").to_string();
        assert_ne!(
            ticket, session_token,
            "el ticket no debe ser el JWT de sesión"
        );

        let decoded = jsonwebtoken::decode::<SseTicketClaims>(
            &ticket,
            &jsonwebtoken::DecodingKey::from_secret(secret.as_ref()).expect("test key"),
            &jsonwebtoken::Validation::default(),
        )
        .expect("ticket válido");
        assert_eq!(decoded.claims.purpose, "sse");
        assert_eq!(decoded.claims.exp - decoded.claims.iat, 60);
    }

    #[tokio::test]
    async fn test_sse_token_emission_without_session_is_401() {
        let app = sse_ticket_test_app("sse_no_session_secret", sse_ticket_config());
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/auth/sse-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn test_issue_sse_ticket_empty_secret_fails() {
        // Contrato #255: con secreto vacío no se puede construir la clave de
        // firma, de modo que la emisión de tickets falla en cerrado (el handler
        // responde 500). Aquí verificamos que no existe clave de firma.
        let keys = SessionKeys {
            encoding: hmac_encoding_key(""),
            decoding: hmac_decoding_key(""),
        };
        assert!(keys.encoding.is_none());
    }

    #[tokio::test]
    async fn emission_without_key_returns_500() {
        // Secreto vacío ⇒ sin clave de firma: la emisión de sesión falla en
        // cerrado (500 "Session creation failed").
        let keys = SessionKeys {
            encoding: hmac_encoding_key(""),
            decoding: hmac_decoding_key(""),
        };
        let error =
            session_encoding_key(&keys).expect_err("sin clave de firma la emisión debe fallar");
        assert_eq!(error.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = body_string(error).await;
        assert!(
            body.contains("Session creation failed"),
            "el cuerpo del 500 debe indicar el fallo de creación de sesión: {body}"
        );
    }

    #[tokio::test]
    async fn test_middleware_empty_secret_returns_401() {
        let app = sse_ticket_test_app("", sse_ticket_config());
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/containers")
                    .header(header::COOKIE, "session=whatever")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_sse_ticket_valid_in_stream() {
        let secret = "sse_ticket_stream_secret";
        let ticket = make_sse_ticket(secret, "user-1", 60);
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/stream?token={}", ticket))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "text/event-stream"
        );
    }

    #[tokio::test]
    async fn test_session_jwt_in_query_is_rejected() {
        let secret = "sse_query_session_secret";
        let session_token = make_sse_session_token(secret, "user-1");
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/stream?token={}", session_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_sse_ticket_outside_stream_is_rejected() {
        let secret = "sse_outside_secret";
        let ticket = make_sse_ticket(secret, "user-1", 60);
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/containers?token={}", ticket))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_sse_ticket_expired_is_rejected() {
        let secret = "sse_expired_secret";
        let ticket = make_sse_ticket(secret, "user-1", -10);
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/stream?token={}", ticket))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_sse_ticket_as_cookie_is_rejected() {
        let secret = "sse_cookie_secret";
        let ticket = make_sse_ticket(secret, "user-1", 60);
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/stream")
                    .header("cookie", format!("session={}", ticket))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_sse_ticket_as_bearer_is_rejected() {
        let secret = "sse_bearer_secret";
        let ticket = make_sse_ticket(secret, "user-1", 60);
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/stream")
                    .header("authorization", format!("Bearer {}", ticket))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_session_cookie_authenticates_stream() {
        let secret = "sse_cookie_session_secret";
        let session_token = make_sse_session_token(secret, "user-1");
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/stream")
                    .header("cookie", format!("session={}", session_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "text/event-stream"
        );
    }

    #[tokio::test]
    async fn test_session_bearer_authenticates_api() {
        let secret = "test_bearer_session_secret";
        let session_token = make_sse_session_token(secret, "user-1");
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/containers")
                    .header("authorization", format!("Bearer {}", session_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn test_session_claims_with_purpose_are_rejected() {
        let secret = "sse_purpose_secret";
        let now = jiff::Timestamp::now().as_second() as usize;
        let claims = SessionClaims {
            sub: "user-1".into(),
            name: "SSE User".into(),
            email: "sse@example.com".into(),
            iat: now,
            last_active: now,
            exp: now + 3600,
            purpose: Some("sse".into()),
        };
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(secret.as_ref()).expect("test key"),
        )
        .expect("token");
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/containers")
                    .header("cookie", format!("session={}", token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn test_sse_ticket_does_not_decode_as_session_claims() {
        let secret = "sse_decode_secret";
        let ticket = make_sse_ticket(secret, "user-1", 60);
        let result = jsonwebtoken::decode::<SessionClaims>(
            &ticket,
            &jsonwebtoken::DecodingKey::from_secret(secret.as_ref()).expect("test key"),
            &jsonwebtoken::Validation::default(),
        );
        assert!(
            result.is_err(),
            "un ticket SSE no debe decodificar como SessionClaims"
        );
    }

    // ── Precedencia sesión/ticket en /api/stream ─────────────

    #[tokio::test]
    async fn test_invalid_session_cookie_with_valid_ticket_authenticates_stream() {
        let secret = "invalid_cookie_valid_ticket_secret";
        let ticket = make_sse_ticket(secret, "sse-user", 60);
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/stream?token={}", ticket))
                    .header("cookie", "session=not-a-valid-jwt")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "text/event-stream"
        );
    }

    #[tokio::test]
    async fn test_invalid_session_cookie_with_invalid_ticket_is_401() {
        let secret = "invalid_cookie_invalid_ticket_secret";
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/stream?token=not-a-ticket")
                    .header("cookie", "session=not-a-valid-jwt")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_expired_session_cookie_with_invalid_ticket_preserves_session_expired() {
        let secret = "expired_cookie_invalid_ticket_secret";
        let session_token = make_sse_session_token_expired(secret);
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/stream?token=not-a-ticket")
                    .header("cookie", format!("session={}", session_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let body = body_string(response).await;
        let json: serde_json::Value = serde_json::from_str(&body).expect("json body");
        assert_eq!(
            json["session_expired"], true,
            "el error de sesión no debe enmascararse cuando el ticket tampoco es válido"
        );
    }

    // ── Ticket inválido por purpose / secreto ────────────────

    #[tokio::test]
    async fn test_sse_ticket_with_wrong_purpose_is_rejected() {
        let secret = "wrong_purpose_secret";
        let ticket = make_sse_ticket_with_purpose(secret, "sse-user", "other", 60);
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/stream?token={}", ticket))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_sse_ticket_signed_with_wrong_secret_is_rejected() {
        let ticket = make_sse_ticket("wrong_secret", "sse-user", 60);
        let app = sse_ticket_test_app("right_secret", sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/stream?token={}", ticket))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn test_sse_token_emission_with_bearer_session() {
        let secret = "sse_bearer_emission_secret";
        let session_token = make_sse_session_token(secret, "user-1");
        let app = sse_ticket_test_app(secret, sse_ticket_config());

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/auth/sse-token")
                    .header("authorization", format!("Bearer {}", session_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    }

    // ── query_token ──────────────────────────────────────────

    #[test]
    fn query_token_extracts_token_from_multiple_params() {
        assert_eq!(
            query_token(Some("foo=1&token=abc&bar=2")).map(|s| s.to_string()),
            Some("abc".to_string())
        );
    }

    #[test]
    fn query_token_returns_none_without_token() {
        assert_eq!(
            query_token(Some("foo=1&bar=2")).map(|s| s.to_string()),
            None
        );
    }

    #[test]
    fn query_token_returns_empty_value() {
        assert_eq!(
            query_token(Some("token=")).map(|s| s.to_string()),
            Some(String::new())
        );
    }

    #[test]
    fn query_token_returns_none_without_query() {
        assert_eq!(query_token(None).map(|s| s.to_string()), None);
    }

    // ── Helpers de clave HMAC (change hmac-key-cache) ─────────

    #[test]
    fn hmac_keys_none_for_empty_secret() {
        assert!(hmac_encoding_key("").is_none());
        assert!(hmac_decoding_key("").is_none());
    }

    #[test]
    fn hmac_keys_none_for_whitespace_secret() {
        assert!(hmac_encoding_key("   ").is_none());
        assert!(hmac_decoding_key("   ").is_none());
    }

    #[test]
    fn hmac_keys_some_for_valid_secret() {
        assert!(hmac_encoding_key("secreto-valido").is_some());
        assert!(hmac_decoding_key("secreto-valido").is_some());
    }
}
