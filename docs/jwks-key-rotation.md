# jwks-key-rotation — Refresco de JWKS y rotación de clave del IdP

## Qué es
Corrige el bug [#304](https://github.com/atareao/alloy/issues/304): tras rotar la clave de firma del proveedor OIDC (Pocket ID v3), el login de Alloy se rompía de forma permanente (`no matching JWK found for token`) hasta reiniciar el contenedor. `JwtValidator` cacheaba las JWKS en memoria **solo cuando estaban vacías**, sin TTL ni refresco ante un `kid` desconocido. La feature añade caducidad por TTL y refresco automático ante `kid` desconocido, de modo que Alloy se auto-sana sin reinicio.

## Ficheros implicados
- `backend/src/state.rs` — `JwtValidator` (único fichero de producción; cache con `kid`, TTL y refetch).
- `openspec/specs/auth/jwks/spec.md` — spec consolidada de la capability.
- `openspec/changes/archive/` — changes SDD archivados: `jwks-key-rotation` (fix de #304), `jwks-ttl-rotation-test` (#306) y `jwks-refetch-rate-limit` (#308).
- `plans/PLAN-055-ARCHIVED.md`, `PLAN-056-ARCHIVED.md` y `PLAN-057-ARCHIVED.md` — planes de las tres fases.

## Cómo funciona
- La caché pasa a ser `JwksCache { keys: Vec<(Option<String>, DecodingKey)>, fetched_at: Option<Instant> }`, es decir, guarda el `kid` de cada clave y el instante del último fetch.
- `fetch_jwks()` (público, misma firma; sigue invocándose al arrancar en `main.rs`) lee además `key["kid"]` y registra `fetched_at = Instant::now()`.
- `needs_refresh(kid, now)` decide el refresco: caché vacía/nunca obtenida, TTL vencido (`saturating_duration_since(*fetched_at) >= ttl`) o `kid` presente que no casa con ninguna clave. Un `kid` ausente no fuerza refresco.
- `validate_token()` extrae el `kid` de la cabecera JWS con `jsonwebtoken::decode_header` (sin verificar). Si `needs_refresh`, hace **un único** `fetch_jwks()` y valida; si el `kid` está presente, decodifica **solo** contra la clave que casa, y si no casa tras el refresco devuelve `Err("no matching JWK found for token")`. Con `kid` ausente itera las claves cacheadas (comportamiento previo). Tope de un refetch por invocación, sin bucles.
- **Single-flight**: `refresh_gate` (`tokio::sync::Mutex<()>`) serializa los refrescos y, tras adquirirlo, `validate_token` **re-evalúa** `needs_refresh` (double-check), de modo que N peticiones concurrentes con el mismo `kid` nuevo comparten un único `fetch_jwks()`.
- **Throttle por ventana**: todo refresco disparado desde `validate_token` anota su instante en `last_refresh`. Un refresco causado por `kid` desconocido sobre caché **no caducada** solo se permite una vez por `min_refetch_interval` (5 s por defecto); dentro de la ventana se valida contra la caché y se devuelve `no matching JWK found for token` sin salir a red. La caducidad por TTL y la caché vacía **no** quedan bloqueadas por el throttle, y `fetch_jwks()` directo (arranque) no lo arma.
- La validación **no se relaja**: se mantiene RS256 + `set_issuer` + `set_audience` + `validate_exp`.

## Variables / configuración
- No hay variables de entorno nuevas. El TTL tiene un valor por defecto de **15 minutos** (`DEFAULT_JWKS_TTL`) y la ventana anti-amplificación **5 s** (`DEFAULT_MIN_REFETCH_INTERVAL`). Ambos son inyectables por código: `JwtValidator::with_ttl(issuer, client_id, ttl)` y `JwtValidator::with_limits(issuer, client_id, ttl, min_refetch_interval)`.

## Cómo habilitar / desplegar
- No requiere configuración: el cambio es transparente. Al desplegar la nueva imagen, el primer login puebla la caché (auto-fetch) y, a partir de ahí, cualquier rotación de clave del IdP se resuelve automáticamente en el siguiente login.

## Decisiones
- **Refetch ante `kid` desconocido con reintento único**: resuelve la rotación sin reinicio y sin bucles contra un IdP roto.
- **TTL con refresco perezoso (15 min)** en vez de un worker periódico: menos superficie y el refresco ocurre en el siguiente login.
- **`std::sync::RwLock`** en vez de `tokio::sync::RwLock`: los guards nunca se sostienen a través de un `.await`; permite que `needs_refresh` sea síncrono/puro. El único guard que cruza un `.await` es el `tokio::sync::Mutex` del gate de refresco.
- **Single-flight + throttle de 5 s** en vez de token bucket por IP o caché negativa de `kid`: el `kid` lo controla el cliente y el validador no conoce la IP; una caché negativa crecería sin cota con entradas del atacante. Coste: tras una rotación, si el primer intento cae dentro de la ventana, el login puede fallar y resolverse en el reintento ≤5 s después. Beneficio: como máximo 1 fetch saliente por ventana y proceso.
- **Registro del intento antes del fetch**: un fallo de red también arma la ventana, evitando reintentos en bucle contra un IdP caído.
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
| `concurrent_unknown_kids_share_single_refetch` | 10 validaciones concurrentes con `kid` distintos ⇒ **1 solo hit** al JWKS. |
| `unknown_kid_within_throttle_window_does_not_refetch` | `kid` desconocido con ventana activa ⇒ **0 fetches**, error rápido. |
| `unknown_kid_after_throttle_window_refetches` | Ventana vencida ⇒ refetch y valida con la clave rotada. |
| `ttl_expiry_bypasses_throttle` | Caché caducada ⇒ refresca aunque la ventana esté activa. |
| `startup_fetch_does_not_arm_throttle` | El `fetch_jwks()` del arranque no arma la ventana. |

Además, `decide_refresh` (función pura) tiene tests unitarios propios (`decide_refresh_*`) para los seis casos de decisión.

## Follow-ups
- Ninguno pendiente. La amplificación por `kid` desconocido queda acotada por el single-flight y la ventana de 5 s (issue #308).
