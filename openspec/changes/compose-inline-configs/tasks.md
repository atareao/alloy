# Tasks: compose-inline-configs

## RED — tests que fallan

- [ ] Tests unitarios de detección (`compose_configs.rs`): sin labels compose → sin plan; labels sin configs inline → sin plan; short syntax `- name` → plan con target `/<name>`; long syntax con `target`/`mode` → plan respetado; `file:`/`external` → fuera del plan.
- [ ] Tests unitarios de interpolación: básica; var no definida → vacía; `:-`/`-` defaults; `$$` literal; `:?` sin definir → error; `.env` ausente.
- [ ] Tests unitarios de resolución de rutas: `working_dir` host → ruta en contenedor; `config_files` fuera de `working_dir` → error; multi-file con orden y merge.
- [ ] Test unitario fail-closed: plan falla → `recreate_container` devuelve `Err` y se restaura el backup (con inyección de dependencias/fakes para el engine).
- [ ] Test de integración `#[ignore]` con daemon (`test_support::podman_client`): crear contenedor alpine con labels compose + configs inline, recrear vía `recreate_container`, verificar fichero presente, contenido interpolado y modo 0400; caso fail-closed (sin `stacks_dir`) verificando que el original sigue corriendo.

## GREEN — implementación mínima

- [ ] Constantes de labels en `models.rs` (`com.docker.compose.project.config_files`, `com.docker.compose.project.working_dir`).
- [ ] Nuevo módulo `backend/src/updates/compose_configs.rs`: `plan_inline_configs(...) -> Result<Vec<InlineConfigFile>, ComposeConfigsError>` (puro) + interpolador.
- [ ] Dep `tar = "0.4"` en `backend/Cargo.toml`; construcción del tarball (dirs padre, modo, uid/gid).
- [ ] Hook en `recreate_container` entre create y start: plan → upload (`put_container_archive`) → start; fail-closed con rollback al backup en cualquier error.
- [ ] Threading de `ALLOY_COMPOSE_STACKS_DIR` (AppState/Settings) hasta `recreate_container` vía `apply_with_guard` y `rollback_to_digest` (actualizar call-sites).
- [ ] `cd backend && just check` (fmt + clippy) y `cd backend && cargo test` en verde.

## REFACTOR

- [ ] Limpieza y docs de módulo; cero warnings de clippy.
- [ ] `cd backend && cargo test` completo en verde.

## Verificación y cierre

- [ ] Test `#[ignore]` ejecutado contra daemon real y en verde.
- [ ] `docs/compose-inline-configs.md` (qué es, ficheros, config, deploy co1 con `:/stacks:ro`, decisiones, follow-ups).
- [ ] Nota de despliegue para el stack de alloy en co1 (repo infra): mount `/home/lorenzo/docker/dockge/stacks:/stacks:ro` + `ALLOY_COMPOSE_STACKS_DIR=/stacks`.
- [ ] Verificación contra PLAN-035 e issue #222 (criterios de aceptación).
- [ ] `openspec archive compose-inline-configs --yes` + cleanup del directorio (quirk POST-ARCHIVE).
