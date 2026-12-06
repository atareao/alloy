# Proposal: lint-all-targets

**Issue:** #272 — ci(clippy): lintear también los targets de test (`--all-targets`) y arreglar `err_expect`
**Fecha:** 2026-12-06
**Estado:** propuesto (pendiente de aprobación)

## Why

`just check` y el job `test` de CI ejecutan `cargo clippy --locked -- -D warnings` **sin `--all-targets`**, así que los lints del código de test (`#[cfg(test)]` y `backend/tests/`) nunca se evalúan. Ya hay uno acumulado: `clippy::err_expect` en `backend/src/auth.rs:2292` (`.err().expect(...)`), invisible para el gate pero visible con `just lint` (`--all-targets --all-features`), que nadie ejecuta en CI.

Consecuencia: la deuda de lints en tests crece sin señal. `--all-targets` no está en `check` porque históricamente `result_large_err` (allow a nivel de crate) tapaba el resto; hoy el árbol está a **un solo hallazgo** de pasar el gate completo.

Verificado: `cargo clippy --all-targets --locked -- -D warnings` en `backend/` → 1 error (`err_expect`, `auth.rs:2292`), nada más.

## What Changes

1. **Arreglo del lint**: `backend/src/auth.rs:2292` `.err().expect(...)` → `.expect_err(...)` (misma semántica, el valor de error sigue siendo el `Response`, y el mensaje de pánico se conserva).
2. **Gate más estricto**: `just check` (`.justfile`) y el step de Clippy de `.github/workflows/ci.yml` pasan a `--all-targets --locked -- -D warnings`. Sin `--all-features` en CI (no hay features no-default relevantes y `--all-features` puede activar combinaciones que nadie usa; `just lint` lo mantiene como herramienta de exploración).
3. **Alcance del spec**: el requirement "Clippy limpio en stable actual" pasa a exigir también los targets de test.

## Impact

- **Specs afectados:** `backend/lint-hygiene` (requirement modificado).
- **Código afectado:** `backend/src/auth.rs` (1 línea, módulo de test), `.justfile` (recipe `check`), `.github/workflows/ci.yml` (step Clippy).
- **Riesgo:** bajo. Si un futuro cambio introduce un lint en tests, CI fallará antes de la PR mergeada — que es el objetivo.
- **Coste CI:** despreciable (mismo `cargo clippy`, solo compila también los targets de test, que ya compila `cargo test`).

## Out of Scope

- `--all-features` en CI (se mantiene en `just lint` como exploración manual).
- Los 4 lints ignorados o `#[allow]` existentes no se revisan aquí.
