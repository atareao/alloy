# Tasks

## 1. RED — tests que fallan

- [x] 1.1 Baseline: `cd backend && cargo test` y `just check` en verde.
- [x] 1.2 Test unitario de decisión: caché con `kid "old"` + token con `kid "new"` / `"unknown"` / sin `kid` → refresco decidido una sola vez cuando corresponde.
- [x] 1.3 Test unitario de TTL: TTL 60 s, caché de hace 10 s → no refresca; caché de hace >60 s → refresca.
- [x] 1.4 Test de integración con servidor axum local (`.well-known/jwks.json`): token `kid "new"` sobre caché `"old"` → refetch y validación OK; `kid "unknown"` → error tras un solo refetch.

## 2. GREEN — implementación mínima

- [x] 2.1 `state.rs`: entrada de caché con `kid`; `fetch_jwks` lee `key["kid"]` y registra `fetched_at`.
- [x] 2.2 `state.rs`: `needs_refresh(kid, now)` + TTL (default 15 min, constructor `with_ttl`).
- [x] 2.3 `state.rs`: `validate_token` parsea el header `kid`, refresca una vez ante desconocido/caducado y reintenta una vez.

## 3. REFACTOR — limpieza

- [x] 3.1 `cd backend && just check` (fmt + clippy `-D warnings`) limpio.
- [x] 3.2 Verificar que `fetch_jwks` público y `main.rs` quedan intactos.

## 4. Documentación de la feature

- [x] 4.1 `docs/jwks-key-rotation.md` + bullet en `docs/architecture.md` (Authentication).

## 5. Auditoría, integración y cierre

- [x] 5.1 `@rust-reviewer`: aprobado sin bloqueantes.
- [x] 5.2 PR `feature/jwks-key-rotation` → `develop` (`Closes #304`) y archivo del change.
