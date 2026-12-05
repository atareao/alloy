# updates/remote-digest-resolve Specification (delta)

## MODIFIED Requirements

### Requirement: Manifiesto autenticado en cualquier registry
La resolución de manifiesto SHALL reutilizar una única cadena de autenticación (probe → 401/403 → challenge → token → retry Bearer) para todos los puntos de entrada, incluidas la consulta por tag y la obtención del config digest tras la ruta del daemon. El challenge SHALL parsearse por pares `clave="valor"` con independencia del esquema de autenticación.

**Contratos**
- `struct Challenge { realm: Option<String>, service: Option<String> }`.
- `fn parse_challenge(header: &str) -> Challenge` — ignora el prefijo de esquema (`Bearer`, `Basic`), trimea espacios y acepta ausencia de `service`.
- `fn token_url_for(challenge: &Challenge, base: &str, registry_host: &str, repo: &str) -> String` — `realm` o `{base}/token`; `service` del challenge o `registry_host`.
- `async fn authenticated_manifest(client, registry_host, repo, reference, creds: Option<&RegistryCredentials>) -> Result<(reqwest::Response, Option<String>), String>`.
- `fetch_manifest_with_auth` y `fetch_manifest_digests` usan la misma cadena en todos sus puntos de entrada.

#### Scenario: Challenge con prefijo Bearer
- **WHEN** el header es `Bearer realm="https://gitea.example/v2/token",service="container_registry",scope="*"`
- **THEN** `parse_challenge` devuelve `realm = Some("https://gitea.example/v2/token")` y `service = Some("container_registry")`
- **AND** la petición de token va al `realm` (no a `https://gitea.example/token`)

#### Scenario: Challenge sin prefijo de esquema
- **WHEN** el header empieza directamente por `realm="https://host/token"`
- **THEN** se comporta igual que con prefijo (compatibilidad con el parser anterior)

#### Scenario: Challenge sin service
- **WHEN** el header no trae `service`
- **THEN** `token_url_for` usa `registry_host` como `service` (comportamiento previo)

#### Scenario: Challenge Basic no rompe
- **WHEN** el header es `Basic realm="Gitea Container Registry"`
- **THEN** `parse_challenge` devuelve `realm = Some("Gitea Container Registry")` y `service = None`
- **AND** el fallo posterior (si lo hay) es accionable, sin panic

#### Scenario: Manifiesto tras daemon con credenciales
- **WHEN** el daemon devuelve un `manifest_digest` pero el registry exige auth para el config digest
- **THEN** se obtiene el `config_digest` real y el resultado es `Resolved` (no `Degraded`)

#### Scenario: Manifiesto sin credenciales y registry público
- **WHEN** el probe devuelve 200 sin challenge
- **THEN** no se pide token y se devuelve el mismo resultado que hoy

#### Scenario: Challenge sin realm
- **WHEN** `Www-Authenticate` no trae `realm` y hay credenciales
- **THEN** se usa `{base}/token` y el fallo (si lo hay) es accionable