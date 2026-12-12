## ADDED Requirements

### Requirement: El lockfile MUST NOT fijar versiones yanked

`backend/Cargo.lock` MUST NOT resolver versiones retiradas (yanked) de sus
dependencias cuando exista una versión publicada no retirada dentro del rango
permitido. En particular, `serde` MUST ser `>= 1.0.230` y `ecdsa` MUST ser
`>= 0.17.1`. La suite de tests y el build MUST seguir en verde.

#### Scenario: serde no yanked

- **GIVEN** `backend/Cargo.lock`
- **WHEN** se inspecciona la versión resuelta de `serde`
- **THEN** es `>= 1.0.230` (1.0.229 está yanked)

#### Scenario: ecdsa no yanked

- **GIVEN** `backend/Cargo.lock`
- **WHEN** se inspecciona la versión resuelta de `ecdsa`
- **THEN** es `>= 0.17.1` (0.17.0 está yanked)

#### Scenario: audit sin warnings de yanked

- **GIVEN** el lockfile actualizado
- **WHEN** se ejecuta `cargo audit` en `backend/`
- **THEN** no reporta `serde`, `serde_core`, `serde_derive` ni `ecdsa` como yanked
