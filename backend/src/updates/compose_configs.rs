//! Planificación de los `configs:` inline de Docker Compose para
//! [`crate::updates::handlers::recreate_container`] (issue #222).
//!
//! El engine NO expone los ficheros `configs:` inline en el spec del contenedor
//! (ni en el inspect de la API 1.52 ni como config objects sin swarm), así que
//! una recreación por spec-copy los pierde. Este módulo los detecta a partir de
//! los labels de compose (`com.docker.compose.project.config_files`,
//! `com.docker.compose.project.working_dir`, `com.docker.compose.project`,
//! `com.docker.compose.service`) y produce un plan puro —
//! [`plan_inline_configs`] — con los ficheros que hay que materializar en el
//! rootfs del contenedor nuevo ANTES de arrancarlo.
//!
//! Limitaciones documentadas (issue #222):
//! - Solo `configs` top-level con `content:` inline; `file:`/`external: true`
//!   quedan fuera del plan (se conservan como hoy).
//! - Merge multi-fichero simplificado: mapa `configs` last-wins y `configs`
//!   del servicio fusionados por `source` last-wins.
//! - La interpolación usa SOLO el `.env` del stack; el entorno de alloy no
//!   participa.
//! - Fail-closed: un proyecto compose con `config_files` y sin
//!   `ALLOY_COMPOSE_STACKS_DIR` configurada aborta la recreación (no se puede
//!   descartar la existencia de configs inline sin leer el compose).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::models::{
    LABEL_COMPOSE_CONFIG_FILES, LABEL_COMPOSE_PROJECT, LABEL_COMPOSE_SERVICE,
    LABEL_COMPOSE_WORKING_DIR,
};

/// Modo por defecto de un fichero inline (`0400`) cuando el compose no define
/// `mode` en la sintaxis larga.
pub const DEFAULT_CONFIG_MODE: u32 = 0o400;

/// Un fichero inline a materializar en el rootfs del contenedor nuevo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineConfigFile {
    /// Ruta absoluta dentro del contenedor (el `target` del compose).
    pub target: PathBuf,
    /// Contenido final (ya interpolado).
    pub content: Vec<u8>,
    /// Modo octal del fichero (compose `mode` o [`DEFAULT_CONFIG_MODE`]).
    pub mode: u32,
    /// UID propietario (compose `uid`, por defecto 0).
    pub uid: u32,
    /// GID propietario (compose `gid`, por defecto 0).
    pub gid: u32,
}

/// Errores de la planificación de configs inline. Cualquiera de ellos aborta
/// la recreación (fail-closed) antes de arrancar el contenedor nuevo.
#[derive(Debug, thiserror::Error)]
pub enum ComposeConfigsError {
    /// Proyecto compose detectado pero `ALLOY_COMPOSE_STACKS_DIR` sin
    /// configurar: no se puede leer el compose para descartar configs inline.
    #[error("ALLOY_COMPOSE_STACKS_DIR sin configurar: no se puede verificar/materializar configs inline del stack '{project}'")]
    NoStacksDir {
        /// Valor del label `com.docker.compose.project`.
        project: String,
    },
    /// Label compose necesario ausente con `config_files` presente.
    #[error("label compose '{label}' ausente en un contenedor con '{files_label}'")]
    MissingLabel {
        /// Label ausente.
        label: &'static str,
        /// Label `config_files` que disparó la detección.
        files_label: &'static str,
    },
    /// Una entrada de `config_files` no está bajo `working_dir`.
    #[error(
        "entrada de config_files '{entry}' fuera de working_dir '{working_dir}' (fail-closed)"
    )]
    FileOutsideWorkingDir {
        /// Entrada de `config_files` no resoluble.
        entry: String,
        /// Label `working_dir`.
        working_dir: String,
    },
    /// Error de E/S leyendo el compose o el `.env` del stack.
    #[error("no se pudo leer '{path}': {source}")]
    Io {
        /// Ruta del fichero.
        path: String,
        /// Error de E/S original.
        source: std::io::Error,
    },
    /// El YAML de compose no se pudo parsear o tiene una forma inesperada.
    #[error("compose yaml inválido en '{path}': {message}")]
    Parse {
        /// Ruta del fichero.
        path: String,
        /// Detalle del error.
        message: String,
    },
    /// El servicio referencia una config top-level inexistente.
    #[error("el servicio '{service}' referencia la config '{name}' inexistente en el compose")]
    MissingConfigDef {
        /// Nombre del servicio.
        service: String,
        /// Nombre de la config ausente.
        name: String,
    },
    /// Error de interpolación de variables en `content:`.
    #[error("interpolación de '{var}': {message}")]
    Interpolation {
        /// Nombre de la variable (o cadena vacía si es un error de sintaxis).
        var: String,
        /// Detalle del error.
        message: String,
    },
    /// El `target` de una config no es una ruta absoluta.
    #[error("target inválido '{target}': debe ser una ruta absoluta dentro del contenedor")]
    InvalidTarget {
        /// Target declarado en el compose.
        target: String,
    },
}

// ── Planificación ────────────────────────────────────────────

