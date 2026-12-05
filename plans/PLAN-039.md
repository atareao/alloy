# PLAN-039 — WARN de arranque sin paths personales (#239)

**Issue:** [#239](https://github.com/atareao/alloy/issues/239)
**Change OpenSpec:** `openspec/changes/startup-warn-generic-mounts/`
**Fecha:** 2026-12-05
**Rama:** `feature/startup-warn-generic-mounts` (desde `develop`)

## Objetivo

El `WARN` de arranque de stacks sin resolver cita un path del home del autor
(`/home/lorenzo/docker/dockge/stacks:/opt/stacks:ro`), que se filtra a los logs de
terceros y es incorrecto como guía (el Dockge del usuario vive en
`%h/.config/dockge/stacks`). Debe ser genérico y sin ningún path absoluto de home.

## Alcance

- `backend/src/updates/compose_configs.rs`:
  - `startup_unresolved_warning` (~465): mensaje genérico.
  - Test `startup_warn_reports_unresolved_stacks` (~2232): afirmar texto genérico y
    ausencia de `/home/`.
- `openspec/changes/startup-warn-generic-mounts/`: proposal + delta de
  `updates/compose-inline-configs` (2 requirements MODIFIED) + tasks.

## Fuera de alcance

- Autodetectar mounts reales de alloy/Dockge.
- Cambiar la lógica de resolución o las causas (`DirectoryMissing`, `NoComposeFile`,
  `NoParent`).
- Frontend, API, despliegue.

## Tareas (TDD)

1. RED: actualizar el test para exigir mensaje genérico y ausencia de `/home/`.
   `cargo test startup_warn` debe fallar.
2. GREEN: reescribir el mensaje del `WARN`; `cargo test` + `just check` verdes.
3. REFACTOR: clippy limpio, doc-comments sin paths personales.
4. Revisión `@rust-reviewer`.
5. PR a `develop` con `Closes #239`.

## Criterios de aceptación

- [ ] El `WARN` no contiene `/home/<usuario>/...`.
- [ ] Mantiene `unresolved/compose_containers`, hasta 3 prefijos y un único `WARN`.
- [ ] Silencio cuando `compose_containers == 0` o `unresolved == 0`.
- [ ] `cargo test` y `just check` verdes en CLI.
- [ ] Spec archivada y plan renombrado a `PLAN-039-ARCHIVED.md` al cerrar.
