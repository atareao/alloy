use bollard::Docker;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::sync::{broadcast, Mutex, Notify};

use axum::extract::FromRef;
use jsonwebtoken::{DecodingKey, EncodingKey};

use crate::config::Config;
use crate::db::DbPool;
use crate::models::*;
use crate::workers::CachedContainers;

pub type OidcStates = Arc<Mutex<HashMap<String, (String, std::time::Instant)>>>;

/// Contenedores en estado terminal `failed-stopped` (rollback que tampoco
/// arrancó). El worker de updates los salta aunque `has_update` siga siendo
/// `true`, hasta una intervención explícita del operador (design D9).
///
/// Newtype sobre el set para poder extraerlo con `State<TerminalFailed>` sin
/// ambigüedad con otros `Arc<Mutex<HashSet<String>>>` del `AppState`
/// (p. ej. `update_in_progress`).
#[derive(Clone, Default)]
pub struct TerminalFailed(pub Arc<Mutex<HashSet<String>>>);

/// Contenedores cuyo último intento de update acabó en rollback para un digest
/// remoto concreto (anti-churn, design D10). El worker los salta mientras el
/// digest remoto resuelto coincida con el registrado; si el digest cambia
/// (nueva versión publicada) vuelve a intentarlo.
///
/// Newtype sobre el mapa `nombre → digest intentado` para poder extraerlo con
/// `State<RolledBackGuard>` sin ambigüedad con otros
/// `Arc<Mutex<HashMap<String, String>>>` del `AppState`.
#[derive(Clone, Default)]
pub struct RolledBackGuard(pub Arc<Mutex<HashMap<String, String>>>);

pub fn http_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("Failed to create reqwest::Client")
    })
}

/// JWT Validator estilo PocketID (oxinbox).
/// Obtiene las JWKS del issuer y valida tokens Bearer con RSA256.
#[derive(Clone)]
pub struct JwtValidator {
    cache: Arc<std::sync::RwLock<JwksCache>>,
    issuer: String,
    client_id: String,
    ttl: std::time::Duration,
    min_refetch_interval: std::time::Duration,
    last_refresh: Arc<std::sync::Mutex<Option<std::time::Instant>>>,
    refresh_gate: Arc<tokio::sync::Mutex<()>>,
}

#[derive(Clone)]
struct JwksCache {
    /// Claves cacheadas: (kid opcional, DecodingKey).
    keys: Vec<(Option<String>, jsonwebtoken::DecodingKey)>,
    /// Instante del último fetch exitoso; `None` = nunca se ha obtenido.
    fetched_at: Option<std::time::Instant>,
}

impl JwksCache {
    fn empty() -> Self {
        Self {
            keys: Vec::new(),
            fetched_at: None,
        }
    }
}

const DEFAULT_JWKS_TTL: std::time::Duration = std::time::Duration::from_secs(15 * 60);

pub const DEFAULT_MIN_REFETCH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);

impl JwtValidator {
    pub fn new(issuer: &str, client_id: &str) -> Self {
        Self::with_ttl(issuer, client_id, DEFAULT_JWKS_TTL)
    }

    /// Constructor con TTL configurable (útil en tests para forzar caducidad).
    pub fn with_ttl(issuer: &str, client_id: &str, ttl: std::time::Duration) -> Self {
        Self::with_limits(issuer, client_id, ttl, DEFAULT_MIN_REFETCH_INTERVAL)
    }

    /// Constructor con TTL y ventana mínima entre refetches por `kid`
    /// desconocido (rate-limit, change `jwks-refetch-rate-limit`).
    pub fn with_limits(
        issuer: &str,
        client_id: &str,
        ttl: std::time::Duration,
        min_refetch_interval: std::time::Duration,
    ) -> Self {
        Self {
            cache: Arc::new(std::sync::RwLock::new(JwksCache::empty())),
            issuer: issuer.to_string(),
            client_id: client_id.to_string(),
            ttl,
            min_refetch_interval,
            last_refresh: Arc::new(std::sync::Mutex::new(None)),
            refresh_gate: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    /// Decisión pura de refresco: la caché se refresca si está vacía/nunca
    /// obtenida, si ha caducado según TTL, o si el `kid` del token es conocido
    /// pero no está presente en la caché. Un token sin `kid` (`None`) no exige
    /// refresco por sí mismo (se intenta contra las claves cacheadas).
    ///
    /// Nota: esta es la decisión básica. El throttle por ventana mínima entre
    /// refetches por `kid` desconocido (change `jwks-refetch-rate-limit`) se
    /// aplica solo dentro de `validate_token`, vía `decide_refresh`.
    pub fn needs_refresh(&self, kid: Option<&str>, now: std::time::Instant) -> bool {
        let cache = self.cache.read().unwrap_or_else(|e| e.into_inner());
        Self::cache_needs_refresh(&cache, kid, now, self.ttl)
    }

    fn cache_needs_refresh(
        cache: &JwksCache,
        kid: Option<&str>,
        now: std::time::Instant,
        ttl: std::time::Duration,
    ) -> bool {
        let Some(fetched_at) = cache.fetched_at else {
            return true;
        };
        if cache.keys.is_empty() {
            return true;
        }
        if now.saturating_duration_since(fetched_at) >= ttl {
            return true;
        }
        match kid {
            Some(k) => !cache
                .keys
                .iter()
                .any(|(cached_kid, _)| cached_kid.as_deref() == Some(k)),
            None => false,
        }
    }

    /// Decisión pura de refresco con throttle (change
    /// `jwks-refetch-rate-limit`): la caducidad por TTL o la caché vacía
    /// siempre refrescan; un `kid` desconocido solo refresca si han pasado
    /// al menos `window` desde el último intento (o si nunca hubo intento).
    fn decide_refresh(
        expired: bool,
        cache_empty: bool,
        unknown_kid: bool,
        last_refresh: Option<std::time::Instant>,
        now: std::time::Instant,
        window: std::time::Duration,
    ) -> bool {
        if expired || cache_empty {
            return true;
        }
        if unknown_kid {
            return last_refresh.is_none_or(|t| now.saturating_duration_since(t) >= window);
        }
        false
    }

    /// Motivo de refresco según el estado actual de la caché. Lee los locks
    /// y los suelta antes de devolver (nunca cruza un `.await`).
    fn refresh_reason(&self, kid: Option<&str>, now: std::time::Instant) -> (bool, bool, bool) {
        let cache = self.cache.read().unwrap_or_else(|e| e.into_inner());
        let expired = cache
            .fetched_at
            .is_some_and(|fetched_at| now.saturating_duration_since(fetched_at) >= self.ttl);
        let cache_empty = cache.keys.is_empty();
        let unknown_kid = kid.is_some_and(|k| {
            !cache
                .keys
                .iter()
                .any(|(cached_kid, _)| cached_kid.as_deref() == Some(k))
        });
        (expired, cache_empty, unknown_kid)
    }

    fn last_refresh_value(&self) -> Option<std::time::Instant> {
        *self.last_refresh.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Marca el intento de refetch (`last_refresh = Some(now)`) ANTES del
    /// fetch, para que el throttle se arme aunque el fetch falle.
    fn mark_refresh_attempt(&self, now: std::time::Instant) {
        *self.last_refresh.lock().unwrap_or_else(|e| e.into_inner()) = Some(now);
    }

    pub async fn fetch_jwks(&self) -> Result<(), String> {
        let jwks_url = format!(
            "{}/.well-known/jwks.json",
            self.issuer.trim_end_matches('/')
        );
        let client = http_client();
        let resp: serde_json::Value = client
            .get(&jwks_url)
            .send()
            .await
            .map_err(|e| format!("failed to fetch JWKS: {e}"))?
            .json()
            .await
            .map_err(|e| format!("failed to parse JWKS response: {e}"))?;

        let keys = resp["keys"]
            .as_array()
            .ok_or_else(|| "JWKS response missing 'keys' array".to_string())?;

        let mut decoding_keys: Vec<(Option<String>, jsonwebtoken::DecodingKey)> = Vec::new();
        for key in keys {
            if let (Some(n), Some(e)) = (
                key["n"].as_str().and_then(|s| {
                    base64::Engine::decode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, s)
                        .ok()
                }),
                key["e"].as_str().and_then(|s| {
                    base64::Engine::decode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, s)
                        .ok()
                }),
            ) {
                let dk = jsonwebtoken::DecodingKey::from_rsa_raw_components(&n, &e);
                let kid = key["kid"].as_str().map(|s| s.to_string());
                decoding_keys.push((kid, dk));
            }
        }

        tracing::info!(
            count = decoding_keys.len(),
            "JWKS fetched from {}",
            jwks_url
        );
        let mut cache = self.cache.write().unwrap_or_else(|e| e.into_inner());
        cache.keys = decoding_keys;
        cache.fetched_at = Some(std::time::Instant::now());
        Ok(())
    }

    pub async fn validate_token(&self, token: &str) -> Result<JwtClaims, String> {
        let header_kid = jsonwebtoken::decode_header(token).ok().and_then(|h| h.kid);

        let now = std::time::Instant::now();
        if self.needs_refresh(header_kid.as_deref(), now) {
            // Single-flight: un solo fetch en vuelo; el resto espera al gate
            // y reevalúa contra la caché ya refrescada. El gate (tokio Mutex)
            // es el único guard que cruza el await; ningún RwLock/std Mutex
            // de caché o throttle se sostiene a través del fetch.
            let _gate = self.refresh_gate.lock().await;
            let now = std::time::Instant::now();
            let (expired, empty, unknown) = self.refresh_reason(header_kid.as_deref(), now);
            let last = self.last_refresh_value();
            if Self::decide_refresh(
                expired,
                empty,
                unknown,
                last,
                now,
                self.min_refetch_interval,
            ) {
                self.mark_refresh_attempt(now);
                self.fetch_jwks().await?;
            }
        }

        let keys: Vec<(Option<String>, jsonwebtoken::DecodingKey)> = {
            let cache = self.cache.read().unwrap_or_else(|e| e.into_inner());
            cache.keys.clone()
        };

        let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::RS256);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[&self.client_id]);
        validation.validate_exp = true;

