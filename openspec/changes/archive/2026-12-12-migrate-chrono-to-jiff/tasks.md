# Tasks

## 1. Baseline y dependencias

- [x] 1.1 Añadir tests de contrato en `backend/src/timezone.rs` que fijen el comportamiento observable actual (regex ISO `%Y-%m-%dT%H:%M:%S%:z`, abreviatura de zona, `is_valid_cron` de 5 campos, `next_cron_time` válido/None) y verificar que pasan en verde con `cargo test timezone`
- [x] 1.2 Añadir `jiff = "1.1"` y `croner = { version = "5", default-features = false, features = ["jiff"] }` a `backend/Cargo.toml`, retirar `chrono`, `chrono-tz` y `cron`, y verificar que `cargo build` resuelve sin `chrono` en `Cargo.lock` (`rg '^name = "chrono' backend/Cargo.lock` vacío). Nota: se omite el feature `std` de `croner` porque en 5.0.2 arrastra `chrono` al lock.

## 2. Migración de timezone.rs (RED → GREEN)

- [x] 2.1 Reescribir `backend/src/timezone.rs` sobre `jiff` (init/parse IANA con fallback+`warn!`, `now_formatted`, `now_time_formatted`, `timezone_abbr`) y verificar `cargo test timezone` verde con los tests de 1.1 sin cambios de aserción de formato
- [x] 2.2 Sustituir `cron` por `croner` en `next_cron_time`/`is_valid_cron` manteniendo la validación de 5 campos, y verificar los tests de cron de 1.1 verdes
- [x] 2.3 Añadir un test DST que cruce una transición de zona (p. ej. `Europe/Madrid`) y verificar que el offset del resultado cambia tras la transición

## 3. Adaptación de call-sites

- [x] 3.1 Migrar los usos directos en `auth.rs`, `notifications.rs`, `admin.rs`, `main.rs` y `updates/common.rs` a `jiff` preservando el formato exacto de cada salida (RFC3339 en notifications, `%Y-%m-%dT%H:%M:%S` en el export de admin), y verificar con los tests de cada módulo
- [x] 3.2 Adaptar los tests de `workers/scheduler.rs` (`Local`/`TimeZone` → `jiff`) y verificar `cargo test scheduler` verde

## 4. Documentación

- [x] 4.1 Escribir `docs/migracion-chrono-jiff.md` (qué es, ficheros implicados, cómo funciona, decisión jiff/croner, follow-ups) y verificar que el fichero existe y enlaza al issue #316

## 5. Verificación integrada

- [x] 5.1 Ejecutar `cd backend && cargo test` (suite completa) y `just check` (fmt+clippy `-D warnings`) y verificar todo verde
- [x] 5.2 Ejecutar `cargo audit` y verificar ausencia de RUSTSEC-2026-0543 y RUSTSEC-2026-0555
- [x] 5.3 Verificar `Cargo.lock` sin entradas `chrono`/`chrono-tz` y sin cambios de formato observable en API/notificaciones

## 6. Correcciones post-review (@rust-reviewer, hallazgos mayores)

- [x] 6.1 Restaurar semántica de cron inválido en `workers/scheduler.rs`: warn + `continue` (no ejecutar), sin fallback a `* * * *` ni `unwrap()`
- [x] 6.2 Forzar DOM∧DOW (AND) en el parseo de cron (`CronParser::builder().dom_and_dow(true)`) en los 3 sitios: `timezone::parse_cron` (usado por `next_cron_time`/`is_valid_cron`) y `scheduler.rs` (worker + helper de tests)
- [x] 6.3 Añadir tests de caracterización DOM∧DOW `0 6 13 * 1`: día-13-no-lunes NO, lunes-no-13 NO, día-13-y-lunes SÍ (en `timezone.rs` y `scheduler.rs`)
- [x] 6.4 Añadir test de zona inválida no vacía (`init("Not/AZone")` + `resolve_tz`) con fallback observable a UTC (`+00:00`) y captura de `tracing::warn!`
- [x] 6.5 Cachear la zona validada en `OnceLock<jiff::tz::TimeZone>` (init resuelve una vez; `get_tz()` no re-parsea)
- [x] 6.6 Documentar en `docs/migracion-chrono-jiff.md` que `admin` `exported_at` usa `TIMEZONE` (`now_local_formatted`) y el AND DOM∧DOW / semántica de cron inválido
