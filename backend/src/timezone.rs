//! Módulo de timezone migrado de chrono/chrono-tz/cron a jiff/croner.
//! API pública que devuelve Strings formateados para evitar filtrar tipos jiff.

use std::sync::OnceLock;

// Configurable timezone, cacheada ya validada en un OnceLock: `init()` la
// resuelve una sola vez, así `get_tz()` nunca re-parsea `TimeZone::get(name)`.
static RESOLVED_TZ: OnceLock<jiff::tz::TimeZone> = OnceLock::new();

/// Valida `tz_str` y devuelve la zona a usar: vacía → UTC sin warning; zona
/// IANA válida → ella misma; zona no vacía inválida → `tracing::warn!` con el
/// valor y el error, y UTC como fallback. Nunca paniquea. Es el camino de
/// validación que usa [`init`], expuesto aparte para poder testearlo sin
/// depender de la inicialización global (un `OnceLock` no se re-inicializa).
fn resolve_tz(tz_str: &str) -> jiff::tz::TimeZone {
    if tz_str.is_empty() {
        return jiff::tz::TimeZone::UTC;
    }
    match jiff::tz::TimeZone::get(tz_str) {
        Ok(tz) => tz,
        Err(e) => {
            tracing::warn!(
                "timezone: zona inválida '{}': {}; se usa UTC como fallback",
                tz_str,
                e
            );
            jiff::tz::TimeZone::UTC
        }
    }
}

/// Initialize the configured timezone. Call once at startup.
/// Accepts IANA timezone names like "Europe/Madrid", "America/New_York", etc.
/// Defaults to UTC if not called or if the string is empty.
/// An invalid non-empty zone logs a warning and falls back to UTC.
pub fn init(tz_str: &str) {
    let _ = RESOLVED_TZ.set(resolve_tz(tz_str));
}

/// Returns the configured timezone as a jiff::tz::TimeZone (cached by `init`).
/// Falls back to UTC if `init` was never called; never re-parses.
fn get_tz() -> jiff::tz::TimeZone {
    RESOLVED_TZ
        .get()
        .cloned()
        .unwrap_or(jiff::tz::TimeZone::UTC)
}

/// Returns the current time as a `ZonedDateTime` in the configured timezone.
/// Falls back to UTC if the timezone hasn't been initialized.
pub fn now_zoned() -> jiff::ZonedDateTime {
    jiff::ZonedDateTime::now().with_time_zone(get_tz())
}

