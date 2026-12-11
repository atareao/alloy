# Tasks — jwks-refetch-rate-limit

## SDD
- [x] Proposal y delta de spec revisados y aprobados por el usuario.
- [x] `touch openspec/changes/jwks-refetch-rate-limit/.approved` tras la aprobación.

## TDD
- [x] RED 1: `concurrent_unknown_kids_share_single_refetch` (N tareas, `hits == 1`).
- [x] RED 2: `unknown_kid_within_throttle_window_does_not_refetch` (2º token ⇒ `hits` sin cambios).
- [x] RED 3: `unknown_kid_after_throttle_window_refetches` (ventana vencida ⇒ resuelve `"new"`). Pasó desde el inicio: guarda anti-sobre-bloqueo.
- [x] RED 4: `ttl_expiry_bypasses_throttle` (caché caducada + ventana activa ⇒ 1 fetch). Pasó desde el inicio: guarda anti-sobre-bloqueo.
- [x] RED 5: `startup_fetch_does_not_arm_throttle` (`fetch_jwks()` directo + kid nuevo ⇒ refetch permitido). Pasó desde el inicio: guarda anti-sobre-bloqueo.
- [x] RED 6 (regresión): los tests existentes siguen verdes sin cambios.
- [x] GREEN: gate `tokio::sync::Mutex` con double-check + registro de último refresco desde `validate_token` + `with_limits(ttl, min_refetch_interval)` (defecto 5 s).
- [x] REFACTOR: `decide_refresh` puro y testeable; zero allocs en el camino caliente si es posible.

## Verificación
- [x] `cd backend && cargo test` verde (787 passed, 0 failed).
- [x] `cd backend && cargo clippy --all-targets -- -D warnings` y `cargo fmt -- --check` limpios.
- [x] Auditoría `@rust-reviewer`: APROBADO; aplicadas la unificación de la decisión bajo el gate, `pub const` y nota en `needs_refresh`.
- [x] Docs: `docs/jwks-key-rotation.md` (ventana, trade-off, tabla de tests).
- [ ] Commit gitmoji en `feature/jwks-refetch-rate-limit` → PR a `develop` → merge.
- [ ] `openspec archive jwks-refetch-rate-limit --yes` **después** del commit.
- [ ] `plans/PLAN-057.md` → `PLAN-057-ARCHIVED.md`; `HANDOFF.md` actualizado.
- [ ] Release posterior: `release/v0.36.6` con #305, #307 y #308.
