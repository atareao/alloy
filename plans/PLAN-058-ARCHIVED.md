# PLAN-058 — Bump de seguridad de serde_json

- **Issue:** #312
- **Rama:** `feature/serde-json-security-bump` (desde `develop`, base `v0.36.6`)
- **Change OpenSpec:** `openspec/changes/deps-serde-json-security/`
- **Fecha:** 2026-12-11

## Objetivo

Eliminar las 3 vulnerabilidades de `serde_json` 1.0.154 que reporta
`cargo audit` (RUSTSEC-2026-0659, -0649 y -0650, esta última desborde de pila
al parsear `Value` no confiable → DoS), subiendo la versión resuelta a
`>= 1.0.157` sin cambios de API ni de manifiesto.

## Estado de partida

- `backend/Cargo.toml`: `serde_json = "1"` (rango abierto).
- `backend/Cargo.lock`: resuelve `serde_json 1.0.154`.
- `cargo audit`: 3 vulnerabilities + 7 warnings allowed (chrono, chrono-tz,
  unsafe-libyaml unmaintained; serde/serde_core/serde_derive yanked).
- `backend/tests/dependency_hygiene.rs` ya contiene helpers para leer
  `Cargo.toml` y `Cargo.lock` (migración `serde_yaml_ng`).

## Alcance

### 1. SDD
- Change `deps-serde-json-security` (proposal + delta + tasks) → aprobación → `.approved`.

### 2. TDD — RED
- Test en `backend/tests/dependency_hygiene.rs`:
  `serde_json_lockfile_is_patched`.
  - Leer `Cargo.lock`, localizar el bloque `[[package]] name = "serde_json"`,
    parsear `version`.
  - Assert: comparación semántica de versión `>= 1.0.157` (helper
    `version_at_least(actual, minimum)` comparando componentes numéricos).
  - Con 1.0.154 debe **fallar**.

### 3. TDD — GREEN
- `cd backend && cargo update -p serde_json` y verificar la versión resuelta
  (`rg -A1 'name = "serde_json"' Cargo.lock`).
- Si `cargo update` no sube por debajo de 1.0.157, usar
  `--precise 1.0.157` (o la última publicada).

### 4. REFACTOR
- Reutilizar `read_manifest`/helpers de lockfile existentes; extraer
  `lockfile_version(name)` si simplifica.

### 5. Verificación
- `cargo test` (787+1), `cargo clippy --all-targets -- -D warnings`,
  `cargo fmt -- --check`.
- `cargo audit`: sin RUSTSEC-2026-0659/0649/0650 (los warnings unmaintained
  pueden seguir; documentarlo).
- `./scripts/check-version-sync.sh .` sigue en verde (0.36.6).

### 6. Cierre
- Marcar el ítem de release en
  `openspec/changes/archive/2026-12-11-jwks-refetch-rate-limit/tasks.md`.
- Commit gitmoji `⬆️ deps(backend): subir serde_json a >=1.0.157 (RUSTSEC)`.
- PR a `develop` → merge → `openspec archive deps-serde-json-security --yes`
  (después del commit) → plan renombrado `PLAN-058-ARCHIVED.md` → `HANDOFF.md`.
- Release `v0.36.7`: PR `develop` → `main`; CI hace bump/tag/release y
  sincroniza `develop`.

## Riesgos

- `serde_json` 1.x es compatible; el riesgo es una regresión semántica en
  parsing de webhooks/Docker. La suite completa lo cubre.
- No actualizar `chrono`/`chrono-tz`/`unsafe-libyaml` en este plan (avisos de
  mantenimiento, no vulnerabilidades): cambio aparte.
- Los warnings "yanked" de `serde` 1.0.229: valorar `cargo update -p serde`
  solo si no arrastra cambios; no es objetivo de este plan.