/// Returns the current time as an ISO string with offset in the configured timezone.
/// Falls back to UTC if the timezone hasn't been initialized.
/// Format: YYYY-MM-DDTHH:MM:SS±HH:MM
pub fn now() -> String {
    now_zoned().strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// Returns the timezone abbreviation (e.g., "CEST", "UTC", "EST") for the configured zone.
pub fn timezone_abbr() -> String {
    now_zoned().strftime("%Z").to_string()
}

/// Formats the current time as `YYYY-MM-DDTHH:MM:SS±HH:MM` in the configured timezone.
pub fn now_formatted() -> String {
    now()
}

/// Formats the current time as `YYYY-MM-DDTHH:MM:SS` in the configured timezone (without offset).
/// This preserves the exact format used in the admin config export.
pub fn now_local_formatted() -> String {
    now_zoned().strftime("%Y-%m-%dT%H:%M:%S").to_string()
}

/// Formats the current time as `HH:MM:SS` in the configured timezone.
#[allow(dead_code)]
pub fn now_time_formatted() -> String {
    now_zoned().strftime("%H:%M:%S").to_string()
}

/// Parsea una expresión cron con un `CronParser` configurado en modo
/// **DOM∧DOW** (`dom_and_dow(true)`): cuando día-del-mes y día-de-semana están
/// ambos restringidos, la fecha MUST cumplir ambos. Preserva la semántica de
/// la crate `cron` 0.17 usada antes de la migración; el parser por defecto de
/// `croner` aplicaría OR, que cambiaría el comportamiento observable.
/// Único punto de parseo de cron de la aplicación (lo usan `next_cron_time`,
/// `is_valid_cron` y el matching del scheduler).
pub(crate) fn parse_cron(expr: &str) -> Result<croner::Cron, croner::errors::CronError> {
    croner::parser::CronParser::builder()
        .dom_and_dow(true)
        .build()
        .parse(expr)
}

/// Compute the next scheduled time from a cron expression, in the configured timezone.
/// Returns `None` if the cron expression is invalid.
pub fn next_cron_time(cron_expr: &str) -> Option<String> {
    let full_expr = format!("0 {}", cron_expr);
    let cron: croner::Cron = parse_cron(&full_expr).ok()?;
    let next = cron.find_next_occurrence(&now_zoned(), false);
    match next {
        Ok(ts) => Some(ts.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()),
        Err(_) => None,
    }
}

/// Valida una expresión cron en el formato canónico de **5 campos**
/// (`minuto hora día-del-mes mes día-de-semana`, p. ej. `0 6 * * *`).
///
/// Punto único de validación de cron de la aplicación: rechaza vacío/whitespace
/// y cualquier expresión que no tenga exactamente 5 campos, y exige que el
/// parseo con la crate `croner` (vía [`parse_cron`], modo DOM∧DOW) tenga
/// éxito (prefijando `"0 "` para el campo de segundos, igual que
/// [`next_cron_time`]).
pub fn is_valid_cron(expr: &str) -> bool {
    if expr.trim().is_empty() {
        return false;
    }
    if expr.split_whitespace().count() != 5 {
        return false;
    }
    parse_cron(&format!("0 {expr}")).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Characteristic test: now_formatted contains 'T' and offset sign
    #[test]
    fn test_now_formatted_contains_offset() {
        init("UTC");
        let s = now_formatted();
        // Should be ISO-like with offset: 2024-01-01T12:00:00+00:00
        assert!(s.contains('T'));
        assert!(s.contains('+') || s.contains('-'));
    }

    /// Characteristic test: timezone abbreviation for UTC
    #[test]
    fn test_timezone_abbr_utc() {
        init("UTC");
        let abbr = timezone_abbr();
        assert_eq!(abbr, "UTC");
    }

    /// Characteristic test: is_valid_cron accepts exactly 5-field expressions
    #[test]
    fn test_is_valid_cron_five_fields() {
        assert!(is_valid_cron("0 6 * * *"));
        assert!(is_valid_cron("*/15 * * * *"));
    }

    /// Characteristic test: is_valid_cron rejects empty/whitespace
    #[test]
    fn test_is_valid_cron_rejects_empty() {
        assert!(!is_valid_cron(""));
        assert!(!is_valid_cron("   "));
    }

    /// Characteristic test: is_valid_cron rejects free text
    #[test]
    fn test_is_valid_cron_rejects_free_text() {
        assert!(!is_valid_cron("not a cron"));
    }

    /// Characteristic test: is_valid_cron rejects 6-field expressions
    #[test]
    fn test_is_valid_cron_rejects_six_fields() {
        assert!(!is_valid_cron("0 0 6 * * *"));
    }

    /// Characteristic test: next_cron_time returns Some for valid expression
    #[test]
    fn test_next_cron_time_valid() {
        init("UTC");
        let next = next_cron_time("0 * * * *");
        assert!(next.is_some());
        let s = next.unwrap();
        // Must contain 'T' and offset
        assert!(s.contains('T'));
        assert!(s.contains('+') || s.contains('-'));
    }

    /// Characteristic test: next_cron_time returns None for empty expression
    #[test]
    fn test_next_cron_time_invalid() {
        init("UTC");
        let next = next_cron_time("");
        assert!(next.is_none());
    }

    /// Characteristic test: now_time_formatted returns HH:MM:SS (8 chars)
    #[test]
    fn test_now_time_formatted_len() {
        init("UTC");
        let s = now_time_formatted();
        assert_eq!(s.len(), 8);
    }

    /// Characteristic test: timezone init with UTC
    #[test]
    fn test_timezone_init_utc() {
        init("UTC");
        let s = now();
        // Just verify we get a valid string with no panic
        assert!(s.contains('T'));
        assert!(s.contains('+') || s.contains('-'));
    }

    /// Characteristic test: timezone init with Europe/Madrid parses correctly
    #[test]
    fn test_timezone_init_europe_madrid_parses_correctly() {
        // Test that the parse works - init accepts the name and jiff can
        // resolve it. (No se lee RESOLVED_TZ: es un OnceLock compartido
        // entre tests en paralelo y otro test puede fijarlo primero.)
        init("Europe/Madrid");
        let tz = jiff::tz::TimeZone::get("Europe/Madrid");
        assert!(tz.is_ok());
    }

    /// Characteristic test: now returns valid string
    #[test]
    fn test_timezone_now_returns_valid_datetime() {
        init("UTC");
        let s = now();
        // Just verify we get a valid string with no panic
        assert!(s.contains('T'));
    }

    /// Characteristic test: timezone init empty falls back to UTC
    #[test]
    fn test_timezone_init_empty_falls_back_to_utc() {
        init("");
        let s = now();
        // Offset should be +00:00 when UTC
        assert!(s.contains("+00:00") || s.ends_with("Z"));
    }

    /// DST: cruzar la transición de primavera en Europe/Madrid debe cambiar el offset.
    /// 2024-03-31 02:00 CET (+01:00) salta a 03:00 CEST (+02:00).
    #[test]
    fn test_dst_transition_changes_offset_europe_madrid() {
        let tz = jiff::tz::TimeZone::get("Europe/Madrid").unwrap();

        let before = jiff::civil::date(2024, 3, 31)
            .at(1, 30, 0, 0)
            .in_tz("Europe/Madrid")
            .unwrap();
        let after = jiff::civil::date(2024, 3, 31)
            .at(3, 30, 0, 0)
            .in_tz("Europe/Madrid")
            .unwrap();

        let before_s = before.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string();
        let after_s = after.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string();

        assert!(
            before_s.ends_with("+01:00"),
            "antes del salto DST debe ser +01:00, got: {before_s}"
        );
        assert!(
            after_s.ends_with("+02:00"),
            "después del salto DST debe ser +02:00, got: {after_s}"
        );

        // La próxima ocurrencia de un cron horario que cruza la transición
        // debe reflejar el offset vigente tras el cambio.
        let cron: croner::Cron = parse_cron("0 0 4 * * *").unwrap(); // 04:00:00 diario
        let next = cron.find_next_occurrence(&before, false).unwrap();
        let next_s = next.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string();
        assert!(
            next_s.ends_with("+02:00"),
            "la ocurrencia tras el salto DST debe llevar +02:00, got: {next_s}"
        );
        assert!(
            next_s.starts_with("2024-03-31T04:00:00"),
            "hora de pared esperada 04:00:00, got: {next_s}"
        );

        // Sanity: la zona parseada es la esperada (mismo tz usado por el módulo).
        let _ = tz;
    }

    /// Helper: fecha/hora UTC para los tests DOM∧DOW.
    fn utc_dt(year: i16, month: i8, day: i8, hour: i8, minute: i8) -> jiff::ZonedDateTime {
        jiff::civil::date(year, month, day)
            .at(hour, minute, 0, 0)
            .in_tz("UTC")
            .unwrap()
    }

    /// Caracterización DOM∧DOW (spec backend/time): con `0 6 13 * 1` (día 13
    /// Y lunes), una fecha día 13 que no es lunes NO coincide. Con el parser
    /// por defecto de croner (OR) sí coincidiría; con `dom_and_dow(true)` no.
    #[test]
    fn test_dom_and_dow_day13_not_monday_no_match() {
        // 2024-01-13 es sábado: día 13, pero no lunes.
        let dt = utc_dt(2024, 1, 13, 6, 0);
        let cron = parse_cron("0 0 6 13 * 1").unwrap();
        assert_eq!(cron.is_time_matching(&dt), Ok(false));
    }

    /// Caracterización DOM∧DOW: un lunes que no es día 13 NO coincide.
    #[test]
    fn test_dom_and_dow_monday_not_day13_no_match() {
        // 2024-01-08 es lunes: día de semana 1, pero no día 13.
        let dt = utc_dt(2024, 1, 8, 6, 0);
        let cron = parse_cron("0 0 6 13 * 1").unwrap();
        assert_eq!(cron.is_time_matching(&dt), Ok(false));
    }

    /// Caracterización DOM∧DOW: sí coincide una fecha que es a la vez día 13
    /// y lunes, a la hora/minuto del patrón.
    #[test]
    fn test_dom_and_dow_day13_and_monday_match() {
        // 2024-05-13 es lunes día 13.
        let dt = utc_dt(2024, 5, 13, 6, 0);
        let cron = parse_cron("0 0 6 13 * 1").unwrap();
        assert_eq!(cron.is_time_matching(&dt), Ok(true));
    }

    /// Zona inválida no vacía: `init("Not/AZone")` degrada a UTC con
    /// `tracing::warn!` y sin panickear. Como `init` escribe en un `OnceLock`
    /// global compartido entre tests en paralelo (otro test puede haberlo
    /// fijado ya a otra zona), el fallback observable se verifica sobre el
    /// camino de validación [`resolve_tz`] que `init` usa internamente:
    /// devuelve UTC (offset `+00:00`) y emite el warn con el valor.
    #[test]
    fn test_invalid_zone_falls_back_to_utc_with_warn() {
        use std::io::Write;
        use std::sync::{Arc, Mutex};

        #[derive(Clone, Default)]
        struct BufWriter(Arc<Mutex<Vec<u8>>>);

        impl Write for BufWriter {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0
                    .lock()
                    .expect("buffer de log no envenenado")
                    .extend_from_slice(buf);
                Ok(buf.len())
            }

            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        impl<'a> tracing_subscriber::fmt::writer::MakeWriter<'a> for BufWriter {
            type Writer = BufWriter;

            fn make_writer(&'a self) -> Self::Writer {
                self.clone()
            }
        }

        // Ejercita la entrada pública la primera vez que llega (si el
        // OnceLock ya estaba fijado por otro test, no re-inicializa: eso es
        // exactamente lo que se documenta arriba). Nunca debe panickear.
        init("Not/AZone");

        let buf = BufWriter::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(buf.clone())
            .with_max_level(tracing::Level::WARN)
            .finish();

        let mut resolved = None;
        tracing::subscriber::with_default(subscriber, || {
            resolved = Some(resolve_tz("Not/AZone"));
        });
        let tz = resolved.expect("resolve_tz devuelve una zona");

        // Fallback observable: UTC, offset +00:00.
        let zoned = jiff::civil::date(2024, 1, 1)
            .at(12, 0, 0, 0)
            .to_zoned_datetime(tz)
            .unwrap();
        let s = zoned.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string();
        assert!(
            s.ends_with("+00:00"),
            "el fallback de zona inválida debe dar offset +00:00, got: {s}"
        );

        let logged =
            String::from_utf8(buf.0.lock().expect("buffer de log").clone()).expect("log en UTF-8");
        assert!(
            logged.contains("Not/AZone"),
            "el warn debe incluir la zona inválida; se obtuvo: {logged:?}"
        );
        assert!(
            logged.contains("inválida"),
            "el warn debe indicar zona inválida; se obtuvo: {logged:?}"
        );
    }
}
