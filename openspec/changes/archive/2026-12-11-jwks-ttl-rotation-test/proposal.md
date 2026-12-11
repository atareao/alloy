# Proposal: test de integración para TTL vencido con rotación

## Why

El fix de #304 (PR #305) añadió caducidad por TTL y refetch ante `kid`
desconocido, con tests de integración que cubren **por separado**:

- `rotation_new_kid_refetches_once_and_validates` — rotación con caché fresca.
- `expired_cache_refreshes_and_validates` — TTL vencido, pero el JWKS servido
  ya contenía la clave del token (no hay rotación real).

No existe cobertura del caso combinado, que es el escenario de producción: el
IdP rota la clave, la caché está caducada y llega un token con el `kid` nuevo.
Un futuro refactor de `needs_refresh`/`validate_token` podría romperlo sin que
ningún test lo detecte.

Issue: #306.

## What Changes

- Nuevo test de integración `expired_cache_with_rotation_refetches_once_and_validates`
  en el módulo de tests de `backend/src/state.rs`, usando el `LocalJwks` ya
  existente:
  - caché sembrada con la clave vieja y `fetched_at` anterior al TTL;
  - el servidor JWKS sirve la clave nueva;
  - token firmado con el `kid` nuevo;
  - `validate_token` debe refetchear **exactamente una vez**, validar con éxito
    y dejar la caché con la clave nueva.
- Delta de spec en `openspec/changes/jwks-ttl-rotation-test/specs/auth/jwks/spec.md`
  añadiendo el escenario a la requirement de TTL.
- Actualizar `docs/jwks-key-rotation.md` con el nuevo escenario cubierto.

Sin cambios de código de producción: el comportamiento actual ya es correcto.

## Impact

- Código: solo `#[cfg(test)]` en `backend/src/state.rs`.
- Specs: `auth/jwks` (escenario adicional).
- Docs: `docs/jwks-key-rotation.md`.
- Riesgo: nulo en producción; los tests usan el servidor JWKS local en
  `127.0.0.1:0`.
