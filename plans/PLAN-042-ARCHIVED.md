# PLAN-042 — jsonwebtoken 10 → 12 (#255)

**Issue:** [#255](https://github.com/atareao/alloy/issues/255)
**Change OpenSpec:** `openspec/changes/jsonwebtoken-12/`
**Fecha:** 2026-12-05
**Rama:** `feature/jsonwebtoken-12` (desde `develop`)

## Objetivo

Subir `jsonwebtoken` de 10 a 12 para que `rsa` llegue a `>= 0.10.0` y cerrar la alerta
Dependabot #79, adaptando `from_secret` (ahora devuelve `Result` porque rechaza secretos
HMAC vacíos) sin romper la validación OIDC/JWKS ni el flujo de sesión/SSE.

## Alcance

- `backend/Cargo.toml` y `backend/Cargo.lock`: `jsonwebtoken` 12.0.0, `rsa` 0.10.x.
- `backend/src/auth.rs`: 6 call sites de producción + call sites de test de `from_secret`.
- `docs/reference.md` y `AGENTS.md`: reflejar la versión y el quirk de `install_default`.

## Fuera de alcance

- Cambiar el backend criptográfico (`rust_crypto` se mantiene) o migrar a `aws_lc_rs`.
- Validación de arranque de `OIDC_CLIENT_SECRET` vacío (follow-up opcional).
- Cambios de API, esquema de claims, frontend o `cookie`.

## Tareas

1. SDD: proposal, design, specs y tasks del change `jsonwebtoken-12`; aprobación explícita.
2. TDD RED → GREEN → REFACTOR según `openspec/changes/jsonwebtoken-12/tasks.md`.
3. Verificar `cargo tree -i rsa` (0.10.x), `cargo test` y `just check` en verde.
4. PR a `develop` con `Closes #255`; release, smoke OIDC en co1 y confirmación de Dependabot #79.
5. Archivar el change y este plan.
