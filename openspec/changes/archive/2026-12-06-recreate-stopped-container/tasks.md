# Tasks

## 1. Setup

- [ ] 1.1 Crear el fixture alpine existente en `backend/src/containers.rs` y verificar que aparece como `#[ignore]` (RED).
- [ ] 1.2 Confirmar que el test de stop idempotente aparece como `ignored` al ejecutar `cargo test` sin daemon.

## 2. Implementation

- [ ] 2.1 Implementar el test de integración `#[ignore]` en `backend/src/containers.rs` para verificar el stop idempotente (RED).
- [ ] 2.2 Ejecutar `just test-integration` con daemon y verificar que el nuevo test pasa (GREEN).

## 3. Refactor & Documentation

- [ ] 3.1 Ejecutar `cargo fmt --all-targets` y `cargo clippy -- -D warnings` (REFACTOR).
- [ ] 3.2 Mover `PLAN.md` a `plans/PLAN-047-ARCHIVED.md` y verificar que la raíz no tiene `PLAN.md`.
- [ ] 3.3 Actualizar `docs/` si aplica la nueva lógica de stop idempotente.

## 4. Finalization

- [ ] 4.1 Ejecutar `openspec archive recreate-stopped-container --yes` y verificar que el directorio del change fue eliminado.