# Tasks — jwks-ttl-rotation-test

## SDD
- [x] Proposal y delta de spec revisados y aprobados por el usuario.
- [x] `touch openspec/changes/jwks-ttl-rotation-test/.approved` tras la aprobación.

## TDD
- [x] RED: test `expired_cache_with_rotation_refetches_once_and_validates` en
      `backend/src/state.rs`. Pasó a la primera: la implementación ya deduplica
      el refetch; el test fija el comportamiento como regresión.
- [x] GREEN: sin cambios de producción; el test pasa con la implementación actual.
- [x] REFACTOR: no aplica; el test usa los helpers existentes y no duplica lógica.

## Verificación
- [x] `cd backend && cargo test` verde (776 passed, 0 failed).
- [x] `cd backend && just check` limpio (fmt + clippy `-D warnings`).
- [x] Docs: `docs/jwks-key-rotation.md` actualizado (tabla de tests + follow-up cerrado).
- [x] Commit gitmoji en `feature/jwks-ttl-rotation-test` (`7bc0dfd`) → PR a `develop`.
- [x] `openspec archive jwks-ttl-rotation-test --yes` **después** del commit.
- [x] `plans/PLAN-056.md` renombrado a `PLAN-056-ARCHIVED.md`.
