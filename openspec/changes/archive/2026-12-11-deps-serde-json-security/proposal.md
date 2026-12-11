# Proposal: subir serde_json a >=1.0.157 por 3 RUSTSEC

## Why

`cargo audit` en `backend/` reporta tres vulnerabilidades en `serde_json`
1.0.154:

- **RUSTSEC-2026-0659** — deserializar un `bool` como clave de mapa puede
  producir un mensaje de error no-UTF-8.
- **RUSTSEC-2026-0649** — deserializar `RawValue` desde `Map` omite la
  validación JSON.
- **RUSTSEC-2026-0650** — parsear `Value` de entrada no confiable puede
  desbordar la pila.

Alloy parsea JSON de fuentes no confiables (respuestas de Docker vía Bollard,
webhooks entrantes, metadata OIDC, payloads de API), por lo que el desborde de
pila es un DoS explotable.

Issue: #312.

## What Changes

- `cargo update -p serde_json` para resolver **>= 1.0.157**. La dependencia
  directa ya es `serde_json = "1"`: no hay cambio de manifiesto ni de API.
- Test de regresión en `backend/tests/dependency_hygiene.rs` que lee
  `Cargo.lock` y exige `serde_json >= 1.0.157`, con el mismo patrón que los
  tests de `serde_yaml_ng` ya existentes.
- Delta de spec en `security/dependency-hygiene` añadiendo el mínimo de
  `serde_json` y sus scenarios de auditoría.
- Se corrige de paso el ítem de release que quedó sin marcar en
  `openspec/changes/archive/2026-12-11-jwks-refetch-rate-limit/tasks.md`.

Sin cambios de código de producción.

## Impact

- `backend/Cargo.lock` (y, si el resolver lo requiere, `backend/Cargo.toml` sin
  cambios de rango).
- Tests: `backend/tests/dependency_hygiene.rs`.
- Specs: `security/dependency-hygiene`.
- Riesgo: bajo; `serde_json` 1.x es compatible. Verificación: suite completa +
  `cargo audit`.
