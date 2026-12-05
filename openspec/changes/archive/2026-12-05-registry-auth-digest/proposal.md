# Proposal: registry-auth-digest

**Issue:** [#236 — check_remote_digest no resuelve registries privados/autenticados (Gitea)](https://github.com/atareao/alloy/issues/236)
**Fecha:** 2026-12-05
**Estado:** propuesto (pendiente de aprobación)
**Capability:** `updates/remote-digest-resolve` (solo ADDED requirements)
**Plan:** `plans/PLAN-037.md`

## Why

El check de digest remoto no funciona contra registries privados/autenticados (detectado con Gitea Container Registry en co1). La resolución falla **antes** del `pull`, así que el update aborta con `cannot check remote digest: ...` y el rollback de #230 no llega a ejercitarse.

Tres carencias independientes, verificadas en el código actual:

- **A. Token exchange anónimo.** `fetch_token` (`backend/src/updates/digest.rs:627`) hace `client.get(token_url).send()` sin credenciales. Gitea exige auth en su realm (`/v2/token`) y responde 401 con cuerpo no-JSON → `serde_json` falla → `token parse failed: error decoding response body`.
- **B. Ruta del daemon sin credenciales.** La rama `other =>` (`backend/src/updates/digest.rs:417`) llama `d.inspect_registry_image(tag_ref(image_full), None)`. Bollard 0.18 acepta `Option<DockerCredentials>` como segundo argumento (se envía en `X-Registry-Auth`); pasarle `None` produce el `401 unauthorized` de `/distribution/{name}/json`.
- **C. Sin fallback útil.** En este Gitea el `/v2/token` anónimo también devuelve 401 (incluso para packages públicos), así que tampoco hay vía sin credenciales.

Además, hoy **nadie lee** `~/.docker/config.json`: solo hay un comentario en `digest.rs:189`. `Config` (`backend/src/config.rs:6`) no tiene campos de registry; los secretos se leen de `/run/secrets/<name>` (`read_secret`, `config.rs:46`).

## What Changes

1. **Nuevo módulo `backend/src/updates/registry_auth.rs`** (helpers puros + lectura de fuentes), sin estado global:
   - `RegistryCredentials { username, password }`.
   - `parse_docker_config_auths(json, host) -> Option<RegistryCredentials>` (puro, testeable).
   - `normalize_host(key)` (quita esquema `https://`, path y `/` final; p. ej. `https://index.docker.io/v1/` → `index.docker.io`).
   - `credentials_for_registry(host)` (I/O) con fuentes en orden: `DOCKER_CONFIG` (dir → `<dir>/config.json`) → `$HOME/.docker/config.json` → `/root/.docker/config.json` → secreto Podman `/run/secrets/alloy-registry-auth` (mismo JSON estilo `config.json`). Gana la primera fuente con entrada para el host.
   - Entrada: decodifica `auth` (base64 `user:pass`, `STANDARD` con fallback `STANDARD_NO_PAD`) o usa `username`/`password`. `identitytoken`, `credsStore` y `credHelpers` **no** se soportan (Out of Scope). El password nunca se loguea; `Debug` lo enmascara.
2. **Token exchange autenticado** (`fetch_token`): nuevo parámetro `creds: Option<&RegistryCredentials>`; con creds aplica `.basic_auth(username, Some(password))`. La cache key pasa a incluir el username (evita reutilizar el token de otro usuario para el mismo `token_url+repo`). Con creds y respuesta no-2xx → error accionable (`credenciales rechazadas por el registry ... usuario '<user>'`, status + preview 300). Sin creds y 401 → error accionable que enumera las fuentes donde configurarlas. La ruta anónima (docker.io, ghcr.io público) no cambia.
3. **Manifiesto autenticado reutilizable**: extraer `authenticated_manifest(client, registry_host, repo, reference, creds) -> Result<reqwest::Response, String>` con la secuencia actual probe → 401/403 → challenge (`Www-Authenticate`/`parse_realm`) → token → retry Bearer. Lo usan `fetch_manifest_with_auth` (rama `other`, tag y manifest-digest) y la ruta "config digest desde daemon", que hoy llama `fetch_manifest_digests(..., None)` y por eso degrada a `DigestResolution::Degraded` en registries autenticados.
4. **Ruta del daemon con credenciales**: `inspect_registry_image(tag_ref(image_full), creds.map(to_docker_credentials))`, con `DockerCredentials { username, password, serveraddress: Some(host), ..Default::default() }`. Si el daemon falla, se mantiene el fallback HTTP (ahora autenticado) y, si este también falla, el `Degraded` actual.
5. **Sin variables de entorno obligatorias, sin labels propios y sin UI.** El operador aporta credenciales montando `/root/.docker/config.json:ro` (o definiendo `DOCKER_CONFIG`) o el secreto `/run/secrets/alloy-registry-auth`.

## Impact

- **Specs:** `updates/remote-digest-resolve` — 4 requirements ADDED (ver `specs/updates/remote-digest-resolve/spec.md`). Sin REMOVED ni MODIFIED.
- **Código:**
  - `backend/src/updates/registry_auth.rs` — **nuevo** (struct, parseo, normalización, fuentes).
  - `backend/src/updates/mod.rs` — `pub mod registry_auth;`.
  - `backend/src/updates/digest.rs` — `resolve_remote_digest` resuelve creds una vez por host y las propaga a `fetch_token`, `fetch_manifest_with_auth`, `fetch_manifest_digests` e `inspect_registry_image`; nuevo `authenticated_manifest`.
  - `backend/src/updates/digest.rs` (`#[cfg(test)]`) — tests nuevos (mock HTTP `axum` en `127.0.0.1:0`, igual que `test_fetch_token_retry_on_429`).
- **Docs:** `docs/registry-auth-digest.md` (fuentes, orden, límites, despliegue) y nota en `docs/deploy-co1.md`.
- **Frontend:** sin cambios.
- **Repo infra (fuera de este repo):** montar el `config.json` o el secreto en la unidad de alloy de co1.

## Out of Scope (follow-ups)

- `credsStore` / `credHelpers` (docker credential helpers: `pass`, `secretservice`, `desktop`).
- `identitytoken` / `registrytoken` (flujos de token de registro).
- Sección `registries:` en `config.yaml` y UI de credenciales (hoy: fichero estándar de Docker o secreto Podman).
- Basic auth directa a `/v2/<repo>/manifests` (solo se autentica el intercambio de token; si algún registry exigiera Basic en el manifiesto, issue aparte).
- Push, `/v2/_catalog` y registries sin cabecera `Docker-Content-Digest`.
