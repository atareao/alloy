# PLAN-046: Comprehensive Dependency Updates — ✅ COMPLETADO (2026-12-06)

## Goal
Update all Rust (backend) and Node.js (frontend) dependencies to their latest versions to prevent future Dependabot alerts and keep the project secure and current.

## Current State
- All tests pass: 753 backend tests (751 + 2 de `dependency_hygiene`), 239 frontend tests
- No open Dependabot alerts or PRs
- Backend compiles and builds successfully
- Frontend builds successfully

## Backend Updates (Cargo.toml)

### Patch Updates (Safe)
- tokio: 1.52.3 → 1.54.1
- tokio-stream: 0.1.18 → 0.1.19
- tokio-util: 0.7.18 → 0.7.20
- bytes: 1.12.1 → 1.12.2
- futures: 0.3.32 → 0.3.34
- thiserror: 2.0.18 → 2.0.21
- uuid: 1.23.5 → 1.29.3
- base64: 0.22.1 → 0.23.1

### Minor Version Updates (Potential Breaking Changes)
- bollard: 0.18.1 → 0.22.0
- reqwest: 0.12.28 → 0.13.5
- rusqlite: 0.38.0 → 0.43.0
- deadpool: 0.13.0 → 0.13.1
- deadpool-sqlite: 0.13.0 → 0.15.0
- tower-http: 0.6.11 → 0.7.1
- cron: 0.15.0 → 0.17.0

### Major/RC Updates
- cookie: 0.18.3 → 0.19.0-rc.0 (release candidate)

### Deprecated Crate Migration
- serde_yaml: 0.9.34+deprecated → `serde_yaml_ng` 0.10 via Cargo rename (`package = "serde_yaml_ng"`), cero churn de imports. ✅ Hecho 2026-12-06 (change `deps-rust-2026-12`).

## Frontend Updates (package.json)

### Patch Updates
- @types/react: 19.3.0 → 19.3.3
- @vitejs/plugin-react: 6.3.0 → 6.3.1
- antd: 6.7.1 → 6.7.2
- vitest: 5.1.1 → 5.1.2

### Minor Updates
- oxlint: 1.94.0 → 1.96.0
- vite: 8.3.8 → 8.4.1

### Major Update (Node Version)
- @types/node: 24.13.3 → 26.6.11 (requires Node 26, currently on Node 24)
- Consider updating package.json engines to Node 26

## Execution Phases

### Phase 1: Backend Patch Updates
- Update patch-level dependencies in Cargo.toml
- Run `cargo check` and `cargo test`
- Fix any compilation errors

### Phase 2: Backend Minor Version Updates
- Update minor version dependencies one by one or in small groups
- Run `cargo check` and `cargo test` after each group
- Fix breaking changes

### Phase 3: Backend Major/RC and Deprecated
- Update cookie to 0.19.0-rc.0
- ~~Migrate serde_yaml to serde_yml~~ → hecho como `serde_yaml_ng` 0.10 (alias Cargo); test `backend/tests/dependency_hygiene.rs`. ✅
- Run tests and fix issues

### Phase 4: Frontend Patch Updates
- Update patch-level dependencies in package.json
- Run `pnpm install` and `pnpm run build` and `pnpm test`

### Phase 5: Frontend Minor/Major Updates
- Update minor version dependencies
- Update @types/node and potentially Node version
- Run build and tests

## Success Criteria
- All backend tests pass (751+)
- All frontend tests pass (239+)
- Backend compiles with `cargo check` (no warnings with `cargo clippy -- -D warnings`)
- Frontend builds with `pnpm run build` (type check passes)
- No new Dependabot alerts generated

## Migración mayor: bollard 0.18.1 → 0.22.0 (2026-12-06)

Motivo: `bollard` 0.18 usa `bollard-stubs` 1.47 (API Engine antigua) y quedó fuera de soporte.

Equivalencias aplicadas (verificadas contra el código fuente de `bollard-0.18.1` y `bollard-0.22.0`, no de memoria):

| 0.18 | 0.22 |
|---|---|
| `bollard::container::{ListContainersOptions, CreateContainerOptions, LogsOptions, …}` | `bollard::query_parameters::{ListContainersOptionsBuilder, …}` (`Builder` + `.build()`) |
| `bollard::image::{CreateImageOptions, RemoveImageOptions, …}` | `bollard::query_parameters::{…Builder}` |
| `bollard::container::Config<T>` (create) | `bollard::models::ContainerCreateBody` (`Config` del inspect sigue existiendo en `bollard::models`) |
| `ContainerSummary.state: Option<String>` | `ContainerSummaryStateEnum` (enum cerrado; `Display` da los mismos literales) |
| `ContainerState.status: Option<String>` | `ContainerStateStatusEnum` |
| `start_container` / `stop_container` → `Result<(), Error>` | devuelven `StartContainerResult` / `StopContainerResult` (`Started`/`AlreadyStarted`, `Stopped`/`AlreadyStopped`) → se mapean a `()` |
| upload de archive con `Bytes` | `bollard::body_full(Bytes)` |
| `UploadToContainerOptions{ no_overwrite_dir_non_dir: "" }` | `no_overwrite_dir_non_dir: None` (equivalente: Docker interpreta `""` como `false`) |

Pérdidas de campos conocidas y aceptadas:
- `ContainerConfig.mac_address` (top-level) desaparece de los stubs 1.57 (Docker lo deprecó en API 1.44). El MAC a nivel de endpoint de red **sí** se preserva (`network_settings.networks` → `networking_config`), que es lo que usan compose y el CLI moderno. Caso raro: un MAC estático top-level no sobrevive a un recreate.
- `HostConfig.kernel_memory_tcp` (cgroup v1 deprecado) desaparece; aparece `umask`.

Comportamiento observable que cambia (mejora):
- `stop` sobre un contenedor ya parado devolvía `Err` (HTTP 304) y abortaba el recreate de un contenedor detenido; ahora se mapea a `Ok`, así que el recreate de un contenedor parado funciona.

Conversión `inspect → ContainerCreateBody`: bollard no expone `From<ContainerConfig> for ContainerCreateBody`, se usa roundtrip serde (`to_value` + `from_value`) y luego se copian explícitamente `host_config` y `networking_config` (los stubs del inspect no los anidan igual). Cubierto por el test `recreate_container_preserves_create_body`.

Fallo silencioso mitigado: al ser enums cerrados, un estado desconocido emitido por un daemon (compat Podman) haría fallar la deserialización de toda la lista; los listados ahora registran `tracing::warn!` y devuelven lista vacía en vez de tragarse el error con `unwrap_or_default()`.

TLS: `reqwest` 0.13 pasa de `native-tls`/OpenSSL a **rustls + aws-lc-rs** → el `Dockerfile` deja de necesitar `openssl-dev`/`openssl-libs-static` y CI valida el build musl (`backend-builder`) en cada PR.

## Cierre (2026-12-06)

Completado y mergeado en `develop` vía PR #270 (issue #269). Change OpenSpec
`deps-rust-2026-12` archivado como `openspec/changes/archive/2026-12-06-deps-rust-2026-12/`;
spec resultante en `openspec/specs/backend/dependencies/spec.md`.

Fuera de alcance, con motivo:
- `cookie` 0.19.0-rc.0: rompe `Display`/`to_string()` de `Cookie` (cabecera `SET_COOKIE` en `auth.rs`). Esperar estable.
- `@types/node` 26: requiere runtime Node 26 (`engines: ^24.15`). Posponer hasta subir Node.