        // Si el token trae kid y hay coincidencia exacta, valida solo contra esa clave.
        if let Some(ref kid) = header_kid {
            if let Some((_, key)) = keys
                .iter()
                .find(|(cached_kid, _)| cached_kid.as_deref() == Some(kid.as_str()))
            {
                let data = jsonwebtoken::decode::<JwtClaims>(token, key, &validation)
                    .map_err(|_| "no matching JWK found for token".to_string())?;
                return Ok(data.claims);
            }
            // kid presente pero no encontrado tras (posible) refresh: error.
            return Err("no matching JWK found for token".to_string());
        }

        // Token sin kid: itera sobre todas las claves cacheadas (comportamiento previo).
        for (_, key) in &keys {
            if let Ok(data) = jsonwebtoken::decode::<JwtClaims>(token, key, &validation) {
                return Ok(data.claims);
            }
        }
        Err("no matching JWK found for token".to_string())
    }

    /// Costura de test: siembra la caché con claves y un `fetched_at` controlado.
    /// Permite probar `needs_refresh` y la lógica de refresco sin red.
    #[cfg(test)]
    fn seed_cache(
        &self,
        keys: Vec<(Option<String>, jsonwebtoken::DecodingKey)>,
        fetched_at: std::time::Instant,
    ) {
        let mut cache = self.cache.write().unwrap_or_else(|e| e.into_inner());
        cache.keys = keys;
        cache.fetched_at = Some(fetched_at);
    }

    /// Costura de test: siembra el instante del último refetch por `kid`
    /// desconocido (ventana de throttle), sin tocar la caché.
    #[cfg(test)]
    fn seed_last_refresh(&self, at: std::time::Instant) {
        *self.last_refresh.lock().unwrap_or_else(|e| e.into_inner()) = Some(at);
    }

    /// Costura de test: número de claves en caché.
    #[cfg(test)]
    fn cache_len(&self) -> usize {
        let cache = self.cache.read().unwrap_or_else(|e| e.into_inner());
        cache.keys.len()
    }
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct OidcMetadata {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub userinfo_endpoint: String,
    pub issuer: String,
    #[serde(rename = "jwks_uri")]
    pub jwks_uri: String,
}

/// Claves HMAC cacheadas para firmar y validar sesiones y tickets SSE.
///
/// Se construyen una sola vez al arrancar a partir de la configuración OIDC.
/// Con un secreto ausente, vacío o en blanco ambas claves son `None`, de modo
/// que la emisión falla en cerrado (`500`) y la validación en cerrado (`401`).
#[derive(Clone)]
pub struct SessionKeys {
    pub encoding: Option<EncodingKey>,
    pub decoding: Option<DecodingKey>,
}

