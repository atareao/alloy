# compose-inline-configs

## Qué es

Preservación de los `configs:` inline de Docker Compose al recrear contenedores
por API (`recreate_container`). Cierra el issue
[#222](https://github.com/atareao/alloy/issues/222): el 2026-12-01 el update
programado de `vector` en `co1` recreó el contenedor **sin**
`/etc/vector/vector.yaml` (exit 78, crash-loop de ~16 h).

**Causa raíz:** el engine NO expone los `configs:` inline en el spec del
contenedor (ni en el inspect de la API 1.52 ni como config objects sin swarm).
`docker compose up` los inyecta en el rootfs al crear el contenedor; una
recreación por spec-copy del inspect los pierde. El upgrade de
docker-compose-plugin 5.0.1 → 5.8.0 (22 nov, co1) cambió el mecanismo de
inyección y disparó el incidente.

## Evolución #229 — resolución dinámica + contenido desde el contenedor

El mecanismo de #222 asumía un **único** root `ALLOY_COMPOSE_STACKS_DIR` y
`join(stacks_dir, project, rel(working_dir))`. En `co1` no se cumple: los stacks
no viven bajo un root común (`<root-de-stacks>/dockge/stacks`,
`<root-de-stacks>/webs`, `<root-de-stacks>/traefik`) y, además, **Dockge
escribe labels con su propio path interno** (`/opt/stacks/<project>`), porque
lanza `docker compose` desde dentro de su contenedor, donde el root de stacks de
Dockge se monta como `/opt/stacks`. #229
sustituye ese modelo:

1. **Resolución por labels de compose**, sin variables de entorno ni label
   propio: (1) `working_dir` si el directorio existe y contiene un compose
   reconocible; (2) directorio padre de la primera entrada de `config_files` si
   contiene un compose. Detección en orden: `compose.yaml`, `compose.yml`,
   `docker-compose.yaml`, `docker-compose.yml`.
2. **Manifest de targets cacheado por proyecto** en SQLite: si el compose es
   localizable se recomputa y hace upsert; si no, se usa el cache (no
   fail-closed por ruta perdida). El contenido NO se cachea.
3. **Contenido desde el contenedor en marcha**: los `configs:` inline no son
   bind mounts (compose los inyecta en el rootfs). El contenedor antiguo es la
   fuente autoritativa: cada target se descarga vía archive API
   (`download_from_container`) con su `mode`/`uid`/`gid` reales y se sube al
   nuevo antes del `start`. Fallback: interpolar el `content:` del compose con
   el `.env` del stack (comportamiento #222).
4. **Metadatos reales**: se usa el `mode` del fichero descargado, no el
   `mode:` del compose (corrige la divergencia `0444` declarado vs `644` real).

## Ficheros implicados

- `backend/src/updates/compose_configs.rs` — núcleo puro, testeable sin daemon:
  - `resolve_stack_compose(labels) -> Result<Option<ResolvedCompose>, ComposeConfigsError>`
  - `plan_inline_configs(labels, service, resolved, cached) -> Result<Vec<InlineConfigFile>, ComposeConfigsError>`
  - `manifest_from_plan(plan)` / `parse_manifest(json)`
  - `interpolate(content, env)` (semántica de interpolación de compose)
  - `build_tar(files)` (tarball: dirs padre a 0755 + ficheros con `mode`/`uid`/`gid`)
  - `summarize_unresolved(labels) -> UnresolvedSummary` /
    `warn_unresolved_stacks(labels)` (diagnóstico de arranque, sin daemon)
- `backend/src/updates/engine.rs` — trait `RecreateEngine` (fake-friendly):
  `upload_archive` y `download_from_container`; impl sobre `bollard::Docker`
  (archive API `GET`/`PUT /containers/{id}/archive`).
- `backend/src/updates/handlers.rs` — `recreate_container` genérico con el hook
  **5.b** entre `create` y `start` (`materialize_inline_configs`): resuelve el
  stack, lee el manifest cacheado como fallback, descarga cada target del
  contenedor antiguo (renombrado a backup), sube el tarball al nuevo y refresca
  el cache. Threading de `Option<&DbPool>` por `apply_with_guard` /
  `run_start_guard` / `rollback_to_digest`.
- `backend/src/db.rs` — tabla `compose_config_manifests(project PK, dir,
  targets_json, updated_at)` + helpers `get/upsert/delete_compose_manifest`.
- `backend/src/main.rs` — WARN único de arranque con el resumen de stacks
  compose no resolubles (`compose_configs::warn_unresolved_stacks`).
- `backend/src/stacks.rs` — `update_stack_h` pasa el pool a `apply_with_guard`.
- `backend/src/workers/scheduler.rs` — `update_check_worker` pasa el pool.
- `backend/src/models.rs` — constantes `LABEL_COMPOSE_*`.
- `backend/src/test_support.rs` — fixtures de daemon para tests `#[ignore]`.

## Cómo funciona

Flujo de `recreate_container` (único mecanismo de recreación: update hacia
`repo:tag` y rollback por digest):

```
1 stop → 2 rename backup → 3 inspect → 4 spec-copy (image/host_config/networks)
5 create (nuevo, parado)
5.b compose_configs::resolve_stack_compose(inspect.labels)
      → Ok(Some(resolved)): plan desde el compose (+ upsert del manifest)
      → Err: plan desde el manifest cacheado del project (si existe)
             sin compose ni cache ⇒ fail-closed
    para cada target: download_from_container(backup, target) → contenido+metadatos reales
                      si falla → content: interpolado del compose
                      si tampoco ⇒ fail-closed
    build_tar → upload_to_container(nuevo, "/", tarball)
6 start → 7 remove backup
```

**Detección de stack:** `working_dir` (si el dir existe y contiene compose) y,
en su defecto, el padre de la primera entrada de `config_files` (separadas por
coma; `:` es legal en POSIX y no separa). En `co1` los labels `/opt/stacks/*`
**no** son obsoletos: son el path interno de Dockge y resuelven con el remapeo
descrito en el despliegue. Un label realmente obsoleto (path inexistente incluso
tras el remapeo) se corrige redeployando el stack (reescribe los labels) o con
el cache ya sembrado.

**Parseo y merge:** `serde_yaml` (alias Cargo de `serde_yaml_ng` 0.10, fork mantenido de la `serde_yaml` 0.9 deprecada); sólo configs top-level con `content:` inline
(`file:`/`external: true` se ignoran — limitación documentada). Precedencia de
ficheros: primero se lee el `resolved.file` autodetectado y después, en orden,
las entradas de `config_files` que existan; las entradas inexistentes se
**ignoran** (no abortan). El merge es **last-wins**: mapa top-level `configs`
last-wins y `configs` del servicio fusionados por `source` last-wins, es decir,
una entrada posterior en `config_files` sobrescribe a la detección automática.

**Interpolación** del `content:` (sólo fallback), con el `.env` del stack
(`<dir del stack>/.env`; ausente ⇒ mapa vacío): `$VAR`/`${VAR}` → valor o
vacío; `${VAR:-def}`/`${VAR-def}`; `${VAR:?}`/`${VAR:?msg}` → error fail-closed;
`$$` → `$` literal. El entorno de alloy NO participa.

**Materialización:** un tarball extraído en `/` con dirs ancestro (0755, root) y
cada fichero con el `mode`/`uid`/`gid` reales descargados del contenedor (o los
del compose si hubo que interpolar).

**Fail-closed:** se aborta antes de arrancar el nuevo contenedor (eliminar el
nuevo, restaurar el backup con su nombre y arrancarlo; `Err` en
`update_history`) **sólo** si: no hay compose localizable **ni** manifest
cacheado; algún target no obtiene contenido (ni descarga ni interpolación); o
falla el upload. Un label obsoleto o `compose.yml` ya no son motivo de aborto
mientras la resolución o el cache funcionen.

## Variables / configuración

**Ninguna.** No se usan `ALLOY_COMPOSE_STACKS_DIR` ni `ALLOY_COMPOSE_PATHS` ni
el label `alloy.compose.path`. La resolución depende exclusivamente de los
labels de compose del contenedor y de los roots montados al mismo path (ver
despliegue).

## Cómo habilitar / desplegar

En co1 los roots reales están documentados en [`docs/deploy-co1.md`](deploy-co1.md).

Alloy resuelve el compose de cada stack leyendo los labels del contenedor. Los
labels llevan **el path tal como lo vio quien creó el contenedor**:

| Label | Valor típico | Fichero real en el host (ejemplo) |
|---|---|---|
| `...project.working_dir` | `/opt/stacks/vector` | `/srv/stacks/vector` |
| `...project.config_files` | `/opt/stacks/matrix/compose.yaml` | `/srv/stacks/matrix/compose.yaml` |
| `...project.config_files` | `/srv/stacks/webs/martaprat.es/compose.yml` | idéntico |
| `...project.config_files` | `/srv/stacks/traefik/compose.yaml` | idéntico |

- Los stacks creados desde **Dockge** llevan `/opt/stacks/<project>`, que es el
  path **dentro del contenedor de Dockge** (`./stacks:/opt/stacks`).
- Los creados desde el **host** (`webs/*`, `traefik`, el propio `dockge`) llevan
  paths de host reales.

Por eso alloy necesita un montaje read-only por cada root de stacks, al mismo
path, más el remapeo del root de Dockge a `/opt/stacks`:

```yaml
volumes:
  - /var/run/docker.sock:/var/run/docker.sock
  - /srv/stacks:/srv/stacks:ro        # root de stacks del host (webs, traefik, dockge/stacks)
  - /srv/stacks:/opt/stacks:ro        # remapeo de los labels de Dockge
```

> [!WARNING]
> En hosts con Dockge, el `/opt/stacks` del host puede ser un directorio
> heredado sin compose (restos de `dendrite`, `homepage`, `matrix`, `navidrome`,
> `nginx-ejemplo`). Montar `/opt/stacks:/opt/stacks:ro` parece lo natural, pero
> deja a todos los stacks de Dockge sin resolver: sus labels apuntan al
> `/opt/stacks` **interno** de Dockge, no a ese.

Si tu root de stacks es `/srv/stacks`, con estos montajes se resuelven todos los
stacks de esa instalación, incluidos los que Dockge crea con labels
`/opt/stacks/...` (`/opt/stacks/matrix/compose.yaml` se lee como
`/srv/stacks/matrix/compose.yaml`).

Verificación (ejemplo; sustituye `<root-de-stacks>` por el root de tu
instalación; en co1, usa los paths reales de
[`docs/deploy-co1.md`](deploy-co1.md)), dentro del contenedor `alloy`:

```sh
docker exec alloy test -f /opt/stacks/matrix/compose.yaml && echo OK-dockge-remap
docker exec alloy test -f <root-de-stacks>/webs/martaprat.es/compose.yml && echo OK-host-path
```

Si un contenedor sigue sin resolver, su label es realmente obsoleto (el path no
existe ni en el host ni en el remapeo): redeploya ese stack para reescribir el
label, o deja que use el manifest cacheado.

## Diagnóstico

Desde el change `compose-configs-diagnostic` (#232) el fallo de resolución
expone su causa (`StackResolveCause`) y el arranque avisa **una sola vez** si
hay stacks sin resolver.

| Causa | Cuándo | Comprobación | Acción |
|---|---|---|---|
| `DirectoryMissing` | El directorio del label no existe **dentro del contenedor** de alloy | `docker inspect alloy --format '{{json .Mounts}}'` y `docker exec alloy test -e <path>` | Montar el root que falta (ver despliegue) o, si el path no existe ni en el host, redeployar el stack para reescribir el label |
| `NoComposeFile` | El directorio existe pero no contiene `compose.yaml`, `compose.yml`, `docker-compose.yaml` ni `docker-compose.yml` | `docker exec alloy ls <dir>` | Revisar el label `config_files` o redeployar el stack |
| `NoParent` | Una entrada de `...project.config_files` no es un path absoluto con directorio padre | `docker inspect <contenedor> --format '{{json .Config.Labels}}'` | Redeployar el stack (reescribe los labels) o sembrar el manifest cacheado |

El `Display` de `StackNotResolved` incluye el path probado y la causa; sólo en
`DirectoryMissing` presenta las **dos** causas posibles (label obsoleto **o**
root no montado) y las comprobaciones de mounts, de modo que el redeploy deja
de ser la única acción sugerida. `NoComposeFile` lista los cuatro nombres
probados y no menciona montajes.

**WARN de arranque:** alloy lista los contenedores en marcha, cuenta los que
tienen labels de compose y cuántos resuelven, y emite un único
`tracing::warn!` si alguno no resuelve:

```text
stacks compose sin resolver al arrancar: M/N sin resolver; prefijos de label no
resueltos: <hasta 3>. Montajes esperados: cada root de stacks al mismo path que
en el host; si usas Dockge, el root de stacks de tu instalación accesible en
/opt/stacks dentro de alloy (remapeo del path interno de Dockge)
```

No hay WARN si todos resuelven o si no hay contenedores de compose. El mensaje
es genérico: no cita paths absolutos de un home concreto (#239). Un fallo al
listar contenedores se registra a `debug` y no impide el arranque.

> [!NOTE]
> El contador de `unresolved` incluye cualquier fallo de resolución, también
> `MissingLabel`: un contenedor cuyo compose **sí** se localiza pero al que le
> falta `com.docker.compose.project` cuenta como no resuelto porque la
> recreación fallaría igual (no se puede cachear por proyecto). El WARN no
> significa necesariamente «compose no encontrado».

## Decisiones

1. **Resolución por labels, no por configuración:** los paths de los labels son
   la única fuente fiable de dónde vive el stack; montar los roots al mismo
   path elimina el remapeo y la variable de entorno. Sin label propio nuevo.
2. **Cache de targets, no de contenido:** los targets son estables y caros de
   redescubrir si el compose desaparece; el contenido debe venir siempre del
   contenedor (autoritativo) para reflejar mutaciones en runtime.
3. **Contenido del contenedor sobre el compose:** los `configs:` inline se
   inyectan en el rootfs; el fichero real (y su modo) es la verdad. Un fallo de
   BD al cachear no aborta la recreación (best-effort).
4. **`.env` del stack como única fuente** de interpolación (sólo fallback).
5. **Merge multi-file simplificado** (last-wins), suficiente para los stacks
   reales; simplificación documentada.
6. **`file:` / `external: true` fuera de scope:** se saltan sin abortar; una
   config referenciada pero inexistente sí aborta.
7. **Tarball único extraído en `/`** con dirs ancestro a 0755.

## Tests

- Unitarios (`cargo test compose_configs`): resolvedor (sin labels, working_dir,
  padre de config_files, `compose.yml`, label obsoleto), plan desde cache,
  interpolación, merge multi-file, targets inválidos/duplicados.
- Unitarios de diagnóstico (`cargo test compose_configs`): causa
  `DirectoryMissing`/`NoComposeFile`/`NoParent`, texto del `Display` por causa,
  `summarize_unresolved` (5/5, 1/3, 0/0, prefijos únicos ≤3) y el WARN de
  arranque capturado con un subscriber de `tracing` (1 WARN con recuento y
  mapeo de montaje; 0 WARN si todo resuelve o no hay compose).
- Unitarios db (`cargo test compose_manifest`): upsert/get/delete y refresco.
- Unitarios con fake engine (`cargo test materialize_should`): descarga gana con
  modo real (644 vs 0444), fallback a interpolación, refresco de cache, uso del
  cache con compose ausente, fail-closed sin contenido.
- Integración `#[ignore]` con daemon: fichero preservado desde el contenedor
  antiguo (contenido y modo real), label obsoleto + manifest cacheado, y
  fail-closed sólo sin compose ni cache.

## Limitaciones documentadas (fail-closed y gaps)

- **Sintaxis de interpolación no soportada** (fail-closed explícito):
  `${VAR?err}` sin `:` (usar `${VAR:?err}`) y defaults con `$` anidado.
- **Dirs ancestro del tarball** se re-aplican a 0755 root; efecto nulo en
  imágenes base, a tener en cuenta con permisos distintos.
- **I/O síncrono** (`std::fs`) al leer compose/`.env` y construir el tarball
  dentro de contexto async: ficheros pequeños, tolerable.
- **Redeploy manual de labels realmente obsoletos** (path inexistente incluso
  con el remapeo de Dockge): no hay auto-reparación; el cache cubre las
  recreaciones posteriores.

## Follow-ups

- Auto-reparación de labels obsoletos (sin redeploy).
- `default_rollback_on_failure=true` (issue #222).
- Soporte de configs `file:`/`external`.
