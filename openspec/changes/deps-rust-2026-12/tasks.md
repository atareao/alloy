# Tasks — deps-rust-2026-12

## Phase 0 — Baseline (caracterización ya existente)
- [x] 54 tests de `updates/compose_configs.rs` cubren configs inline (content, mode, uid/gid, string|mapping).
- [x] 11 tests de `config.rs` cubren carga de `config.yaml`.
- [x] `cargo test` verde sobre `serde_yaml` 0.9 (751 passed / 16 ignored).

## Phase 2 — TDD
- [x] RED: `backend/tests/dependency_hygiene.rs` (`yaml_dependency_is_serde_yaml_ng` rojo, `yaml_semantics_are_preserved` verde como caracterización).
- [x] GREEN: `backend/Cargo.toml` → `serde_yaml = { package = "serde_yaml_ng", version = "0.10" }`; `cargo update -p serde_yaml` (Removing serde_yaml v0.9.34+deprecated / Adding serde_yaml_ng v0.10.0); suite verde.
- [x] REFACTOR: `just check` limpio (fmt + clippy `-D warnings`).
- [x] Verificar `cargo tree -p serde_yaml_ng` (0.10.0) y ausencia de `name = "serde_yaml"` en `Cargo.lock`.
- [x] `docs/reference.md` (tabla de dependencias al día) y `docs/compose-inline-configs.md` (alias `serde_yaml_ng`).
- [x] Revisión `@rust-reviewer` sobre el diff de la rama (bollard 0.22 + refresh completo). Hallazgos MAJOR/MINOR aplicados:
  - [x] bollard: test `recreate_container_preserves_create_body` (spec-copy del inspect sin pérdidas).
  - [x] bollard: enums de estado cerrados → `tracing::warn!` en vez de `unwrap_or_default()` silencioso en listados.
  - [x] bollard: comentarios de la semántica 304 (`AlreadyStarted`/`AlreadyStopped`).
  - [x] `Dockerfile` sin openssl + job `docker-build` (musl) en CI para el cambio de TLS a rustls/aws-lc-rs.
  - [x] `rust-version = "1.85"` en `backend/Cargo.toml`.
  - [x] `dependency_hygiene.rs` endurecido (solo sección `[dependencies]`; lock tolera transitivas).
  - [x] `PLAN.md` restaurado (nunca sobreescribir un plan versionado); detalle bollard movido a `plans/PLAN-046.md`.
- [ ] Commits gitmoji (`🔧 chore(deps): …`) y PR a `develop` (este repo usa `develop`, no `development`).
- [ ] Archivar change con `openspec archive deps-rust-2026-12 --yes`.
