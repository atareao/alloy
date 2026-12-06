# Proposal: deps-rust-2026-12

**Issue:** [#269 — chore(deps): actualización integral de dependencias Rust/Node (dic 2026) + migración serde_yaml](https://github.com/atareao/alloy/issues/269)
**Fecha:** 2026-12-06
**Estado:** propuesto (pendiente de aprobación)

## Why

`serde_yaml` 0.9.34 está **deprecado upstream** (dtolnay la archivó: "use serde_yaml_ng or serde_yml"). Sigue en `backend/Cargo.toml:22` y es la única dependencia del backend sin mantenimiento; el resto del refresh de dependencias (PLAN-046) ya está aplicado en la rama `feature/deps-rust-2026-12` y verificado (751 tests, `just check` limpio, `@rust-reviewer` sin regresiones).

Además el working tree de la rama quedó sin change proposal (violación del guard `openspec/validate-workflow.sh`); este change formaliza el refresh completo y cubre la migración pendiente.

## What Changes

1. **Fork mantenido, import-compatible**: sustituir la dependencia por `serde_yaml_ng` 0.10 usando **rename de Cargo** — `serde_yaml = { package = "serde_yaml_ng", version = "0.10" }` — de modo que las ~30 referencias a `serde_yaml::{Value, Mapping, Number, from_str}` en `backend/src/config.rs` y `backend/src/updates/compose_configs.rs` **no cambian**. `serde_yaml_ng` 0.10 es un fork directo del árbol 0.9.34 de dtolnay sin el aviso de deprecación: API y mensajes de error idénticos → riesgo de regresión mínimo.
2. **Sin cambio de semántica**: parseo de `configs:` inline de compose (`content:`, `mode` octal, `uid`/`gid` string|número) y de `config.yaml` (`port`, etc.) MUST producir los mismos valores y los mismos errores `ComposeConfigsError::Parse` que hoy.
3. **Refresh de dependencias ya aplicado** (backend: tokio, bollard 0.22, reqwest 0.13, rusqlite 0.43, tower-http 0.7, cron 0.17…; frontend: antd 6.7.2, vite 8.4.1, vitest 5.1.2, oxlint 1.96.0) queda cubierto por este change y documentado en `plans/PLAN-046.md`.

## Impact

- **Specs afectados:** nuevo capability `backend/dependencies`.
- **Código afectado:**
  - `backend/Cargo.toml` — 1 línea (dep + rename). Sin cambios en `backend/src/**` por la parte YAML (el cambio de bollard 0.22, incluido en este mismo refresh, sí toca `backend/src/**`; ver `plans/PLAN-046.md`).
  - `backend/Cargo.lock` — resolución de `serde_yaml_ng`.
  - `docs/reference.md` — fila de dependencias (nombre del crate mantenido) y nota en `docs/compose-inline-configs.md`.
- **Riesgos:** `serde_yaml_ng` 0.10 no ha recibido release desde 2024-05 (fork congelado del 0.9.34 estable, ~20 M descargas recientes). Alternativa `serde_yml` 0.0.13 tiene mantenimiento activo pero versionado `0.0.x` y calidad discutida; se elige `serde_yaml_ng` por compatibilidad exacta. Criterio de rollback: revertir la línea de `Cargo.toml`.

## Out of Scope

- `cookie` 0.18.3 → 0.19.0-rc.0 (rompe `Display` de `Cookie`; esperar estable).
- `@types/node` 24 → 26 (requiere runtime Node 26; `engines: ^24.15`).