impl SessionKeys {
    /// Construye las claves a partir de la configuración recibida.
    ///
    /// No usa `Config::oidc_client_secret()` (que hace `expect`) para no
    /// abortar cuando el secreto está ausente: un secreto ausente, vacío o en
    /// blanco produce `None` en ambas claves.
    pub fn from_config(config: &Config) -> Self {
        let secret = config.oidc_client_secret.as_deref().unwrap_or("");
        Self {
            encoding: crate::auth::hmac_encoding_key(secret),
            decoding: crate::auth::hmac_decoding_key(secret),
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub docker: Docker,
    pub config: Config,
    /// Claves HMAC cacheadas (una sola construcción al arrancar).
    pub session_keys: Arc<SessionKeys>,
    pub tx: broadcast::Sender<StateEvent>,
    pub oidc_states: OidcStates,
    pub oidc_metadata: Option<OidcMetadata>,
    pub jwt_validator: JwtValidator,
    pub update_history: Arc<Mutex<Vec<UpdateHistoryEntry>>>,
    pub update_policies: Arc<Mutex<Vec<UpdatePolicy>>>,

    pub cached_containers: CachedContainers,
    pub settings: Arc<Mutex<Settings>>,
    pub db: DbPool,
    /// Set of container names currently being updated by the scheduler.
    /// The state worker checks this set and skips notifications for these
    /// containers to avoid duplicate alerts during scheduled updates.
    pub update_in_progress: Arc<Mutex<HashSet<String>>>,
    /// Contenedores en estado terminal `failed-stopped` que el worker de
    /// updates debe saltar hasta intervención explícita del operador.
    pub terminal_failed: TerminalFailed,
    /// Contenedores cuyo último update acabó en rollback para un digest remoto
    /// concreto: el worker los salta hasta que cambie la versión remota o haya
    /// intervención explícita del operador (anti-churn, design D10).
    pub rolled_back: RolledBackGuard,
    /// Progress cache for batch check/update operations.
    /// Stores the latest BatchProgress counters.
    pub progress_cache: Arc<Mutex<BatchProgress>>,
    /// Cancellation flag for batch check/update operations.
    /// Set to true when the user clicks Cancel; checked between iterations.
    pub cancel_check: Arc<AtomicBool>,
    /// Notify mechanism for long-polling state endpoint.
    /// When state or progress changes, notify_waiters() wakes up
    /// the GET /api/state handler so it returns immediately.
    pub state_notify: Arc<Notify>,
    /// Broadcast channel for batch update progress (`update-progress` SSE event).
    pub progress_tx: broadcast::Sender<UpdateProgress>,
    /// Broadcast channel for UI notifications (`notification` SSE event).
    pub notif_tx: broadcast::Sender<NotifEvent>,
    /// Broadcast channel for incremental container state changes
    /// (`container-event` SSE event).
    pub container_event_tx: broadcast::Sender<ContainerEvent>,
}

// FromRef implementations so handlers can extract individual types via State extractor
impl axum::extract::FromRef<AppState> for Docker {
    fn from_ref(state: &AppState) -> Self {
        state.docker.clone()
    }
}

impl axum::extract::FromRef<AppState> for Config {
    fn from_ref(state: &AppState) -> Self {
        state.config.clone()
    }
}

impl FromRef<AppState> for Arc<SessionKeys> {
    fn from_ref(state: &AppState) -> Self {
        state.session_keys.clone()
    }
}

impl axum::extract::FromRef<AppState> for broadcast::Sender<StateEvent> {
    fn from_ref(state: &AppState) -> Self {
        state.tx.clone()
    }
}

impl axum::extract::FromRef<AppState> for broadcast::Sender<UpdateProgress> {
    fn from_ref(state: &AppState) -> Self {
        state.progress_tx.clone()
    }
}

impl axum::extract::FromRef<AppState> for broadcast::Sender<NotifEvent> {
    fn from_ref(state: &AppState) -> Self {
        state.notif_tx.clone()
    }
}

impl axum::extract::FromRef<AppState> for broadcast::Sender<ContainerEvent> {
    fn from_ref(state: &AppState) -> Self {
        state.container_event_tx.clone()
    }
}

impl axum::extract::FromRef<AppState> for Arc<Mutex<Vec<UpdateHistoryEntry>>> {
    fn from_ref(state: &AppState) -> Self {
        state.update_history.clone()
    }
}

impl axum::extract::FromRef<AppState> for Arc<Mutex<Vec<UpdatePolicy>>> {
    fn from_ref(state: &AppState) -> Self {
        state.update_policies.clone()
    }
}

impl axum::extract::FromRef<AppState> for TerminalFailed {
    fn from_ref(state: &AppState) -> Self {
        state.terminal_failed.clone()
    }
}

impl axum::extract::FromRef<AppState> for RolledBackGuard {
    fn from_ref(state: &AppState) -> Self {
        state.rolled_back.clone()
    }
}

impl axum::extract::FromRef<AppState> for OidcStates {
    fn from_ref(state: &AppState) -> Self {
        state.oidc_states.clone()
    }
}

impl axum::extract::FromRef<AppState> for Option<OidcMetadata> {
    fn from_ref(state: &AppState) -> Self {
        state.oidc_metadata.clone()
    }
}

impl axum::extract::FromRef<AppState> for JwtValidator {
    fn from_ref(state: &AppState) -> Self {
        state.jwt_validator.clone()
    }
}

impl axum::extract::FromRef<AppState> for CachedContainers {
    fn from_ref(state: &AppState) -> Self {
        state.cached_containers.clone()
    }
}

impl axum::extract::FromRef<AppState> for Arc<Mutex<Settings>> {
    fn from_ref(state: &AppState) -> Self {
        state.settings.clone()
    }
}

impl axum::extract::FromRef<AppState> for DbPool {
    fn from_ref(state: &AppState) -> Self {
        state.db.clone()
    }
}

impl axum::extract::FromRef<AppState> for Arc<Mutex<BatchProgress>> {
    fn from_ref(state: &AppState) -> Self {
        state.progress_cache.clone()
    }
}

impl axum::extract::FromRef<AppState> for Arc<AtomicBool> {
    fn from_ref(state: &AppState) -> Self {
        state.cancel_check.clone()
    }
}

impl axum::extract::FromRef<AppState> for Arc<Notify> {
    fn from_ref(state: &AppState) -> Self {
        state.state_notify.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    // ── OidcMetadata deserialization ─────────────────────────

    #[test]
    fn test_oidc_metadata_deserialize_full() {
        let json = r#"{
            "authorization_endpoint": "https://auth.example.com/authorize",
            "token_endpoint": "https://auth.example.com/token",
            "userinfo_endpoint": "https://auth.example.com/userinfo",
            "issuer": "https://auth.example.com",
            "jwks_uri": "https://auth.example.com/.well-known/jwks.json"
        }"#;
        let meta: OidcMetadata = serde_json::from_str(json).unwrap();
        assert_eq!(
            meta.authorization_endpoint,
            "https://auth.example.com/authorize"
        );
        assert_eq!(meta.token_endpoint, "https://auth.example.com/token");
        assert_eq!(meta.userinfo_endpoint, "https://auth.example.com/userinfo");
        assert_eq!(meta.issuer, "https://auth.example.com");
        assert_eq!(
            meta.jwks_uri,
            "https://auth.example.com/.well-known/jwks.json"
        );
    }

    #[test]
    fn test_oidc_metadata_deserialize_minimal() {
        let json = r#"{
            "authorization_endpoint": "https://auth.example.com/authorize",
            "token_endpoint": "https://auth.example.com/token",
            "userinfo_endpoint": "https://auth.example.com/userinfo",
            "issuer": "https://auth.example.com",
            "jwks_uri": "https://auth.example.com/.well-known/jwks.json"
        }"#;
        let meta: OidcMetadata = serde_json::from_str(json).unwrap();
        assert_eq!(meta.issuer, "https://auth.example.com");
    }

    #[test]
    fn test_oidc_metadata_jwks_uri_rename() {
        // Verify the serde rename attribute works
        let json = r#"{
            "authorization_endpoint": "https://auth.example.com/authorize",
            "token_endpoint": "https://auth.example.com/token",
            "userinfo_endpoint": "https://auth.example.com/userinfo",
            "issuer": "https://auth.example.com",
            "jwks_uri": "https://keys.example.com/jwks"
        }"#;
        let meta: OidcMetadata = serde_json::from_str(json).unwrap();
        assert_eq!(meta.jwks_uri, "https://keys.example.com/jwks");
    }

