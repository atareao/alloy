# Proposal: compose-inline-configs

**Issue:** [#222 — recreate_container pierde los configs: inline de compose → crash-loop de 16 h en stacks Dockge (vector @ co1)](https://github.com/atareao/alloy/issues/222)
**Fecha:** 2026-12-02
**Estado:** propuesto (pendiente de aprobación)

## Why

El 2026-12-01 06:02 CET el scheduler de alloy actualizó `vector` en `co1` y el contenedor nuevo nació **sin** `/etc/vector/vector.yaml` → exit 78 → crash-loop de ~16 h (944 reinicios) hasta la remediación manual de las 22:58 (`docker compose up -d --force-recreate`).

Causa raíz (D1): `recreate_container` (backend/src/updates/handlers.rs:168) reconstruye el contenedor nuevo por **spec-copy del inspect** (`config` + `host_config` + `networking_config`). Los ficheros definidos como `configs:` inline en el `compose.yaml` NO forman parte del spec del contenedor: el engine no los expone en el inspect (verificado con API 1.52: `Configs: null`; sin swarm no hay docker config objects). Compose los inyecta en el rootfs al crear el contenedor, así que un recreate por API los pierde. El upgrade de docker-compose-plugin 5.0.1 → 5.8.0 (22 nov, co1) cambió el mecanismo de inyección: los recreados anteriores (30 oct, 17 nov) conservaban el fichero; desde entonces se pierde.

Defecto agravante (D2, solo observación): `vector` no tiene fila en `update_policies` → `fallback_update_policy` (models.rs:465) usa `rollback_on_failure=false` → `apply_with_guard` (handlers.rs:474) devuelve `Updated` con `attempts: 0` sin correr la guarda: éxito en falso en logs/UI/BD mientras el contenedor crasheaba. **Fuera de scope de este change** (follow-up del issue).

Stacks afectados en co1: `vector`, `quantum`, `matrix`, `hookbridge`.

## What Changes

1. **Recreate compose-aware**: `recreate_container` detecta, antes de arrancar el contenedor nuevo, si pertenece a un stack compose con `configs:` con `content:` inline (labels `com.docker.compose.project.config_files`, `com.docker.compose.project.working_dir`, `com.docker.compose.service`) y materializa cada fichero inline en el rootfs del contenedor nuevo vía `PUT /containers/{id}/archive` (bollard `UploadToContainer`, tarball), modo `0400` por defecto (o el `mode` del compose), **entre create y start**.
2. **Interpolación**: el `content:` se interpola igual que hace compose con el `.env` del stack (`$VAR`, `${VAR}`, `${VAR:-def}`, `${VAR-def}`, `$$` literal, `${VAR:?}` → error). Fuente de valores: SOLO el `.env` del stack (limitación documentada: el entorno de alloy no es el entorno del stack).
3. **Fail-closed**: si hay configs inline y la materialización falla (`ALLOY_COMPOSE_STACKS_DIR` sin configurar, compose no legible/resoluble, error de parseo o interpolación, error de upload), la recreación se aborta antes de start: se elimina el contenedor nuevo, se restaura el backup (nombre original + start) y `recreate_container` devuelve `Err` → el desenlace queda registrado en `update_history` como fallo. El contenedor antiguo sigue corriendo.
4. **Config**: nueva variable de entorno `ALLOY_COMPOSE_STACKS_DIR` (raíz de stacks de Dockge montada read-only dentro del contenedor de alloy, p. ej. `/stacks`). Resolución host→contenedor: `join(stacks_dir, <project label>, <ruta relativa a working_dir>)`.
5. **Rollback coherente**: `rollback_to_digest` (handlers.rs:304) delega en `recreate_container`, así que hereda el mecanismo corregido sin cambios extra (D10/D11 intactos).

## Impact

- **Specs afectados:** nuevo capability `updates/compose-inline-configs`. `updates/update-check` NO cambia (la semántica de `rollback_on_failure=false` se conserva).
- **Código afectado:**
  - `backend/src/updates/handlers.rs` — hook en `recreate_container` entre create y start; threading de `stacks_dir` a través de `apply_with_guard` / `rollback_to_digest` y sus call-sites.
  - Nuevo módulo `backend/src/updates/compose_configs.rs` — detección, parseo, interpolación y plan de ficheros (puro, testeable sin daemon).
  - `backend/src/models.rs` — nuevas constantes de labels (`com.docker.compose.project.config_files`, `com.docker.compose.project.working_dir`).
  - `backend/src/main.rs` / AppState — lectura de `ALLOY_COMPOSE_STACKS_DIR`.
  - `backend/Cargo.toml` — nueva dep `tar` (construir el tarball); `serde_yaml` ya está en deps.
  - `backend/src/test_support.rs` — fixture para el test de integración con daemon.
  - `docs/compose-inline-configs.md` — documentación de la feature.
- **Despliegue (repo infra, fuera de este repo):** el stack de alloy en co1 necesita montar los stacks de Dockge en read-only: `/home/lorenzo/docker/dockge/stacks:/stacks:ro` + env `ALLOY_COMPOSE_STACKS_DIR=/stacks`.

## Out of Scope (follow-ups del issue #222)

- `default_rollback_on_failure=true` por defecto (activar la guarda para contenedores sin política explícita).
- Semántica de `FailedStopped` (no parar el contenedor si la imagen anterior tampoco arranca sano).
- Observabilidad de acciones de update en `docker logs alloy` (subscriber/filtro de tracing).
- Marca de "configs inline preservadas" en historia/alertas.
- `configs` con `file:` (no inline) o `external: true` — quedan como hoy (limitación documentada).
