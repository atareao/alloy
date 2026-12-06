# PLAN-051 — Higiene de planes y cobertura del stop idempotente

## Goal
Archivar el `PLAN.md` raíz obsoleto (§IX) y dejar cubierto con un test de integración el stop idempotente que bollard 0.22 introdujo en la recreación de contenedores.

## Scope / Non-Goals
**Scope:** mover `PLAN.md` a `plans/PLAN-047-ARCHIVED.md`; añadir un test `#[ignore]` del stop idempotente (issue #284, change `recreate-stopped-container`); corregir en el spec de integración el conteo de tests ignored (12 obsoleto → 17 real).
**Non-Goals:** cambios en código de producción, contrato HTTP o frontend; el smoke test contra co1 (segunda tarea pendiente del HANDOFF).

## References
- Issue: #284
- Change: `recreate-stopped-container`
- Doc: `docs/recreate-stopped-container.md`

## Tasks
- [x] 1.1 Mover `PLAN.md` a `plans/PLAN-047-ARCHIVED.md` (sha256 idéntico) y verificar que la raíz no tiene `PLAN.md`.
- [x] 1.2 Añadir test `#[ignore]` `test_integration_stop_container_es_idempotente_sobre_un_contenedor_parado` en `backend/src/containers.rs`.
- [x] 1.3 Ejecutar el test con daemon (`-- --ignored`) y verificar que pasa.
- [x] 1.4 `just check` limpio y `cargo test` verde (752 passed / 17 ignored).
- [x] 1.5 Archivar el change con `openspec archive recreate-stopped-container --yes` y borrar el directorio del change si queda.
- [x] 1.6 Renombrar este plan a `plans/PLAN-051-ARCHIVED.md`.