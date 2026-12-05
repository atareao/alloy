# PLAN-044 — Helper único y caché de la clave HMAC de sesión

**Issue:** #261
**Change OpenSpec:** `openspec/changes/hmac-key-cache/`
**Rama:** `feature/hmac-key-cache` (desde `develop`)

## Objetivo

Una sola forma de construir la clave HMAC de sesión (`from_secret`) y dejar de reconstruirla en cada request, cacheando `EncodingKey`/`DecodingKey` en `AppState` al arrancar. Comportamiento externo idéntico: secreto vacío → emitir 500, validar 401.

## Alcance

- `backend/src/auth.rs`: `hmac_encoding_key` / `hmac_decoding_key` como único punto de construcción; `issue_sse_ticket`/`validate_sse_ticket` reciben la clave, no el secreto.
- `backend/src/state.rs`: tipo `SessionKeys` (Clone) + campo `session_keys` en `AppState` + `FromRef<AppState> for SessionKeys`.
- `backend/src/main.rs`: construir `SessionKeys` una vez; el middleware recibe `SessionKeys` por extensiones en lugar del secreto en claro.
- `backend/src/test_support.rs`: rellenar `session_keys` en `test_app_state`.
- Tests: secreto vacío (los 3 de #255) siguen verdes + tests de `SessionKeys`.

## Fuera de alcance

- Algoritmo, backend criptográfico, claims, expiración (#262).

## Fases

1. **SDD:** change `hmac-key-cache` → aprobación.
2. **TDD RED:** tests de `SessionKeys` (vacío → `None`; válido → `Some`) que no compilan.
3. **TDD GREEN:** helpers + `SessionKeys` + cableado; `cargo test` en verde.
4. **REFACTOR:** `just check`, revisión de que `from_secret` solo existe en los helpers (producción).
5. **Auditoría:** `@rust-reviewer`; PR a `develop`.

## Verificación final

- [ ] `rg -n "from_secret" backend/src` solo aparece en los 2 helpers (y en tests).
- [ ] `cargo test` ≥ 743 passed, `just check` limpio.
- [ ] Sin `unwrap()`/`expect()` nuevos en producción.