# Migración chrono/chrono-tz/cron a jiff/croner

## Qué es

Migración de las dependencias de fecha/hora del backend de `chrono` + `chrono-tz` +
`cron` a `jiff` + `croner`, para eliminar las alertas de seguridad/mantenimiento:

- **RUSTSEC-2026-0543** (`chrono`, unmaintained).
- **RUSTSEC-2026-0555** (`chrono-tz`, unmaintained).

Cierra el [issue #316](https://github.com/atareao/alloy/issues/316).

## Ficheros implicados

- `backend/Cargo.toml` — dependencias: se retiran `chrono`, `chrono-tz`, `cron`; se
  añaden `jiff` y `croner`.
- `backend/Cargo.lock` — deja de contener `chrono`/`chrono-tz`/`cron`.
- `backend/src/timezone.rs` — API central de zona horaria y cron (migrada a `jiff`/`croner`).
- `backend/src/workers/scheduler.rs` — matching del cron de update-check (usa `timezone::now_zoned()`).
- `backend/src/auth.rs` — fechas JWT (`jiff::Timestamp` + `jiff::Span`).
- `backend/src/notifications.rs` — timestamps RFC3339 (`jiff::Timestamp::now().to_string()`).
- `backend/src/admin.rs` — exportación de config (`now_local_formatted()`), reutiliza `timezone::next_cron_time`.
- `backend/src/updates/common.rs` — hora de notificación en hora local (`jiff::ZonedDateTime`).
- `backend/src/main.rs` — tests ajustados a `jiff`.
- `openspec/changes/migrate-chrono-to-jiff/` — propuesta, specs delta, design y tasks.

## Cómo funciona

- `timezone.rs` mantiene una API pública que devuelve `String` formateados (no filtra
  tipos de `jiff` fuera del módulo). Guarda el nombre IANA en un `OnceLock<String>` y
  resuelve la zona bajo demanda con `jiff::tz::TimeZone::get`.
- `init(tz_str)` valida la zona una sola vez y cachea el `jiff::tz::TimeZone` ya
  resuelto en un `OnceLock` (`get_tz()` no re-parsea en cada `now_*`): cadena vacía →
  UTC (sin warning); zona no vacía inválida → `tracing::warn!` con el valor y el error y
  fallback a UTC (sin panic); zona válida → se usa tal cual.
- `now_zoned()` devuelve el `ZonedDateTime` actual en la zona configurada; el resto de
  helpers (`now`/`now_formatted`, `now_local_formatted`, `now_time_formatted`,
  `timezone_abbr`, `next_cron_time`) se apoyan en él.
- Formatos preservados (sin cambios observables):
  - `now_formatted()` / `next_cron_time()`: `YYYY-MM-DDTHH:MM:SS±HH:MM` (offset con `:`).
  - `now_local_formatted()` (export admin): `YYYY-MM-DDTHH:%M:%S` (sin offset).
  - `now_time_formatted()`: `HH:MM:%S`.
  - Notificaciones webhook/Valet: RFC3339 vía `Timestamp::now().to_string()`.
- Cron: expresiones canónicas de **5 campos** (`min hour dom month dow`). Se valida el
  conteo de campos y se parsea con `croner` prefijando `0 ` (segundos), igual que antes.
  `next_cron_time` calcula la próxima ocurrencia en la zona configurada.
- Semántica DOM∧DOW: `cron` 0.17 aplicaba **AND** cuando día-del-mes y día-de-semana
  están ambos restringidos; el parser por defecto de `croner` aplica **OR**. Todo el
  parseo de cron de la app ( `next_cron_time`, `is_valid_cron` y el matching del
  scheduler) pasa por un único helper (`timezone::parse_cron`) que construye
  `CronParser::builder().dom_and_dow(true)`, preservando el AND previo (p. ej.
  `0 6 13 * 1` solo coincide si la fecha es a la vez día 13 y lunes).
- Scheduler ante cron inválido: si la expresión no parsea, el worker registra
  `tracing::warn!("update_check: cron inválido '<expr>': <error>")` y **no ejecuta**
  ese ciclo (semántica original con `cron` 0.17). Sin patrones por defecto que
  disparen cada minuto.
- `admin` `exported_at`: antes de la migración usaba la hora local del host
  (`chrono::Local`); ahora usa la zona configurada `TIMEZONE` vía
  `now_local_formatted()`, con el **mismo formato** `YYYY-MM-DDTHH:MM:SS` (sin
  offset). El cambio observable es solo la zona de referencia (explícita y
  determinista en vez de la del host).

## Decisión jiff/croner (y por qué se elimina `cron`)

- Se elige **`jiff` 1.1** (tzdb incorporada, soporte IANA/DST, API de `Zoned`/`Span`/
  `Timestamp`) frente a `time`+`time-tz` por ergonomía y por ser la recomendación de los
  advisories.
- Se elige **`croner` 5** con feature `jiff` frente a `cron` 0.17 porque `cron` 0.17
  depende **incondicionalmente** de `chrono ~0.4`: mantener `cron` dejaría `chrono` en el
  árbol y no resolvería el advisory. `croner` soporta evaluación sobre `jiff::Zoned`.
- **Nota importante (verificada):** en `croner` 5.0.2 habilitar el feature `std`
  (`features = ["std","jiff"]`) hace que `chrono` vuelva a entrar en `Cargo.lock`
  (aunque el árbol compilado no lo enlace), reintroduciendo RUSTSEC-2026-0543. Por eso
  se declara `croner = { version = "5", default-features = false, features = ["jiff"] }`
  (sin `std`). Verificado con `cargo tree`/`cargo metadata`/`cargo audit`.
- El cálculo de próxima ejecución y el matching del scheduler respetan DST (ver test
  `test_dst_transition_changes_offset_europe_madrid`).

## Verificación

```bash
cd backend && cargo test          # suite completa verde (incluye timezone + scheduler)
cd backend && just check          # fmt + clippy -D warnings limpio
cd backend && cargo audit         # sin RUSTSEC-2026-0543 ni RUSTSEC-2026-0555
rg '^name = "(chrono|chrono-tz|cron)"' backend/Cargo.lock  # vacío
```

## Follow-ups

- No hay follow-ups funcionales. Mantener la restricción de no reactivar el feature
  `std` de `croner` mientras 5.0.2 arrastre `chrono` en el lock; reevaluar en una
  versión futura de `croner` si elimina esa dependencia del lock.
- La migración `serde_yaml_ng` → `serde-saphyr` se sigue por separado (issue #317).
