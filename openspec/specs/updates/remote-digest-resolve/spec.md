# updates/remote-digest-resolve Specification

## Purpose
Especifica la resolución de digests remotos durante el chequeo de actualizaciones: progreso inicial antes de procesar contenedores, listado y concurrencia acotados, plazo global y reintentos de token ajustados a ese plazo, además de las credenciales por registry host usadas para intercambiar tokens y leer manifiestos autenticados. Existe para que un registry lento o una credencial caducada no bloqueen ni tumben el chequeo completo de la flota.

## Requirements

### Requirement: Initial progress before per-container processing
`check_and_apply_all` SHALL emit an `update-progress` event with `checked = 0`
and the known `total` as soon as the container list is available, before any
per-container digest resolution. This makes the UI show `0 / N` immediately so a
stall is attributable.

#### Scenario: First progress event carries total and zero checked
- **WHEN** `check_and_apply_all` has obtained the container list (`total = N`)
- **THEN** it emits exactly one `update-progress` with `total = N`, `checked = 0`, `done = false` before the loop starts
- **AND** no second initial event is emitted

### Requirement: Bounded container listing in the check batch
The Docker container listing calls in `check_and_apply_all` SHALL be wrapped in a
`CONTAINER_FETCH_TIMEOUT` (15s) and degrade best-effort (log a warning, continue
with an empty list) instead of blocking the batch indefinitely.

#### Scenario: Listing timeout degrades to empty list
- **WHEN** `fetch_containers_without_size` or the raw `list_containers` exceeds `CONTAINER_FETCH_TIMEOUT`
- **THEN** the timeout is logged as a warning and the batch continues with an empty list
- **AND** the batch never hangs forever on the listing

### Requirement: Global digest resolution timeout
`check_remote_digest_impl` SHALL wrap its entire body, including the
`digest_semaphore().acquire()`, in `tokio::time::timeout(DIGEST_TIMEOUT, …)` and
return `Err(DIGEST_TIMEOUT_MSG)` on expiry.

#### Scenario: Exhausted semaphore times out
- **WHEN** the semaphore is exhausted and the permit cannot be acquired within `DIGEST_TIMEOUT`
- **THEN** `check_remote_digest_impl` returns `Err(DIGEST_TIMEOUT_MSG)` rather than hanging

### Requirement: Token fetch retries fit the deadline
`fetch_token` SHALL retry on HTTP 429 and send errors with exponential backoff
(`2/4/8s`, `TOKEN_MAX_RETRIES = 3`) plus jitter, so the total retry budget stays
below `DIGEST_TIMEOUT` and a persistent 429 surfaces as a 429 error, not a timeout.

#### Scenario: Persistent 429 surfaces as rate-limit error
- **WHEN** the token endpoint keeps returning 429
- **THEN** `fetch_token` retries at most 3 times and returns an error containing `429`
- **AND** the error is not masked as `DIGEST_TIMEOUT_MSG`

#### Scenario: Transient 429 then success
- **WHEN** the token endpoint returns 429 twice and then 200 with a token
- **THEN** `fetch_token` returns that token after retrying

### Requirement: Bounded digest concurrency for overlapping triggers
The digest resolver SHALL limit concurrency with `DIGEST_SEMAPHORE_LIMIT` (8) so
that overlapping triggers (manual check, scheduler, stacks) cannot exhaust the
registry or the daemon.

#### Scenario: Semaphore exposes the configured limit
- **WHEN** the digest semaphore is initialized
- **THEN** its available permits equal `DIGEST_SEMAPHORE_LIMIT` (>= 8)

### Requirement: Resolución de credenciales por registry host
El backend SHALL resolver credenciales por host desde fuentes estándar de Docker, sin variables de entorno obligatorias, sin UI y sin estado global mutable.

**Contratos**
- `pub struct RegistryCredentials { pub username: String, pub password: String }` — `Clone`, `PartialEq`; `Debug` manual que enmascara el password.
- `pub fn parse_docker_config_auths(json: &str, host: &str) -> Option<RegistryCredentials>` — puro, sin I/O.
- `pub fn normalize_host(key: &str) -> String` — quita esquema, path y `/` final.
- `pub fn credentials_for_registry(host: &str) -> Option<RegistryCredentials>` — I/O.
- `pub fn docker_config_paths() -> Vec<PathBuf>` — orden de fuentes.
- Fuentes, en orden: `DOCKER_CONFIG` (directorio → `<dir>/config.json`), `$HOME/.docker/config.json`, `/root/.docker/config.json`, secreto `/run/secrets/alloy-registry-auth` (JSON con la misma forma `{"auths":{...}}`). Gana la primera fuente que contenga el host.

#### Scenario: Entrada `auth` en base64
- **WHEN** el JSON contiene `{"auths":{"gitea.example":{"auth":"<base64 de user:token>"}}}`
- **THEN** `parse_docker_config_auths(json, "gitea.example")` devuelve `Some(RegistryCredentials { username: "user", password: "token" })`

