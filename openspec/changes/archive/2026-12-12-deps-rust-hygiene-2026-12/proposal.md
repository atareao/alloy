# Proposal: eliminar crates yanked del lockfile y actualizar chrono

## Why

Tras el bump de `serde_json` (#312), `cargo audit` sigue reportando:

- `serde`, `serde_core` y `serde_derive` **1.0.229 yanked** (publicados por
  error; 1.0.230 es la versión válida).
- `ecdsa` **0.17.0 yanked** (transitiva de `jsonwebtoken` → `p256`/`p384`;
  0.17.1 corrige).
- `chrono` 0.4.45 (unmaintained en todas las versiones; 0.4.46 es la última
  publicada, se actualiza por higiene aunque el advisory siga).

Issue: #315.

## What Changes

- `cargo update -p serde -p ecdsa -p chrono`.
- Tests en `backend/tests/dependency_hygiene.rs` que exigen que el lockfile no
  fije `serde` 1.0.229 ni `ecdsa` 0.17.0 (helpers existentes
  `lockfile_package_version` / `version_at_least`).
- Delta de spec en `security/dependency-hygiene`: requirement de versiones
  yanked.

Sin cambios de código de producción ni de manifiesto.

## Impact

- `backend/Cargo.lock`.
- `backend/tests/dependency_hygiene.rs`.
- Riesgo: bajo (`serde` patch, `ecdsa` patch, `chrono` patch).
- Fuera de alcance: migración `chrono` → `jiff` (#316) y `serde_yaml_ng` →
  `serde-saphyr` (#317).
