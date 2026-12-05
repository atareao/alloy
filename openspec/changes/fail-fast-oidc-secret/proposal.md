# Proposal: fail-fast-oidc-secret

**Issue:** [#260 — Arranque: abortar si OIDC_CLIENT_SECRET está vacío](https://github.com/atareao/alloy/issues/260)
**Fecha:** 2026-12-05
**Estado:** aprobado (TDD completado, pendiente de PR)
**Plan:** `plans/PLAN-043.md`

## Why

`backend/src/main.rs` solo comprueba `is_none()` de los cuatro ajustes OIDC. Un `OIDC_CLIENT_SECRET=""` (variable declarada pero vacía) pasa el gate: el servidor arranca y, desde la migración a `jsonwebtoken` 12 (#255), toda emisión de sesión falla con `500` y toda validación con `401`, sin diagnóstico claro. Además, `Config::oidc_client_secret()` usa `expect("OIDC_CLIENT_SECRET is required")`, así que el fallo aparece tarde, en el primer request, en vez de abortar al arrancar.

## What Changes

1. Nuevo helper testeable en `backend/src/config.rs`:
   `pub fn missing_required_oidc(&self) -> Vec<&'static str>`
   Devuelve, en orden fijo (`OIDC_ISSUER_URL`, `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET`, `OIDC_REDIRECT_URL`), cada ajuste que sea `None`, cadena vacía o solo espacios.
2. `backend/src/main.rs`: el gate de arranque deja de encadenar `is_none()` y usa el helper. Si la lista no está vacía, registra un `error!` que nombra exactamente las variables afectadas y ejecuta `std::process::exit(1)` **antes** del discovery OIDC y de construir el estado.
3. Sin cambios en `Config::load` (no se normalizan valores), ni en `oidc_client_secret()` (`expect` se mantiene como defensa), ni en el flujo OIDC, la firma/validación de sesión, la API o el frontend.

## Capabilities

- **New Capabilities**: `auth/startup-config`.
- **Modified Capabilities**: ninguna (`auth/session` no cambia: la validación de secreto vacío en emisión/verificación sigue igual).

## Impact

- Código: `backend/src/config.rs` (+ tests), `backend/src/main.rs`.
- Documentación: `docs/architecture.md` (validación de arranque).
- Sin cambios: `auth.rs`, `state.rs`, rutas, claims, esquema, frontend.
- Despliegue: único cambio observable, un aborto claro al arrancar si el secreto está en blanco; en el caso correcto, comportamiento idéntico.
