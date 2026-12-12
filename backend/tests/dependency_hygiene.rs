//! Characterization tests de la migración `serde_yaml` 0.9 → `serde_yaml_ng` 0.10.
//!
//! Cubren el requirement "El parseo YAML MUST usar una implementación mantenida
//! e import-compatible" del change `deps-rust-2026-12`:
//!
//! - La dependencia se declara con rename (`package = "serde_yaml_ng"`), de modo
//!   que los imports existentes `serde_yaml::...` siguen compilando sin churn.
//! - `Cargo.lock` resuelve el crate real `serde_yaml_ng` y ya no el `serde_yaml`
//!   0.9 (sin mantenimiento).
//! - La semántica observable al parsear YAML a [`serde_yaml::Value`] es idéntica
//!   a la de la implementación anterior (números, secuencias, strings y errores).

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

/// Extrae la declaración de la dependencia `serde_yaml` **de la sección
/// `[dependencies]`** del manifiesto, ignorando el resto de secciones.
///
/// Soporta los dos formatos válidos de TOML:
/// - tabla inline: `serde_yaml = { package = "serde_yaml_ng", version = "0.10" }`
/// - tabla expandida: `[dependencies.serde_yaml]` seguida de sus claves.
///
/// La comparación es por clave exacta antes del primer `=` (en la sección
/// `[dependencies]`) para no confundirla con dependencias cuyo nombre empiece
/// por `serde_yaml` (p. ej. `serde_yaml_ng`) ni con `[dev-dependencies]`.
fn yaml_dependency_decl(manifest: &str) -> Option<String> {
    let mut section = String::new();
    let mut table_form = String::new();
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
                if key.trim() == "serde_yaml" {
                    // Tabla inline: devolvemos el valor y terminamos.
                    return Some(normalize_inline_table(value));
                }
            }
        } else if section == "[dependencies.serde_yaml]" {
            // Tabla expandida: acumulamos cada `clave = valor` de la sección.
            table_form.push_str(&normalize_inline_table(trimmed));
        }
    }
    (!table_form.is_empty()).then_some(table_form)
}

/// Quita todo el espacio en blanco de una tabla inline TOML para poder afirmar
/// hechos (`package = "serde_yaml_ng"`) sin depender del formato exacto.
fn normalize_inline_table(value: &str) -> String {
    value.chars().filter(|c| !c.is_whitespace()).collect()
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
fn yaml_dependency_is_serde_yaml_ng() {
    // 1) La sección `[dependencies]` del manifiesto debe renombrar
    //    `serde_yaml_ng` a `serde_yaml`. Se limita a esa sección para no
    //    confundirla con `[dev-dependencies]` ni con una transitiva futura.
    let manifest = read_manifest();
    let decl = yaml_dependency_decl(&manifest).expect(
        "Cargo.toml debe declarar `serde_yaml` en `[dependencies]` \
         (tabla inline o `[dependencies.serde_yaml]`)",
    );

    assert!(
        decl.contains("package=\"serde_yaml_ng\""),
        "la dependencia `serde_yaml` debe renombrar el paquete `serde_yaml_ng`; \
         declaración actual: `{decl}`"
    );

    let version_ok = decl.contains("version=\"0.10\"") || decl.contains("version=\"0.10.");
    assert!(
        version_ok,
        "la dependencia `serde_yaml` debe fijar la versión mantenida 0.10.x; \
         declaración actual: `{decl}`"
    );

    // 2) El lock debe resolver el crate real mantenido.
    let lock = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.lock"))
        .expect("no se pudo leer backend/Cargo.lock");
    let has_ng = lock.lines().any(|l| l.trim() == "name = \"serde_yaml_ng\"");
    assert!(
        has_ng,
        "Cargo.lock debe contener un bloque para `serde_yaml_ng`"
    );

    // 3) `alloy` no debe depender DIRECTAMENTE del `serde_yaml` antiguo.
    //    No se prohíbe su presencia absoluta en el lock: una dependencia
    //    transitiva de otro crate podría arrastrarlo (p. ej. una build-dep de
    //    una herramienta de terceros) sin que eso sea un fallo de esta
    //    migración. Solo importa que no sea dependencia directa de `alloy`.
    let alloy_deps = alloy_lock_dependencies(&lock)
        .expect("Cargo.lock debe contener el bloque del paquete `alloy`");
    assert!(
        alloy_deps.iter().any(|d| d == "serde_yaml_ng"),
        "`alloy` debe depender directamente de `serde_yaml_ng` en el lock; \
         deps: {alloy_deps:?}"
    );
    assert!(
        !alloy_deps.iter().any(|d| d == "serde_yaml"),
        "`alloy` NO debe depender directamente del `serde_yaml` antiguo (las \
         transitivas no cuentan); deps: {alloy_deps:?}"
    );
}

#[test]
fn yaml_semantics_are_preserved() {
    let raw = "a: 1\nb: [x, y]\nc:\n  mode: 0440\n  uid: \"1000\"\n  gid: 1000\n";
    let doc: serde_yaml::Value =
        serde_yaml::from_str(raw).expect("el YAML válido debe parsear a serde_yaml::Value");

    // Estructura básica: escalar y secuencia.
    assert_eq!(
        doc.get("a").and_then(serde_yaml::Value::as_u64),
        Some(1),
        "el escalar `a` debe ser el número 1"
    );
    let seq = doc
        .get("b")
        .and_then(serde_yaml::Value::as_sequence)
        .expect("`b` debe ser una secuencia");
    assert_eq!(seq.len(), 2, "`b` debe tener dos elementos");

    // Mapping anidado con `mode` octal.
    let c = doc.get("c").expect("debe existir el mapping `c`");
    let mode = c.get("mode").expect("`c.mode` debe existir");

    // Según el core schema de YAML 1.2, un escalar con ceros a la izquierda
    // seguido de dígitos NO es un número sino un string (serde_yaml 0.9 lo
    // resuelve así). `parse_octal_mode` del proyecto reinterpreta ese texto
    // como octal, por lo que la semántica observable sigue siendo 0o440.
    assert!(
        mode.is_string(),
        "`c.mode` (0440) debe parsearse como string YAML 1.2, no como número; valor real: {mode:?}"
    );
    assert_eq!(
        mode.as_str(),
        Some("0440"),
        "`c.mode` debe conservar el texto \"0440\""
    );
    let mode_octal = u32::from_str_radix(mode.as_str().expect("mode es string"), 8)
        .expect("`0440` debe ser octal válido");
    assert_eq!(
        mode_octal, 0o440,
        "`c.mode` debe interpretarse como octal 0o440 (288)"
    );

    // `uid` entre comillas es string; `gid` desnudo es número.
    let uid = c.get("uid").expect("`c.uid` debe existir");
    assert!(uid.is_string(), "`c.uid` entre comillas debe ser un string");
    assert_eq!(
        uid.as_str(),
        Some("1000"),
        "`c.uid` debe conservar el valor \"1000\" como texto"
    );

    let gid = c.get("gid").expect("`c.gid` debe existir");
    assert!(gid.is_number(), "`c.gid` desnudo debe ser un número");
    assert_eq!(
        gid.as_u64(),
        Some(1000),
        "`c.gid` debe parsearse como el número 1000"
    );

    // YAML malformado debe devolver Err.
    let invalid = serde_yaml::from_str::<serde_yaml::Value>("a: [1, 2");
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
