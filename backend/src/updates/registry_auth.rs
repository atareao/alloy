//! Resolución de credenciales por registry host desde fuentes estándar de
//! Docker y el secreto Podman (`/run/secrets/alloy-registry-auth`).
//!
//! La resolución es pura salvo `credentials_for_registry`, que lee ficheros.
//! Nunca registra el password en claro: el `Debug` de [`RegistryCredentials`]
//! lo enmascara.

use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use base64::Engine;

/// Credenciales de un registry.
///
/// `Debug` se implementa a mano para enmascarar el password (`****`); nunca
/// aparece en claro en trazas.
#[derive(Clone, PartialEq, Eq)]
pub struct RegistryCredentials {
    pub username: String,
    pub password: String,
}

impl fmt::Debug for RegistryCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "RegistryCredentials {{ username: {:?}, password: \"****\" }}",
            self.username
        )
    }
}

/// Normaliza una clave de registry quitando el esquema (`https://`), el path y
/// el `/` final (p. ej. `https://index.docker.io/v1/` → `index.docker.io`).
pub fn normalize_host(key: &str) -> String {
    let trimmed = key.trim();
    let after_scheme = match trimmed.split_once("://") {
        Some((_, rest)) => rest,
        None => trimmed,
    };
    let host = after_scheme.split('/').next().unwrap_or(after_scheme);
    host.trim_end_matches('/').to_lowercase()
}

/// Canonicaliza un host de registry aplicando [`normalize_host`] y el alias de
/// Docker Hub: `index.docker.io` y `registry-1.docker.io` se tratan como
/// `docker.io`, para que las claves reales de `~/.docker/config.json` casen con
/// el host efectivo de resolución.
fn canonical_host(host: &str) -> String {
    let normalized = normalize_host(host);
    match normalized.as_str() {
        "index.docker.io" | "registry-1.docker.io" => "docker.io".to_string(),
        _ => normalized,
    }
}

/// Extrae las credenciales para `host` del JSON de un `config.json` de Docker
/// (`{"auths":{...}}`).
///
/// Acepta la entrada `auth` en base64 (`user:token`) o los campos explícitos
/// `username`/`password`. Devuelve `None` si el host no está, el JSON no es
/// válido o la entrada es inservible.
pub fn parse_docker_config_auths(json: &str, host: &str) -> Option<RegistryCredentials> {
    match lookup_docker_config_auths(json, host) {
        AuthLookup::Found(creds) => Some(creds),
        AuthLookup::HostMissing | AuthLookup::Unusable(_) => None,
    }
}

/// Resultado detallado de buscar credenciales en un JSON `config.json`.
///
/// Conserva el motivo (`HostMissing` vs `Unusable`) para que
/// [`credentials_for_registry`] pueda emitir un `WARN` solo cuando la fuente
/// existe pero no sirve, y `debug!` cuando simplemente falta el host.
enum AuthLookup {
    Found(RegistryCredentials),
    HostMissing,
    Unusable(&'static str),
}

fn lookup_docker_config_auths(json: &str, host: &str) -> AuthLookup {
    let value: serde_json::Value = match serde_json::from_str(json) {
        Ok(value) => value,
        Err(_) => return AuthLookup::Unusable("JSON inválido"),
    };
    let auths = match value.get("auths").and_then(|a| a.as_object()) {
        Some(auths) => auths,
        None => return AuthLookup::Unusable("falta el objeto 'auths'"),
    };
    let target = canonical_host(host);
    let entry = match auths
        .iter()
        .find(|(key, _)| canonical_host(key) == target)
        .map(|(_, entry)| entry)
    {
        Some(entry) => entry,
        None => return AuthLookup::HostMissing,
    };

    // Prefer the standard base64 `auth` field when it decodes to `user:secret`.
    if let Some(auth) = entry.get("auth").and_then(|a| a.as_str()) {
        if let Ok(decoded) = STANDARD
            .decode(auth)
            .or_else(|_| STANDARD_NO_PAD.decode(auth))
        {
            if let Ok(text) = String::from_utf8(decoded) {
                if let Some((username, password)) = text.split_once(':') {
                    if !username.is_empty() && !password.is_empty() {
                        return AuthLookup::Found(RegistryCredentials {
                            username: username.to_string(),
                            password: password.to_string(),
                        });
                    }
                }
            }
        }
    }

    // Fall back to explicit `username`/`password`. `identitytoken` and
    // `registrytoken` are intentionally ignored.
    let username = entry.get("username").and_then(|v| v.as_str());
    let password = entry.get("password").and_then(|v| v.as_str());
    match (username, password) {
        (Some(username), Some(password)) if !username.is_empty() && !password.is_empty() => {
            AuthLookup::Found(RegistryCredentials {
                username: username.to_string(),
                password: password.to_string(),
            })
        }
        _ => AuthLookup::Unusable("entrada sin credenciales utilizables"),
    }
}

/// Rutas candidatas de `config.json`, en orden de precedencia.
///
/// Orden: `DOCKER_CONFIG` (dir → `<dir>/config.json`), `$HOME/.docker/config.json`
/// y `/root/.docker/config.json`, sin duplicados. El secreto Podman
/// (`/run/secrets/alloy-registry-auth`) se consulta aparte en
/// [`credentials_for_registry`].
pub fn docker_config_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();

