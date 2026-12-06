# backend/lint-hygiene Specification

## Purpose
Garantizar que el backend de Alloy pase `cargo clippy -- -D warnings` en el toolchain Rust
stable actual (1.99.x), sin bloquear CI por lints de estilo inherentes al patrón de axum.

## Requirements

### Requirement: Clippy limpio en stable actual

`cd backend && cargo clippy --all-targets -- -D warnings` MUST terminar sin errores ni warnings en
el toolchain stable actual, **incluidos los targets de test** (`#[cfg(test)]` y `backend/tests/`).
El lint `clippy::result_large_err` MUST estar permitido a nivel de crate, dado que los handlers axum
devuelven `Result<T, Response>` por diseño.

El gate (`just check` y el step Clippy de CI) MUST invocar clippy con `--all-targets`.

#### Scenario: Clippy en CI verde

- **Given** el toolchain stable actual
- **When** se ejecuta `cargo clippy --all-targets --locked -- -D warnings` en `backend/`
- **Then** termina con éxito (exit 0) y sin warnings

#### Scenario: Un lint nuevo en código de test rompe el gate

- **Given** un `.err().expect(...)` en un módulo de test
- **When** se ejecuta `just check` o el job `test` de CI
- **Then** clippy falla con `clippy::err_expect` y la PR no puede mergearse

#### Scenario: Sin cambio de comportamiento

- **Given** el arreglo de `auth.rs:2292` a `.expect_err(...)`
- **When** se ejecuta `cargo test` en `backend/`
- **Then** todos los tests siguen pasando igual que antes
