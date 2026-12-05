# Proposal: jsonwebtoken-12

**Issue:** [#255 — Upgrade jsonwebtoken 10 → 12 para resolver rsa < 0.10 (Dependabot #79)](https://github.com/atareao/alloy/issues/255)
**Fecha:** 2026-12-05
**Estado:** propuesto (pendiente de aprobación)
**Plan:** `plans/PLAN-042.md`

## Why

La alerta Dependabot #79 (`rsa` 0.9.10, *Marvin attack*) solo se cierra con `rsa >= 0.10.0`, y la primera versión publicada de `jsonwebtoken` que la admite es **12.0.0**. Hoy `rsa` entra únicamente por `jsonwebtoken` 10.4.0 y `cargo update` no puede resolverlo.

## What Changes

1. `backend/Cargo.toml`: `jsonwebtoken = { version = "12", features = ["rust_crypto"] }`; `backend/Cargo.lock` pasa a `jsonwebtoken 12.0.0` y `rsa 0.10.x` (con las rustcrypto nuevas que arrastra: `hmac` 0.13, `sha2` 0.11, `p256`/`p384` 0.14, `ed25519-dalek` 3).
2. **BREAKING (upstream):** `EncodingKey::from_secret` y `DecodingKey::from_secret` devuelven `Result` en 12 porque rechazan secretos HMAC vacíos. Hay que adaptar los 6 puntos de producción de `backend/src/auth.rs` y los call sites de test.
3. Comportamiento resultante (fail-closed): con secreto HMAC vacío, emitir sesión o ticket SSE falla con `500` y validar sesión o ticket responde `401`, en lugar de firmar/verificar con una clave vacía.
4. `test_session_token_empty_secret` invierte su contrato: de «se puede firmar con secreto vacío» a «el secreto vacío se rechaza».
5. Sin cambios en `main.rs` (`crypto::rust_crypto::DEFAULT_PROVIDER` e `install_default()` conservan firma), ni en `state.rs` (`from_rsa_raw_components` sigue infalible), ni en la API, ni en el frontend.

## Capabilities

- **New Capabilities**: ninguna.
- **Modified Capabilities**:
  - `security/dependency-hygiene` — MODIFIED: lockfile del backend con `jsonwebtoken >= 12.0.0` y `rsa >= 0.10.0`.
  - `auth/session` — ADDED: el secreto HMAC de sesión MUST no estar vacío (emisión y verificación fail-closed).

## Impact

- Código: `backend/src/auth.rs` (6 sitios de producción + tests), `backend/Cargo.toml`, `backend/Cargo.lock`.
- Documentación: `docs/reference.md` (tabla de dependencias), `AGENTS.md` del proyecto (quirk de `install_default`).
- Sin cambios: `state.rs`, `main.rs`, rutas, esquema de claims, frontend.
- Despliegue: la versión la bumpea `release-prepare`; tras merge y release, redeploy en co1 y smoke de login OIDC real (JWKS + token).
