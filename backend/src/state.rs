use bollard::Docker;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::sync::{broadcast, Mutex, Notify, RwLock};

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
    jwks: Arc<RwLock<Vec<jsonwebtoken::DecodingKey>>>,
    issuer: String,
    client_id: String,
}

impl JwtValidator {
    pub fn new(issuer: &str, client_id: &str) -> Self {
        Self {
            jwks: Arc::new(RwLock::new(Vec::new())),
            issuer: issuer.to_string(),
            client_id: client_id.to_string(),
        }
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

        let mut decoding_keys = Vec::new();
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
                decoding_keys.push(dk);
            }
        }

        tracing::info!(
            count = decoding_keys.len(),
            "JWKS fetched from {}",
            jwks_url
        );
        *self.jwks.write().await = decoding_keys;
        Ok(())
    }

    pub async fn validate_token(&self, token: &str) -> Result<JwtClaims, String> {
        let keys = {
            let jwks = self.jwks.read().await;
            if jwks.is_empty() {
                // Auto-fetch on first use
                drop(jwks);
                self.fetch_jwks().await?;
                return Box::pin(self.validate_token(token)).await;
            }
            jwks.clone()
        };

        let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::RS256);
        validation.set_issuer(&[&self.issuer]);
        validation.set_audience(&[&self.client_id]);
        validation.validate_exp = true;

        for key in &keys {
            if let Ok(data) = jsonwebtoken::decode::<JwtClaims>(token, key, &validation) {
                return Ok(data.claims);
            }
        }
        Err("no matching JWK found for token".to_string())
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
        let jwks = validator.jwks.blocking_read();
        assert!(jwks.is_empty());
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
}
