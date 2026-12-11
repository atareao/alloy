# Design: jwks-key-rotation

## Context

Ver `proposal.md` — Why. Hoy `JwtValidator` (backend/src/state.rs) guarda `jwks: Arc<RwLock<Vec<DecodingKey>>>`, rellenado solo cuando está vacío. `fetch_jwks()` parsea `n`/`e` de cada clave JWKS pero descarta el `kid`. `validate_token` itera todas las claves cacheadas; con caché vacía hace un fetch y recursa. No hay TTL ni búsqueda por `kid`.

## Goals / Non-Goals

- **Goals**: auto-sanar ante rotación de clave del IdP; acotar la staleness con TTL; mantener intactos el comportamiento de validación y la superficie pública; hacer la decisión de refresco testeable sin red.
- **Non-Goals**: cambiar algoritmo (sigue RS256 RS256), claims, validación de issuer/audience, firma de sesión ni el flujo de login OIDC; soportar múltiples issuers.

## Decisions

- **D1 — Guardar `kid` por clave.** Entrada de caché `{ kid: Option<String>, key: DecodingKey }`; `fetch_jwks` también lee `key["kid"]`. Permite comparar el `kid` del token con las claves cacheadas. Alternativa (solo claves) descartada: no se puede decidir el refetch sin intentar decodificar.
- **D2 — Refetch ante `kid` desconocido, reintento único.** Parsear la cabecera con `jsonwebtoken::decode_header(token)` (sin verificar). Si el `kid` está presente y no casa → `fetch_jwks()` una vez y reintentar. Tope de un reintento para no entrar en bucle contra un IdP roto. Alternativa (refetch siempre que falle) descartada: carga extra por cada token inválido.
- **D3 — TTL con refresco perezoso.** Registrar `fetched_at: Instant`; caché caducada cuando `now - fetched_at >= ttl`. Comprobar TTL antes del match por `kid`. TTL por defecto 15 min; inyectable vía constructor `with_ttl` para tests. Alternativa (worker periódico tipo `oidc_states_cleanup`) descartada: más superficie, y el refresco perezoso ya cubre la rotación en el siguiente login.
- **D4 — Mantener `Vec` (sin mapa `kid -> key`).** Pocas claves; el escaneo lineal basta y evita tipos nuevos.
- **D5 — Costuras de test.** Método puro `needs_refresh(kid, now) -> bool`, más un constructor crate-visible para el TTL; test de integración con servidor axum local sirviendo `.well-known/jwks.json` y `issuer` apuntando a él.

## Risks / Trade-offs

- [Tormenta de refetch con tokens inválidos] → tope de un reintento + TTL: un token basura provoca como mucho un fetch extra, y solo si el `kid` es desconocido.
- [Clock skew] → `Instant` es monótono; el TTL no depende del reloj de pared.
- [Fallo del fetch durante la rotación] → el error de `fetch_jwks` se propaga; `auth_callback` devuelve 401 como hoy (sin cambios).
- [Arranque en frío] → se conserva el auto-fetch del primer uso.

## Migration Plan

- Sin migración de datos. Desplegar la nueva imagen; en el primer login tras el reinicio se puebla la caché. Rollback = imagen anterior (el bug reaparece hasta reiniciar).

## Open Questions

(ninguna)
