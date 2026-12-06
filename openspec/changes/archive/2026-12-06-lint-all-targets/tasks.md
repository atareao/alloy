# Tasks — lint-all-targets

- [x] RED: cambiar el gate a `--all-targets` (`.justfile` + CI) y comprobar que falla con `err_expect` en `auth.rs:2292`.
- [x] GREEN: `.err().expect(...)` → `.expect_err(...)`; `just check` y `cargo clippy --all-targets --locked -- -D warnings` en verde.
- [x] Verificar `cargo test` (752 unit + 2 integración) sin cambios de comportamiento.
- [x] Commits gitmoji (`👷 ci(clippy): …` + `✅ test(auth): …` o un único `👷 ci`), PR a `develop`.
- [ ] Archivar change con `openspec archive lint-all-targets --yes`.
