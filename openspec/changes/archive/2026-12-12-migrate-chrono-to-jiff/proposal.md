# Proposal

## Why

`cargo audit` reporta `chrono` (RUSTSEC-2026-0543) y `chrono-tz` (RUSTSEC-2026-0555) como
`unmaintained` en **todas** las versiones, con recomendación oficial de migrar a `jiff`.
Hoy `chrono`/`chrono-tz` entran por dos vías: uso directo nuestro (`timezone.rs`, scheduler,
formateos) y de forma **transitiva** vía la crate `cron` 0.17, que depende
incondicionalmente de `chrono ~0.4`. Eliminar el aviso exige abordar ambas vías.

## What Changes

- Sustituir `chrono` y `chrono-tz` por `jiff` (tzdb incorporada) en todo `backend/src/`.
- Sustituir la crate `cron` 0.17 por `croner` 5 (feature `jiff`, sin `chrono`) para el
  parseo y el cálculo de próximas ejecuciones cron, eliminando así la vía transitiva.
- Reescribir `timezone.rs` sobre la API de `jiff` manteniendo su contrato público
  (mismas firmas de salida: `DateTime`/string ISO con offset, abreviatura de zona).
- Adaptar `workers/scheduler.rs` y los formateos de `auth.rs`, `notifications.rs`,
  `admin.rs`, `main.rs`, `updates/common.rs`.
- **BREAKING (interno)**: `jiff` no expone `DateTime<FixedOffset>`; los puntos que hoy
  devuelven tipos `chrono` pasan a tipos `jiff`/string. No hay cambio de contrato en la
  API HTTP ni en la UI: mismos formatos observables.

## Capabilities

### New Capabilities
- `backend/time`: comportamiento de la zona horaria configurable, formateos de fecha/hora
  y cálculo de próximas ejecuciones cron (contrato de `timezone.rs` y del scheduler).

### Modified Capabilities
- `backend/dependencies`: ampliar el propósito para incluir el reemplazo de las
  dependencias de fecha/hora (`chrono`/`chrono-tz`/`cron` → `jiff`/`croner`) con
  ausencia de advisories RUSTSEC asociados y sin cambios observables.

## Impact

- **Dependencias**: `backend/Cargo.toml` — alta de `jiff` 1.1 y `croner` 5 (feature `jiff`);
  baja de `chrono`, `chrono-tz` y `cron`. `backend/Cargo.lock` sin `chrono`/`chrono-tz`.
- **Código**: `backend/src/timezone.rs`, `backend/src/workers/scheduler.rs`,
  `backend/src/auth.rs`, `backend/src/notifications.rs`, `backend/src/admin.rs`,
  `backend/src/main.rs`, `backend/src/updates/common.rs`.
- **API/UI**: sin cambios de formato observable (mismos strings ISO-8601 con offset,
  misma abreviatura de zona, misma semántica DST).
- **Verificación**: `cargo audit` sin RUSTSEC-2026-0543/0555; suite completa verde.
- **Issue**: #316.
