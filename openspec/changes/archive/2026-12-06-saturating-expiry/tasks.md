# Tasks: saturating-expiry

## 1. RED — tests que fallan

- [x] 1.1 Baseline: `cd backend && cargo test` (749 passed) y `just check` en verde.
- [x] 1.2 Test `future_timestamps_do_not_panic` en `auth.rs`: token con `iat`/`last_active` +600 s servido por `auth_me` → 200, `authenticated: true`, remanentes > 0 (verificación: fallaba con panic underflow en debug).

## 2. GREEN — implementación mínima

- [x] 2.1 `auth.rs`: `saturating_sub` en `idle_remaining` (~254), `session_remaining` (~255) y `remaining_secs` del refresco (~629) (verificación: test 1.2 en verde).
- [x] 2.2 `rg -n "now - claims\\." src/auth.rs` sin resultados en producción (verificación: solo tests, si los hay, quedan fuera de la búsqueda).

## 3. REFACTOR — limpieza

- [x] 3.1 `cd backend && just check` (fmt + clippy `-D warnings`) limpio.
- [x] 3.2 Test del 2º escenario del spec: `test_middleware_future_timestamps_no_sliding_refresh` (middleware con timestamps futuros → no refresca cookie, 200) (verificación: 751 passed).

## 4. Documentación de la feature

- [x] 4.1 `docs/architecture.md`: bullet «Expiración saturante» en Authentication.

## 5. Auditoría, integración y cierre

- [x] 5.1 `@rust-reviewer`: APROBADO (sin bloqueantes; sugerencia del 2º test aplicada).
- [ ] 5.2 PR `feature/saturating-expiry` → `develop` (`Closes #262`) y archivo del change.
---