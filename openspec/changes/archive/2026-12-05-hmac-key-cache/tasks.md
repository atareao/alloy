# Tasks: hmac-key-cache

## 1. RED — tests que fallan

- [x] 1.1 Baseline: `cd backend && cargo test` (743 passed) y `just check` en verde.
- [x] 1.2 Test de `hmac_encoding_key`/`hmac_decoding_key`: vacío y `"   "` → `None`; `"secreto-valido"` → `Some` (verificación: fallaba con E0425).
- [x] 1.3 Test de `SessionKeys::from_config`: secreto válido → ambos `Some`; secreto vacío → ambos `None` (verificación: fallaba con E0433).

## 2. GREEN — implementación mínima

- [x] 2.1 `auth.rs`: `hmac_encoding_key`/`hmac_decoding_key` como único punto de `from_secret` en producción (verificación: `rg -n "from_secret" src/auth.rs` solo helpers y tests).
- [x] 2.2 `state.rs`: `SessionKeys` + `AppState.session_keys: Arc<SessionKeys>` + `FromRef<AppState> for Arc<SessionKeys>`.
- [x] 2.3 `main.rs` y `test_support.rs`: construir las claves una vez; el middleware inserta el `Arc` en extensiones (verificación: `cargo check`).
- [x] 2.4 Sustituir los 5 call sites y adaptar tests que insertaban el secreto en extensiones (verificación: `cargo test` en verde, incluidos los tests de secreto vacío de #255).

## 3. REFACTOR — limpieza

- [x] 3.1 Revisión de auditoría aplicada: `Arc<SessionKeys>` (sin clonar material de clave por request), test `emission_without_key_returns_500`, comentario obsoleto de `main.rs` y comentarios RED limpiados.
- [x] 3.2 `cd backend && just check` (fmt + clippy `-D warnings`) limpio; `cargo test` → 749 passed.

## 4. Documentación de la feature

- [x] 4.1 `docs/architecture.md`: bullet «Claves HMAC cacheadas» en Authentication.

## 5. Auditoría, integración y cierre

- [x] 5.1 `@rust-reviewer`: APROBADO sin bloqueantes (sugerencias aplicadas).
- [ ] 5.2 PR `feature/hmac-key-cache` → `develop` (gitmoji, `Closes #261`) y archivo del change.