#### Scenario: Credenciales en campos explícitos
- **WHEN** la entrada contiene `username` y `password` en lugar de `auth`
- **THEN** se devuelven esos valores tal cual

#### Scenario: Clave con esquema y path
- **WHEN** la clave es `https://index.docker.io/v1/` y se busca el host `index.docker.io`
- **THEN** `normalize_host` la reduce a `index.docker.io` y la entrada se encuentra

#### Scenario: Host sin entrada
- **WHEN** el JSON no contiene el host solicitado (o `auths` está vacío)
- **THEN** la resolución devuelve `None` sin error y sin panic

#### Scenario: JSON inválido o entrada inservible
- **WHEN** el fichero no es JSON válido, o la entrada tiene `auth` vacío / base64 sin `:` / solo `identitytoken`
- **THEN** se devuelve `None`, se emite un único `WARN` con el motivo y no se propaga error

#### Scenario: El password no aparece en logs
- **WHEN** se emite el `Debug` de `RegistryCredentials` o cualquier traza de resolución
- **THEN** el password aparece enmascarado y nunca en claro

#### Scenario: Precedencia de `DOCKER_CONFIG`
- **WHEN** `DOCKER_CONFIG=/tmp/x` y `/tmp/x/config.json` contiene el host
- **THEN** se usa esa entrada y no la de `/root/.docker/config.json`

### Requirement: Token exchange autenticado
`fetch_token` SHALL enviar autenticación Basic al endpoint de token cuando existan credenciales para el registry, y SHALL devolver errores accionables cuando las credenciales falten o sean rechazadas.

**Contratos**
- `async fn fetch_token(client: &reqwest::Client, token_url: &str, repo: &str, tag: &str, creds: Option<&RegistryCredentials>) -> Result<String, String>`.
- Con `Some(creds)` → `.basic_auth(&creds.username, Some(&creds.password))`.
- Cache key = `token_url` + `repo` + `username` (vacío si anónimo).
- Se conservan los reintentos ante 429/errores de envío (`TOKEN_MAX_RETRIES = 3`, backoff 2/4/8s + jitter).

#### Scenario: Basic auth en el intercambio de token
- **WHEN** un mock HTTP recibe `GET /token?...` desde `fetch_token` con credenciales
- **THEN** la petición incluye `Authorization: Basic <base64(user:pass)>`
- **AND** la respuesta 200 con `{"token":"..."}` devuelve ese token

#### Scenario: Ruta anónima intacta
- **WHEN** `fetch_token` se llama con `creds = None` (docker.io, ghcr.io público)
- **THEN** no se envía cabecera `Authorization` y el token se obtiene como hoy

#### Scenario: Credenciales rechazadas
- **WHEN** el endpoint de token responde 401/403 habiendo credenciales
- **THEN** el error contiene `credenciales rechazadas`, el usuario (nunca el password) y el status
- **AND** no se enmascara como `DIGEST_TIMEOUT_MSG`

#### Scenario: Falta de credenciales con 401
- **WHEN** el endpoint responde 401 y no hay credenciales para ese host
- **THEN** el error enumera las fuentes (`DOCKER_CONFIG`, `~/.docker/config.json`, `/root/.docker/config.json`, `/run/secrets/alloy-registry-auth`)

#### Scenario: Caché separada por usuario
- **WHEN** se resuelve el mismo `token_url`+`repo` con dos usuarios distintos
- **THEN** se hace un intercambio de token por usuario (la segunda llamada no reutiliza el token del primero)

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

### Requirement: Ruta del daemon con credenciales
La inspección vía daemon SHALL enviar las credenciales resueltas del registry para que `/distribution/{name}/json` funcione con registries autenticados.

**Contratos**
- `fn to_docker_credentials(&RegistryCredentials, host: &str) -> bollard::auth::DockerCredentials` con `username`, `password` y `serveraddress: Some(host)`.
- Llamada: `inspect_registry_image(tag_ref(image_full), creds.map(|c| to_docker_credentials(c, &registry_host)))`.

#### Scenario: Daemon con credenciales
- **WHEN** hay credenciales para el host y se consulta un contenedor de registry desconocido
- **THEN** la llamada a `inspect_registry_image` se hace con `Some(DockerCredentials)` (no con `None`)

#### Scenario: Daemon sin credenciales
- **WHEN** no hay credenciales para el host
- **THEN** se sigue llamando con `None` y se mantiene el comportamiento actual (fallback HTTP)

#### Scenario: Fallback degradado preservado
- **WHEN** el daemon falla y el manifiesto HTTP autenticado tampoco puede dar el config digest
- **THEN** se devuelve `DigestResolution::Degraded` con el manifest digest, como hoy
