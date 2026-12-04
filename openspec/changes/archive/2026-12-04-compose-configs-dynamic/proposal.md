# Proposal: compose-configs-dynamic

**Issue:** [#229 — recreate compose-aware: resolución de ruta por stack (dinámica+cacheada) y contenido desde el contenedor](https://github.com/atareao/alloy/issues/229)
**Fecha:** 2026-12-04
**Estado:** propuesto (pendiente de aprobación)
**Modifica:** capability `updates/compose-inline-configs` (introducida por #222)

## Why

El mecanismo de #222 preserva los `configs:` inline de compose, pero su resolución de rutas asume un **único** root `ALLOY_COMPOSE_STACKS_DIR` y calcula `join(stacks_dir, <project>, <rel a working_dir>)`. En `co1` eso no se cumple:

- **Los stacks viven en 4 roots distintos:** `/opt/stacks`, `/home/lorenzo/docker/dockge/stacks`, `/home/lorenzo/docker/webs`, `/home/lorenzo/docker/traefik`. No hay root común.
- **Los labels van obsoletos:** `continuwuation` (project `matrix`) declara `config_files=/opt/stacks/matrix/compose.yaml`, que **no existe**; el compose real está en `/home/lorenzo/docker/dockge/stacks/matrix/compose.yaml`.
- **Los nombres de fichero varían:** `compose.yaml` y `compose.yml` (y `docker-compose.*`).

Resultado: la recreación falla en fail-closed para `continuwuation`, `ledld_mariadb`, `lc_mariadb`, `mp_mariadb`, `zennotes` (vistos en `docker logs alloy` de co1: `ALLOY_COMPOSE_STACKS_DIR sin configurar` / `materialización … falló`). Ninguno puede actualizarse.

### Hallazgo clave que cambia el diseño

Los `configs:` inline **NO son bind mounts**. Verificado en co1: `element_web` tiene `Mounts=[]` y `Binds=null`, pero `/app/config.json` existe con el contenido del compose (`docker diff` muestra `A /tmp/element-web-config/config.json`). Compose **inyecta el contenido en el filesystem del contenedor**. Por tanto:

> El contenedor en marcha es la **fuente autoritativa** del contenido de cada config inline, y se puede round-trip vía la archive API (Bollard `download_from_container` / `upload_to_container`, ya usada por alloy).

Bonus detectado: el `mode: "0444"` declarado en compose **no se aplica** (el fichero real quedó `644`). Materializar con el `mode` del compose diverge del contenedor real. Usar el fichero real del contenedor corrige esto de raíz.

## What Changes

1. **Resolución dinámica por labels de compose, sin variables de entorno** (reemplaza el root único `ALLOY_COMPOSE_STACKS_DIR`): cadena por contenedor —
   1. label `com.docker.compose.project.working_dir`, **si** el directorio existe y contiene un compose reconocible;
   2. directorio padre de la primera entrada de `com.docker.compose.project.config_files`, **si** contiene un compose reconocible.
   Detección de fichero: `compose.yaml`, `compose.yml`, `docker-compose.yaml`, `docker-compose.yml`.
   Los roots de stacks se montan en alloy al **mismo path** que en el host (`/opt/stacks:ro`, `/home/lorenzo/docker:ro`), así que los paths de los labels son válidos dentro del contenedor sin remapeo.
   **No** se añaden `ALLOY_COMPOSE_PATHS` ni label `alloy.compose.path`. Un label obsoleto se corrige redeployando el stack (reescribe los labels); el cache cubre los casos posteriores.
2. **Manifest de targets cacheado por proyecto**: los `target` inline resueltos se persisten por `project` en SQLite. Cuando el compose es localizable, se recomputa y se refresca el cache; si deja de ser localizable, se usa el manifest cacheado (no fail-closed por ruta perdida).
3. **Contenido desde el contenedor en marcha**: para cada target, el contenido (y el `mode`/`uid`/`gid` reales) se obtiene descargando el fichero del contenedor antiguo vía archive API, y se sube al nuevo ANTES del `start`. Fallback: interpolación del `content:` del compose (comportamiento de #222) solo si el fichero no se puede descargar.
4. **Metadatos reales**: se usa el `mode`/`uid`/`gid` del fichero descargado del contenedor, no el `mode` declarado en compose (corrige la divergencia 0444 vs 644).
5. **Fail-closed preservado pero afinado**: solo se aborta si (a) no hay compose localizable **ni** manifest cacheado, o (b) ni la descarga del contenedor ni la interpolación del compose producen contenido, o (c) falla el upload. Con diagnóstico claro (path inexistente + sugerencia de redeploy).

## Impact

- **Specs afectados:** `updates/compose-inline-configs` (2 REMOVED + 4 ADDED + 1 MODIFIED requirement; ver spec delta).
- **Código afectado:**
  - `backend/src/updates/compose_configs.rs` — nuevo `resolve_stack_compose(labels)` (puro, sin daemon) + detección de fichero (4 variantes); `plan_inline_configs` acepta contenido desde contenedor.
  - `backend/src/updates/handlers.rs` — `recreate_container` descarga los targets del contenedor antiguo antes del `start` y los sube al nuevo; resolución por labels + cache; threading.
  - `backend/src/updates/engine.rs` — exponer `download_from_container` en el trait `RecreateEngine` (fake-friendly en tests).
  - `backend/src/db.rs` — tabla `compose_config_manifests(project PK, dir, targets_json, updated_at)` + helpers get/upsert/delete (también en `test_pool`).
  - `backend/src/main.rs` / `AppState` — **eliminar** `ALLOY_COMPOSE_STACKS_DIR` del flujo de recreate.
- **Docs:** `docs/compose-inline-configs.md` (actualizar resolución por labels + same-path mounts + cache + contenido desde contenedor).
- **Despliegue (repo infra, fuera de este repo):** montar en alloy los roots reales en read-only al **mismo path** que en el host: `/opt/stacks:ro` y `/home/lorenzo/docker:ro`. Con eso, 4 de los 5 stacks fallidos se resuelven solos; `matrix` (`continuwuation`) requiere **un redeploy** para reescribir su label obsoleto.

## Out of Scope (follow-ups)

- `configs` con `file:` (no inline) o `external: true` — siguen fuera (limitación de #222).
- Auto-reparación de labels obsoletos (reescribirlos en el contenedor sin redeploy).
- Descubrimiento de targets por `docker diff` (descartado por ruido).
- Cambiar `default_rollback_on_failure` (sigue en el issue #222).
