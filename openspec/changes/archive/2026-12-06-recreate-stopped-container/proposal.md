# Proposal

## Why

Bollard 0.22 convirtió el 304 del daemon en `Ok(AlreadyStopped)`, lo que significa que recrear un contenedor ya parado ya no falla. Sin embargo, esta garantía solo vive en comentarios, y la raíz mantiene un `PLAN.md` obsoleto en lugar de archivarlo en `plans/` (§IX).

## What Changes

- Mover `PLAN.md` a `plans/PLAN-047-ARCHIVED.md`.
- Añadir test de integración `#[ignore]` para el stop idempotente.
- Corregir el conteo de tests ignored en el spec de integración: el contrato de la suite de tests se modifica para incluir un nuevo caso de prueba `#[ignore]` sobre el stop idempotente; el conteo real de tests ignored pasa de 16 a 17 (el texto del spec decía 12, obsoleto).
- Sin cambios BREAKING.

## Capabilities

### New Capabilities
- (Ninguna)

### Modified Capabilities
- `updates`: el flujo de recreación de un contenedor pasa a tener requisito explícito de stop idempotente (un contenedor ya detenido no aborta la recreación con `AppError::Docker`).
- `backend/integration-tests`: El contrato de la suite de tests se modifica para incluir un nuevo caso de prueba `#[ignore]` sobre el stop idempotente; el conteo real de tests ignored pasa de 16 a 17 (el texto del spec decía 12, obsoleto).

## Impact

backend/src/containers.rs (solo `#[cfg(test)]`), plans/, openspec/specs/backend/integration-tests.