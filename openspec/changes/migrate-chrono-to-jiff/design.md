# Design

## Context

Ver `proposal.md` — Why. Estado actual relevante:

- `backend/src/timezone.rs` (API central): `OnceLock<chrono_tz::Tz>`, `now() -> DateTime<FixedOffset>`,
  `timezone_abbr()`, `now_formatted()`, `now_time_formatted()`, `next_cron_time()`, `is_valid_cron()`.
- `cron` 0.17 se usa en `timezone.rs` (`Schedule::upcoming`) y en el matching de `scheduler.rs`
  (`Timelike`, tests con `chrono::{Local, TimeZone}`).
- `cron` 0.17 depende **incondicionalmente** de `chrono ~0.4` (features `clock`); por tanto
  migrar solo nuestro código deja `chrono` en el árbol y el advisory persiste.
- Otros usos directos: `auth.rs` (`Utc`, `Duration`), `notifications.rs` (`Utc::now().to_rfc3339()`),
  `admin.rs` (`Local::now().format("%Y-%m-%dT%H:%M:%S")`), `main.rs` (test `Utc`),
  `updates/common.rs` (`Local`).

## Goals / Non-Goals

**Goals:**
- Eliminar `chrono` y `chrono-tz` del árbol de dependencias (directo y transitivo).
- Preservar exactamente los formatos y la semántica observable (API/UI/notificaciones/DST).

**Non-Goals:**
- No cambiar la API HTTP, el esquema de configuración ni la UI.
- No tocar `serde_yaml_ng` → `serde-saphyr` (issue #317, cambio separado).

## Decisions

### Decisión 1: `jiff` como sustituto de fecha/hora
`jiff` 1.1 (tzdb incorporada, sin `chrono`) reemplaza a `chrono` + `chrono-tz`.
*Alternativas:* `time` + `time-tz` (menos ergonomía para zonas IANA y DST; recomendación oficial
de los advisories cita `jiff` primero). Se elige `jiff`.

Mapeo de API:
- `chrono_tz::Tz` → `jiff::tz::TimeZone`; `Tz` parse (`str::parse`) → `TimeZone::get(name) -> Result`.
- `chrono_tz::UTC` → `TimeZone::UTC`.
- `Utc::now()` → `jiff::Timestamp::now()` / `Zoned::now()`.
- `now() -> DateTime<FixedOffset>` (hoy string-formatable) → devolver `String` ISO ya formateado
  o `jiff::Zoned`; se prioriza `String` en la frontera pública para no exponer tipos de librería
  fuera del módulo (reduce churn en call-sites).
- `format("%Y-%m-%dT%H:%M:%S%:z")` → `jiff::fmt::strtime` (`%Y-%m-%dT%H:%M:%S%:z` compatible) o
  `Zoned` + `strftime`-style. Verificar `%:z` (offset con dos puntos).
- `format("%Z")` (abreviatura) → `Zoned::strftime("%Z")` (jiff soporta abreviatura de zona).
- `chrono::Duration` (solo en tests de `auth.rs`) → `jiff::Span` / segundos.
- `Utc::now().to_rfc3339()` (notifications) → `Timestamp::now().to_string()` (RFC 3339 compatible).
- `Local::now().format("%Y-%m-%dT%H:%M:%S")` (admin) → `Zoned::now()` con la zona configurada y
  el mismo patrón (sin offset, para preservar el formato exacto del export).

### Decisión 2: `croner` 5 (feature `jiff`) en lugar de `cron`
`croner = { version = "5", default-features = false, features = ["std", "jiff"] }` no arrastra
`chrono`. `cron` 0.17 sí lo arrastra incondicionalmente.
*Alternativas:* mantener `cron` y aceptar el advisory (no cumple el criterio del issue);
`jiff-cron` 0.3 (más joven, menos cobertura). Se elige `croner`.

- `next_cron_time`: `croner::Cron::new(expr).find_next(now_zoned)` sobre `jiff::Zoned` en la zona
  configurada; formatear igual.
- `is_valid_cron`: validación de 5 campos se conserva a nivel de módulo (conteo de campos) antes
  de delegar el parseo en `croner::Cron::new(...).is_ok()`.
- Tests de `scheduler.rs`: sustituir `chrono::{Local, TimeZone}` por `jiff` (`civil::date().at(...).in_tz(...)`).

### Decisión 3: Frontera pública en `String`
`timezone::now()` hoy devuelve un tipo `chrono` que en la práctica siempre se formatea. Pasar a
`String` (ISO con offset) o a un tipo propio evita filtrar `jiff` por todo el código y concentra
el cambio en `timezone.rs`.

## Risks / Trade-offs

- **[`%:z` y `%Z` no idénticos entre chrono y jiff]** → tests de contrato en `timezone.rs`
  (regex del formato, abreviatura exacta) antes de tocar call-sites; ajustar el patrón de jiff si difiere.
- **[`croner` cambia la semántica de "próxima ocurrencia" en bordes DST]** → tests DST explícitos
  (zona con transición) comparando offset antes/después.
- **[`jiff` 1.x es reciente]** → pin a `1.1` con `Cargo.lock`; `cargo audit` sin advisories.
- **[Churn de tipos en `scheduler.rs`]** → limitado: el scheduler consume `timezone::now*()` como
  string hoy; los tests son los que más cambian.

## Migration Plan

1. RED: tests de contrato de `timezone.rs`/scheduler sobre comportamiento actual (baseline).
2. GREEN: alta de `jiff`/`croner`, reescritura de `timezone.rs`, adaptación de call-sites.
3. REFACTOR: `just check` limpio, `cargo audit` sin los dos advisories.
4. Rollback: revert del commit (cambio contenido en `Cargo.*` + 7 ficheros).

## Open Questions

- Ninguna que afecte a specs/approach/tasks. El patrón exacto de `%Z`/`%:z` se confirma en RED.
