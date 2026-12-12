//! Characterization tests de la migración `serde_yaml_ng` 0.10 → `serde-saphyr` 3
//! (change `migrate-serde-yaml-to-saphyr`, issue #317).
//!
//! Cubren el requirement "El parseo YAML MUST usar `serde-saphyr` sin
//! `unsafe-libyaml`":
//!
//! - `backend/Cargo.toml` declara `serde-saphyr` 3 y ya no `serde_yaml`.
//! - `Cargo.lock` contiene `serde-saphyr` y **no** `serde_yaml_ng`,
//!   `serde_yaml` ni `unsafe-libyaml` (RUSTSEC-2024-0449).
//! - La semántica observable al deserializar YAML con targets tipados de
//!   `serde-saphyr` es la misma que con la implementación anterior
//!   (escalares, secuencias, `mode` octal, `uid` string / `gid` número y
//!   errores en YAML malformado). `serde-saphyr` es tipado y no expone un
//!   `Value`, así que aquí se modela con structs/enums `#[serde(untagged)]`
//!   equivalentes a los de producción.

use serde::Deserialize;
use std::fs;

/// Lee el `Cargo.lock` del crate bajo test (`backend/`).
fn read_lockfile() -> String {
    fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.lock"))
        .expect("no se pudo leer backend/Cargo.lock")
}

/// Lee el `Cargo.toml` del crate bajo test (`backend/`).
fn read_manifest() -> String {
    fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .expect("no se pudo leer backend/Cargo.toml")
}

/// Extrae la declaración de la dependencia `dep` **de la sección
/// `[dependencies]`** del manifiesto, ignorando el resto de secciones.
///
/// Soporta los dos formatos válidos de TOML:
/// - tabla inline: `serde-saphyr = { version = "3", default-features = false }`
/// - tabla expandida: `[dependencies.serde-saphyr]` seguida de sus claves.
///
/// La comparación es por clave exacta antes del primer `=` (en la sección
/// `[dependencies]`) para no confundirla con dependencias cuyo nombre empiece
/// por el buscado ni con `[dev-dependencies]`.
fn dependency_decl(manifest: &str, dep: &str) -> Option<String> {
    let mut section = String::new();
    let mut table_form = String::new();
    let table_section = format!("[dependencies.{dep}]");
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.to_string();
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if section == "[dependencies]" {
            if let Some((key, value)) = trimmed.split_once('=') {
                if key.trim() == dep {
                    // Tabla inline: devolvemos el valor y terminamos.
                    return Some(normalize_inline_table(value));
                }
            }
        } else if section == table_section {
            // Tabla expandida: acumulamos cada `clave = valor` de la sección.
            table_form.push_str(&normalize_inline_table(trimmed));
        }
    }
    (!table_form.is_empty()).then_some(table_form)
}

/// Quita todo el espacio en blanco de una tabla inline TOML para poder afirmar
/// hechos (`version = "3"`) sin depender del formato exacto.
fn normalize_inline_table(value: &str) -> String {
    value.chars().filter(|c| !c.is_whitespace()).collect()
}

/// ¿El lockfile contiene un bloque `[[package]]` con `name = "<package>"`?
fn lockfile_has_package(lock: &str, package: &str) -> bool {
    let wanted = format!("name = \"{package}\"");
    lock.lines().any(|l| l.trim() == wanted)
}

/// Devuelve la lista de dependencias directas del paquete `alloy` según
/// `Cargo.lock` (bloque `[[package]]` con `name = "alloy"`), o `None` si el
/// bloque no existe.
///
/// Se usa para distinguir una dependencia directa de una transitiva: `alloy`
/// no debe listar el `serde_yaml` antiguo como dependencia propia, aunque otro
/// crate de la gráfica lo arrastre.
fn alloy_lock_dependencies(lock: &str) -> Option<Vec<String>> {
    let mut in_alloy = false;
    let mut in_deps = false;
    let mut deps = Vec::new();
    for line in lock.lines() {
        let trimmed = line.trim();
        if trimmed == "[[package]]" {
            // Un nuevo paquete cierra cualquier bloque previo.
            in_alloy = false;
            in_deps = false;
            continue;
        }
        if !in_alloy {
            if trimmed == "name = \"alloy\"" {
                in_alloy = true;
            }
            continue;
        }
        if in_deps {
            if trimmed == "]" {
                return Some(deps);
            }
            // Cada entrada tiene la forma `"<nombre>",`.
            let entry = trimmed.trim_end_matches(',').trim_matches('"');
            if !entry.is_empty() {
                deps.push(entry.to_string());
            }
        } else if trimmed.starts_with("dependencies = [") {
            in_deps = true;
            // Forma compacta de una sola línea: `dependencies = ["a", "b"]`.
            let inner = trimmed
                .trim_start_matches("dependencies = [")
                .trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim();
            if !inner.is_empty() {
                for entry in inner.split(',') {
                    let entry = entry.trim().trim_matches('"');
                    if !entry.is_empty() {
                        deps.push(entry.to_string());
                    }
                }
                return Some(deps);
            }
        }
    }
    None
}

