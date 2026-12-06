# Tasks

## 1. RED — tests que fallan
- [x] 1.1 `backend/src/docker_client.rs`: test unitario `connect_docker(Some("unix:///nonexistent".into()))` devuelve `Err` sin panic
- [x] 1.2 Test opt-in `#[ignore]` que construye el cliente con `API_DEFAULT_VERSION`, negocia y comprueba `client_version() <= daemon` + `list_containers` 200
- [x] 1.3 Ejecutar `cargo test` (verde salvo el nuevo test, que falla por módulo inexistente) y `cargo test -- --ignored -- nocapture` contra podman rootless

## 2. GREEN — implementación mínima
- [x] 2.1 Crear `backend/src/docker_client.rs` con `pub(crate) async fn connect_docker(host: Option<String>) -> Result<bollard::Docker, bollard::errors::Error>`
- [x] 2.2 Encadenar `negotiate_version()` y loguear `INFO` con la versión negociada
- [x] 2.3 `backend/src/main.rs`: usar el helper; en `Err` registrar `ERROR` y `std::process::exit(1)`

## 3. REFACTOR
- [x] 3.1 `cargo fmt` + `just check` (clippy `--all-targets -D warnings`)
- [x] 3.2 Revisar que no queda ningún `API_DEFAULT_VERSION` en `main.rs`

## 4. Verificación
- [x] 4.1 `cargo test` completo (ignored intactos) y `openspec validate --all`
- [x] 4.2 `docs/architecture.md`: nota de una línea sobre la negociación de API en el arranque
- [ ] 4.3 Release `0.35.1`, redeploy en `co1` y repetir el smoke test (sin `too new` en logs)