/// Documento compose reducido a lo que necesitamos.
#[derive(Debug, Deserialize, Default)]
struct ComposeDoc {
    #[serde(default)]
    configs: BTreeMap<String, serde_yaml::Value>,
    #[serde(default)]
    services: BTreeMap<String, ServiceDef>,
}

/// Servicio reducido a sus entradas `configs:`.
#[derive(Debug, Deserialize, Default)]
struct ServiceDef {
    #[serde(default)]
    configs: Option<Vec<serde_yaml::Value>>,
}

/// Entrada `configs:` de un servicio (sintaxis corta o larga).
#[derive(Debug, Clone)]
struct ServiceConfigEntry {
    source: String,
    target: Option<String>,
    mode: Option<u32>,
    uid: Option<u32>,
    gid: Option<u32>,
}

/// Calcula el plan de ficheros inline a materializar en el contenedor nuevo.
///
/// Devuelve una lista **vacía** (no-op) si el contenedor no es de compose (sin
/// `config_files`) o si su servicio no usa ninguna config inline. Cualquier
/// error de detección/parseo/interpolación es fail-closed: la recreación debe
/// abortarse antes de `start`.
///
/// `labels` son los labels del inspect del contenedor, `service` el valor del
/// label `com.docker.compose.service` y `stacks_dir` la raíz de stacks montada
/// dentro de alloy (`ALLOY_COMPOSE_STACKS_DIR`).
pub fn plan_inline_configs(
    labels: &HashMap<String, String>,
    service: &str,
    stacks_dir: Option<&Path>,
) -> Result<Vec<InlineConfigFile>, ComposeConfigsError> {
    let config_files = match labels.get(LABEL_COMPOSE_CONFIG_FILES) {
        None => return Ok(Vec::new()),
        Some(v) => v,
    };
    if service.is_empty() {
        return Err(ComposeConfigsError::MissingLabel {
            label: LABEL_COMPOSE_SERVICE,
            files_label: LABEL_COMPOSE_CONFIG_FILES,
        });
    }
    let working_dir =
        labels
            .get(LABEL_COMPOSE_WORKING_DIR)
            .ok_or(ComposeConfigsError::MissingLabel {
                label: LABEL_COMPOSE_WORKING_DIR,
                files_label: LABEL_COMPOSE_CONFIG_FILES,
            })?;
    let project = labels
        .get(LABEL_COMPOSE_PROJECT)
        .ok_or(ComposeConfigsError::MissingLabel {
            label: LABEL_COMPOSE_PROJECT,
            files_label: LABEL_COMPOSE_CONFIG_FILES,
        })?;
    let stacks_dir = stacks_dir.ok_or_else(|| ComposeConfigsError::NoStacksDir {
        project: project.clone(),
    })?;

    let compose_dir = stacks_dir.join(project);
    let merged = read_and_merge(config_files, working_dir, &compose_dir)?;

    // Entradas `configs:` del servicio, fusionadas por `source` (last-wins).
    let Some(entries) = merged
        .services
        .get(service)
        .and_then(|s| s.configs.as_ref())
    else {
        return Ok(Vec::new());
    };
    let mut by_source: BTreeMap<String, ServiceConfigEntry> = BTreeMap::new();
    for raw in entries {
        let entry =
            parse_service_config_entry(raw).map_err(|message| ComposeConfigsError::Parse {
                path: config_files.clone(),
                message,
            })?;
        by_source.insert(entry.source.clone(), entry);
    }

    let env = load_stack_env(&compose_dir)?;
    let mut plan = Vec::new();
    let mut targets_seen: BTreeSet<String> = BTreeSet::new();
    for (source, entry) in by_source {
        let Some(def) = merged.configs.get(&source) else {
            return Err(ComposeConfigsError::MissingConfigDef {
                service: service.to_string(),
                name: source,
            });
        };
        let Some(content) = inline_content(def).map_err(|message| ComposeConfigsError::Parse {
            path: config_files.clone(),
            message,
        })?
        else {
            // `file:` / `external: true` u otra forma: fuera de scope (issue #222).
            continue;
        };
        let target = match &entry.target {
            Some(t) => t.clone(),
            // Sintaxis corta: el target por defecto es `/<name>`.
            None => format!("/{source}"),
        };
        if !target.starts_with('/') {
            return Err(ComposeConfigsError::InvalidTarget { target });
        }
        // Defense-in-depth: `..`/`.` en el target podría escribir fuera de la
        // ruta esperada dentro del contenedor.
        if Path::new(&target).components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir | std::path::Component::CurDir
            )
        }) {
            return Err(ComposeConfigsError::InvalidTarget { target });
        }
        // Dos sources con el mismo target son un conflicto que compose
        // rechazaría: fail-closed en vez de un orden de materialización arbitrario.
        if !targets_seen.insert(target.clone()) {
            return Err(ComposeConfigsError::Parse {
                path: config_files.clone(),
                message: format!("target '{target}' duplicado entre configs distintas"),
            });
        }
        let interpolated = interpolate(&content, &env)?;
        plan.push(InlineConfigFile {
            target: PathBuf::from(target),
            content: interpolated.into_bytes(),
            mode: entry.mode.unwrap_or(DEFAULT_CONFIG_MODE),
            uid: entry.uid.unwrap_or(0),
            gid: entry.gid.unwrap_or(0),
        });
    }
    Ok(plan)
}

