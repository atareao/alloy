# Tasks — Issue #225

## TDD (RED → GREEN → REFACTOR)

### RED — escribir pruebas fallidas ✅
- [x] S3: `test_digest_semaphore_limit_8_allows_10_concurrent` — verifica `available_permits() >= 8` + adquirir 8 permisos. **Falla en RED**: límite actual = 4.
- [x] S4: `test_fetch_token_retry_on_429` — mock axum: 429, 429 → 200 `{"token":"retried-token"}`. **Falla en RED**: `token status: 429` sin reintentos.
- [x] S5: `test_check_remote_digest_timeout_handled` — resolución colgada (semáforo agotado) → Err timeout 30s. **Falla en RED**: se cuelga >35s.
- [x] S5b: `test_check_remote_digest_global_timeout` — igual vía `check_remote_digest_with_docker`. **Falla en RED**: se cuelga >35s.

Resultado CLI: `cargo test --bin alloy updates::digest::tests::` → **33 passed; 4 failed** (RED correcto). `cargo fmt --check` limpio; `cargo clippy --all-targets -- -D warnings` limpio.

> ⚠️ Nota para GREEN: el `tokio::time::timeout(30s)` DEBE envolver **todo** `check_remote_digest_impl` (incluido el `acquire()` del semáforo), no solo las peticiones HTTP. Los tests 3 y 4 simulan "registry colgado" agotando el semáforo global.

### GREEN — implementación mínima (en curso)
- [x] Aumentar `digest_semaphore` a 8 en `digest.rs` (`DIGEST_SEMAPHORE_LIMIT = 8`).
- [x] Envolver `check_remote_digest_impl` con `tokio::time::timeout(30s)` → cuerpo movido a `check_remote_digest_inner`; timeout cubre `acquire()`.
- [x] Reintentos con backoff + jitter en `fetch_token` (max 5: 2/4/8/16/32s + jitter; solo 429 y errores de envío).
- [ ] (Diferido) Campo `digest_semaphore_limit` en `Settings` — no requerido por los tests; requiere plumbing DB. TODO.
- [ ] (Diferido) Persistencia en DB del límite — ligado al campo anterior.

GREEN verificado: `cargo test --bin alloy` → **662 passed, 0 failed, 14 ignored**; fmt y clippy limpios.

### REFACTOR — limpiar
- [x] Formato, tipos, estructura (sin cambios extra necesarios).
- [x] Clippy (`cargo clippy --all-targets -- -D warnings`) sin warnings.
- [ ] Auditar con @rust-reviewer. Re-run tests.

### ARCHIVE
- [ ] `openspec archive issue-225 --yes` → elimina dir.


## Review fixes (ronda 2 — @rust-reviewer)

### MAJOR 3 — Cause raíz real: el stall ocurre ANTES del bucle de digests
El síntoma "0 / 0" implica que no se ha emitido ningún `update-progress`; el primer evento se emite SOLO tras `fetch_containers` + `list_containers` + lecturas DB (handlers.rs:1285-1415). Si `fetch_containers` (Bollard `list_containers` con `size: true`) se cuelga, la UI queda en 0/0 sin logs de `check_and_apply_all`.
- [x] Envolver `fetch_containers` y `list_containers` en `tokio::time::timeout` en `check_and_apply_all`.
- [x] Emitir un `update_progress(total, 0, ...)` inicial EN CUANTO se conozca `total` (antes del bucle) para que la UI muestre `0/N` y un stall sea atribuible.
- [x] Evaluar el coste de `size: true` en `fetch_containers`: si es la causa, listar sin tamaño en el path `check` (o timeout dedicado). Documentar.

### MAJOR 1 — Budget de reintentos (62s) > timeout global (30s)
`TOKEN_MAX_RETRIES` 2/4/8/16/32 = 62s de sleeps dentro de 30s → reintentos 4-5 muertos y 429 persistente se enmascara como "timeout".
- [x] Reducir `TOKEN_MAX_RETRIES` a 3 (2+4+8 = 14s) para que quepa en el deadline, o hacer el retry deadline-aware. Actualizar tests.

### MAJOR 2 — Tests de timeout suman ~60s de wall-clock
- [x] Usar `#[tokio::test(start_paused = true)]` (o inyectar un timeout corto) para que los tests de timeout sean sub-segundo. Verificar auto-advance en `Semaphore::acquire`; si no, `tokio::time::advance`.

### MINOR
- [x] `Mutex::lock().unwrap()` en `fetch_token` (digest.rs:620,712) → `unwrap_or_else(|e| e.into_inner())` para no propagar veneno.
- [x] Test del semáforo: simplificar a aserción sobre `available_permits()`/`DIGEST_SEMAPHORE_LIMIT`; quitar loop redundante y renombrar.
- [x] Extraer `const DIGEST_TIMEOUT` + `const DIGEST_TIMEOUT_MSG` y reutilizar en tests.
- [x] Revisar justificación del límite 4→8 (los loops son secuenciales); corregir comentario o revertir a 4.

### Verificación final ronda 2
- [x] `cargo test --bin alloy` verde (662+), timeout tests sub-segundo.
- [x] `cargo clippy --all-targets -- -D warnings` y `cargo fmt --check` limpios.
- [ ] Re-review @rust-reviewer.