    #[test]
    fn test_oidc_metadata_rejects_missing_fields() {
        let json = r#"{
            "authorization_endpoint": "https://auth.example.com/authorize"
        }"#;
        let result: Result<OidcMetadata, _> = serde_json::from_str(json);
        assert!(result.is_err());
    }

    #[test]
    fn test_oidc_metadata_rejects_empty_string() {
        let result: Result<OidcMetadata, _> = serde_json::from_str("");
        assert!(result.is_err());
    }

    // ── JwtValidator ─────────────────────────────────────────

    #[test]
    fn test_jwt_validator_new() {
        let validator = JwtValidator::new("https://issuer.test", "client-123");
        assert_eq!(validator.issuer, "https://issuer.test");
        assert_eq!(validator.client_id, "client-123");
    }

    #[test]
    fn test_jwt_validator_new_empty_jwks() {
        let validator = JwtValidator::new("https://issuer.test", "client-123");
        assert_eq!(validator.cache_len(), 0);
    }

    // ── JwtValidator::needs_refresh (change jwks-key-rotation) ──
    // Costura de test: `seed_cache` siembra claves + `fetched_at`; `needs_refresh`
    // es puro (recibe `now`) y no toca red.

    fn dummy_decoding_key() -> jsonwebtoken::DecodingKey {
        // Clave dummy válida para el tipo; `needs_refresh` solo compara `kid`.
        jsonwebtoken::DecodingKey::from_rsa_raw_components(&[1, 2, 3], &[1, 0, 1])
    }

    #[test]
    fn needs_refresh_known_kid_fresh_cache_does_not_refresh() {
        let v = JwtValidator::with_ttl(
            "https://issuer.test",
            "client-123",
            std::time::Duration::from_secs(60),
        );
        let now = std::time::Instant::now();
        v.seed_cache(vec![(Some("known".into()), dummy_decoding_key())], now);
        assert!(!v.needs_refresh(Some("known"), now));
    }

    #[test]
    fn needs_refresh_new_kid_unknown_triggers_refresh() {
        let v = JwtValidator::with_ttl(
            "https://issuer.test",
            "client-123",
            std::time::Duration::from_secs(60),
        );
        let now = std::time::Instant::now();
        v.seed_cache(vec![(Some("old".into()), dummy_decoding_key())], now);
        assert!(v.needs_refresh(Some("new"), now));
    }

    #[test]
    fn needs_refresh_unknown_kid_triggers_refresh() {
        let v = JwtValidator::with_ttl(
            "https://issuer.test",
            "client-123",
            std::time::Duration::from_secs(60),
        );
        let now = std::time::Instant::now();
        v.seed_cache(vec![(Some("old".into()), dummy_decoding_key())], now);
        assert!(v.needs_refresh(Some("unknown"), now));
    }

    #[test]
    fn needs_refresh_no_kid_fresh_cache_does_not_require_refresh() {
        let v = JwtValidator::with_ttl(
            "https://issuer.test",
            "client-123",
            std::time::Duration::from_secs(60),
        );
        let now = std::time::Instant::now();
        v.seed_cache(vec![(Some("known".into()), dummy_decoding_key())], now);
        assert!(!v.needs_refresh(None, now));
    }

    #[test]
    fn needs_refresh_ttl_within_window_does_not_refresh() {
        let v = JwtValidator::with_ttl(
            "https://issuer.test",
            "client-123",
            std::time::Duration::from_secs(60),
        );
        let now = std::time::Instant::now();
        // Caché obtenida hace 10 s con TTL 60 s.
        let fetched_at = now - std::time::Duration::from_secs(10);
        v.seed_cache(
            vec![(Some("known".into()), dummy_decoding_key())],
            fetched_at,
        );
        assert!(!v.needs_refresh(Some("known"), now));
    }

    #[test]
    fn needs_refresh_ttl_expired_triggers_refresh() {
        let v = JwtValidator::with_ttl(
            "https://issuer.test",
            "client-123",
            std::time::Duration::from_secs(60),
        );
        let now = std::time::Instant::now();
        // Caché obtenida hace más de 60 s.
        let fetched_at = now - std::time::Duration::from_secs(61);
        v.seed_cache(
            vec![(Some("known".into()), dummy_decoding_key())],
            fetched_at,
        );
        assert!(v.needs_refresh(Some("known"), now));
    }

    #[test]
    fn needs_refresh_empty_cache_triggers_refresh() {
        let v = JwtValidator::with_ttl(
            "https://issuer.test",
            "client-123",
            std::time::Duration::from_secs(60),
        );
        let now = std::time::Instant::now();
        // Validador recién construido: cached_at None, keys vacías.
        assert!(v.needs_refresh(Some("new"), now));
        assert!(v.needs_refresh(None, now));
    }

    #[test]
    fn needs_refresh_unknown_kid_on_fresh_cache_requires_refresh() {
        // Cobertura unitaria de la decisión de refresco: un `kid` ausente en una
        // caché fresca fuerza un refresh. El tope "un solo refetch y luego error"
        // se cubre en integración (`unknown_kid_refreshes_once_and_errors`), donde
        // `validate_token` realiza el refetch real contra un JWKS local.
        let cache = JwksCache {
            keys: vec![(Some("old".to_string()), dummy_decoding_key())],
            fetched_at: Some(std::time::Instant::now()),
        };
        let now = std::time::Instant::now();
        assert!(JwtValidator::cache_needs_refresh(
            &cache,
            Some("unknown"),
            now,
            std::time::Duration::from_secs(60)
        ));
    }

    // ── JwtValidator::decide_refresh (change jwks-refetch-rate-limit) ──
    //
    // Requirement de coalescencia del spec `auth/jwks` («Refetch JWKS ante
    // kid desconocido acotado», change `jwks-refetch-rate-limit`, #308): los
    // kid desconocidos concurrentes comparten un único refetch y, tras ese
    // intento, el throttle acota los siguientes a uno por ventana. La
    // decisión pura que lo gobierna es `decide_refresh`: caducidad o caché
    // vacía siempre refrescan; un kid desconocido solo fuera de la ventana
    // (o sin intento previo). Sin motivo, nunca refresca.

    #[test]
    fn decide_refresh_expired_always_allows() {
        let now = Instant::now();
        assert!(JwtValidator::decide_refresh(
            true,
            false,
            false,
            Some(now),
            now,
            Duration::from_secs(60)
        ));
    }

    #[test]
    fn decide_refresh_empty_cache_allows() {
        let now = Instant::now();
        assert!(JwtValidator::decide_refresh(
            false,
            true,
            false,
            Some(now),
            now,
            Duration::from_secs(60)
        ));
    }

    #[test]
    fn decide_refresh_unknown_kid_without_previous_attempt_allows() {
        let now = Instant::now();
        assert!(JwtValidator::decide_refresh(
            false,
            false,
            true,
            None,
            now,
            Duration::from_secs(60)
        ));
    }

    #[test]
    fn decide_refresh_unknown_kid_within_window_blocks() {
        let now = Instant::now();
        assert!(!JwtValidator::decide_refresh(
            false,
            false,
            true,
            Some(now),
            now,
            Duration::from_secs(60)
        ));
    }

    #[test]
    fn decide_refresh_unknown_kid_at_window_boundary_allows() {
        let now = Instant::now();
        let last = now - Duration::from_secs(60);
        assert!(JwtValidator::decide_refresh(
            false,
            false,
            true,
            Some(last),
            now,
            Duration::from_secs(60)
        ));
    }

    #[test]
    fn decide_refresh_without_reason_does_not_refresh() {
        let now = Instant::now();
        assert!(!JwtValidator::decide_refresh(
            false,
            false,
            false,
            None,
            now,
            Duration::from_secs(60)
        ));
    }

    #[test]
    fn test_jwt_validator_clone() {
        let v1 = JwtValidator::new("https://issuer.test", "client-123");
        let v2 = v1.clone();
        assert_eq!(v2.issuer, "https://issuer.test");
        assert_eq!(v2.client_id, "client-123");
    }

    // ── http_client ──────────────────────────────────────────

    #[test]
    fn test_http_client_exists() {
        let client = http_client();
        // Verify it's a properly configured client (not panicking)
        assert_eq!(
            std::mem::size_of_val(client),
            std::mem::size_of::<reqwest::Client>()
        );
    }

    #[test]
    fn test_http_client_is_singleton() {
        let c1 = http_client();
        let c2 = http_client();
        assert!(std::ptr::eq(c1, c2));
    }

    // ── SessionKeys::from_config (change hmac-key-cache) ─────

    #[test]
    fn session_keys_from_config_with_valid_secret() {
        let cfg = Config {
            oidc_client_secret: Some("secreto-valido".into()),
            ..Default::default()
        };
        let keys = SessionKeys::from_config(&cfg);
        assert!(keys.encoding.is_some());
        assert!(keys.decoding.is_some());
    }

    #[test]
    fn session_keys_from_config_with_empty_secret() {
        for secret in [Some(""), Some("   ")] {
            let cfg = Config {
                oidc_client_secret: secret.map(str::to_string),
                ..Default::default()
            };
            let keys = SessionKeys::from_config(&cfg);
            assert!(keys.encoding.is_none());
            assert!(keys.decoding.is_none());
        }
    }

    // ── Integración JWKS local (change jwks-key-rotation) ─────
    //
    // Costura de test: el crate es binario (sin `lib.rs`), por lo que un test
    // en `backend/tests/` no puede importar `JwtValidator`. Estos tests viven
    // en este módulo (mismo patrón que los de `main.rs`) y ejercitan solo la
    // API pública (`new`/`fetch_jwks`/`validate_token`) contra un axum local
    // en 127.0.0.1 que sirve `/.well-known/jwks.json` y cuenta peticiones.
    // Pares RSA de test: PEM estático embebido (sin dependencia dev nueva).

    const OLD_PEM: &str = r#"-----BEGIN PRIVATE KEY-----