    if let Ok(dir) = std::env::var("DOCKER_CONFIG") {
        let dir = dir.trim();
        if !dir.is_empty() {
            paths.push(PathBuf::from(dir).join("config.json"));
        }
    }

    if let Ok(home) = std::env::var("HOME") {
        let home = home.trim();
        if !home.is_empty() {
            paths.push(PathBuf::from(home).join(".docker").join("config.json"));
        }
    }

    paths.push(PathBuf::from("/root/.docker/config.json"));

    let mut seen = HashSet::new();
    paths.retain(|path| seen.insert(path.clone()));
    paths
}

/// Ruta del secreto Podman con la misma forma `{"auths":{...}}`.
const PODMAN_SECRET_PATH: &str = "/run/secrets/alloy-registry-auth";

/// Lee las credenciales desde la variable de entorno `ALLOY_REGISTRY_AUTH_JSON`.
/// Retorna `Some(creds)` si el JSON es válido y contiene el host, `None` en caso contrario.
fn alloy_registry_auth_env(host: &str) -> Option<RegistryCredentials> {
    if let Ok(json) = std::env::var(ALLOY_REGISTRY_AUTH_JSON_ENV) {
        if let Some(creds) = parse_docker_config_auths(&json, host) {
            return Some(creds);
        }
        tracing::debug!(
            "registry_auth: variable establecida pero sin credenciales para '{}'",
            host
        );
    }
    None
}

/// Contiene credenciales de registry en formato `{"auths":{...}}` establecidas
/// mediante la variable de entorno `ALLOY_REGISTRY_AUTH_JSON`.
/// Si está establecida, toma prioridad sobre `DOCKER_CONFIG`, `~/.docker/config.json`,
/// `/root/.docker/config.json` y el secreto Podman.
const ALLOY_REGISTRY_AUTH_JSON_ENV: &str = "ALLOY_REGISTRY_AUTH_JSON";

/// Resuelve credenciales para `host` recorriendo [`docker_config_paths`] en
/// orden y quedándose con la primera fuente que contenga el host; luego
/// consulta el secreto Podman.
pub fn credentials_for_registry(host: &str) -> Option<RegistryCredentials> {
    /// Aviso único, en toda la vida del proceso, de fuente ilegible.
    static WARNED: AtomicBool = AtomicBool::new(false);

    // Primero: verificar variable de entorno ALLOY_REGISTRY_AUTH_JSON
    if let Ok(_json) = std::env::var(ALLOY_REGISTRY_AUTH_JSON_ENV) {
        if let Some(creds) = alloy_registry_auth_env(host) {
            tracing::debug!(
                "registry_auth: credenciales desde variable de entorno ALLOY_REGISTRY_AUTH_JSON"
            );
            return Some(creds);
        }
    }

    // Nota: lectura local pequeña (~KB) dentro de un async; acotada por DIGEST_SEMAPHORE_LIMIT
    for path in docker_config_paths() {
        match std::fs::read_to_string(&path) {
            Ok(contents) => {
                if let Some(creds) = parse_docker_config_auths(&contents, host) {
                    return Some(creds);
                }
                match lookup_docker_config_auths(&contents, host) {
                    AuthLookup::Unusable(reason) => warn_once_unusable(&WARNED, &path, reason),
                    _ => tracing::debug!(
                        "registry_auth: sin credenciales para '{}' en {}",
                        host,
                        path.display()
                    ),
                }
            }
            Err(_) => {
                tracing::debug!(
                    "registry_auth: no se pudo leer {} (se ignora)",
                    path.display()
                );
            }
        }
    }

    let secret = Path::new(PODMAN_SECRET_PATH);
    if let Ok(contents) = std::fs::read_to_string(secret) {
        if let Some(creds) = parse_docker_config_auths(&contents, host) {
            return Some(creds);
        }
        match lookup_docker_config_auths(&contents, host) {
            AuthLookup::Unusable(reason) => warn_once_unusable(&WARNED, secret, reason),
            _ => tracing::debug!(
                "registry_auth: sin credenciales para '{}' en {}",
                host,
                secret.display()
            ),
        }
    }

    None
}

