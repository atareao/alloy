# Proposal: generic-host-paths

**Issue:** [#246 — Limpieza: paths del home del autor en fixtures y ejemplo de despliegue](https://github.com/atareao/alloy/issues/246)
**Fecha:** 2026-12-05
**Estado:** aprobado
**Capability:** ninguna (higiene de fixtures/ejemplo; sin comportamiento)
**Plan:** `plans/PLAN-040.md`
**Origen:** residuo detectado por `@rust-reviewer` al revisar #239.

## Why

#239 eliminó el path del home del autor del `WARN` de arranque, pero quedan dos
residuos del mismo tipo:

- `backend/src/db.rs:2563,2568`: el fixture de `compose_manifest_upsert_get_delete`
  usa `/home/lorenzo/docker/dockge/stacks/matrix` como `dir` y en el assert.
- `deploy/co1.compose.example.yaml:2,30,37,38`: el ejemplo de despliegue monta
  `/home/lorenzo/docker...`, así que copiarlo tal cual solo funciona en esa máquina.

No hay fuga a logs ni cambio de comportamiento, pero contradice la regla (spec de
`updates/compose-inline-configs`) de no citar paths absolutos de un home concreto y
hace que el ejemplo no sea portable.

## What Changes

1. `backend/src/db.rs`: fixture a un path neutro (`/srv/stacks/matrix`), con el assert
   alineado. Sin tocar la lógica de `upsert_compose_manifest`/`get_compose_manifest`.
2. `deploy/co1.compose.example.yaml`: `/srv/stacks` fijo como root de ejemplo (sin
   `${HOME}`), montado a `/srv/stacks` y a `/opt/stacks` (remapeo de Dockge) y
   comentario que explica que cada root debe montarse al mismo path que en el host
   (y que cada root adicional necesita su propio montaje `:ro`).
3. Sin cambios de código de producción ni de API.

## Impact

- `backend/src/db.rs` (solo `#[cfg(test)]`), `deploy/co1.compose.example.yaml`,
  `docs/compose-inline-configs.md`.
- `docs/compose-inline-configs.md` pasa a ser genérica (roots neutros `/srv/stacks`):
  lo específico de co1 se documenta en `docs/deploy-co1.md`, que no se modifica.
- Sin delta de specs: no cambia comportamiento ni contratos.
- Sin cambios de despliegue real (co1 usa su `compose.yaml`, no el ejemplo).

## Out of Scope

- Reescribir `docs/deploy-co1.md` (sus paths documentan co1 y son legítimos).
- Cambiar los mounts reales de co1.
