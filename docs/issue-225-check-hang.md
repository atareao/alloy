# Issue #225 — `check` se cuelga en "0 / 0 — 🔍 Verificando..."

## Qué es
Arreglo del cuelgue del comando **check** (bulk check/update) reportado en el issue
[#225](https://github.com/atareao/alloy/issues/225): la UI quedaba en
`🔄 Revisando y actualizando containers...` / `0 / 0 — 🔍 Verificando...` sin avanzar
y sin logs de `check_and_apply_all`, porque el batch se bloqueaba **antes** de emitir
el primer evento de progreso.

## Causa raíz
`check_and_apply_all` (`backend/src/updates/handlers.rs`) computaba `total` y emitía
el primer `update-progress` **solo después** de:
1. `fetch_containers()` — que usaba Bollard `list_containers { size: true }`, una
   llamada cara que puede tardar/bloquearse con el daemon,
2. `list_containers()` crudo,
3. varias lecturas de BD.

Si (1) se colgaba, no se emitió nunca progreso → la UI quedaba en `0 / 0`.
A esto se sumaba, como hardening, la resolución de digests remotos sin timeout
global ni reintentos, y un semáforo de 4.

## Ficheros implicados
- `backend/src/containers.rs` — `fetch_containers_opts`, `fetch_containers_without_size`.
- `backend/src/updates/handlers.rs` — `check_and_apply_all`, `emit_initial_progress`,
  `CONTAINER_FETCH_TIMEOUT`.
- `backend/src/updates/digest.rs` — `DIGEST_TIMEOUT`, `DIGEST_TIMEOUT_MSG`,
  `TOKEN_MAX_RETRIES`, retries con backoff, semáforo.
- `backend/Cargo.toml` — `tokio` con feature `test-util` en `[dev-dependencies]`.

## Cómo funciona
1. `check_and_apply_all` lista contenedores **sin** `size: true`
   (`fetch_containers_without_size`), con timeout `CONTAINER_FETCH_TIMEOUT = 15s`.
2. En cuanto se conoce `total`, **emite `update-progress` con `checked=0`**
   (`emit_initial_progress`) antes del bucle → la UI muestra `0/N` y cualquier
   stall posterior es atribuible.
3. La resolución de digest remoto (`check_remote_digest_impl`) queda envuelta en
   `tokio::time::timeout(DIGEST_TIMEOUT = 30s)`, que cubre también el `acquire()`
   del semáforo. `fetch_token` reintenta ante 429 / errores de envío con backoff
   `2/4/8s` (máx 3 reintentos, caben en el deadline), con jitter.
4. Al final del batch se hace un refresco acotado con `size: true` para devolver
   `size_mb` correcto en la respuesta HTTP y en el `StateEvent` (fallback a la lista
   en mano si falla).

## Configuración / variables
- `CONTAINER_FETCH_TIMEOUT` (15s): timeout de los listados Docker en el batch.
- `DIGEST_TIMEOUT` (30s): deadline de resolución de digest remoto.
- `DIGEST_SEMAPHORE_LIMIT` (8): concurrencia máxima de resolución de digests entre
  triggers solapados (check manual + scheduler + stacks).
- `TOKEN_MAX_RETRIES` (3): reintentos del token de registry.
Sin nuevas variables de entorno ni migraciones.

## Decisiones
- `fetch_containers_without_size` para el listado inicial: `size: true` era el
  sospechoso principal del cuelgue; el tamaño se rellena al final.
- Timeout global envolviendo **todo** `check_remote_digest_impl` (incluido el
  semáforo), no solo la petición HTTP.
- Tests de timeout con `#[tokio::test(start_paused = true)]` (reloj virtual) para
  pasar de ~60s a milisegundos.

## Follow-ups (no bloqueantes, de la review)
- **MINOR-1:** hasta 30s de `0/0` si ambos listados consumen su timeout; emitir un
  progreso indeterminado antes de listar.
- **MINOR-2:** triple listado por batch; llevar `image_id` en `ContainerInfo` para
  eliminar uno.
- **MINOR-3:** el `done` se retrasa si el refresco final agota su timeout; emitir
  `done` antes del refresco.
- **MINOR-4:** si el listado crudo timeout pero `fetch_containers_without_size`
  funciona, `raw_map` vacío → batch "completado" sin comprobar nada. Derivar
  `total` del crudo o log distinto.
- **NIT:** assertions exactas del semáforo; comentario sobre errores de daemon
  tragados en `fetch_containers_opts`.