/// Lee y fusiona, en orden, los ficheros de `config_files` (separados por
/// comas; el `:` es legal en rutas POSIX y NO es separador), resolviendo cada
/// entrada host como `<stacks_dir>/<project>/<ruta relativa a working_dir>`.
///
/// Merge simplificado: mapa top-level `configs` last-wins; `configs` del
/// servicio se fusionan por `source` last-wins.
fn read_and_merge(
    config_files: &str,
    working_dir: &str,
    compose_dir: &Path,
) -> Result<ComposeDoc, ComposeConfigsError> {
    let mut configs: BTreeMap<String, serde_yaml::Value> = BTreeMap::new();
    let mut services: BTreeMap<String, ServiceDef> = BTreeMap::new();
    for entry in config_files.split(',').map(str::trim) {
        if entry.is_empty() {
            continue;
        }
        let rel = Path::new(entry).strip_prefix(working_dir).map_err(|_| {
            ComposeConfigsError::FileOutsideWorkingDir {
                entry: entry.to_string(),
                working_dir: working_dir.to_string(),
            }
        })?;
        // Defense-in-depth: `..`/`.` en la parte relativa escaparían del
        // working_dir resuelto ⇒ fail-closed.
        if rel.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir | std::path::Component::CurDir
            )
        }) {
            return Err(ComposeConfigsError::FileOutsideWorkingDir {
                entry: entry.to_string(),
                working_dir: working_dir.to_string(),
            });
        }
        let path = compose_dir.join(rel);
        let text = std::fs::read_to_string(&path).map_err(|e| ComposeConfigsError::Io {
            path: path.display().to_string(),
            source: e,
        })?;
        let doc: ComposeDoc =
            serde_yaml::from_str(&text).map_err(|e| ComposeConfigsError::Parse {
                path: entry.to_string(),
                message: e.to_string(),
            })?;
        for (k, v) in doc.configs {
            configs.insert(k, v);
        }
        for (k, v) in doc.services {
            services.insert(k, v);
        }
    }
    Ok(ComposeDoc { configs, services })
}

/// Extrae el `content:` inline de una definición top-level de config.
///
/// - `Ok(None)` para `file:`, `external: true` u otras formas sin `content:`
///   (fuera de scope: se saltan sin abortar, conservando el comportamiento
///   actual).
/// - `Err` si `content:` está presente pero no es una cadena (fail-closed).
fn inline_content(def: &serde_yaml::Value) -> Result<Option<String>, String> {
    let Some(map) = def.as_mapping() else {
        return Ok(None);
    };
    let Some(content) = map.get(serde_yaml::Value::String("content".into())) else {
        return Ok(None);
    };
    content
        .as_str()
        .map(|s| Some(s.to_string()))
        .ok_or_else(|| "content: debe ser una cadena (fail-closed)".to_string())
}

/// Parsea una entrada `configs:` de un servicio (corta o larga).
///
/// `Err` con un mensaje descriptivo si la entrada es inválida o si
/// `mode`/`uid`/`gid` no se pueden interpretar (fail-closed, sin fallback
/// silencioso a defaults).
fn parse_service_config_entry(raw: &serde_yaml::Value) -> Result<ServiceConfigEntry, String> {
    match raw {
        // Sintaxis corta: `- name`.
        serde_yaml::Value::String(name) => Ok(ServiceConfigEntry {
            source: name.clone(),
            target: None,
            mode: None,
            uid: None,
            gid: None,
        }),
        serde_yaml::Value::Mapping(map) => {
            let source = map
                .get(serde_yaml::Value::String("source".into()))
                .and_then(|v| v.as_str())
                .ok_or("entrada 'configs' sin 'source' válido")?
                .to_string();
            let target = map
                .get(serde_yaml::Value::String("target".into()))
                .map(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .ok_or("'target' debe ser una cadena")
                })
                .transpose()?;
            let mode = match map.get(serde_yaml::Value::String("mode".into())) {
                None => None,
                Some(v) => Some(parse_octal_mode(v).ok_or_else(|| {
                    format!("'mode' inválido ({v:?}): se esperaba octal (p. ej. 0400)")
                })?),
            };
            let uid = match map.get(serde_yaml::Value::String("uid".into())) {
                None => None,
                Some(v) => Some(
                    parse_u32(v)
                        .ok_or_else(|| format!("'uid' inválido ({v:?}): entero decimal"))?,
                ),
            };
            let gid = match map.get(serde_yaml::Value::String("gid".into())) {
                None => None,
                Some(v) => Some(
                    parse_u32(v)
                        .ok_or_else(|| format!("'gid' inválido ({v:?}): entero decimal"))?,
                ),
            };
            Ok(ServiceConfigEntry {
                source,
                target,
                mode,
                uid,
                gid,
            })
        }
        _ => Err("entrada 'configs' no reconocida (se esperaba nombre o mapa)".to_string()),
    }
}

