# PLAN-045 — Restas saturantes en la expiración de sesión

**Issue:** #262
**Change OpenSpec:** `openspec/changes/saturating-expiry/`
**Rama:** `feature/saturating-expiry` (desde `develop`)

## Objetivo

Que un token válidamente firmado con `iat`/`last_active` en el futuro (reloj desajustado o emisor legítimo con skew) se trate como «sin tiempo transcurrido» en vez de provocar underflow y panic en builds debug.

## Alcance

- `backend/src/auth.rs`, 3 restas de producción: `idle_remaining` (~254), `session_remaining` (~255) y `remaining_secs` del refresco deslizante (~629).
- Test: claims con `iat`/`last_active` futuros → sesión válida, sin panic.

## Fuera de alcance

- `nbf`/clock skew global, cambios de TTL o de contrato.

## Fases

1. **SDD:** change `saturating-expiry` → aprobación.
2. **TDD RED:** test con timestamps futuros (en debug, sin la corrección, la resta entraría en underflow → panic; verificar cómo se manifiesta antes de corregir).
3. **TDD GREEN:** `saturating_sub` en las 3 restas.
4. **REFACTOR:** `just check`, revisión de que no queda resta no saturante en producción.
5. **Auditoría y PR:** `@rust-reviewer`, PR a `develop`, archivo del change.

## Verificación final

- [ ] Test de timestamps futuros en verde.
- [ ] `cargo test` ≥ 749 y `just check` limpio.
- [ ] `rg -n "now - claims\\." backend/src/auth.rs` sin resultados en producción.
