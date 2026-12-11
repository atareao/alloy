## ADDED Requirements

### Requirement: `serde_json` MUST estar parcheado frente a RUSTSEC-2026-0650

`backend/Cargo.lock` MUST resolver `serde_json >= 1.0.157`, versión que corrige
RUSTSEC-2026-0659, RUSTSEC-2026-0649 y RUSTSEC-2026-0650 (desborde de pila al
parsear `Value` de entrada no confiable). La suite de tests y el build MUST
seguir en verde, sin cambios de comportamiento observables.

#### Scenario: Lockfile con serde_json parcheado

- **GIVEN** `backend/Cargo.lock`
- **WHEN** se inspecciona la versión resuelta de `serde_json`
- **THEN** es `>= 1.0.157`

#### Scenario: Auditoría sin las RUSTSEC de serde_json

- **GIVEN** el estado tras el cambio
- **WHEN** se ejecuta `cargo audit` en `backend/`
- **THEN** no reporta RUSTSEC-2026-0659, RUSTSEC-2026-0649 ni RUSTSEC-2026-0650

#### Scenario: Sin regresión funcional

- **GIVEN** el lockfile actualizado
- **WHEN** se ejecuta `cargo test`, `cargo clippy -- -D warnings` y
  `cargo fmt -- --check`
- **THEN** todo pasa sin errores ni warnings
