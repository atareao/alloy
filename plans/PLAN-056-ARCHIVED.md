# PLAN-056 — Test de integración: TTL vencido con rotación de clave servida

- **Issue:** #306 (follow-up de #304 / PR #305)
- **Rama:** `feature/jwks-ttl-rotation-test` (desde `develop`)
- **Change OpenSpec:** `openspec/changes/jwks-ttl-rotation-test/`
- **Fecha:** 2026-12-11

## Objetivo

Cubrir con un test de integración el escenario combinado que hoy no tiene
cobertura: caché de JWKS caducada por TTL **y** rotación de clave del IdP, es
decir, token con `kid` nuevo servido por el issuer. Debe verificarse que
`validate_token` refetchea exactamente una vez (la caducidad y el `kid`
desconocido no suman dos fetch), valida con la clave nueva y deja la caché
actualizada.

## Estado de partida

- `backend/src/state.rs` ya implementa `JwksCache { keys, fetched_at }`,
  `needs_refresh(kid, now)`, TTL por defecto 15 min (`with_ttl`) y
  `validate_token` con un único refetch + reintento.
- Tests de integración existentes (con `LocalJwks` en `127.0.0.1:0`):
  - `rotation_new_kid_refetches_once_and_validates` (rotación, caché fresca)
  - `expired_cache_refreshes_and_validates` (TTL vencido, sin rotación real)
  - `unknown_kid_refreshes_once_and_errors`
  - `empty_cache_auto_fetches_and_validates`
  - `known_kid_does_not_refetch`
  - `token_without_kid_validates_against_cached_keys`

## Alcance

### 1. SDD
- Change proposal `jwks-ttl-rotation-test` (proposal + delta de spec + tasks).
- Delta en `specs/auth/jwks/spec.md`: nuevo scenario «Caché caducada con
  rotación de clave servida» dentro de la requirement de TTL.
- Aprobación explícita del usuario y `.approved`.

### 2. TDD — RED
- Nuevo test `expired_cache_with_rotation_refetches_once_and_validates` en el
  módulo de tests de `backend/src/state.rs`:
  1. `LocalJwks::start(jwks_for("old", OLD_N))`.
  2. `JwtValidator::with_ttl(issuer, client, Duration::from_secs(0))`.
  3. `seed_cache(vec![(Some("old"), old_key)], now - 1s)`.
  4. Servidor pasa a `jwks_for("new", NEW_N)`.
  5. Token firmado con `NEW_PEM` y `kid = "new"`.
  6. Asserts: claims OK, `server.hits() == 1`, caché contiene `"new"` y no `"old"`.
- Ejecutar `cargo test -p alloy state::tests::expired_cache_with_rotation` y
  confirmar el resultado (si ya pasa, documentar que el comportamiento estaba
  cubierto implícitamente; si falla, es una regresión real).

### 3. TDD — GREEN
- Código de producción: sin cambios esperados. Solo si el test revela un fallo,
  corregir `needs_refresh`/`validate_token` con el mínimo cambio.

### 4. REFACTOR
- Extraer helpers si el test duplica lógica de los vecinos; mantener nombres y
  estilo del módulo.

### 5. Verificación
- `cd backend && cargo test`
- `cd backend && just check` (fmt + clippy `-D warnings`)
- `cd backend && cargo fmt -- --check`
- `cd frontend && pnpm exec tsc -b` solo si se toca frontend (no aplica).

### 6. Cierre
- Docs: añadir el nuevo escenario a `docs/jwks-key-rotation.md`.
- Commit gitmoji: `✅ test(jwks): cubrir TTL vencido con rotación de clave`.
- PR a `develop`; fusionar.
- `openspec archive jwks-ttl-rotation-test --yes` **después** del commit
  (el pre-commit hook exige proposal activo) y verificar que el directorio del
  change se elimina.
- Renombrar este plan a `plans/PLAN-056-ARCHIVED.md`.
- Actualizar `HANDOFF.md`.

## Riesgos

- El escenario podría pasar ya sin cambios: es aceptable; el valor es la
  cobertura explícita y la protección contra regresiones.
- `Duration::from_secs(0)` fuerza caducidad inmediata; usar `fetched_at` en el
  pasado para que el test sea determinista.
- No tocar la lógica de producción sin un fallo reproducible.
