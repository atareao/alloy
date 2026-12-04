# Tasks: compose-configs-dynamic

## RED — tests que fallan

- [x] Tests unitarios del resolvedor `resolve_stack_compose` (`compose_configs.rs`, puro, sin daemon):
  - [x] sin labels compose → `Ok(None)`
  - [x] prioridad 1: `working_dir` válido (contiene compose) → usa ese dir
  - [x] prioridad 2: sin `working_dir` pero `config_files` resoluble → usa el padre
  - [x] detección de fichero: `compose.yml` (no `.yaml`) se reconoce
  - [x] label obsoleto (dir inexistente) y sin cache → `Err` con diagnóstico (fail-closed)
- [x] Tests unitarios del cache de manifest (helpers `db.rs` sobre `test_pool`): upsert/get/delete de `compose_config_manifests`; recomputar refresca el cache; uso del cache cuando el compose no es localizable.
- [x] Tests unitarios de `plan_inline_configs` con targets desde manifest cacheado (compose ausente) → plan correcto.
- [x] Tests unitarios del origen de contenido: (a) descarga del contenedor (fake engine) gana; (b) fallback a interpolación si la descarga falla; (c) ni descarga ni interpolación → `Err`.
- [x] Test unitario de metadatos: el `mode` del fichero descargado (`644`) se usa en vez del `0444` del compose.
- [x] Test de integración `#[ignore]` con daemon (`test_support::podman_client`):
  - [x] contenedor alpine con labels compose + configs inline en dir con `compose.yml` → recrear → fichero preservado (contenido y modo real)
  - [x] contenedor con label obsoleto pero manifest cacheado → recreación OK
  - [x] fail-closed solo sin compose y sin cache

## GREEN — implementación mínima

- [x] `backend/src/updates/compose_configs.rs`: `resolve_stack_compose(labels) -> Result<Option<ResolvedCompose>, ComposeConfigsError>` + `find_compose_file(dir)` con las 4 variantes de nombre; ajustar `plan_inline_configs` para aceptar `ResolvedCompose`.
- [x] `backend/src/db.rs`: tabla `compose_config_manifests` en `apply_schema` + helpers `get_compose_manifest` / `upsert_compose_manifest` / `delete_compose_manifest` (sobre `test_pool` también).
- [x] `backend/src/updates/engine.rs`: exponer `download_from_container` en el trait `RecreateEngine` (fake-friendly).
- [x] `backend/src/updates/handlers.rs`: en `recreate_container`, resolver stack por labels (→ cache fallback) antes del `create`; descargar cada target del contenedor antiguo; subir al nuevo con modo real; fallback a interpolación; actualizar cache; fail-closed con diagnóstico.
- [x] `backend/src/main.rs` / `AppState`: eliminar `ALLOY_COMPOSE_STACKS_DIR` del flujo de recreate (ya no se lee).
- [x] `cd backend && just check` (fmt + clippy) y `cd backend && cargo test` en verde.

## REFACTOR

- [x] Limpieza y docs de módulo; cero warnings de clippy.
- [x] `cd backend && cargo test` completo en verde.

## Revisión del reviewer — fixes

- [x] Validar targets del manifest cacheado con `validate_target` (absoluto, sin `..`/`.`); test con target relativo y con `..`.
- [x] Distinguir servicio ausente del compose (caer al cache, no vaciarlo) vs. servicio presente sin configs inline (plan vacío legítimo); tests de ambos.
- [x] `decode_archive_file` elige la entrada que coincide con el path solicitado (basename/ruta) con fallback a una única entrada regular; tests.
- [x] Sin `unwrap()` en `SystemTime::now().duration_since(UNIX_EPOCH)` (`unwrap_or_default`).
- [x] `get_compose_manifest` loguea el error real y distingue `QueryReturnedNoRows`.
- [x] Docs: precedencia de `config_files` (resolved.file primero, last-wins, entradas inexistentes ignoradas).

## Verificación y cierre

- [x] Test `#[ignore]` ejecutado contra daemon real en verde.
- [x] `docs/compose-inline-configs.md` actualizado (resolución por labels + same-path mounts + cache + contenido desde contenedor; nota de redeploy de matrix).
- [x] Verificación de regresión: los escenarios de #222 (interpolación, fail-closed por upload, rollback) siguen en verde.
- [x] Revisión `@rust-reviewer` y fixes.
- [ ] `openspec archive compose-configs-dynamic --yes` + cleanup del directorio (quirk POST-ARCHIVE).
