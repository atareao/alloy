# PLAN-043 — Fail-fast si OIDC_CLIENT_SECRET está vacío

**Issue:** #260
**Change OpenSpec:** `openspec/changes/fail-fast-oidc-secret/`
**Rama:** `feature/fail-fast-oidc-secret` (desde `development`)

## Objetivo

Abortar el arranque con un mensaje explícito cuando `OIDC_CLIENT_SECRET` (o cualquiera de los cuatro ajustes OIDC obligatorios) esté ausente **o vacío/solo espacios**, en lugar de arrancar y fallar en cerrado en cada request.

## Alcance

- `backend/src/config.rs`: helper testeable `Config::missing_required_oidc(&self) -> Vec<&'static str>`.
- `backend/src/main.rs`: el gate de arranque usa el helper y nombra las variables que faltan.
- Tests unitarios del helper en `config.rs`.
- `docs/architecture.md`: nota de validación de arranque.

## Fuera de alcance

- Longitud mínima o allowlist del secreto.
- Cambios en flujo OIDC, firma/validación de sesión, API o frontend.

## Fases

1. **SDD:** change `fail-fast-oidc-secret` (proposal + delta `auth/startup-config` + tasks) → aprobación del usuario.
2. **TDD RED:** baseline verde (`cargo test`, `just check`); tests del helper que no compilan/fallan.
3. **TDD GREEN:** helper + uso en `main.rs`; `cargo test` en verde.
4. **REFACTOR:** `just check` (fmt + clippy `-D warnings`), revisión del diff, sin secretos en logs.
5. **Docs:** `docs/architecture.md`.
6. **Auditoría y cierre:** `@rust-reviewer`, PR a `development`, release según gitflow, issue #260 cerrado.

## Verificación final

- [ ] Con `OIDC_CLIENT_SECRET=""` el arranque aborta con código 1 y mensaje que nombra `OIDC_CLIENT_SECRET`.
- [ ] Con los cuatro ajustes presentes y no vacíos el arranque sigue igual que hoy.
- [ ] `cd backend && cargo test` y `just check` en verde.
- [ ] `docs/architecture.md` actualizado.
