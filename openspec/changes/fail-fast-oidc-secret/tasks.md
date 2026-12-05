# Tasks: fail-fast-oidc-secret

## 1. RED — tests que fallan

- [x] 1.1 Baseline antes de tocar nada: `cd backend && cargo test` y `just check` en verde (verificación: ambos comandos salen con código 0; baseline 738 tests).
- [x] 1.2 Añadir en `backend/src/config.rs` los tests `missing_required_oidc_detects_blank_secret`, `missing_required_oidc_detects_whitespace_secret`, `missing_required_oidc_empty_when_all_present`, `missing_required_oidc_lists_all_in_order` y `missing_required_oidc_does_not_normalize` (verificación: `cargo test missing_required_oidc` falla con 4 errores `E0599` por método inexistente).

## 2. GREEN — implementación mínima

- [x] 2.1 Implementar `pub fn missing_required_oidc(&self) -> Vec<&'static str>` en `backend/src/config.rs`, en orden fijo y tratando `None`, `""` y solo espacios como ausentes (verificación: `cargo test missing_required_oidc` en verde).
- [x] 2.2 En `backend/src/main.rs`, sustituir el gate `is_none()` por el helper, justo después de `Config::load()` y **antes** de `init_db`: si la lista no está vacía, `tracing::error!` nombrando las variables y `std::process::exit(1)` (verificación: `rg -n "missing_required_oidc|init_db" src/main.rs` muestra el gate antes; `cargo check` sin errores).
- [x] 2.3 `cd backend && cargo test` completo en verde (verificación: 743 passed, 0 failed).
- [x] 2.4 Revisión de auditoría aplicada: test del escenario «no normaliza» y gate movido antes de la BD (verificación: 5 tests `missing_required_oidc*` en verde).

## 3. REFACTOR — limpieza

- [x] 3.1 Revisar el diff: ningún secreto en logs (solo nombres de variables), mensaje claro, sin `unwrap()`/`expect()` nuevos (verificación: `git diff` revisado).
- [x] 3.2 `cd backend && just check` (fmt + clippy `-D warnings`) y `cargo fmt --check` (verificación: sin salida de error).

## 4. Documentación de la feature

- [x] 4.1 `docs/architecture.md`: notas de fail-fast al arranque y del alcance de la validación (valor efectivo; asimetría `read_secret`/env) (verificación: `rg -n "missing_required_oidc|Alcance de la validación" docs/architecture.md`).

## 5. Auditoría, integración y cierre

- [x] 5.1 `@rust-reviewer` sobre el diff (verificación: APROBADO sin bloqueantes; 2 recomendaciones aplicadas).
- [ ] 5.2 PR `feature/fail-fast-oidc-secret` → `development` con commit gitmoji y cierre del issue #260 (verificación: PR mergeado e issue cerrado).
- [ ] 5.3 Tras merge: `openspec archive fail-fast-oidc-secret` y limpieza del directorio del change.