/// Extrae la versión de un paquete `package` desde un `Cargo.lock` (formato
/// lockfile v3: bloques `[[package]]` con `name = "..."` y `version = "..."`).
///
/// Recorre los bloques línea a línea, sin dependencias externas. Devuelve la
/// primera coincidencia (suficiente para crates del workspace como `serde_json`).
fn lockfile_package_version(lock: &str, package: &str) -> Option<String> {
    let mut in_pkg = false;
    let mut current_name: Option<String> = None;
    let mut current_version: Option<String> = None;
    for line in lock.lines() {
        let trimmed = line.trim();
        if trimmed == "[[package]]" {
            if let (Some(name), Some(ver)) = (&current_name, &current_version) {
                if name == package {
                    return Some(ver.clone());
                }
            }
            in_pkg = true;
            current_name = None;
            current_version = None;
            continue;
        }
        if !in_pkg {
            continue;
        }
        if let Some(value) = trimmed.strip_prefix("name = ") {
            current_name = Some(value.trim().trim_matches('"').to_string());
        } else if let Some(value) = trimmed.strip_prefix("version = ") {
            current_version = Some(value.trim().trim_matches('"').to_string());
        }
    }
    if let (Some(name), Some(ver)) = (current_name, current_version) {
        if name == package {
            return Some(ver);
        }
    }
    None
}

/// Compara versiones semánticas numéricas (`major.minor.patch[. ...]`).
///
/// Devuelve `true` si `actual >= minimum`. Cada componente se compara como
/// entero; los componentes ausentes se tratan como 0 (p. ej. `"1.0" == "1.0.0"`).
/// Los sufijos prerelease se ignoran tomando solo el prefijo numérico de cada
/// componente (`"1.0.0-beta.1"` se compara como `1.0.0`) — decisión documentada:
/// este helper se usa para pins de seguridad mínimos, no para ordenar prereleases.
fn version_at_least(actual: &str, minimum: &str) -> bool {
    fn components(v: &str) -> Vec<u64> {
        v.split('.')
            .map(|part| {
                let numeric: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
                numeric.parse::<u64>().unwrap_or(0)
            })
            .collect()
    }

    let a = components(actual);
    let m = components(minimum);
    let len = a.len().max(m.len());
    for i in 0..len {
        let av = *a.get(i).unwrap_or(&0);
        let mv = *m.get(i).unwrap_or(&0);
        if av > mv {
            return true;
        }
        if av < mv {
            return false;
        }
    }
    true
}