MIIEvAIBADANBgkqhkiG9w0BAQEFAASCBKYwggSiAgEAAoIBAQCoVEDp46jJKXMu
LTXvRC1ZEFLMw+XCICoo/m16PO3PSIFO3U+IkTbILHC2/h5JdBD480yAr7MscawA
ryKKVPCdvVEjNfp2GV0psGtkf2ZVgElCHVPi9W7hg7SbbblBcPvV3Px0ykUbnLXs
Wt6JgdVZK4WztHH6YZkql4edL1qdB98IdLMAWaAXuPl9LPyn6SImNOBrw9enL9uq
nrfcTuP8DaoSWUE2/LfP1s7aRRXk52YBhEkMWTWD+nSDEzDtbqEbzoHW7Gj8Oblf
gKtDfmxvMzdVT6ZvVs1WuHHDAyqCmPiy63RrgcFFTaCUfaS+kmZ3XE3VvhrNuhhj
DPkBoldhAgMBAAECggEAEGMtc6e8g6MDqdvwa4QHZyuR6AntSQ4hFJ8acONUIpE0
N4WPq+O5Qdkjuwj30V5Zlab4DHIufxXs8R8bvXxh9XVcHBGx+cPj4D5i4iSOBaZo
22UoCMksm4tbLqOKvM5/UfWC5WrYugSyaFl7X0cyykzUpidbzkyooO8iHoEg8PcO
BBvJGno+aASKpO5OCcf+BY6nXOh9QYFT0m7Sye57SuYuqAYw88mHZLRkjkeReAWW
rcOqFCspINaFHTs39kVf5sSkJBDcVjd8+ApzrcmbXMVDA8VH7mCkUTfWpW5l3d3J
wxrXZkvb2XDcEdWHiojkS7ER5NDaYimtqfxKKEWiLQKBgQDWtzFJWwlEyg08kOIY
6UDj83pKDkHU3E7Xrf5VFVJIv1TeA2kAYfy4cEtajAGplLwSGlBmxbTr595ZOzN5
lo8Q/zZR5kj+4g8KpEkp0VX/XluARh+cdXRyx3rGVdHJoL1jxhkgm5i1F+knG1/J
gTZTYvNb/AweHGcSPDGnDeDzjQKBgQDIsc8nysFrkrndduwg4UXWUMtsKZ0WgOhI
8G7dOZbvBUBu9nqmujKyYFNhgDPYV8pcSO43FZc+05ro575yHbvGjdJ7FWbXaAtH
OIGyIGd5f8KMYFYUCnPQmXI3m7wYN6qV3Lzhi0SniOWAk8jzCmKSRNWyaL8wmiue
jjewgGC0JQKBgF5Xx/QvZ/ctwHsoPfAsLTL7vHPlp89brdjevq2r3KfSSfvzC6P7
aguwa6uxcNmOXMSng0RlAoXVL8GNXaTDHsGdIcUCpng349wNK4iQTnUShKnsJd+d
TDlSpQOYmcE6O30ngcruEz8e7nccdA4aFEC3ba6xJLHmUPOWN0rrsjfRAoGABQTl
YGJiufT+bvp1Z1Ea9QQqQjc8NX7d0E0rCJ9TFgE0nlHNuXO4pttf2nVhVozDg9FT
G8+Pa8PRAPgivCngM1QCqo9bdhGlDo/sNm83B0PZsrcKEBA+2z2rLJbZemWR/5N4
qc9Y1TPIQZHwmZtt4aiVC5QxC98fLiTyYZikUn0CgYBA6HUtUZfc5esJYVyr1vdW
8hMWYVigT4YIThiwOiP7mA9H0At5ebqCjS2MBMoRrF7e+qV4cho44bHzpD0k5L89
qyDR7dFwptw+1Xi0n2yno+3E4md5jkbZ6p2a5lz8IyFoYZfkW74UcGik2IwfukqG
vjXfIkmDctGNVPxyuIbyYA==
-----END PRIVATE KEY-----"#;

    const NEW_PEM: &str = r#"-----BEGIN PRIVATE KEY-----
