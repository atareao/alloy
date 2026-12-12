# PLAN-059 — Higiene de dependencias: yanked + chrono

- **Issue:** #315
- **Rama:** `feature/deps-rust-hygiene-2026-12`
- **Change OpenSpec:** `openspec/changes/deps-rust-hygiene-2026-12/`
- **Fecha:** 2026-12-12

## Objetivo

Quitar del `Cargo.lock` las versiones **yanked** (`serde` 1.0.229, `ecdsa`
0.17.0) y subir `chrono` a 0.4.46. Los advisories de `chrono`/`chrono-tz` son
`unmaintained` en todas las versiones: no se resuelven aquí (issue #316,
migración a `jiff`).

## Estado de partida

- `serde`/`serde_core`/`serde_derive` 1.0.229 (yanked) → 1.0.230 disponible.
- `ecdsa` 0.17.0 (yanked) vía `jsonwebtoken` → `p256`/`p384` → 0.17.1.
- `chrono` 0.4.45 → 0.4.46; `chrono-tz` 0.10.4 ya es la última.
- `unsafe-libyaml` 0.2.11 vía `serde_yaml_ng` 0.10 (issue #317).
- Helpers de lockfile ya existen en `backend/tests/dependency_hygiene.rs`.

## Pasos

1. SDD: proposal + delta + tasks (hecho) → aprobación → `.approved`.
2. RED: tests `serde_lockfile_is_not_yanked` (`>= 1.0.230`) y
   `ecdsa_lockfile_is_not_yanked` (`>= 0.17.1`) con
   `lockfile_package_version`/`version_at_least`; deben fallar.
3. GREEN: `cd backend && cargo update -p serde -p ecdsa -p chrono`; revisar
   `git diff backend/Cargo.lock` (solo esos paquetes y sus checksums).
4. REFACTOR: helper `assert_lockfile_at_least(lock, crate, min)` si reduce
   duplicación.
5. Verificación: `cargo test`, `clippy --all-targets -- -D warnings`,
   `fmt -- --check`, `cargo audit` (solo deben quedar chrono, chrono-tz y
   unsafe-libyaml, los tres `unmaintained`).
6. Cierre: commit gitmoji → PR a `develop` → merge → `openspec archive` (tras
   el commit) → `PLAN-059-ARCHIVED.md` → `HANDOFF.md`.
7. Release `v0.36.8`: PR `develop` → `main` (release automática).

## Riesgos

- `ecdsa` 0.17.1 es patch; p256/p384 0.14 lo aceptan. Si el resolver no sube,
  `cargo update -p ecdsa --precise 0.17.1`.
- `chrono` 0.4.46 es patch: sin cambios de API esperados.
- Los warnings de `unmaintained` seguirán: no son regresión, están cubiertos
  por #316/#317.