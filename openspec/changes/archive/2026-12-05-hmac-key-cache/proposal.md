# Proposal: hmac-key-cache

**Issue:** [#261 — auth: helper único y caché de la clave HMAC](https://github.com/atareao/alloy/issues/261)
**Fecha:** 2026-12-05
**Estado:** aprobado (TDD completado, pendiente de PR)
**Plan:** `plans/PLAN-044.md`

## Why

Tras #255, `EncodingKey::from_secret` / `DecodingKey::from_secret` devuelven `Result` y se invocan en 5 puntos de producción de `auth.rs` (login, `auth_me`, emisión y validación de ticket SSE, middleware y refresco deslizante). Cada invocación duplica el secreto (`to_vec()`) por request y repite el mismo bloque de tres líneas. El secreto es inmutable durante la vida del proceso, así que reconstruir la clave en cada request es trabajo y código redundante.

## What Changes

1. `backend/src/auth.rs`:
   - `fn hmac_encoding_key(secret: &str) -> Option<EncodingKey>` y `fn hmac_decoding_key(secret: &str) -> Option<DecodingKey>` como **único** punto que llama a `from_secret` en producción.
   - `issue_sse_ticket` y `validate_sse_ticket` pasan a recibir `&EncodingKey` / `&DecodingKey` en lugar de `&str`.
2. `backend/src/state.rs`: nuevo `#[derive(Clone)] pub struct SessionKeys { pub encoding: Option<EncodingKey>, pub decoding: Option<DecodingKey> }` con `SessionKeys::from_config(&Config)`; campo `pub session_keys: SessionKeys` en `AppState`; `impl FromRef<AppState> for SessionKeys`.
3. `backend/src/main.rs`: `SessionKeys` se construye una vez al construir `AppState`; el closure del middleware inserta `SessionKeys` (clonado) en las extensiones en lugar del `String` del secreto.
4. Handlers (`auth_login`, `auth_me`, `sse_token_h`, middleware): usan la clave cacheada; secreto vacío → `encoding`/`decoding` son `None`, emisión responde `500` y validación `401` (contrato de #255 sin cambios).
5. `backend/src/test_support.rs`: `test_app_state` rellena `session_keys` desde la config recibida.

## Capabilities

- **Modified Capabilities**: `auth/session` — ADDED: construcción única y caché de la clave HMAC en `AppState`.

## Impact

- Código: `auth.rs`, `state.rs`, `main.rs`, `test_support.rs` (+ tests de `auth.rs`/`main.rs` que insertan el secreto en extensiones).
- Sin cambios: API, claims, algoritmo, expiración, frontend.
- Despliegue: sin cambios operativos; mismo comportamiento de error con secreto vacío.