MIIEvwIBADANBgkqhkiG9w0BAQEFAASCBKkwggSlAgEAAoIBAQC43UKm3eNKFt8x
1HKqnJ+YZ+72fPfEKO1nQm0WuhYjnFVrhBIFSHhQDAvLuJ4kjIhKTIbcIE8uyd7X
2NHwpzDokjzpO6pJiWG27/6QDG4RUBUpDVYj8xohDdh3qfx8Jffu/w3uWP4cggJw
0RbJ9OqJHGUxoezzM6gx+gwDfck8tjp595CqyClfruuB1qWGGVcWXlvs5CEQPyxb
qssJFyNzkmGNy2FLEJbWA+A/nWUXjVCbSXxO2KyDDT6SAZOuQFnM3McnQipGuYMH
Bb8gCGFc/4m4C/hrBWN1G19K5AiGzi8Zg8594wYSVa425cndg1H+F3zZkxdaA83D
7StNTPQ/AgMBAAECggEAVwgkBvdTuF/IOGdyjIwsPs4/nF/9LaavDfwh6580KRPC
y1lkOoSBz/271+9U1JQs3f3lR+EWJkr31NrJC+lKh1PBxXRHmVNKY5vdVufjMddn
/um+cjJTTNh93uhya+hcL3J4lovjJny2tXJarj3V5TMvGQzIxz68orq7yTEA+slq
2DOQTn9GAwsHoIDWhapSsmsuF5z1m6/Uw1aG0nUntKOUX+14c4hq5tCdLyr88RNs
bs6KnLBhIrndnihlA+0/iZPtAuudRC8eHtS76b3OeUixfZgyD927rHfkesB0HMUS
CU6FbjucjyJIw3iLbDPap898eGFx8U2rDRDhvFNrYQKBgQDmNJCTDDmOSiIOyBxw
trC6FN2yzLrdTv7pCBUndXGhjbzkoJ0mLpy42yl3enpaEFmXElF/6VY9oI2jqpWM
0bN4Yw2CPBmYI4xm5Tgq22J7O5CpE4q/I5FLpCvMC/8Hjj8phAGIyBeYg0NVAvT+
gcvItimNnFxt+HHcHAD38WUI1wKBgQDNlBbJTA3DeNd/a3LCZ6/3OQtvNHr/ewuW
yTovwc/fCw+Tf7FbFHrqg9OOSqLvLrGDc82K5eQoiEzbX2HHRQJW3F1Ld1/+hC7m
SLWk4AXLp1bb8au5fGyUY0SQL951XqMLX06ssCCZj4vAyVP80dMPHdyblqQMaNuz
3o01Ut562QKBgQDOC7B3nZKKlDoFpwElta9a7sA8gFilK0aoB27/wXPymO3AaS4f
dcsa/jcQVNTcdhPqTyAZcB2bzW/ZVR7ESxHrKCV4Mxjpfq/1jScH3RM5n+fsHayr
RkePP6Nf4EDlX2GTZC8HYakU/jAvEBV/E2f1/24T7Sch2yT2US5gvnSjQwKBgQCf
+0O0STxYxxyk60A2a6xzru/oDaY+VUoSgOyIJ8KV56yqc2/Y2lpBUG99RzX+/o5k
JuVo1zi0FkYBXfvgsCJ+6CSuSuroTYOV8DVzZmb8MnCU30BtK5fv7kR4FNiA7DHj
8rpuBu6Hsj7mu4ZhtAQUun9okVV+1sdK9cFcIu5CGQKBgQCW6GghXp4JFRK2LAWY
Fc/6gA70N7FDwqfWJGoKkDCgkVsfVKq9Ilw82ItIehtn8DWVxjRhxSBx9oUM4KGm
Wv4w5P8vEawutKK19d1yJbSXeHhcdXr2N2UuXmbKlO3lWR4NMfJxkC8wLla9tkoz
dE2hhNG+Hv+Qa27Rms+1Wqe2Gw==
-----END PRIVATE KEY-----"#;

    const OLD_N: &str = "qFRA6eOoySlzLi0170QtWRBSzMPlwiAqKP5tejztz0iBTt1PiJE2yCxwtv4eSXQQ-PNMgK-zLHGsAK8iilTwnb1RIzX6dhldKbBrZH9mVYBJQh1T4vVu4YO0m225QXD71dz8dMpFG5y17FreiYHVWSuFs7Rx-mGZKpeHnS9anQffCHSzAFmgF7j5fSz8p-kiJjTga8PXpy_bqp633E7j_A2qEllBNvy3z9bO2kUV5OdmAYRJDFk1g_p0gxMw7W6hG86B1uxo_Dm5X4CrQ35sbzM3VU-mb1bNVrhxwwMqgpj4sut0a4HBRU2glH2kvpJmd1xN1b4azboYYwz5AaJXYQ";
    const NEW_N: &str = "uN1Cpt3jShbfMdRyqpyfmGfu9nz3xCjtZ0JtFroWI5xVa4QSBUh4UAwLy7ieJIyISkyG3CBPLsne19jR8Kcw6JI86TuqSYlhtu_-kAxuEVAVKQ1WI_MaIQ3Yd6n8fCX37v8N7lj-HIICcNEWyfTqiRxlMaHs8zOoMfoMA33JPLY6efeQqsgpX67rgdalhhlXFl5b7OQhED8sW6rLCRcjc5JhjcthSxCW1gPgP51lF41Qm0l8Ttisgw0-kgGTrkBZzNzHJ0IqRrmDBwW_IAhhXP-JuAv4awVjdRtfSuQIhs4vGYPOfeMGElWuNuXJ3YNR_hd82ZMXWgPNw-0rTUz0Pw";

    fn jwks_for(kid: &str, n: &str) -> serde_json::Value {
        serde_json::json!({
            "keys": [{
                "kty": "RSA",
                "kid": kid,
                "use": "sig",
                "alg": "RS256",
                "n": n,
                "e": "AQAB"
            }]
        })
    }

    fn ensure_crypto_provider() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let _ = jsonwebtoken::crypto::rust_crypto::DEFAULT_PROVIDER.install_default();
        });
    }

    fn sign_rs256_token(issuer: &str, client_id: &str, kid: Option<&str>, pem: &str) -> String {
        ensure_crypto_provider();
        let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
        header.kid = kid.map(|s| s.to_string());
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time")
            .as_secs() as usize;
        let claims = serde_json::json!({
            "sub": "user-1",
            "iss": issuer,
            "aud": client_id,
            "iat": now,
            "exp": now + 3600,
        });
        let key = jsonwebtoken::EncodingKey::from_rsa_pem(pem.as_bytes()).expect("RSA PEM");
        jsonwebtoken::encode(&header, &claims, &key).expect("sign token")
    }

    struct LocalJwks {
        issuer: String,
        hits: Arc<std::sync::atomic::AtomicUsize>,
        current: Arc<std::sync::RwLock<serde_json::Value>>,
        handle: tokio::task::JoinHandle<()>,
    }

    impl LocalJwks {
        async fn start(initial: serde_json::Value) -> Self {
            use std::sync::atomic::AtomicUsize;
            let hits = Arc::new(AtomicUsize::new(0));
            let current = Arc::new(std::sync::RwLock::new(initial));
            type Shared = (Arc<AtomicUsize>, Arc<std::sync::RwLock<serde_json::Value>>);
            async fn handler(
                axum::extract::State((hits, current)): axum::extract::State<Shared>,
            ) -> axum::Json<serde_json::Value> {
                hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let v = current.read().expect("jwks lock").clone();
                axum::Json(v)
            }
            let app = axum::Router::new()
                .route("/.well-known/jwks.json", axum::routing::get(handler))
                .with_state((hits.clone(), current.clone()));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind jwks test server");
            let addr = listener.local_addr().expect("local addr");
            let handle = tokio::spawn(async move {
                axum::serve(listener, app).await.expect("serve jwks");
            });
            Self {
                issuer: format!("http://{addr}"),
                hits,
                current,
                handle,
            }
        }

        fn set(&self, v: serde_json::Value) {
            *self.current.write().expect("jwks lock") = v;
        }

        fn hits(&self) -> usize {
            self.hits.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    impl Drop for LocalJwks {
        fn drop(&mut self) {
            self.handle.abort();
        }
    }

    #[tokio::test]
    async fn rotation_new_kid_refetches_once_and_validates() {
        let server = LocalJwks::start(jwks_for("old", OLD_N)).await;
        let validator = JwtValidator::new(&server.issuer, "client-123");
        validator.fetch_jwks().await.expect("initial fetch");
        assert_eq!(server.hits(), 1);

        server.set(jwks_for("new", NEW_N));
        let token = sign_rs256_token(&server.issuer, "client-123", Some("new"), NEW_PEM);
        let claims = validator
            .validate_token(&token)
            .await
            .expect("new kid should validate after one refetch");
        assert_eq!(claims.sub, "user-1");
        assert_eq!(server.hits(), 2, "exactly one refetch on rotation");
    }

    #[tokio::test]
    async fn unknown_kid_refreshes_once_and_errors() {
        let server = LocalJwks::start(jwks_for("old", OLD_N)).await;
        let validator = JwtValidator::new(&server.issuer, "client-123");
        validator.fetch_jwks().await.expect("initial fetch");
        assert_eq!(server.hits(), 1);

        let token = sign_rs256_token(&server.issuer, "client-123", Some("unknown"), NEW_PEM);
        let err = validator
            .validate_token(&token)
            .await
            .expect_err("unknown kid must fail");
        assert_eq!(err, "no matching JWK found for token");
        assert_eq!(server.hits(), 2, "at most one refetch for unknown kid");
    }

    #[tokio::test]
    async fn empty_cache_auto_fetches_and_validates() {
        let server = LocalJwks::start(jwks_for("new", NEW_N)).await;
        let validator = JwtValidator::new(&server.issuer, "client-123");
        let token = sign_rs256_token(&server.issuer, "client-123", Some("new"), NEW_PEM);
        let claims = validator
            .validate_token(&token)
            .await
            .expect("empty cache should auto-fetch and validate");
        assert_eq!(claims.sub, "user-1");
        assert_eq!(server.hits(), 1);
    }

    #[tokio::test]
    async fn expired_cache_refreshes_and_validates() {
        // Escenario spec "Caché caducada refresca" a nivel validate_token:
        // caché fresco-sembrada pero TTL=0 (caducada de inmediato) => refetch 1 vez.
        let server = LocalJwks::start(jwks_for("new", NEW_N)).await;
        let validator = JwtValidator::with_ttl(
            &server.issuer,
            "client-123",
            std::time::Duration::from_secs(0),
        );
        validator.seed_cache(
            vec![(Some("new".into()), dummy_decoding_key())],
            std::time::Instant::now(),
        );

        let token = sign_rs256_token(&server.issuer, "client-123", Some("new"), NEW_PEM);
        let claims = validator
            .validate_token(&token)
            .await
            .expect("expired cache should refetch and validate");
        assert_eq!(claims.sub, "user-1");
        assert_eq!(
            server.hits(),
            1,
            "expired cache must trigger exactly one refetch"
        );
    }

    // Escenario «Caché caducada con rotación de clave servida» del spec
    // `auth/jwks` (change `jwks-ttl-rotation-test`): la caché está caducada por
    // TTL y el IdP ya rota la clave; la validación debe hacer un único refetch
    // (la caducidad y el kid desconocido no suman dos fetches) y validar con la
    // clave nueva.
    #[tokio::test]
    async fn expired_cache_with_rotation_refetches_once_and_validates() {
        let server = LocalJwks::start(jwks_for("old", OLD_N)).await;
        let validator = JwtValidator::with_ttl(
            &server.issuer,
            "client-123",
            std::time::Duration::from_secs(60),
        );
        let past = std::time::Instant::now() - std::time::Duration::from_secs(61);
        validator.seed_cache(vec![(Some("old".into()), dummy_decoding_key())], past);

        server.set(jwks_for("new", NEW_N));
        let token = sign_rs256_token(&server.issuer, "client-123", Some("new"), NEW_PEM);
        let claims = validator
            .validate_token(&token)
            .await
            .expect("expired cache with rotation should refetch once and validate");
        assert_eq!(claims.sub, "user-1");
        assert_eq!(
            server.hits(),
            1,
            "TTL expiry and unknown kid must not sum two fetches"
        );
        let now = std::time::Instant::now();
        assert!(
            !validator.needs_refresh(Some("new"), now),
            "cache must hold the rotated key"
        );
        assert!(
            validator.needs_refresh(Some("old"), now),
            "old key must be gone"
        );
    }

    #[tokio::test]
    async fn known_kid_does_not_refetch() {
        let server = LocalJwks::start(jwks_for("old", OLD_N)).await;
        let validator = JwtValidator::new(&server.issuer, "client-123");
        validator.fetch_jwks().await.expect("initial fetch");
        assert_eq!(server.hits(), 1);

        let token = sign_rs256_token(&server.issuer, "client-123", Some("old"), OLD_PEM);
        let claims = validator
            .validate_token(&token)
            .await
            .expect("known kid should validate from cache");
        assert_eq!(claims.sub, "user-1");
        assert_eq!(server.hits(), 1, "known kid must not refetch");
    }

    #[tokio::test]
    async fn token_without_kid_validates_against_cached_keys() {
        let server = LocalJwks::start(jwks_for("old", OLD_N)).await;
        let validator = JwtValidator::new(&server.issuer, "client-123");
        validator.fetch_jwks().await.expect("initial fetch");

        let token = sign_rs256_token(&server.issuer, "client-123", None, OLD_PEM);
        let claims = validator
            .validate_token(&token)
            .await
            .expect("token without kid should validate against cache");
        assert_eq!(claims.sub, "user-1");
        assert_eq!(server.hits(), 1, "token without kid must not refetch");
    }

    // ── Rate-limit de refetch por kid desconocido (change
    //    `jwks-refetch-rate-limit`, issue #308) ─────────────────────────
    //
    // Spec `auth/jwks` — Requirement «Refetch JWKS ante kid desconocido
    // acotado»: un `kid` desconocido solo puede disparar un refetch como
    // máximo cada `min_refetch_interval`, los `kid` desconocidos concurrentes
    // comparten un único refetch, la caducidad por TTL nunca se ve bloqueada
    // por la ventana, y el fetch de arranque no arma la ventana. Estos tests
    // definen ese comportamiento nuevo (fase RED: fallan sin el gate).

    #[tokio::test]
    async fn concurrent_unknown_kids_share_single_refetch() {
        let server = LocalJwks::start(jwks_for("old", OLD_N)).await;
        let validator = JwtValidator::with_limits(
            &server.issuer,
            "client-123",
            std::time::Duration::from_secs(60),
            std::time::Duration::from_secs(60),
        );

        let mut handles = Vec::new();
        for i in 0..10 {
            let validator = validator.clone();
            let issuer = server.issuer.clone();
            handles.push(tokio::spawn(async move {
                let kid = format!("attacker-{i}");
                let token = sign_rs256_token(&issuer, "client-123", Some(&kid), NEW_PEM);
                validator.validate_token(&token).await
            }));
        }
        for handle in handles {
            let result = handle.await.expect("spawned validation must not panic");
            assert!(result.is_err(), "unknown kid must fail validation");
        }
        assert_eq!(
            server.hits(),
            1,
            "concurrent unknown kids must share a single refetch"
        );
    }

    #[tokio::test]
    async fn unknown_kid_within_throttle_window_does_not_refetch() {
        let server = LocalJwks::start(jwks_for("old", OLD_N)).await;
        let validator = JwtValidator::with_limits(
            &server.issuer,
            "client-123",
            std::time::Duration::from_secs(60),
            std::time::Duration::from_secs(60),
        );
        let now = std::time::Instant::now();
        validator.seed_cache(vec![(Some("old".into()), dummy_decoding_key())], now);
        validator.seed_last_refresh(now);

        let token = sign_rs256_token(&server.issuer, "client-123", Some("unknown"), NEW_PEM);
        let err = validator
            .validate_token(&token)
            .await
            .expect_err("unknown kid inside throttle window must fail");
        assert_eq!(err, "no matching JWK found for token");
        assert_eq!(
            server.hits(),
            0,
            "unknown kid inside throttle window must not refetch"
        );
    }

    #[tokio::test]
    async fn unknown_kid_after_throttle_window_refetches() {
        let server = LocalJwks::start(jwks_for("old", OLD_N)).await;
        let validator = JwtValidator::with_limits(
            &server.issuer,
            "client-123",
            std::time::Duration::from_secs(60),
            std::time::Duration::from_secs(60),
        );
        let now = std::time::Instant::now();
        validator.seed_cache(vec![(Some("old".into()), dummy_decoding_key())], now);
        validator.seed_last_refresh(now - std::time::Duration::from_secs(61));

        server.set(jwks_for("new", NEW_N));
        let token = sign_rs256_token(&server.issuer, "client-123", Some("new"), NEW_PEM);
        let claims = validator
            .validate_token(&token)
            .await
            .expect("unknown kid after throttle window should refetch and validate");
        assert_eq!(claims.sub, "user-1");
        assert_eq!(
            server.hits(),
            1,
            "expired throttle window must allow exactly one refetch"
        );
    }

    #[tokio::test]
    async fn ttl_expiry_bypasses_throttle() {
        let server = LocalJwks::start(jwks_for("old", OLD_N)).await;
        let validator = JwtValidator::with_limits(
            &server.issuer,
            "client-123",
            std::time::Duration::from_secs(0),
            std::time::Duration::from_secs(60),
        );
        let now = std::time::Instant::now();
        validator.seed_cache(vec![(Some("old".into()), dummy_decoding_key())], now);
        validator.seed_last_refresh(now);

        let token = sign_rs256_token(&server.issuer, "client-123", Some("old"), OLD_PEM);
        let claims = validator
            .validate_token(&token)
            .await
            .expect("TTL expiry must bypass the throttle window and refetch");
        assert_eq!(claims.sub, "user-1");
        assert_eq!(
            server.hits(),
            1,
            "TTL expiry must trigger exactly one refetch despite throttle window"
        );
    }

    #[tokio::test]
    async fn startup_fetch_does_not_arm_throttle() {
        let server = LocalJwks::start(jwks_for("old", OLD_N)).await;
        let validator = JwtValidator::with_limits(
            &server.issuer,
            "client-123",
            std::time::Duration::from_secs(60),
            std::time::Duration::from_secs(60),
        );
        validator.fetch_jwks().await.expect("initial fetch");
        assert_eq!(server.hits(), 1);

        server.set(jwks_for("new", NEW_N));
        let token = sign_rs256_token(&server.issuer, "client-123", Some("new"), NEW_PEM);
        let claims = validator
            .validate_token(&token)
            .await
            .expect("startup fetch must not arm the throttle window");
        assert_eq!(claims.sub, "user-1");
        assert_eq!(
            server.hits(),
            2,
            "first unknown kid after startup fetch must refetch exactly once"
        );
    }
}
