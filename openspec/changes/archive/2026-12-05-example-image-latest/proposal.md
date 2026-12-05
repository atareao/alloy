# Proposal: example-image-latest

**Issue:** [#250 — Ejemplo de despliegue: usar :latest en la imagen](https://github.com/atareao/alloy/issues/250)
**Fecha:** 2026-12-05
**Estado:** propuesto (pendiente de aprobación)
**Capability:** ninguna (solo ejemplo de despliegue; sin comportamiento)
**Plan:** `plans/PLAN-041.md`
**Origen:** follow-up de #246 (detectado al cerrar la limpieza de paths).

## Why

`deploy/co1.compose.example.yaml` pincha `ghcr.io/atareao/alloy:0.28.0` y comenta
«Versión actual desplegada: 0.28.0», pero la última release es 0.34.5. El ejemplo
queda inservible como plantilla (arranca una versión con bugs ya corregidos de
#229, #236, #240 y #239) y el comentario envejece en cada release.

Decisión del usuario: usar `:latest` en el ejemplo y punto.

## What Changes

1. `image: ghcr.io/atareao/alloy:0.28.0` → `ghcr.io/atareao/alloy:latest`.
2. Eliminar la línea «Versión actual desplegada: 0.28.0» (envejece sola).
3. Reformular el bloque «CLAVE» para que no se contradiga con el ejemplo:
   `:latest` en el ejemplo para no envejecer, pero **en producción pinchar siempre
   `:X.Y.Z`** (deploy no reproducible si no). El aviso pasa a ser una recomendación
   explícita en vez de «NUNCA uses :latest» mientras el propio fichero lo usa.

## Impact

- Solo `deploy/co1.compose.example.yaml`. Sin código, tests, API ni frontend.
- No cambia el despliegue real de co1 (usa su `compose.yaml` con pin `0.34.4`).

## Out of Scope

- Cambiar la política de releases ni el workflow `release.yml`.
- El `compose.yaml` real de co1.
