# PLAN-060 — Migrar chrono/chrono-tz/cron a jiff/croner

- **Issue:** #316
- **Change OpenSpec:** `openspec/changes/migrate-chrono-to-jiff/`
- **Rama:** `feature/migrate-chrono-to-jiff`
- **Estado:** pendiente de aprobación del spec

## Objetivo

Eliminar los advisories RUSTSEC-2026-0543 (`chrono`) y RUSTSEC-2026-0555 (`chrono-tz`),
`unmaintained` en todas las versiones, sustituyéndolos por `jiff` (tzdb incorporada) y
`croner` (feature `jiff`), sin cambios de comportamiento observable.

## Hallazgo clave

`cron` 0.17 depende incondicionalmente de `chrono ~0.4`. Migrar solo nuestro código NO
elimina `chrono` del árbol. Por eso también se sustituye `cron` por `croner` 5
(`default-features = false, features = ["std","jiff"]`), que no arrastra `chrono`.

## Alcance

- Dependencias: alta `jiff` 1.1 y `croner` 5 (jiff); baja `chrono`, `chrono-tz`, `cron`.
- Código: `backend/src/timezone.rs`, `backend/src/workers/scheduler.rs`, `auth.rs`,
  `notifications.rs`, `admin.rs`, `main.rs`, `updates/common.rs`.
- Sin cambios en API HTTP, UI, esquema de configuración ni formatos observables.

## Tareas (TDD RED → GREEN → REFACTOR)

1. Baseline y dependencias
   - Tests de contrato de `timezone.rs` (formato ISO, abreviatura, cron 5 campos) en verde con la versión actual.
   - Alta de `jiff`/`croner`, baja de `chrono`/`chrono-tz`; `Cargo.lock` sin `chrono`.
2. Migración de `timezone.rs`
   - Reescritura sobre `jiff` (init/fallback UTC + `warn!`, formateos, abreviatura).
   - `cron` → `croner` en `next_cron_time`/`is_valid_cron`.
   - Test DST con transición de zona.
3. Adaptación de call-sites
   - `auth.rs`, `notifications.rs` (RFC3339), `admin.rs` (`%Y-%m-%dT%H:%M:%S`), `main.rs`, `updates/common.rs`.
   - Tests de `scheduler.rs` (`Local`/`TimeZone` → `jiff`).
4. Documentación
   - `docs/migracion-chrono-jiff.md`.
5. Verificación integrada
   - `cargo test` + `just check` verdes; `cargo audit` sin RUSTSEC-2026-0543/0555;
     `Cargo.lock` sin `chrono`/`chrono-tz`; sin cambios de formato observable.

## Criterios de aceptación

- [ ] `cargo audit` sin RUSTSEC-2026-0543 ni RUSTSEC-2026-0555.
- [ ] Suite completa verde y `just check` limpio.
- [ ] Sin cambios de formato observable en API/notificaciones/export.
- [ ] `docs/migracion-chrono-jiff.md` creado.

## Flujo

SDD (change proposal creado) → aprobación + `.approved` → TDD RED/GREEN/REFACTOR →
commit gitmoji → PR a develop → merge → `openspec archive` → plan `-ARCHIVED` →
PR develop→main (release vampus) → verificar tag/release/binarios.