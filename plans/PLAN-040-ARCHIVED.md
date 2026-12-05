# PLAN-040 — Paths genéricos en fixtures y ejemplo de despliegue (#246)

**Issue:** [#246](https://github.com/atareao/alloy/issues/246)
**Change OpenSpec:** `openspec/changes/generic-host-paths/` (skip_specs)
**Fecha:** 2026-12-05
**Rama:** `feature/generic-host-paths` (desde `develop`)

## Objetivo

Eliminar los últimos paths del home del autor: fixture de test en `backend/src/db.rs`
y ejemplo `deploy/co1.compose.example.yaml`, para que no se filtren a otras
instalaciones y el ejemplo sea portable.

## Alcance

- `backend/src/db.rs`: test `compose_manifest_upsert_get_delete` →
  `/srv/stacks/matrix` (dir y assert).
- `deploy/co1.compose.example.yaml`: paths neutros/placeholder y comentario del mapeo
  (mismo path que en el host; Dockge → `/opt/stacks`).
- Sin cambios de comportamiento ni delta de specs.

## Fuera de alcance

- `docs/deploy-co1.md` (sus paths documentan co1 y son correctos).
- Mounts reales de co1.

## Tareas (TDD)

1. GREEN directo (sin cambio de comportamiento): ajustar fixture, ejecutar
   `cargo test compose_manifest_upsert_get_delete`.
2. `cargo test` completo + `just check` verdes.
3. Ejemplo de despliegue portable; `rg -n "home/lorenzo" backend/src deploy/*.example.yaml`
   sin resultados.
4. Revisión `@rust-reviewer` (rápida, solo test).
5. PR a `develop` con `Closes #246`; archivar change y plan.

## Criterios de aceptación

- [x] `rg -n "home/lorenzo" backend/src deploy/*.example.yaml` sin resultados.
- [x] `cargo test` 736+ passed, 0 failed.
- [x] `just check` exit 0.
- [x] Ejemplo copiable a otra máquina sin editar rutas de home.