#[test]
fn yaml_dependency_is_serde_saphyr() {
    // 1) La sección `[dependencies]` del manifiesto debe declarar
    //    `serde-saphyr` 3.x. Se limita a esa sección para no confundirla con
    //    `[dev-dependencies]` ni con una transitiva futura.
    let manifest = read_manifest();
    let decl = dependency_decl(&manifest, "serde-saphyr").expect(
        "Cargo.toml debe declarar `serde-saphyr` en `[dependencies]` \
         (tabla inline o `[dependencies.serde-saphyr]`)",
    );

    let version_ok = decl.contains("version=\"3\"") || decl.contains("version=\"3.");
    assert!(
        version_ok,
        "la dependencia `serde-saphyr` debe fijar la versión 3.x; \
         declaración actual: `{decl}`"
    );
    assert!(
        dependency_decl(&manifest, "serde_yaml").is_none(),
        "Cargo.toml ya NO debe declarar `serde_yaml` en `[dependencies]`"
    );

    // 2) El lock debe resolver `serde-saphyr` y NO debe contener los crates
    //    retirados en absoluto (ninguna transitiva los arrastra).
    let lock = read_lockfile();
    assert!(
        lockfile_has_package(&lock, "serde-saphyr"),
        "Cargo.lock debe contener un bloque para `serde-saphyr`"
    );
    for banned in ["serde_yaml_ng", "serde_yaml", "unsafe-libyaml"] {
        assert!(
            !lockfile_has_package(&lock, banned),
            "Cargo.lock NO debe contener `{banned}` (RUSTSEC-2024-0449)"
        );
    }

    // 3) `alloy` debe depender DIRECTAMENTE de `serde-saphyr` en el lock.
    let alloy_deps = alloy_lock_dependencies(&lock)
        .expect("Cargo.lock debe contener el bloque del paquete `alloy`");
    assert!(
        alloy_deps.iter().any(|d| d == "serde-saphyr"),
        "`alloy` debe depender directamente de `serde-saphyr` en el lock; \
         deps: {alloy_deps:?}"
    );
    assert!(
        !alloy_deps.iter().any(|d| d == "serde_yaml_ng"),
        "`alloy` NO debe depender directamente de `serde_yaml_ng`; \
         deps: {alloy_deps:?}"
    );
    assert!(
        !alloy_deps.iter().any(|d| d == "serde_yaml"),
        "`alloy` NO debe depender directamente de `serde_yaml`; \
         deps: {alloy_deps:?}"
    );
}

/// Escalar YAML string-o-número, el mismo patrón `#[serde(untagged)]` que usa
/// producción para `mode`/`uid`/`gid` (tipos `ModeValue`/`UidGid` en
/// `updates::compose_configs`): `serde-saphyr` es tipado y no expone `Value`.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum ScalarValue {
    Text(String),
    Number(u64),
}

/// Normaliza un [`ScalarValue`] como lo hace `parse_octal_mode` en producción:
/// el texto y el número `440`/`0440` se reinterpretan en octal (`0o440` = 288).
fn scalar_as_octal_mode(value: &ScalarValue) -> u32 {
    let text = match value {
        ScalarValue::Text(s) => s.trim().trim_start_matches("0o").to_string(),
        ScalarValue::Number(n) => n.to_string(),
    };
    u32::from_str_radix(&text, 8).expect("el mode escalar debe ser octal válido")
}

/// Normaliza un [`ScalarValue`] como `parse_u32` en producción: decimal en
/// string o en número a entero sin signo.
fn scalar_as_u32(value: &ScalarValue) -> u32 {
    match value {
        ScalarValue::Text(s) => s.trim().parse().expect("uid/gid string decimal"),
        ScalarValue::Number(n) => u32::try_from(*n).expect("uid/gid número en rango u32"),
    }
}

#[derive(Debug, Deserialize)]
struct YamlDetail {
    mode: ScalarValue,
    uid: ScalarValue,
    gid: ScalarValue,
}

#[derive(Debug, Deserialize)]
struct YamlDoc {
    a: u64,
    b: Vec<String>,
    c: YamlDetail,
}

/// Opciones de compatibilidad con `serde_yaml` que usa producción al parsear
/// los `configs:` de compose (ver `read_and_merge` en
/// `backend/src/updates/compose_configs.rs`):
///
/// - `leading_zero_numbers_as_strings`: un entero decimal con ceros a la
///   izquierda (`0440`) se conserva como string, igual que hacía
///   `serde_yaml`. Sin esta opción `serde-saphyr` infiere `440.0` (float) y
///   el enum untagged `String | u64` no casaría.
/// - `duplicate_keys: LastWins`: las claves duplicadas se quedan con la
///   última, como en el `Mapping` de `serde_yaml`.
fn compat_options() -> serde_saphyr::Options {
    serde_saphyr::options! {
        leading_zero_numbers_as_strings: true,
        duplicate_keys: serde_saphyr::options::DuplicateKeyPolicy::LastWins,
    }
}

