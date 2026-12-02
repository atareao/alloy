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

## Ficheros implicados

- `backend/src/updates/compose_configs.rs` — módulo nuevo (núcleo puro,
  testeable sin daemon):
  - `plan_inline_configs(labels, service, stacks_dir) -> Result<Vec<InlineConfigFile>, ComposeConfigsError>`
  - `interpolate(content, env)` (semántica de interpolación de compose)
  - `build_tar(files)` (tarball: dirs padre a 0755 + ficheros con `mode`/`uid`/`gid`)
- `backend/src/updates/engine.rs` — trait `RecreateEngine` (inyección del
  engine para tests unitarios sin daemon) + impl sobre `bollard::Docker`
  (incluye `upload_to_container` = `PUT /containers/{id}/archive`).
- `backend/src/updates/handlers.rs` — `recreate_container` genérico sobre
  `E: RecreateEngine` con el hook **5.b** entre `create` y `start`
  (`materialize_inline_configs`); threading de `stacks_dir` por
  `apply_with_guard` / `run_start_guard` / `rollback_to_digest` /
  `apply_single_policy` / `check_and_apply_all` / `apply_policies_background`.
- `backend/src/stacks.rs` — `update_stack_h` extrae `State<Option<PathBuf>>`.
- `backend/src/workers/scheduler.rs` — `update_check_worker` recibe
  `compose_stacks_dir: Option<PathBuf>`.
- `backend/src/state.rs` — campo `AppState.compose_stacks_dir` +
  `FromRef` para `Option<PathBuf>`.
- `backend/src/main.rs` — lectura de `ALLOY_COMPOSE_STACKS_DIR`.
- `backend/src/models.rs` — constantes `LABEL_COMPOSE_CONFIG_FILES` y
  `LABEL_COMPOSE_WORKING_DIR`.
- `backend/Cargo.toml` — deps `tar = "0.4"` y `bytes = "1"`.
- `backend/src/test_support.rs` — `ensure_fixture_image` pública;
  `test_app_state` con `compose_stacks_dir: None`.

## Cómo funciona

Flujo de `recreate_container` (el único mecanismo de recreación: sirve al
update hacia `repo:tag` y al rollback por digest):

```
1 stop → 2 rename backup → 3 inspect → 4 spec-copy (image/host_config/networks)
5 create (nuevo, parado)
5.b [NUEVO] compose_configs::plan_inline_configs(inspect.labels, service, stacks_dir)
      → plan vacío (no-compose o sin inline): no-op, flujo idéntico al actual
      → plan no vacío: build_tar → upload_to_container(cid, "/", tarball)
      → cualquier error ⇒ remove nuevo + rename backup→nombre + start original
        + Err (queda en update_history como fallo)   [fail-closed]
6 start → 7 remove backup
```

**Detección:** labels `com.docker.compose.project.config_files`,
`com.docker.compose.project.working_dir`, `com.docker.compose.project` y
`com.docker.compose.service`. `config_files` va separado por comas (tolera
también `:`).

**Parseo y merge:** `serde_yaml`; sólo se consideran las configs top-level con
`content:` inline (`file:` y `external: true` se ignoran — limitación
documentada). Con varios ficheros: mapa top-level `configs` last-wins y
`configs` del servicio fusionados por `source` last-wins (simplificación
documentada del merge de compose).

**Interpolación** del `content:`, sólo con el `.env` del stack
(`<stacks_dir>/<project>/.env`; ausente ⇒ mapa vacío): `$VAR`/`${VAR}` → valor
o vacío; `${VAR:-def}`/`${VAR-def}`; `${VAR:?}`/`${VAR:?msg}` → error
fail-closed; `$$` → `$` literal (por tanto `$${X}` produce el literal `${X}`).
El entorno de alloy NO participa.

**Materialización:** un solo tarball extraído en `/` con entradas de
directorio (0755, root) para todos los ancestros de cada `target` y el fichero
con su `mode` (por defecto `0400`), `uid` y `gid` (por defecto 0).

**Fail-closed:** cualquier error de plan (label ausente, `config_files` fuera
de `working_dir`, compose ilegible/no resoluble, config referenciada
inexistente, error de interpolación) o de upload aborta la recreación ANTES de
arrancar el contenedor nuevo, restaura el backup y devuelve `Err`.

## Variables / configuración

- `ALLOY_COMPOSE_STACKS_DIR` (opcional, env — no va en el struct `Settings` de
  la BD): raíz de los stacks de Dockge montada read-only dentro del contenedor
  de alloy. Resolución: `<stacks_dir>/<project label>/<ruta relativa a
  working_dir>`.

## Cómo habilitar / desplegar (co1, repo infra)

