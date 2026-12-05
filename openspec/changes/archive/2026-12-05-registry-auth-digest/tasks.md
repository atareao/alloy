# Tasks: registry-auth-digest

## RED — tests que fallan

- [x] `registry_auth.rs` (tests unitarios, puros): `parse_docker_config_auths` con `auth` base64, con `username`/`password`, con clave `https://host/v1/`, host ausente, JSON inválido, `auth` vacío / sin `:` / solo `identitytoken` → `None`.
- [x] `normalize_host`: quita `https://`, path y `/` final; idempotente con host desnudo.
- [x] `docker_config_paths`: `DOCKER_CONFIG` como directorio tiene prioridad; sin él, `$HOME/.docker/config.json` antes que `/root/.docker/config.json` (usar `tempfile` para el caso `DOCKER_CONFIG`).
- [x] `Debug` de `RegistryCredentials` no contiene el password en claro.
- [x] `fetch_token` con credenciales: mock `axum` en `127.0.0.1:0` que exige `Authorization: Basic ...` y devuelve `{"token":"t"}`.
- [x] `fetch_token` con `creds = None`: el mock verifica que NO llega `Authorization` y se mantiene el flujo anónimo.
- [x] `fetch_token` con creds y 401: error contiene `credenciales rechazadas` + usuario y NO contiene el password.
- [x] `fetch_token` con 401 y sin creds: error enumera las cuatro fuentes.
- [x] Caché por usuario: dos llamadas mismo `token_url`+`repo`, usuarios distintos → dos hits en el mock.
- [x] `to_docker_credentials`: `username`, `password` y `serveraddress` correctos; `None` cuando no hay creds (caso `credential_source` de `inspect_registry_image` cubierto por separado con un helper `daemon_auth(creds, host)` que los tests puedan aseverar sin daemon).
- [x] Regresión: `test_fetch_token_retry_on_429`, `test_fetch_token_*` de #225 y los tests de timeout siguen verdes.

## GREEN — implementación mínima

- [x] `backend/src/updates/registry_auth.rs`: struct + `Debug` enmascarado, `normalize_host`, `parse_docker_config_auths`, `docker_config_paths`, `credentials_for_registry`, `to_docker_credentials`, lectura del secreto `/run/secrets/alloy-registry-auth`.
- [x] `backend/src/updates/mod.rs`: registrar `pub mod registry_auth;`.
- [x] `digest.rs` / `resolve_remote_digest`: resolver `let creds = registry_auth::credentials_for_registry(&registry_host);` una vez por host y propagarlo a las ramas `docker.io`, `ghcr.io` y `other`.
- [x] `fetch_token`: parámetro `creds`, `.basic_auth`, cache key con username, errores accionables.
- [x] `authenticated_manifest`: extraer la secuencia probe/challenge/token/retry de `fetch_manifest_with_auth` sin cambiar su comportamiento externo.
- [x] `fetch_manifest_with_auth(..., creds)` y `fetch_manifest_digests(..., creds)` usan la cadena; la obtención del config digest tras el daemon pasa por ella.
- [x] `inspect_registry_image(..., creds.map(to_docker_credentials))`.
- [x] `cd backend && cargo test` y `cd backend && just check` en verde.

## REFACTOR

- [x] Sin duplicar la construcción de `token_url` (helper puro `token_url_for(realm, host, repo)`), cero `unwrap()` nuevos, `#[allow]` innecesarios fuera.
- [x] Trazas: nunca el password; `debug!` de host+usuario, `warn!` único por fallo de credenciales.
- [x] `cd backend && cargo clippy --all-targets -- -D warnings` y `cargo fmt -- --check` limpios.

## Revisión del reviewer — fixes

- [x] `@rust-reviewer` sobre `registry_auth.rs` + cambios de `digest.rs`; aplicar hallazgos.
- [x] Verificar que el `Debug` enmascarado y los mensajes de error no filtran secretos.
- [x] Verificar que la cache key no rompe el límite del semáforo ni el presupuesto de `DIGEST_TIMEOUT`.

## Verificación y cierre

- [x] `docs/registry-auth-digest.md` (fuentes y orden, límites, cómo montar `config.json`/secreto en co1).
- [x] Nota de despliegue en `docs/deploy-co1.md` (mount `:ro` o secreto Podman).
- [x] `cd backend && cargo test` completo en verde (725 passed / 0 failed / 16 ignored) + `just check` OK.
- [ ] E2E en co1 contra Gitea (no hecho).
- [ ] PR a `develop` con `🐛 fix(digest): ...` referenciando #236 y `Closes #236`.
- [ ] `openspec archive registry-auth-digest --yes` + borrar `openspec/changes/registry-auth-digest/` si queda.

## Pendiente tras merge

- [ ] E2E en co1 contra Gitea (no hecho): `POST /api/update/<container>` sobre una imagen de `gitea.territoriolinux.es` con el secreto montado.
- [ ] PR a `develop` (gitmoji + `Closes #236`).
- [ ] `openspec archive registry-auth-digest --yes` + borrar `openspec/changes/registry-auth-digest/` si queda.