/// Emite un `WARN` la primera vez (a lo largo del proceso) que una fuente
/// existe pero no es utilizable; las siguientes caen a `debug!`.
fn warn_once_unusable(warned: &AtomicBool, path: &Path, reason: &str) {
    if !warned.swap(true, Ordering::Relaxed) {
        tracing::warn!(
            "registry_auth: {} no usable ({}); se ignora (aviso único)",
            path.display(),
            reason
        );
    } else {
        tracing::debug!(
            "registry_auth: {} no usable ({}); se ignora",
            path.display(),
            reason
        );
    }
}

/// Mapea credenciales resueltas a `bollard::auth::DockerCredentials` para la
/// inspección vía daemon (`X-Registry-Auth`).
pub fn to_docker_credentials(
    creds: Option<&RegistryCredentials>,
    host: &str,
) -> Option<bollard::auth::DockerCredentials> {
    creds.map(|creds| bollard::auth::DockerCredentials {
        username: Some(creds.username.clone()),
        password: Some(creds.password.clone()),
        serveraddress: Some(host.to_string()),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Serializa el único test que muta variables de entorno.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn creds(username: &str, password: &str) -> RegistryCredentials {
        RegistryCredentials {
            username: username.to_string(),
            password: password.to_string(),
        }
    }

    /// 1. Entrada `auth` en base64 `user:token`.
    #[test]
    fn test_parse_auth_base64() {
        let json = r#"{"auths":{"gitea.example":{"auth":"dXNlcjp0b2tlbg=="}}}"#;
        assert_eq!(
            parse_docker_config_auths(json, "gitea.example"),
            Some(creds("user", "token"))
        );
    }

    /// 2. Credenciales en campos explícitos `username`/`password`.
    #[test]
    fn test_parse_explicit_username_password() {
        let json = r#"{"auths":{"gitea.example":{"username":"alice","password":"s3cret"}}}"#;
        assert_eq!(
            parse_docker_config_auths(json, "gitea.example"),
            Some(creds("alice", "s3cret"))
        );
    }

    /// 3. `normalize_host` quita esquema y path, y es idempotente.
    #[test]
    fn test_normalize_host_strips_scheme_and_path() {
        assert_eq!(
            normalize_host("https://index.docker.io/v1/"),
            "index.docker.io"
        );
        assert_eq!(normalize_host("gitea.example"), "gitea.example");
    }

    /// 4. Host sin entrada → `None`.
    #[test]
    fn test_parse_missing_host_returns_none() {
        let json = r#"{"auths":{}}"#;
        assert_eq!(parse_docker_config_auths(json, "gitea.example"), None);
    }

    /// 5. JSON inválido → `None` sin panic.
    #[test]
    fn test_parse_invalid_json_returns_none() {
        assert_eq!(
            parse_docker_config_auths("{not json", "gitea.example"),
            None
        );
    }

    /// 6. Entradas inservibles (`auth` vacío, base64 sin `:`, solo
    ///    `identitytoken`) → `None` en los tres casos.
    #[test]
    fn test_parse_unusable_auth_entries() {
        let empty_auth = r#"{"auths":{"gitea.example":{"auth":""}}}"#;
        assert_eq!(parse_docker_config_auths(empty_auth, "gitea.example"), None);

        // "bm9jb2xvbg==" es base64 de "nocolon" (sin `:`).
        let no_colon = r#"{"auths":{"gitea.example":{"auth":"bm9jb2xvbg=="}}}"#;
        assert_eq!(parse_docker_config_auths(no_colon, "gitea.example"), None);

        let identity_only = r#"{"auths":{"gitea.example":{"identitytoken":"abc"}}}"#;
        assert_eq!(
            parse_docker_config_auths(identity_only, "gitea.example"),
            None
        );
    }

    /// 7. `DOCKER_CONFIG` como directorio tiene prioridad.
    #[test]
    fn test_docker_config_paths_prefers_docker_config_dir() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().expect("tempdir");
        std::env::set_var("DOCKER_CONFIG", dir.path());

        let paths = docker_config_paths();

        std::env::remove_var("DOCKER_CONFIG");

        assert_eq!(paths.first(), Some(&dir.path().join("config.json")));
    }

    /// 8. `Debug` enmascara el password (hoy falla: `derive` temporal).
    #[test]
    fn test_debug_masks_password() {
        let c = creds("user", "super-secret-password");
        let rendered = format!("{:?}", c);
        assert!(
            !rendered.contains("super-secret-password"),
            "el Debug no debe filtrar el password: {rendered}"
        );
        assert!(
            rendered.contains("****"),
            "el Debug debe enmascarar el password con '****': {rendered}"
        );
    }

    /// 9. `to_docker_credentials` mapea campos y respeta `None`.
    #[test]
    fn test_to_docker_credentials_maps_fields() {
        let c = creds("user", "token");
        let mapped = to_docker_credentials(Some(&c), "gitea.example")
            .expect("debe mapear las credenciales a DockerCredentials");
        assert_eq!(mapped.username.as_deref(), Some("user"));
        assert_eq!(mapped.password.as_deref(), Some("token"));
        assert_eq!(mapped.serveraddress.as_deref(), Some("gitea.example"));

        assert_eq!(to_docker_credentials(None, "x"), None);
    }

    /// 10. Los alias de Docker Hub se canonicalizan al comparar claves.
    #[test]
    fn test_parse_canonicalizes_docker_hub_alias() {
        // Clave real de Docker Hub (`https://index.docker.io/v1/`), buscada como
        // `docker.io` y como `registry-1.docker.io`.
        let json = r#"{"auths":{"https://index.docker.io/v1/":{"auth":"dXNlcjp0b2tlbg=="}}}"#;
        assert_eq!(
            parse_docker_config_auths(json, "docker.io"),
            Some(creds("user", "token"))
        );
        assert_eq!(
            parse_docker_config_auths(json, "registry-1.docker.io"),
            Some(creds("user", "token"))
        );

        // Clave `docker.io`, buscada como `index.docker.io`.
        let json = r#"{"auths":{"docker.io":{"auth":"dXNlcjp0b2tlbg=="}}}"#;
        assert_eq!(
            parse_docker_config_auths(json, "index.docker.io"),
            Some(creds("user", "token"))
        );
    }

    /// 11. `credentials_for_registry` lee `DOCKER_CONFIG/config.json` (I/O real
    ///     con `tempfile`). Precedencia: gana `DOCKER_CONFIG` frente a
    ///     `/root/.docker/config.json` (que no se puede escribir en pruebas).
    #[test]
    fn test_credentials_for_registry_reads_docker_config() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_docker_config = std::env::var("DOCKER_CONFIG").ok();
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("config.json"),
            r#"{"auths":{"gitea.example":{"auth":"dXNlcjp0b2tlbg=="}}}"#,
        )
        .expect("escribir config.json");
        std::env::set_var("DOCKER_CONFIG", dir.path());

        let resolved = credentials_for_registry("gitea.example");

        match prev_docker_config {
            Some(value) => std::env::set_var("DOCKER_CONFIG", value),
            None => std::env::remove_var("DOCKER_CONFIG"),
        }

        assert_eq!(
            resolved,
            Some(creds("user", "token")),
            "debe devolver las credenciales de DOCKER_CONFIG, no de /root"
        );
    }

    /// 12. Sin el host en `DOCKER_CONFIG`, cae al secreto Podman **solo si
    ///     existe**. Si no se puede escribir `/run/secrets` (entornos sin
    ///     privilegios) el test se omite, nunca se falsea (ver `docs/`).
    #[test]
    fn test_credentials_for_registry_secret_fallback() {
        let secret = Path::new(PODMAN_SECRET_PATH);
        // Nunca sobrescribir un secreto real: solo se ejecuta si no existe.
        if secret.exists() {
            eprintln!("omitido: {PODMAN_SECRET_PATH} ya existe; no se toca");
            return;
        }
        let json = r#"{"auths":{"gitea.example":{"auth":"dXNlcjp0b2tlbg=="}}}"#;
        if std::fs::write(secret, json).is_err() {
            eprintln!("omitido: sin permiso para escribir {PODMAN_SECRET_PATH}");
            return;
        }

        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_docker_config = std::env::var("DOCKER_CONFIG").ok();
        let prev_home = std::env::var("HOME").ok();
        let dir = tempfile::tempdir().expect("tempdir");
        // `DOCKER_CONFIG` y `HOME` apuntan a un dir sin el host → única fuente
        // con el host es el secreto.
        std::fs::write(dir.path().join("config.json"), r#"{"auths":{}}"#).expect("config vacío");
        std::env::set_var("DOCKER_CONFIG", dir.path());
        std::env::set_var("HOME", dir.path());

        let resolved = credentials_for_registry("gitea.example");

        match prev_docker_config {
            Some(value) => std::env::set_var("DOCKER_CONFIG", value),
            None => std::env::remove_var("DOCKER_CONFIG"),
        }
        match prev_home {
            Some(value) => std::env::set_var("HOME", value),
            None => std::env::remove_var("HOME"),
        }
        let _ = std::fs::remove_file(secret);

        assert_eq!(resolved, Some(creds("user", "token")));
    }
    /// 13. `ALLOY_REGISTRY_AUTH_JSON` env var tiene la máxima prioridad.
    #[test]
    fn test_credentials_for_registry_env_var_priority() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_env = std::env::var(ALLOY_REGISTRY_AUTH_JSON_ENV).ok();
        let prev_docker_config = std::env::var("DOCKER_CONFIG").ok();
        let prev_home = std::env::var("HOME").ok();
        let dir = tempfile::tempdir().expect("tempdir");
        // DOCKER_CONFIG and HOME point to empty config
        std::fs::write(dir.path().join("config.json"), r#"{"auths":{}}"#).expect("config vacío");
        std::env::set_var("DOCKER_CONFIG", dir.path());
        std::env::set_var("HOME", dir.path());
        // Set the env var with creds
        std::env::set_var(
            ALLOY_REGISTRY_AUTH_JSON_ENV,
            r#"{"auths":{"gitea.example":{"auth":"dXNlcjp0b2tlbg=="}}}"#,
        );

        let resolved = credentials_for_registry("gitea.example");

        match prev_env {
            Some(value) => std::env::set_var(ALLOY_REGISTRY_AUTH_JSON_ENV, value),
            None => std::env::remove_var(ALLOY_REGISTRY_AUTH_JSON_ENV),
        }
        match prev_docker_config {
            Some(value) => std::env::set_var("DOCKER_CONFIG", value),
            None => std::env::remove_var("DOCKER_CONFIG"),
        }
        match prev_home {
            Some(value) => std::env::set_var("HOME", value),
            None => std::env::remove_var("HOME"),
        }

        assert_eq!(
            resolved,
            Some(creds("user", "token")),
            "ALLOY_REGISTRY_AUTH_JSON debe tener prioridad sobre DOCKER_CONFIG"
        );
    }

    /// 14. `ALLOY_REGISTRY_AUTH_JSON` env var sin el host buscado → None.
    #[test]
    fn test_credentials_for_registry_env_var_missing_host() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_env = std::env::var(ALLOY_REGISTRY_AUTH_JSON_ENV).ok();
        std::env::set_var(
            ALLOY_REGISTRY_AUTH_JSON_ENV,
            r#"{"auths":{"other.host":{"auth":"dXNlcjp0b2tlbg=="}}}"#,
        );

        let resolved = credentials_for_registry("gitea.example");

        match prev_env {
            Some(value) => std::env::set_var(ALLOY_REGISTRY_AUTH_JSON_ENV, value),
            None => std::env::remove_var(ALLOY_REGISTRY_AUTH_JSON_ENV),
        }

        assert_eq!(resolved, None, "sin el host buscado debe devolver None");
    }

    /// 15. `ALLOY_REGISTRY_AUTH_JSON` con JSON inválido → None.
    #[test]
    fn test_credentials_for_registry_env_var_invalid_json() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_env = std::env::var(ALLOY_REGISTRY_AUTH_JSON_ENV).ok();
        std::env::set_var(ALLOY_REGISTRY_AUTH_JSON_ENV, "{not json");

        let resolved = credentials_for_registry("gitea.example");

        match prev_env {
            Some(value) => std::env::set_var(ALLOY_REGISTRY_AUTH_JSON_ENV, value),
            None => std::env::remove_var(ALLOY_REGISTRY_AUTH_JSON_ENV),
        }

        assert_eq!(resolved, None, "JSON inválido debe devolver None");
    }
}
