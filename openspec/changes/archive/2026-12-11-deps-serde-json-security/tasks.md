# Tasks — deps-serde-json-security

## SDD
- [x] Proposal y delta de spec aprobados por el usuario.
- [x] `touch openspec/changes/deps-serde-json-security/.approved`.

## TDD
- [x] RED: test `serde_json_lockfile_is_patched`; falló con 1.0.154 como se esperaba.
- [x] GREEN: `cargo update -p serde_json --precise 1.0.157` (solo version+checksum).
- [x] REFACTOR: helpers `lockfile_package_version` y `version_at_least` + unitario.

## Verificación
- [x] `cargo test` 787+4 verdes; clippy y fmt limpios.
- [x] `cargo audit` sin RUSTSEC-2026-0659/0649/0650.
- [x] Docs/spec: delta en `security/dependency-hygiene`.
- [x] Nota de release marcada en `openspec/changes/archive/2026-12-11-jwks-refetch-rate-limit/tasks.md`.
- [x] Commit gitmoji `eee9879` → PR a `develop`.
- [ ] Release `v0.36.7` (PR `develop` → `main`). Pendiente al archivar; se anota en el handoff.
