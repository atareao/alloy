# backend/dependencies — Delta

## ADDED Requirements

### Requirement: Las dependencias de fecha/hora MUST ser implementaciones mantenidas y sin advisories asociados

`backend/Cargo.toml` MUST declarar la fecha/hora sobre `jiff` y el parseo cron sobre una
implementación que no arrastre `chrono` (p. ej. `croner` con feature `jiff`).
`Cargo.lock` MUST NOT contener `chrono` ni `chrono-tz`, y `cargo audit` MUST NOT reportar
RUSTSEC-2026-0543 ni RUSTSEC-2026-0555.

#### Scenario: Lockfile sin chrono

- **Given** el `Cargo.toml` migrado a `jiff`/`croner`
- **When** se ejecuta `cargo build --locked` y se inspecciona `Cargo.lock`
- **Then** no aparece ninguna entrada `name = "chrono"` ni `name = "chrono-tz"`

#### Scenario: Audit limpio de los advisories objetivo

- **Given** el lockfile migrado
- **When** se ejecuta `cargo audit`
- **Then** no se reporta RUSTSEC-2026-0543 ni RUSTSEC-2026-0555

### Requirement: La migración de fecha/hora MUST NOT cambiar el comportamiento observable

La migración MUST NOT alterar los formatos de fecha/hora expuestos en la API HTTP,
notificaciones o exportaciones, ni la semántica de zonas/DST. La suite completa MUST
quedar verde y `just check` limpio.

#### Scenario: Suite completa tras la migración

- **Given** las dependencias migradas
- **When** se ejecuta `cargo test` y `just check`
- **Then** todos los tests pasan sin warnings de clippy
