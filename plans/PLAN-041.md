# PLAN-041 — Ejemplo de despliegue con :latest (#250)

**Issue:** [#250](https://github.com/atareao/alloy/issues/250)
**Change OpenSpec:** `openspec/changes/example-image-latest/` (skip_specs)
**Fecha:** 2026-12-05
**Rama:** `feature/example-image-latest` (desde `develop`)

## Objetivo

`deploy/co1.compose.example.yaml` pincha 0.28.0 (última release: 0.34.5), así que el
ejemplo arranca una versión obsoleta. Usar `:latest` y eliminar el comentario de
versión que envejece, sin contradecir el consejo de pinear en producción.

## Alcance

- `deploy/co1.compose.example.yaml`:
  - `image:` → `ghcr.io/atareao/alloy:latest`.
  - Quitar «Versión actual desplegada: 0.28.0».
  - Reformular el bloque CLAVE: ejemplo con `:latest`; producción con `:X.Y.Z`.

## Fuera de alcance

- Workflow `release.yml`, política de releases, `compose.yaml` real de co1.

## Tareas

1. Aplicar los tres cambios del ejemplo.
2. Verificar `rg -n "0\.28\.0" deploy/` sin resultados y YAML válido.
3. PR a `develop` con `Closes #250`; archivar change y plan.

## Criterios de aceptación

- [ ] El ejemplo referencia `:latest` y ya no menciona 0.28.0.
- [ ] El comentario recomienda pin `:X.Y.Z` en producción sin autocontradecirse.
- [ ] YAML válido; solo cambia el ejemplo.