En el stack de alloy @ co1 (Dockge, repo infra — fuera de este repo):

```yaml
volumes:
  - /home/lorenzo/docker/dockge/stacks:/stacks:ro
environment:
  ALLOY_COMPOSE_STACKS_DIR=/stacks
```

Sin esa configuración, los contenedores de compose con `configs:` inline
fallarán la actualización (fail-closed, sin pérdida de config) — sustituye a la
mitigación temporal `action=none` en sus update_policies. Stacks afectados en
co1: `vector`, `quantum`, `matrix`, `hookbridge`.

## Decisiones

1. **Fail-closed sobre la presencia de labels compose:** si hay
   `config_files` y `ALLOY_COMPOSE_STACKS_DIR` no está configurada, la
   recreación aborta aunque no podamos *descartar* la existencia de configs
   inline (requeriría leer el compose, imposible sin la raíz de stacks).
   Preferible un update que falla a uno que arranca sin su config
   (crash-loop de #222). Los contenedores sin labels compose siguen
   idénticos al flujo actual.
2. **`.env` del stack como única fuente** de interpolación: el entorno de
   alloy no es el entorno del stack; no se mezclan fuentes.
3. **Merge multi-file simplificado** (last-wins): no cubre todas las reglas de
   merge de compose (suficiente para los stacks reales de co1; simplificación
   documentada).
4. **`file:` / `external: true` fuera de scope:** se saltan del plan sin
   abortar (el comportamiento actual para esos ficheros no cambia); una config
   *referenciada* pero inexistente en el compose sí aborta (estado sospechoso).
5. **`$${X}` → `${X}` literal** (semántica de compose): el spec dice "$$ → $
   literal"; por tanto `$${LITERAL}` produce el texto `${LITERAL}` y NO un
   escape doble.
6. **Tarball único extraído en `/`** con dirs ancestro a 0755: garantiza que
   los dirs padre del `target` existan en el contenedor nuevo sin depender de
   que el path de extracción pre-exista.
7. **Threading por parámetro** (`stacks_dir: Option<&Path>`) y no por `Settings`:
   es config de despliegue (mount), no estado editable desde la UI.

## Tests

- Unitarios (`cargo test compose_configs`): detección (short/long syntax,
  `file:`/`external` fuera, labels ausentes), interpolación (defaults,
  escapes, `:?` fail, `.env` ausente), rutas (resolución host→contenedor,
  fuera de `working_dir`, multi-file merge), fail-closed sin `stacks_dir`.
- Unitario con fake engine: fail-closed de `recreate_container` restaura el
  backup en el orden exacto (`remove` nuevo → `rename` backup → `start`
  original) vía el trait `RecreateEngine`.
- Integración `#[ignore]` con daemon (`cargo test -- --ignored
  integration_recreate`): recreación deja `/etc/vector/vector.yaml`
  materializado (contenido interpolado, modo 0400, dir padre presente) y
  fail-closed sin `stacks_dir` con el original corriendo tras el rollback.

## Limitaciones documentadas (fail-closed y gaps)

- **Sintaxis de interpolación no soportada** (fail-closed explícito con
  `ComposeConfigsError::Interpolation`):
  - `${VAR?err}` (error obligatorio **sin** `:`, variante de compose 2.x) —
    usar `${VAR:?err}`.
  - Defaults con `$` anidado (`${A:-${B}}`, `${A-x$y}`) — no se expanden y
    abortan en vez de emitir texto interpolado incorrecto.
- **Entradas de directorio del tarball**: los dirs ancestro se crean a 0755
  root; para dirs que YA existen en el rootfs del contenedor la extracción
  re-aplica esos metadatos. En imágenes base los dirs comunes (`/etc`, `/var`,
  …) ya son 0755 root, así que el efecto práctico es nulo, pero es una
  limitación a tener en cuenta para stacks con dirs padre con permisos
  distintos.
- **I/O síncrono** (`std::fs`) al leer compose/`.env` y construir el tarball
  dentro de contexto async: ficheros pequeños, tolerable; migrar a `tokio::fs`
  como mejora futura si algún stack tiene compose muy grandes.

## Follow-ups (issue #222, fuera de scope aquí)

- `default_rollback_on_failure=true` (activar la guarda por defecto; evita el
  "✅ attempts=0" en falso observado en #222, defecto D2).
- Semántica `FailedStopped` (no parar el contenedor si la imagen anterior
  tampoco arranca sano).
- Observabilidad de acciones de update en `docker logs alloy`.
- Marca de "configs inline preservadas" en historia/alertas.
- Soporte de configs `file:`/`external` (hoy quedan como antes del fix).
