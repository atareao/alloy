# PLAN-035 — compose-inline-configs (issue #222)

> ⚠️ **Superado por #229 (2026-12-04).** Las menciones a `ALLOY_COMPOSE_STACKS_DIR` y al mount `/stacks:ro` describen el diseño antiguo, ya eliminado. Ver `docs/compose-inline-configs.md`.

**Issue:** https://github.com/atareao/alloy/issues/222 · **Rama:** `feature/compose-inline-configs` (desde `development`) · **Spec:** `openspec/changes/compose-inline-configs/`

## Objetivo

Que `recreate_container` preserve los `configs:` inline de Docker Compose (materializándolos en el contenedor nuevo antes de start, fail-closed ante cualquier error), eliminando la clase de incidente del issue #222 (vector @ co1, crash-loop de 16 h).

## Diagnóstico confirmado

- **D1:** recreate por spec-copy del inspect pierde los `configs:` inline (no están en el spec del contenedor; el engine no los expone; sin swarm no hay config objects).
- **D2 (observado, fuera de scope):** sin política → `rollback_on_failure=false` → la guarda no corre → "✅ attempts=0" en falso (`apply_with_guard`, handlers.rs:490-495).
- **Trigger:** docker-compose-plugin 5.0.1→5.8.0 (22 nov) cambió la inyección de configs (recreados 30 oct/17 nov OK; 1 dic KO).

## Arquitectura

```
recreate_container (handlers.rs:168)
  1 stop → 2 rename backup → 3 inspect → 4 spec-copy (image/host_config/networks)
  5 create (nuevo, parado)
  5.b [NUEVO] compose_configs::plan_inline_configs(inspect, stacks_dir)
        → por cada config inline: tar(0400, dirs padre) → put_container_archive
        → error ⇒ remove nuevo + restore backup + start original + Err
  6 start → 7 remove backup
rollback_to_digest (handlers.rs:304) → reusa recreate_container (hereda el fix)
```

- Nuevo módulo: `backend/src/updates/compose_configs.rs` (detección + parse + interpolación + plan; puro y testeable sin daemon).
- Upload: bollard `put_container_archive` (PUT /containers/{id}/archive) con tarball de la crate `tar` (dep nueva).
- Config: env `ALLOY_COMPOSE_STACKS_DIR` (mount ro de los stacks de Dockge en el compose de alloy @ co1 — repo infra).
- Interpolación solo con el `.env` del stack; merge multi-file simplificado.

## Tareas (detalle en openspec/changes/compose-inline-configs/tasks.md)

1. RED: unit tests de detección/interpolación/rutas/fail-closed.
2. GREEN: módulo + hook + dep `tar` + threading de config.
3. Test de integración `#[ignore]` con daemon (regresión #222: fichero presente tras recreate).
4. REFACTOR + `just check` + suite completa verde.
5. `docs/compose-inline-configs.md` + nota de deploy co1.
6. Archive del change + PR a `development`.

## Criterios de aceptación

- [ ] Recreate de contenedor compose con configs inline deja el fichero materializado (contenido interpolado, modo 0400) ANTES de start.
- [ ] Fallo de materialización ⇒ contenedor original intacto y corriendo + error en `update_history`.
- [ ] `rollback_to_digest` también materializa.
- [ ] Contenedores no-compose y stacks sin inline: comportamiento idéntico al actual.
- [ ] Tests: unit verde + `#[ignore]` con daemon verde; `just check` limpio.

## Fuera de scope (follow-ups del #222)

`default_rollback_on_failure=true` · semántica `FailedStopped` · observabilidad de updates en `docker logs` · marca "configs preservadas" · configs `file:`/`external`.

## Deploy (co1, repo infra)

- Stack alloy: añadir `/home/lorenzo/docker/dockge/stacks:/stacks:ro` + env `ALLOY_COMPOSE_STACKS_DIR=/stacks`.
- Sin esa config: los stacks con inline configs fallarán la actualización (fail-closed, sin pérdida de config) — sustituye a la mitigación temporal `action=none`.
