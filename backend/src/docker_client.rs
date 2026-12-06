//! Conexión al daemon de contenedores con negociación de la versión de la API.
//!
//! bollard 0.22 fija `API_DEFAULT_VERSION = 1.57`, pero hay daemons que solo
//! exponen versiones anteriores (p. ej. Docker 29.1.3 publica 1.52) y rechazan
//! cualquier petición con una versión superior. Por eso el cliente se construye
//! con el transporte elegido y se negocia la versión contra `/version` antes de
//! usarlo.

use bollard::Docker;

/// Timeout de lectura/escritura de cada conexión hyper con el daemon (segundos).
const REQUEST_TIMEOUT_SECS: u64 = 120;

/// Normaliza el valor de `DOCKER_HOST`: `None`, cadena vacía o solo espacios se
/// tratan como «no definido» (`None`).
///
/// Replica la semántica de [`crate::test_support`], donde un `DOCKER_HOST`
/// vacío o en blanco equivale a no definido, para que ambos caminos resuelvan
/// el mismo socket. El valor devuelto va trimmeado.
pub(crate) fn normalize_host(raw: Option<String>) -> Option<String> {
    raw.map(|host| host.trim().to_string())
        .filter(|host| !host.is_empty())
}

/// Construye el cliente de Docker y negocia la versión de la API con el daemon.
///
/// `host` sigue la forma de `DOCKER_HOST`: `unix:///ruta/al/socket` o una URL
/// HTTP. Con `None` se usa el socket local por defecto.
///
/// # Errors
/// Devuelve el error de bollard si el transporte no se puede construir o si la
/// negociación contra `/version` falla (daemon inalcanzable o respuesta sin
/// `ApiVersion`).
pub(crate) async fn connect_docker(host: Option<String>) -> Result<Docker, bollard::errors::Error> {
    let client = match host.as_deref() {
        Some(h) if h.starts_with("unix://") => {
            Docker::connect_with_socket(h, REQUEST_TIMEOUT_SECS, bollard::API_DEFAULT_VERSION)?
        }
        Some(h) => {
            Docker::connect_with_http(h, REQUEST_TIMEOUT_SECS, bollard::API_DEFAULT_VERSION)?
        }
        None => Docker::connect_with_local_defaults()?,
    };
    let negotiated = client.negotiate_version().await?;
    let version = negotiated.client_version();
    tracing::info!("🔌 Docker API negociada: {version}");
    Ok(negotiated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bollard::query_parameters::ListContainersOptions;

    /// Host del daemon accesible en este entorno, si lo hay.
    ///
    /// Prefiere `DOCKER_HOST`; si no está definido, usa el socket resuelto por
    /// [`crate::test_support::podman_socket`] (podman rootless en desarrollo).
    fn daemon_host() -> Option<String> {
        if let Some(host) = normalize_host(std::env::var("DOCKER_HOST").ok()) {
            return Some(host);
        }
        let socket = crate::test_support::podman_socket();
        std::path::Path::new(&socket)
            .exists()
            .then(|| format!("unix://{socket}"))
    }

    /// Parsea `"MAJOR.MINOR"` en una tupla comparable, o `None` si no encaja.
    fn parse_version(raw: &str) -> Option<(usize, usize)> {
        let (major, minor) = raw.split_once('.')?;
        Some((major.parse().ok()?, minor.parse().ok()?))
    }

    #[test]
    fn normalize_host_descarta_vacio_y_blanco() {
        assert_eq!(normalize_host(None), None);
        assert_eq!(normalize_host(Some(String::new())), None);
        assert_eq!(normalize_host(Some("   ".into())), None);
        assert_eq!(
            normalize_host(Some(" unix:///var/run/docker.sock ".into())),
            Some("unix:///var/run/docker.sock".to_string())
        );
    }

    #[tokio::test]
    async fn connect_docker_con_unix_inexistente_devuelve_err() {
        let result = connect_docker(Some("unix:///nonexistent/alloy-docker.sock".into())).await;
        assert!(
            result.is_err(),
            "un socket inexistente no debe producir un cliente válido"
        );
    }

    #[tokio::test]
    async fn connect_docker_con_http_inalcanzable_devuelve_err() {
        let result = connect_docker(Some("http://127.0.0.1:1".into())).await;
        assert!(
            result.is_err(),
            "un endpoint HTTP inalcanzable no debe producir un cliente válido"
        );
    }

    #[tokio::test]
    #[ignore = "requiere un daemon de contenedores accesible"]
    async fn connect_docker_negocia_una_version_no_superior_al_daemon() {
        let Some(host) = daemon_host() else {
            panic!(
                "test opt-in sin daemon: define DOCKER_HOST o arranca podman.socket \
                 (ver src/test_support.rs)"
            );
        };
        let docker = connect_docker(Some(host.clone()))
            .await
            .unwrap_or_else(|e| panic!("no se pudo conectar al daemon {host}: {e}"));

        let server = docker
            .version()
            .await
            .expect("el daemon debe responder /version");
        let raw = server
            .api_version
            .as_deref()
            .expect("la respuesta /version debe incluir ApiVersion");
        let server_version = parse_version(raw)
            .unwrap_or_else(|| panic!("ApiVersion inesperada del daemon: {raw:?}"));
        let client = docker.client_version();

        assert!(
            (client.major_version, client.minor_version) <= server_version,
            "la versión del cliente {} supera la del daemon {raw}",
            client
        );

        docker
            .list_containers(Some(ListContainersOptions::default()))
            .await
            .expect("list_containers debe funcionar con la versión negociada");
    }
}
