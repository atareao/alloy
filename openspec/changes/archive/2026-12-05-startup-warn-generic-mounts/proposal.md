# Proposal: startup-warn-generic-mounts

**Issue:** [#239 — El WARN de arranque incluye un path del home del autor](https://github.com/atareao/alloy/issues/239)
**Fecha:** 2026-12-05
**Estado:** propuesto (pendiente de aprobación)
**Capability:** `updates/compose-inline-configs` (2 requirements MODIFIED)
**Plan:** `plans/PLAN-039.md`
**Origen:** reporte de usuario (Victor) sobre v0.34.3 en `ahnenerbe`.

## Why

El `WARN` de arranque que emite `startup_unresolved_warning`
(`backend/src/updates/compose_configs.rs:465`) incluye un path absoluto del home del
autor:

```
Montajes esperados: cada root de stacks al mismo path que en el host y el remapeo
de Dockge /home/lorenzo/docker/dockge/stacks:/opt/stacks:ro
```

Ese path es específico de la instalación del autor: se filtra a los logs de cualquier
usuario y, peor, es **incorrecto** como guía. El usuario reporta Dockge en
`%h/.config/dockge/stacks` (quadlet: `Volume=%h/.config/dockge/stacks:/opt/stacks:Z`),
así que seguirlo al pie de la letra no resuelve su caso. El test
(`compose_configs.rs:2232`) fija el path personal como contrato, perpetuándolo.

## What Changes

1. El texto del `WARN` pasa a ser genérico y sin ningún path absoluto de home:
   los roots de stacks se montan al mismo path que en el host y, si se usa Dockge,
   su root de stacks (el que cada instalación monte en `/opt/stacks`) debe estar
   disponible en `/opt/stacks` dentro de alloy.
2. Se conserva la estructura del mensaje: `unresolved/compose_containers`, hasta 3
   prefijos de label, un único `WARN`, silencio si `compose_containers == 0` o
   `unresolved == 0`.
3. Se actualiza el test para afirmar el texto genérico y la **ausencia** de paths
   `/home/...` en el mensaje.
4. Sin cambios en la lógica de resolución, en la detección de causas ni en el daemon.

## Impact

- Código: `backend/src/updates/compose_configs.rs` — `startup_unresolved_warning`
  (~465) y `startup_warn_reports_*` (~2232); sin cambios de firma.
- Specs: `updates/compose-inline-configs` — MODIFIED
  `Resolución del directorio del stack por labels de compose` (el párrafo del
  remapeo de Dockge deja de citar un path personal) y MODIFIED
  `Diagnóstico de stacks compose no resolubles` (contenido del `WARN` genérico).
- Docs: nota breve en `docs/` de la feature si el texto actual la cita.
- Sin cambios de despliegue, configuración, API ni frontend.

## Out of Scope

- Autodetectar los mounts reales de alloy o de Dockge para emitir un path concreto.
- Cambiar la cadena de resolución o las causas (`DirectoryMissing`,
  `NoComposeFile`, `NoParent`).
- Añadir comprobaciones HTTP/health checks (seguimos solo con el `WARN` de arranque).