/// Interpreta un `mode` de compose como octal (convención documentada de
/// compose, p. ej. `mode: 0400`, que YAML parsea como entero decimal 400).
fn parse_octal_mode(v: &serde_yaml::Value) -> Option<u32> {
    let text = match v {
        serde_yaml::Value::Number(n) => n.to_string(),
        serde_yaml::Value::String(s) => s.trim().trim_start_matches("0o").to_string(),
        _ => return None,
    };
    u32::from_str_radix(&text, 8).ok()
}

/// Parsea un `uid`/`gid` de compose (entero YAML o string decimal).
fn parse_u32(v: &serde_yaml::Value) -> Option<u32> {
    match v {
        serde_yaml::Value::Number(n) => n.as_u64().map(|n| u32::try_from(n).ok())?,
        serde_yaml::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

// ── Interpolación ────────────────────────────────────────────

/// Carga el `.env` del stack (`compose_dir/.env`). Un `.env` ausente no es un
/// error: interpola con el mapa vacío.
fn load_stack_env(compose_dir: &Path) -> Result<HashMap<String, String>, ComposeConfigsError> {
    let path = compose_dir.join(".env");
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(parse_env_file(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HashMap::new()),
        Err(e) => Err(ComposeConfigsError::Io {
            path: path.display().to_string(),
            source: e,
        }),
    }
}

/// Parsea un `.env` de stack (convención dotenv de compose-spec): `KEY=VALUE`
/// por línea, ignorando comentarios y líneas en blanco; acepta el prefijo
/// `export ` y comentarios inline (sólo en valores sin comillas y precedidos
/// de espacio: `KEY=v # c` → `v`). Comillas simples/dobles que envuelven todo
/// el valor se eliminan.
fn parse_env_file(text: &str) -> HashMap<String, String> {
    let mut env = HashMap::new();
    for line in text.lines() {
        let mut line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Prefijo `export ` del dotenv de compose-spec.
        if let Some(rest) = line
            .strip_prefix("export ")
            .or_else(|| line.strip_prefix("export\t"))
        {
            line = rest.trim_start();
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        let value = value.trim();
        let mut value = value.to_string();
        let first = value.chars().next();
        match first {
            Some(quote @ ('"' | '\'')) => {
                // Valor entrecomillado: todo lo que sigue a la comilla de
                // cierre (comentarios incluidos) se descarta. Comilla sin
                // cerrar: valor tal cual.
                if let Some(end_rel) = value[1..].find(quote) {
                    value = value[1..1 + end_rel].to_string();
                }
            }
            _ => {
                // Sin comillas: comentario inline (sólo con espacio previo).
                if let Some(pos) = value
                    .char_indices()
                    .find(|&(i, c)| c == '#' && i > 0 && value[..i].ends_with([' ', '\t']))
                    .map(|(i, _)| i)
                {
                    value.truncate(pos);
                    value = value.trim_end().to_string();
                }
            }
        }
        env.insert(key.to_string(), value);
    }
    env
}

/// Interpola `content` con `env` usando la semántica de compose:
///
/// - `$$` → `$` literal.
/// - `$VAR` / `${VAR}` → valor de `VAR`, cadena vacía si no está definida.
/// - `${VAR:-def}` → `def` si `VAR` no está definida o está vacía.
/// - `${VAR-def}` → `def` si `VAR` no está definida.
/// - `${VAR:?}` / `${VAR:?msg}` → error si `VAR` no está definida o está vacía.
///
/// La única fuente de valores es `env` (el `.env` del stack); el entorno de
/// alloy NO participa.
pub fn interpolate(
    content: &str,
    env: &HashMap<String, String>,
) -> Result<String, ComposeConfigsError> {
    let chars: Vec<char> = content.chars().collect();
    let mut out = String::with_capacity(content.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '$' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        match chars.get(i + 1) {
            Some('$') => {
                out.push('$');
                i += 2;
            }
            Some('{') => {
                let end = chars[i + 2..]
                    .iter()
                    .position(|&c| c == '}')
                    .map(|p| p + i + 2)
                    .ok_or_else(|| ComposeConfigsError::Interpolation {
                        var: String::new(),
                        message: "'{' sin '}' de cierre".into(),
                    })?;
                let inner: String = chars[i + 2..end].iter().collect();
                out.push_str(&expand_braced(&inner, env)?);
                i = end + 1;
            }
            Some(&c) if is_name_start(c) => {
                let end = i
                    + 1
                    + chars[i + 1..]
                        .iter()
                        .take_while(|&&c| is_name_char(c))
                        .count();
                let name: String = chars[i + 1..end].iter().collect();
                out.push_str(env.get(&name).map(String::as_str).unwrap_or(""));
                i = end;
            }
            _ => {
                out.push('$');
                i += 1;
            }
        }
    }
    Ok(out)
}

/// Expande el interior de `${...}`.
fn expand_braced(
    inner: &str,
    env: &HashMap<String, String>,
) -> Result<String, ComposeConfigsError> {
    let name_end = inner
        .char_indices()
        .take_while(|&(_, c)| is_name_char(c))
        .map(|(i, c)| i + c.len_utf8())
        .last()
        .unwrap_or(0);
    let name = &inner[..name_end];
    let rest = &inner[name_end..];
    if name.is_empty() || !is_name_start(name.chars().next().unwrap_or('\0')) {
        return Err(ComposeConfigsError::Interpolation {
            var: name.to_string(),
            message: format!("nombre de variable inválido en '${{{inner}}}'"),
        });
    }
    let value = env.get(name);
    let result = match rest {
        "" => value.map(String::as_str).unwrap_or("").to_string(),
        rest if rest.starts_with(":-") => {
            let default = &rest[2..];
            reject_unsupported_syntax(name, inner, default)?;
            match value.filter(|v| !v.is_empty()) {
                Some(v) => v.clone(),
                None => default.to_string(),
            }
        }
        rest if rest.starts_with('-') => {
            let default = &rest[1..];
            reject_unsupported_syntax(name, inner, default)?;
            match value {
                Some(v) => v.clone(),
                None => default.to_string(),
            }
        }
        rest if rest.starts_with(":?") => {
            let required = value.filter(|v| !v.is_empty());
            match required {
                Some(v) => v.clone(),
                None => {
                    let msg = &rest[2..];
                    return Err(ComposeConfigsError::Interpolation {
                        var: name.to_string(),
                        message: format!(
                            "variable obligatoria no definida{}",
                            if msg.is_empty() {
                                String::new()
                            } else {
                                format!(": {msg}")
                            }
                        ),
                    });
                }
            }
        }
        // `${VAR?err}` (error obligatorio sin ':', variante de compose 2.x):
        // no soportado; fail-closed explícito.
        rest if rest.starts_with('?') => {
            return Err(ComposeConfigsError::Interpolation {
                var: name.to_string(),
                message: format!(
                    "sintaxis no soportada en '${{{inner}}}': '?err' sin ':' (usa ':?')"
                ),
            });
        }
        rest => {
            return Err(ComposeConfigsError::Interpolation {
                var: name.to_string(),
                message: format!("sintaxis no soportada en '${{{inner}}}': '{rest}'"),
            });
        }
    };
    Ok(result)
}

/// Los defaults anidados (`${A:-${B}}`) y cualquier `$` dentro del default no
/// se expanden: fail-closed en vez de emitir texto interpolado incorrecto.
fn reject_unsupported_syntax(
    name: &str,
    inner: &str,
    default: &str,
) -> Result<(), ComposeConfigsError> {
    if default.contains('$') {
        return Err(ComposeConfigsError::Interpolation {
            var: name.to_string(),
            message: format!("sintaxis no soportada en '${{{inner}}}': defaults con '$' anidado"),
        });
    }
    Ok(())
}

fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

// ── Tarball ──────────────────────────────────────────────────

/// Construye el tarball de materialización: entradas de directorio (0755,
/// root) para todos los ancestros de cada target y el fichero con su
/// `mode`/`uid`/`gid`. Las rutas son relativas a `/` para poder extraer con
/// `path = "/"`.
pub fn build_tar(files: &[InlineConfigFile]) -> Result<Vec<u8>, ComposeConfigsError> {
    let mut builder = tar::Builder::new(Vec::new());
    // Ancestros de todos los targets (sin el propio fichero ni '/'), ordenados
    // para que los padres precedan a los hijos.
    let mut dirs: BTreeSet<PathBuf> = BTreeSet::new();
    for file in files {
        let target =
            file.target
                .strip_prefix("/")
                .map_err(|_| ComposeConfigsError::InvalidTarget {
                    target: file.target.display().to_string(),
                })?;
        let mut ancestors = target.ancestors();
        ancestors.next(); // el target en sí
        for a in ancestors {
            // `ancestors()` termina con la raíz vacía para rutas relativas.
            if a.as_os_str().is_empty() {
                break;
            }
            dirs.insert(a.to_path_buf());
        }
    }
    for dir in dirs {
        let mut header = tar::Header::new_gnu();
        header.set_size(0);
        header.set_mode(0o755);
        header.set_uid(0);
        header.set_gid(0);
        header.set_mtime(0);
        header.set_entry_type(tar::EntryType::Directory);
        header.set_cksum();
        builder
            .append_data(&mut header, &dir, std::io::empty())
            .map_err(tar_error)?;
    }
    for file in files {
        let rel =
            file.target
                .strip_prefix("/")
                .map_err(|_| ComposeConfigsError::InvalidTarget {
                    target: file.target.display().to_string(),
                })?;
        let mut header = tar::Header::new_gnu();
        header.set_size(file.content.len() as u64);
        header.set_mode(file.mode);
        header.set_uid(u64::from(file.uid));
        header.set_gid(u64::from(file.gid));
        header.set_mtime(0);
        header.set_entry_type(tar::EntryType::Regular);
        header.set_cksum();
        builder
            .append_data(&mut header, rel, file.content.as_slice())
            .map_err(tar_error)?;
    }
    builder.into_inner().map_err(tar_error)
}

fn tar_error(e: std::io::Error) -> ComposeConfigsError {
    ComposeConfigsError::Io {
        path: "<tarball>".to_string(),
        source: e,
    }
}

// ── Tests (RED) ──────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const PROJECT: &str = "proj";
    const SERVICE: &str = "web";

    /// Fixture de stack: tempdir con `stacks/proj/` y los ficheros indicados.
    /// Devuelve (root, labels) donde los labels apuntan a los paths host.
    fn stack_fixture(files: &[(&str, &str)]) -> (TempDir, HashMap<String, String>) {
        let root = TempDir::new().expect("tempdir");
        let wd = root.path().join(PROJECT);
        std::fs::create_dir_all(&wd).expect("crear working_dir");
        let mut names = Vec::new();
        for (name, content) in files {
            let path = wd.join(name);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).expect("crear dir padre");
            }
            std::fs::write(&path, content).expect("escribir fichero");
            if name.ends_with(".yaml") || name.ends_with(".yml") {
                names.push(path.display().to_string());
            }
        }
        let labels = HashMap::from([
            (LABEL_COMPOSE_CONFIG_FILES.to_string(), names.join(",")),
            (
                LABEL_COMPOSE_WORKING_DIR.to_string(),
                wd.display().to_string(),
            ),
            (LABEL_COMPOSE_PROJECT.to_string(), PROJECT.to_string()),
            (LABEL_COMPOSE_SERVICE.to_string(), SERVICE.to_string()),
        ]);
        (root, labels)
    }

    fn plan_with(root: &TempDir, labels: &HashMap<String, String>) -> Vec<InlineConfigFile> {
        plan_inline_configs(labels, SERVICE, Some(root.path())).expect("plan ok")
    }

    // ── Detección ────────────────────────────────────────────

    #[test]
    fn detect_should_return_empty_plan_when_no_compose_labels() {
        let plan = plan_inline_configs(&HashMap::new(), SERVICE, None).expect("sin plan");
        assert!(plan.is_empty(), "sin labels compose no hay nada que hacer");
    }

    #[test]
    fn detect_should_return_empty_plan_when_service_has_no_inline_configs() {
        let (root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  fileconf:
    file: ./external.txt
services:
  web:
    image: alpine
    configs:
      - fileconf
",
        )]);
        let plan = plan_with(&root, &labels);
        assert!(plan.is_empty(), "configs con file: están fuera de scope");
    }

    #[test]
    fn detect_should_return_empty_plan_when_service_has_no_configs_key() {
        let (root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
services:
  web:
    image: alpine
",
        )]);
        assert!(plan_with(&root, &labels).is_empty());
    }

    #[test]
    fn detect_short_syntax_should_plan_target_slash_name_with_default_mode() {
        let (root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  appconf:
    content: 'hello'
services:
  web:
    image: alpine
    configs:
      - appconf
",
        )]);
        let plan = plan_with(&root, &labels);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].target, PathBuf::from("/appconf"));
        assert_eq!(plan[0].mode, 0o400);
        assert_eq!(plan[0].uid, 0);
        assert_eq!(plan[0].gid, 0);
        assert_eq!(plan[0].content, b"hello");
    }

    #[test]
    fn detect_long_syntax_should_respect_target_mode_uid_gid() {
        let (root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  appconf:
    content: 'x'
services:
  web:
    image: alpine
    configs:
      - source: appconf
        target: /etc/app/app.yaml
        mode: 0440
        uid: '1000'
        gid: '1000'
",
        )]);
        let plan = plan_with(&root, &labels);
        assert_eq!(plan[0].target, PathBuf::from("/etc/app/app.yaml"));
        assert_eq!(plan[0].mode, 0o440);
        assert_eq!(plan[0].uid, 1000);
        assert_eq!(plan[0].gid, 1000);
    }

    #[test]
    fn detect_should_fail_closed_without_stacks_dir_for_compose_container() {
        let (_, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  appconf:
    content: 'x'
services:
  web:
    image: alpine
    configs:
      - appconf
",
        )]);
        let err = plan_inline_configs(&labels, SERVICE, None).unwrap_err();
        assert!(
            matches!(err, ComposeConfigsError::NoStacksDir { .. }),
            "sin ALLOY_COMPOSE_STACKS_DIR debe ser fail-closed: {err:?}"
        );
    }

    #[test]
    fn detect_should_fail_closed_when_service_label_missing() {
        let (root, labels) = stack_fixture(&[("compose.yaml", "services: {}")]);
        let err = plan_inline_configs(&labels, "", Some(root.path())).unwrap_err();
        assert!(
            matches!(err, ComposeConfigsError::MissingLabel { .. }),
            "service vacío con config_files presente debe fallar: {err:?}"
        );
    }

    // ── Interpolación ────────────────────────────────────────

    fn env_from(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn interpolate_should_replace_defined_variable() {
        let env = env_from(&[("VALET_TOKEN", "abc")]);
        assert_eq!(
            interpolate("token=${VALET_TOKEN}", &env).unwrap(),
            "token=abc"
        );
        assert_eq!(
            interpolate("token=$VALET_TOKEN", &env).unwrap(),
            "token=abc"
        );
    }

    #[test]
    fn interpolate_should_replace_undefined_with_empty() {
        let env = env_from(&[]);
        assert_eq!(interpolate("x=${NO_EXISTE}y", &env).unwrap(), "x=y");
        assert_eq!(interpolate("x=$NO_EXISTE y", &env).unwrap(), "x= y");
    }

    #[test]
    fn interpolate_should_apply_defaults() {
        let env = env_from(&[("B", "2"), ("EMPTY", "")]);
        assert_eq!(interpolate("${A:-x}", &env).unwrap(), "x");
        assert_eq!(interpolate("${B:-x}", &env).unwrap(), "2");
        assert_eq!(interpolate("${EMPTY:-x}", &env).unwrap(), "x");
        assert_eq!(interpolate("${B-y}", &env).unwrap(), "2");
        assert_eq!(interpolate("${EMPTY-y}", &env).unwrap(), "");
        assert_eq!(interpolate("${A-y}", &env).unwrap(), "y");
    }

    #[test]
    fn interpolate_should_escape_dollar_sign() {
        let env = env_from(&[]);
        assert_eq!(interpolate("$$HOME=$$PATH", &env).unwrap(), "$HOME=$PATH");
    }

    #[test]
    fn interpolate_should_fail_on_required_missing_variable() {
        let env = env_from(&[]);
        let err = interpolate("${TOKEN:?obligatoria}", &env).unwrap_err();
        assert!(
            matches!(err, ComposeConfigsError::Interpolation { ref var, .. } if var == "TOKEN"),
            "{err:?}"
        );
        assert!(interpolate("${TOKEN:?}", &env).is_err());
    }

    #[test]
    fn interpolate_should_fail_on_question_mark_without_colon() {
        // `${VAR?err}` (variante de compose 2.x sin ':'): fail-closed explícito.
        let env = env_from(&[]);
        let err = interpolate("${TOKEN?obligatoria}", &env).unwrap_err();
        assert!(
            matches!(err, ComposeConfigsError::Interpolation { ref var, .. } if var == "TOKEN"),
            "{err:?}"
        );
        assert!(interpolate("x${A?}y", &env).is_err());
    }

    #[test]
    fn interpolate_should_fail_on_nested_defaults() {
        // Defaults anidados (${A:-${B}}) y cualquier '$' en el default:
        // fail-closed, nunca texto interpolado incorrecto.
        let env = env_from(&[("B", "2")]);
        assert!(interpolate("${A:-${B}}", &env).is_err());
        assert!(interpolate("${A-${B}}", &env).is_err());
        assert!(interpolate("${A:-x$y}", &env).is_err());
    }

    #[test]
    fn interpolate_should_use_stack_env_file() {
        let (root, labels) = stack_fixture(&[
            (
                "compose.yaml",
                r"
configs:
  appconf:
    content: 'token=${SECRET} missing=${UNDEF} escaped=$${LITERAL} defaulted=${A:-x}'
services:
  web:
    image: alpine
    configs:
      - appconf
",
            ),
            (".env", "# comentario\nSECRET=abc\n"),
        ]);
        let plan = plan_with(&root, &labels);
        assert_eq!(
            plan[0].content,
            b"token=abc missing= escaped=${LITERAL} defaulted=x"
        );
    }

    #[test]
    fn interpolate_should_treat_missing_env_file_as_empty() {
        let (root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  appconf:
    content: '${UNDEF}-$${LIT}'
services:
  web:
    image: alpine
    configs:
      - appconf
",
        )]);
        let plan = plan_with(&root, &labels);
        assert_eq!(plan[0].content, b"-${LIT}");
    }

    #[test]
    fn env_file_should_support_export_prefix_and_inline_comments() {
        let env = parse_env_file(
            "export A=1\nexport\tB=2\nC=3 # comentario inline\nD=\"4\" # comilla\nE='v # x'\nF=5#sin espacio\n",
        );
        assert_eq!(env.get("A").map(String::as_str), Some("1"));
        assert_eq!(env.get("B").map(String::as_str), Some("2"));
        assert_eq!(env.get("C").map(String::as_str), Some("3"));
        assert_eq!(env.get("D").map(String::as_str), Some("4"));
        // El '#' dentro de comillas es parte del valor.
        assert_eq!(env.get("E").map(String::as_str), Some("v # x"));
        // Sin espacio previo, el '#' es parte del valor (dotenv de compose).
        assert_eq!(env.get("F").map(String::as_str), Some("5#sin espacio"));
    }

    #[test]
    fn paths_should_fail_closed_on_parent_dir_in_config_files_rel() {
        let root = TempDir::new().expect("tempdir");
        let wd = root.path().join(PROJECT);
        std::fs::create_dir_all(&wd).expect("wd");
        let labels = HashMap::from([
            (
                LABEL_COMPOSE_CONFIG_FILES.to_string(),
                format!("{}/../escape.yaml", wd.display()),
            ),
            (
                LABEL_COMPOSE_WORKING_DIR.to_string(),
                wd.display().to_string(),
            ),
            (LABEL_COMPOSE_PROJECT.to_string(), PROJECT.to_string()),
        ]);
        let err = plan_inline_configs(&labels, SERVICE, Some(root.path())).unwrap_err();
        assert!(
            matches!(err, ComposeConfigsError::FileOutsideWorkingDir { .. }),
            "'..' en la parte relativa debe ser fail-closed: {err:?}"
        );
    }

    #[test]
    fn paths_should_fail_closed_on_relative_target() {
        let (root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  appconf:
    content: 'x'
services:
  web:
    image: alpine
    configs:
      - source: appconf
        target: ../etc/passwd
",
        )]);
        let err = plan_inline_configs(&labels, SERVICE, Some(root.path())).unwrap_err();
        assert!(
            matches!(err, ComposeConfigsError::InvalidTarget { .. }),
            "'..' en el target debe ser fail-closed: {err:?}"
        );
    }

    #[test]
    fn paths_should_fail_closed_on_invalid_mode_uid_gid() {
        let (root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  appconf:
    content: 'x'
services:
  web:
    image: alpine
    configs:
      - source: appconf
        mode: 'no-es-modo'
",
        )]);
        let err = plan_inline_configs(&labels, SERVICE, Some(root.path())).unwrap_err();
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    #[test]
    fn paths_should_fail_closed_on_non_string_content() {
        let (root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  appconf:
    content: 1234
services:
  web:
    image: alpine
    configs:
      - appconf
",
        )]);
        let err = plan_inline_configs(&labels, SERVICE, Some(root.path())).unwrap_err();
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    #[test]
    fn paths_should_fail_closed_on_duplicated_targets() {
        let (root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  c1:
    content: 'uno'
  c2:
    content: 'dos'
services:
  web:
    image: alpine
    configs:
      - source: c1
        target: /a.txt
      - source: c2
        target: /a.txt
",
        )]);
        let err = plan_inline_configs(&labels, SERVICE, Some(root.path())).unwrap_err();
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    // ── Resolución de rutas ──────────────────────────────────

    #[test]
    fn paths_should_resolve_working_dir_into_stacks_dir() {
        let (root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  appconf:
    content: 'resuelto'
services:
  web:
    image: alpine
    configs:
      - source: appconf
        target: /etc/vector/vector.yaml
",
        )]);
        let plan = plan_with(&root, &labels);
        // Se leyó <stacks_dir>/proj/compose.yaml (el fichero escrito en el
        // working_dir host), lo que prueba la resolución host→contenedor.
        assert_eq!(plan[0].content, b"resuelto");
        assert_eq!(plan[0].target, PathBuf::from("/etc/vector/vector.yaml"));
    }

    #[test]
    fn paths_should_fail_closed_when_config_file_is_outside_working_dir() {
        let root = TempDir::new().expect("tempdir");
        let wd = root.path().join(PROJECT);
        std::fs::create_dir_all(&wd).expect("wd");
        let outside = root.path().join("fuera.yaml");
        std::fs::write(&outside, "configs: {}\n").expect("escribir");
        let labels = HashMap::from([
            (
                LABEL_COMPOSE_CONFIG_FILES.to_string(),
                outside.display().to_string(),
            ),
            (
                LABEL_COMPOSE_WORKING_DIR.to_string(),
                wd.display().to_string(),
            ),
            (LABEL_COMPOSE_PROJECT.to_string(), PROJECT.to_string()),
        ]);
        let err = plan_inline_configs(&labels, SERVICE, Some(root.path())).unwrap_err();
        assert!(
            matches!(err, ComposeConfigsError::FileOutsideWorkingDir { .. }),
            "{err:?}"
        );
    }

    #[test]
    fn paths_should_merge_multiple_files_last_wins() {
        let (root, labels) = stack_fixture(&[
            (
                "a.yaml",
                r"
configs:
  shared:
    content: 'de-a'
  only_a:
    content: 'a'
services:
  web:
    image: alpine
    configs:
      - shared
",
            ),
            (
                "b.yaml",
                r"
configs:
  shared:
    content: 'de-b'
services:
  web:
    image: alpine
    configs:
      - shared
",
            ),
        ]);
        // El label de config_files ya contiene "a.yaml,b.yaml".
        let plan = plan_with(&root, &labels);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].content, b"de-b", "last-wins entre ficheros");
    }

    #[test]
    fn paths_should_merge_service_configs_by_source_last_wins() {
        let (root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  c1:
    content: 'uno'
  c2:
    content: 'dos'
services:
  web:
    image: alpine
    configs:
      - source: c1
        target: /a.txt
      - source: c1
        target: /b.txt
",
        )]);
        let plan = plan_with(&root, &labels);
        assert_eq!(plan.len(), 1, "misma source → last-wins");
        assert_eq!(plan[0].target, PathBuf::from("/b.txt"));
    }

    #[test]
    fn paths_should_fail_closed_on_unparsable_compose() {
        let (root, labels) = stack_fixture(&[("compose.yaml", ":\n  - [roto")]);
        let err = plan_inline_configs(&labels, SERVICE, Some(root.path())).unwrap_err();
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    #[test]
    fn paths_should_fail_closed_on_missing_config_def() {
        let (root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
services:
  web:
    image: alpine
    configs:
      - fantasma
",
        )]);
        let err = plan_inline_configs(&labels, SERVICE, Some(root.path())).unwrap_err();
        assert!(
            matches!(err, ComposeConfigsError::MissingConfigDef { .. }),
            "{err:?}"
        );
    }
}
