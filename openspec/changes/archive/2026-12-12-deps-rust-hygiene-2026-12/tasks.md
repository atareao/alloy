# Tasks — deps-rust-hygiene-2026-12

## SDD
- [x] Proposal y delta aprobados; `.approved` creado.

## TDD
- [x] RED: `serde_lockfile_is_not_yanked` y `ecdsa_lockfile_is_not_yanked` fallaron con 1.0.229 / 0.17.0.
- [x] GREEN: `cargo update -p serde -p ecdsa -p chrono` → 1.0.230 / 0.17.1 / 0.4.46.
- [x] REFACTOR: `read_lockfile` + `assert_lockfile_at_least`; `serde_json_lockfile_is_patched` reutiliza ambos.

## Verificación
- [x] `cargo test` (787 + 6), clippy `-D warnings` y fmt limpios.
- [x] `cargo audit` sin yanked; quedan chrono/chrono-tz/unsafe-libyaml (#316/#317).
- [x] Commit → PR #318 → merge → archive → release `v0.36.8` publicada.
