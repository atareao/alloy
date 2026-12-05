# Tasks: jsonwebtoken-12

## 1. RED — tests que fallan

- [x] 1.1 Baseline antes de tocar nada: `cd backend && cargo test` y `just check` en verde (verificación: ambos comandos salen con código 0; anotar el número de tests).
- [x] 1.2 Sustituir `test_session_token_empty_secret` por `test_empty_secret_key_is_rejected`, que afirma `Err` al construir `EncodingKey::from_secret` y `DecodingKey::from_secret` con secreto vacío (verificación: `cargo test test_empty_secret_key_is_rejected` falla con el código actual, porque en 10.x `from_secret` devuelve `Self` y no compila la aserción).

## 2. GREEN — implementación mínima

- [x] 2.1 `backend/Cargo.toml`: `jsonwebtoken = { version = "12", features = ["rust_crypto"] }`; `cargo update -p jsonwebtoken --precise 12.0.0` (verificación: `cargo tree -i rsa` muestra `rsa v0.10.x` y ningún `rsa v0.9`; `rg -n '"jsonwebtoken"|name = "jsonwebtoken"' backend/Cargo.lock -A2` muestra 12.0.0).
- [x] 2.2 Adaptar los 6 sitios de producción de `backend/src/auth.rs`: login (~196) y refresco deslizante (~595) mapean el `Err` de la clave a `500`; `issue_sse_ticket` (~360) lo propaga con `?`; `auth_me` (~222), `validate_sse_ticket` (~375) y el middleware (~422) lo mapean a `401` (verificación: `cargo check` sin errores y `rg -n "unwrap\(\)|expect\(" backend/src/auth.rs` sin nuevas apariciones en rutas de producción).
- [x] 2.3 Adaptar los call sites de test de `auth.rs` con `.unwrap()`/`.expect(...)` sin cambiar sus expectativas, y hacer pasar `test_empty_secret_key_is_rejected` (verificación: `cargo test` en verde, incluidos los tests de sesión, sliding y tickets SSE).
- [x] 2.4 `cd backend && just check` (fmt + clippy `-D warnings`) (verificación: sin warnings ni reformateos pendientes).

## 3. REFACTOR — limpieza

- [x] 3.1 Revisar el diff completo: ningún `unwrap()`/`expect()` nuevo en rutas de producción, ningún log que incluya el secreto, y `map_err` coherente con el código de estado de cada ruta (verificación: `git diff` revisado y `cargo test` de nuevo en verde).
- [x] 3.2 Ejecutar `cargo clippy --all-targets -- -D warnings` y `cargo fmt --check` (verificación: ambos sin salida de error).

## 4. Documentación de la feature

- [x] 4.1 `docs/reference.md`: actualizar la fila de `jsonwebtoken` de 10 a 12 (y mencionar `rsa 0.10` si la tabla lista transitivas relevantes) (verificación: `rg -n "jsonwebtoken" docs/` sin ninguna referencia a la versión 10).
- [x] 4.2 `AGENTS.md` del proyecto: mantener el quirk de `DEFAULT_PROVIDER.install_default()` y precisar que aplica a `jsonwebtoken` v10+ incluida la 12 (verificación: `rg -n "jsonwebtoken" AGENTS.md` refleja v12).

## 5. Auditoría, integración y cierre

- [x] 5.1 `@rust-reviewer` sobre el diff; corregir los hallazgos bloqueantes y re-ejecutar `cargo test` y `just check` (verificación: informe del reviewer sin bloqueantes y suite en verde).
- [x] 5.2 PR a `develop` con `⬆️ deps(backend): bump jsonwebtoken 10 → 12 (#255)` y `Closes #255` (verificación: CI del PR en verde y merge completado).
- [x] 5.3 Tras la release y el redeploy en co1, smoke OIDC real: login → callback → cookie `session` → `GET /api/auth/me` 200 → `GET /api/auth/sse-token` 200 → `/api/stream?token=` conecta → logout (verificación: sesión válida en navegador contra el despliegue).
- [x] 5.4 Confirmar el cierre de Dependabot #79 con `gh api repos/atareao/alloy/dependabot/alerts --jq '.[] | select(.number==79) | .state'` (verificación: estado `fixed` o `dismissed`).
- [x] 5.5 `openspec archive jsonwebtoken-12 --yes`; si queda el directorio del change, eliminarlo; renombrar `plans/PLAN-042.md` a `plans/PLAN-042-ARCHIVED.md` (verificación: no existe `openspec/changes/jsonwebtoken-12/` ni `plans/PLAN-042.md`).
