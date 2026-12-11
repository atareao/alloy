# PLAN-055 — Refresco de JWKS en `JwtValidator` (rotación de clave del IdP)

**Issue:** [#304](https://github.com/atareao/alloy/issues/304) — 🐛 auth: JwtValidator cachea las JWKS en memoria y nunca las refresca → login roto tras rotar la clave del IdP
**Fecha:** 2026-12-11
**Rama:** `feature/jwks-key-rotation` (desde `develop`)
**Change OpenSpec:** `openspec/changes/jwks-key-rotation/`

## Objetivo

Que una rotación de clave del IdP OIDC no rompa el login de Alloy hasta reiniciar el contenedor. El validador debe auto-sanar refrescando las JWKS ante un `kid` desconocido y caducando la caché por TTL.

## Alcance

- `backend/src/state.rs` → `JwtValidator` (cache con `kid`, TTL, refetch ante `kid` desconocido, reintento único en `validate_token`).
- Tests unitarios + test de integración con servidor JWKS local.
- Docs de feature.
- **Fuera de alcance:** flujo OIDC, firma/validación de sesión, API, frontend, algoritmos/claims.

## Tareas (ver `openspec/changes/jwks-key-rotation/tasks.md` para el detalle TDD)

1. RED: tests de decisión de refresco, TTL e integración (servidor JWKS local).
2. GREEN: cache con `kid` + `fetched_at`; `needs_refresh(kid, now)`; `validate_token` con parseo de header y reintento único.
3. REFACTOR: `just check` (fmt + clippy `-D warnings`).
4. Docs: `docs/jwks-key-rotation.md` + bullet en `docs/architecture.md`.
5. Auditoría `@rust-reviewer`, PR a `develop` (`Closes #304`), archivo del change y de este plan.

## Criterios de aceptación

- Token con `kid` nuevo tras rotación → login OK sin reinicio.
- Token con `kid` desconocido → 401 (`no matching JWK found for token`) tras un único refetch.
- Caché caducada (TTL) → refetch antes de validar.
- `cargo test` verde y `just check` limpio.

## Metodología

SDD + TDD obligatorio (AGENTS.md). Rama `feature/*` desde `develop`, PR a `develop`, commits gitmoji. Al cerrar: marcar tareas y renombrar a `plans/PLAN-055-ARCHIVED.md`.