#[test]
fn yaml_semantics_are_preserved() {
    let raw = "a: 1\nb: [x, y]\nc:\n  mode: 0440\n  uid: \"1000\"\n  gid: 1000\n";
    let doc: YamlDoc = serde_saphyr::from_str_with_options(raw, compat_options())
        .expect("el YAML válido debe parsear a targets tipados");

    // Estructura básica: escalar y secuencia.
    assert_eq!(doc.a, 1, "el escalar `a` debe ser el número 1");
    assert_eq!(doc.b, vec!["x".to_string(), "y".to_string()]);

    // `mode: 0440`: según el core schema de YAML 1.2 un escalar con ceros a
    // la izquierda seguido de dígitos NO es un número JSON; `parse_octal_mode`
    // reinterpreta tanto el texto como el número decimal como octal, así que
    // la semántica observable es 0o440 (288) en cualquier caso.
    assert_eq!(
        scalar_as_octal_mode(&doc.c.mode),
        0o440,
        "`c.mode` (0440) debe interpretarse como octal 0o440 (288); valor real: {:?}",
        doc.c.mode
    );

    // `uid` entre comillas es string; `gid` desnudo es número, y ambos
    // normalizan al mismo entero decimal que con `serde_yaml`.
    assert!(
        matches!(&doc.c.uid, ScalarValue::Text(s) if s == "1000"),
        "`c.uid` entre comillas debe ser el string \"1000\"; valor real: {:?}",
        doc.c.uid
    );
    assert_eq!(scalar_as_u32(&doc.c.uid), 1000);
    assert!(
        matches!(&doc.c.gid, ScalarValue::Number(1000)),
        "`c.gid` desnudo debe ser el número 1000; valor real: {:?}",
        doc.c.gid
    );
    assert_eq!(scalar_as_u32(&doc.c.gid), 1000);

    // YAML malformado debe devolver Err.
    let invalid = serde_saphyr::from_str_with_options::<YamlDoc>("a: [1, 2", compat_options());
    assert!(
        invalid.is_err(),
        "el YAML malformado `a: [1, 2` debe devolver Err"
    );
}

#[test]
fn version_at_least_compares_semver_components() {
    // Igual.
    assert!(version_at_least("1.0.157", "1.0.157"));
    // Mayor.
    assert!(version_at_least("1.0.158", "1.0.157"));
    assert!(version_at_least("2.0.0", "1.9.9"));
    // Menor.
    assert!(!version_at_least("1.0.154", "1.0.157"));
    assert!(!version_at_least("0.9.9", "1.0.0"));
    // Distintos largos: comparación numérica, no lexicográfica.
    assert!(!version_at_least("1.0.9", "1.0.10"));
    assert!(version_at_least("1.0.10", "1.0.9"));
    // Componente ausente tratado como 0.
    assert!(version_at_least("1.0", "1.0.0"));
    assert!(!version_at_least("1.0", "1.0.1"));
    // Sufijos prerelease ignorados por diseño (se compara solo el prefijo numérico).
    assert!(version_at_least("1.0.157-beta.1", "1.0.157"));
    assert!(!version_at_least("1.0.156-beta.1", "1.0.157"));
}

/// Afirma que un crate en el lockfile cumple la versión mínima requerida.
///
/// # Panics
/// - Si el crate no está presente en el lockfile.
/// - Si la versión del crate es menor que `minimum`.
fn assert_lockfile_at_least(lock: &str, krate: &str, minimum: &str) {
    let version = lockfile_package_version(lock, krate)
        .unwrap_or_else(|| panic!("Cargo.lock debe contener el crate `{krate}`"));
    assert!(
        version_at_least(&version, minimum),
        "El lockfile fija `{krate} {version}` < `{minimum}` (versión yanked o insegura)"
    );
}

/// Requirement (change `deps-serde-json-security`): `serde_json` MUST estar
/// parcheado frente a RUSTSEC-2026-0650. La versión mínima segura es 1.0.157.
#[test]
fn serde_json_lockfile_is_patched() {
    let lock = read_lockfile();
    assert_lockfile_at_least(&lock, "serde_json", "1.0.157");
}

/// Requirement (change `deps-rust-hygiene-2026-12`): El lockfile MUST NOT fijar
/// versiones yanked. `serde` 1.0.229 fue yanked; la versión segura mínima es 1.0.230.
#[test]
fn serde_lockfile_is_not_yanked() {
    let lock = read_lockfile();
    assert_lockfile_at_least(&lock, "serde", "1.0.230");
}

/// Requirement (change `deps-rust-hygiene-2026-12`): El lockfile MUST NOT fijar
/// versiones yanked. `ecdsa` 0.17.0 fue yanked; la versión segura mínima es 0.17.1.
#[test]
fn ecdsa_lockfile_is_not_yanked() {
    let lock = read_lockfile();
    assert_lockfile_at_least(&lock, "ecdsa", "0.17.1");
}
