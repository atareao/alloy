# Proposal: saturating-expiry

**Issue:** [#262 — auth: saturating_sub en comprobaciones de expiración de sesión](https://github.com/atareao/alloy/issues/262)
**Fecha:** 2026-12-05
**Estado:** propuesto (pendiente de aprobación)
**Plan:** `plans/PLAN-045.md`

## Why

`auth_me` y el refresco deslizante calculan tiempos transcurridos con restas directas (`now - claims.last_active`, `now - claims.iat`). Con un token firmado válido cuyos timestamps están en el futuro (reloj del emisor adelantado, skew, o token emitido por el propio Alloy con reloj desajustado), `usize` hace underflow y el binario panickea en debug. El resto de comprobaciones de expiración ya usan `saturating_sub`; estas tres quedaron fuera en #255.

## What Changes

1. `backend/src/auth.rs`:
   - `idle_remaining = (idle_timeout_secs as usize).saturating_sub(now.saturating_sub(claims.last_active))`
   - `session_remaining = (max_duration_secs as usize).saturating_sub(now.saturating_sub(claims.iat))`
   - En el refresco deslizante: `(max_duration_secs as i64).saturating_sub(now.saturating_sub(claims.iat) as i64)`
2. Test unitario: `SessionClaims` con `iat`/`last_active` en el futuro → `/api/auth/me` responde `200` con `authenticated: true` y remanentes `> 0`, sin panic.
3. Sin cambios en TTL, claims, algoritmo ni códigos de estado.

## Capabilities

- **Modified Capabilities**: `auth/session` — ADDED: las restas de expiración MUST ser saturantes.

## Impact

- Código: `backend/src/auth.rs` (3 líneas de producción + tests).
- Sin cambios: API, frontend, `SessionKeys` (#261), configuración.
