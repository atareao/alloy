# jwks-key-rotation — Refresco de JWKS y rotación de clave del IdP

## Qué es
Corrige el bug [#304](https://github.com/atareao/alloy/issues/304): tras rotar la clave de firma del proveedor OIDC (Pocket ID v3), el login de Alloy se rompía de forma permanente (`no matching JWK found for token`) hasta reiniciar el contenedor. `JwtValidator` cacheaba las JWKS en memoria **solo cuando estaban vacías**, sin TTL ni refresco ante un `kid` desconocido. La feature añade caducidad por TTL y refresco automático ante `kid` desconocido, de modo que Alloy se auto-sana sin reinicio.

## Ficheros implicados
- `backend/src/state.rs` — `JwtValidator` (único fichero de producción; cache con `kid`, TTL y refetch).
- `openspec/specs/auth/jwks/spec.md` — spec consolidada de la capability.
- `openspec/changes/archive/` — changes SDD archivados: `jwks-key-rotation` (fix de #304) y `jwks-ttl-rotation-test` (cobertura del escenario combinado, #306).
- `plans/PLAN-055-ARCHIVED.md` y `plans/PLAN-056-ARCHIVED.md` — planes de ambas fases.

## Cómo funciona
- La caché pasa a ser `JwksCache { keys: Vec<(Option<String>, DecodingKey)>, fetched_at: Option<Instant> }`, es decir, guarda el `kid` de cada clave y el instante del último fetch.
- `fetch_jwks()` (público, misma firma; sigue invocándose al arrancar en `main.rs`) lee además `key["kid"]` y registra `fetched_at = Instant::now()`.
- `needs_refresh(kid, now)` decide el refresco: caché vacía/nunca obtenida, TTL vencido (`saturating_duration_since(*fetched_at) >= ttl`) o `kid` presente que no casa con ninguna clave. Un `kid` ausente no fuerza refresco.
- `validate_token()` extrae el `kid` de la cabecera JWS con `jsonwebtoken::decode_header` (sin verificar). Si `needs_refresh`, hace **un único** `fetch_jwks()` y valida; si el `kid` está presente, decodifica **solo** contra la clave que casa, y si no casa tras el refresco devuelve `Err("no matching JWK found for token")`. Con `kid` ausente itera las claves cacheadas (comportamiento previo). Tope de un refetch por invocación, sin bucles.
- La validación **no se relaja**: se mantiene RS256 + `set_issuer` + `set_audience` + `validate_exp`.

## Variables / configuración
- No hay variables de entorno nuevas. El TTL tiene un valor por defecto de **15 minutos** (`DEFAULT_JWKS_TTL`), inyectable por código vía `JwtValidator::with_ttl(issuer, client_id, ttl)`.

## Cómo habilitar / desplegar
- No requiere configuración: el cambio es transparente. Al desplegar la nueva imagen, el primer login puebla la caché (auto-fetch) y, a partir de ahí, cualquier rotación de clave del IdP se resuelve automáticamente en el siguiente login.

## Decisiones
- **Refetch ante `kid` desconocido con reintento único**: resuelve la rotación sin reinicio y sin bucles contra un IdP roto.
- **TTL con refresco perezoso (15 min)** en vez de un worker periódico: menos superficie y el refresco ocurre en el siguiente login.
- **`std::sync::RwLock`** en vez de `tokio::sync::RwLock`: los guards nunca se sostienen a través de un `.await`; permite que `needs_refresh` sea síncrono/puro.
- Detalle completo en `openspec/changes/jwks-key-rotation/design.md`.

## Tests

Los tests viven en el módulo `#[cfg(test)] mod tests` de `backend/src/state.rs`. Los de
`needs_refresh` son unitarios y puros (sin red); los de `validate_token` levantan un JWKS
local con `LocalJwks` en `127.0.0.1:0` y cuentan los hits del endpoint.

Escenarios de integración cubiertos:

| Test | Qué cubre |
|---|---|
| `rotation_new_kid_refetches_once_and_validates` | Rotación con caché fresca: un refetch y valida. |
| `expired_cache_with_rotation_refetches_once_and_validates` | **TTL vencido + rotación servida**: un único refetch (la caducidad y el `kid` nuevo no suman dos), valida y la caché queda con la clave nueva. |
| `unknown_kid_refreshes_once_and_errors` | `kid` desconocido no publicado: un refetch y error. |
| `empty_cache_auto_fetches_and_validates` | Caché vacía: auto-fetch en el primer uso. |
| `known_kid_does_not_refetch` | `kid` cacheado: sin refetch. |
| `token_without_kid_validates_against_cached_keys` | Token sin `kid`: itera la caché sin refetch. |

## Follow-ups
- Valorar rate-limit global del refetch por `kid` desconocido si apareciese abuso (hoy acotado por invocación y por TTL).
