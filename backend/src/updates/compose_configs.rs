//! Planificación de los `configs:` inline de Docker Compose para
//! [`crate::updates::handlers::recreate_container`] (issues #222 y #229).
//!
//! El engine NO expone los ficheros `configs:` inline en el spec del contenedor
//! (ni en el inspect de la API 1.52 ni como config objects sin swarm), así que
//! una recreación por spec-copy los pierde. Este módulo:
//! - resuelve el stack por los labels de compose
//!   ([`resolve_stack_compose`]), sin variables de entorno: `working_dir` si
//!   contiene un compose reconocible, o el directorio padre de la primera
//!   entrada de `config_files`;
//! - planifica los targets ([`plan_inline_configs`]) desde el compose o desde
//!   el manifest cacheado por proyecto (SQLite) cuando el compose ya no es
//!   localizable;
//! - aporta el `content:` interpolado como fallback (issue #222) mientras el
//!   contenido autoritativo se descarga del contenedor antiguo en
//!   [`crate::updates::handlers::recreate_container`].
//!
//! Limitaciones documentadas:
//! - Solo `configs` top-level con `content:` inline; `file:`/`external: true`
//!   quedan fuera del plan (se conservan como hoy).
//! - Merge multi-fichero simplificado: mapa `configs` last-wins y `configs`
//!   del servicio fusionados por `source` last-wins.
//! - La interpolación usa SOLO el `.env` del stack; el entorno de alloy no
//!   participa.
//! - Fail-closed: sin compose localizable **ni** manifest cacheado la
//!   recreación aborta (no se puede descartar la existencia de configs inline).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::{de, Deserialize, Deserializer, Serialize};

use crate::models::{
    LABEL_COMPOSE_CONFIG_FILES, LABEL_COMPOSE_PROJECT, LABEL_COMPOSE_SERVICE,
    LABEL_COMPOSE_WORKING_DIR,
};

/// Modo por defecto de un fichero inline (`0400`) cuando el compose no define
/// `mode` en la sintaxis larga.
pub const DEFAULT_CONFIG_MODE: u32 = 0o400;

/// Nombres de fichero compose reconocidos, en orden de detección.
pub const COMPOSE_FILE_NAMES: [&str; 4] = [
    "compose.yaml",
    "compose.yml",
    "docker-compose.yaml",
    "docker-compose.yml",
];

/// Causa concreta del fallo de resolución de un stack compose
/// (change `compose-configs-diagnostic`, issue #232).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackResolveCause {
    /// El directorio del label no existe dentro del contenedor (label obsoleto
    /// o root no montado: el mensaje presenta ambas posibilidades).
    DirectoryMissing,
    /// El directorio existe pero no contiene un compose reconocible.
    NoComposeFile,
    /// La entrada de `config_files` no tiene directorio padre utilizable.
    NoParent,
}

/// Resumen de resolución sobre un conjunto de contenedores (diagnóstico de
/// arranque, sin daemon).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnresolvedSummary {
    /// Contenedores con labels de compose inspeccionados.
    pub compose_containers: usize,
    /// Cuántos de ellos no resuelven su compose.
    pub unresolved: usize,
    /// Hasta 3 prefijos distintos de labels no resueltos (para el WARN).
    pub sample_prefixes: Vec<String>,
}

/// Stack compose resuelto a partir de los labels del contenedor (issue #229).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedCompose {
    /// Label `com.docker.compose.project`.
    pub project: String,
    /// Directorio del stack (contiene el compose).
    pub dir: PathBuf,
    /// Fichero compose detectado dentro de `dir`.
    pub file: PathBuf,
}

/// Target inline serializable para el manifest cacheado por proyecto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigTarget {
    /// Ruta absoluta dentro del contenedor.
    pub target: String,
    /// Modo declarado en el compose (fallback si no hay descarga).
    pub mode: u32,
    /// UID declarado en el compose.
    pub uid: u32,
    /// GID declarado en el compose.
    pub gid: u32,
}

/// Un fichero inline planificado a materializar en el rootfs del contenedor nuevo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineConfigFile {
    /// Ruta absoluta dentro del contenedor (el `target` del compose).
    pub target: PathBuf,
    /// Contenido interpolado del compose (fallback si la descarga falla).
    /// `None` cuando los targets proceden del manifest cacheado.
    pub content: Option<Vec<u8>>,
    /// Modo octal del fichero (compose `mode` o [`DEFAULT_CONFIG_MODE`]).
    pub mode: u32,
    /// UID propietario (compose `uid`, por defecto 0).
    pub uid: u32,
    /// GID propietario (compose `gid`, por defecto 0).
    pub gid: u32,
}

/// Fichero ya materializable con su contenido y metadatos definitivos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterializedFile {
    /// Ruta absoluta dentro del contenedor.
    pub target: PathBuf,
    /// Contenido definitivo (del contenedor antiguo o interpolado).
    pub content: Vec<u8>,
    /// Modo real del fichero.
    pub mode: u32,
    /// UID real del fichero.
    pub uid: u32,
    /// GID real del fichero.
    pub gid: u32,
}

/// Errores de la planificación de configs inline. Cualquiera de ellos aborta
/// la recreación (fail-closed) antes de arrancar el contenedor nuevo.
#[derive(Debug, thiserror::Error)]
pub enum ComposeConfigsError {
    /// No se pudo localizar dinámicamente el compose del stack (labels
    /// obsoletos, root no montado o fichero movido) y no hay manifest cacheado.
    #[error("{}", stack_not_resolved_message(project, tried, cause))]
    StackNotResolved {
        /// Proyecto compose (o cadena vacía si falta el label).
        project: String,
        /// Detalle de las rutas probadas y por qué fallaron.
        tried: String,
        /// Causa concreta del fallo (dirige el diagnóstico accionable).
        cause: StackResolveCause,
    },
    /// Hay labels compose pero ni compose localizable ni manifest cacheado.
    #[error(
        "sin compose localizable para '{project}' ni manifest cacheado: \
         no se pueden resolver los configs inline (fail-closed)"
    )]
    NoComposeSource {
        /// Proyecto compose.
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

/// Opciones de parseo YAML de compose compatibles con la semántica anterior
/// (`serde_yaml` 0.10, change `migrate-serde-yaml-to-saphyr`):
///
/// - `leading_zero_numbers_as_strings`: un entero con ceros a la izquierda
///   (`0440`) se conserva como string, igual que en `serde_yaml`. Sin esta
///   opción `serde-saphyr` lo infiere como `440.0` (float) y el enum untagged
///   `String | u64` de `mode`/`uid`/`gid` no casaría.
/// - `duplicate_keys: LastWins`: las claves duplicadas se quedan con la
///   última aparición, como en el `Mapping` de `serde_yaml`. Es global: en
///   los nombres de mapa (`configs:`/`services:`) reproduce exactamente el
///   last-wins previo; dentro de un mapping de detalle vía enum untagged,
///   saphyr rechaza la clave duplicada (`Parse`, fail-closed), más estricto
///   que el DOM perezoso previo. Decisión consciente (ver docs/ y el test
///   `paths_should_fail_closed_on_duplicate_detail_field`).
fn compose_yaml_options() -> serde_saphyr::Options {
    serde_saphyr::options! {
        leading_zero_numbers_as_strings: true,
        duplicate_keys: serde_saphyr::options::DuplicateKeyPolicy::LastWins,
    }
}

/// Documento compose reducido a lo que necesitamos.
///
/// Los mapas van envueltos en `Option` porque `serde-saphyr` rechaza un
/// mapping `configs:`/`services:` en blanco (`null` u omitido) donde
/// `serde_yaml` aceptaba vacío; `None` se normaliza a mapa vacío (ver
/// [`ComposeDoc::into_parts`]). Por la misma razón el valor de cada servicio
/// es `Option<ServiceDef>`: un servicio en blanco (`web:` sin cuerpo) es un
/// servicio presente sin entradas.
#[derive(Debug, Deserialize, Default)]
struct ComposeDoc {
    #[serde(default)]
    configs: Option<BTreeMap<String, ConfigEntry>>,
    #[serde(default)]
    services: Option<BTreeMap<String, Option<ServiceDef>>>,
}

impl ComposeDoc {
    /// Normaliza el documento wire a mapas sin `Option` (en blanco = vacío).
    fn into_parts(self) -> (BTreeMap<String, ConfigEntry>, BTreeMap<String, ServiceDef>) {
        let configs = self.configs.unwrap_or_default();
        let services = self
            .services
            .unwrap_or_default()
            .into_iter()
            .map(|(name, def)| (name, def.unwrap_or_default()))
            .collect();
        (configs, services)
    }
}

/// Documento ya fusionado de varios ficheros compose (last-wins por clave).
struct MergedCompose {
    configs: BTreeMap<String, ConfigEntry>,
    services: BTreeMap<String, ServiceDef>,
}

/// Entrada `configs:` en forma corta o larga.
///
/// `serde-saphyr` es tipado y no expone un `Value`, así que la entrada se
/// modela con este enum untagged en los dos contextos donde aparece: la
/// definición top-level (`configs: { nombre: <entrada> }`) y las entradas de
/// cada servicio (`services.<svc>.configs: [<entrada>, …]`).
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum ConfigEntry {
    /// Sintaxis corta: un nombre suelto (`- appconf` en un servicio, o
    /// `simple: mi-config` en top-level).
    Name(String),
    /// Sintaxis larga: mapping con campos (ver [`ConfigDetail`]).
    Detail(ConfigDetail),
    /// Valor en blanco (`~`, `null` u omitido). `serde_yaml` lo conservaba
    /// como `Value::Null` (ignorado en top-level, rechazado en servicio);
    /// esta variante conserva esa semántica sin romper la deserialización.
    Empty(()),
}

/// Detalle de una config en sintaxis larga. Top-level y servicio comparten
/// los campos que `compose_configs` inspecciona; el resto (p. ej. `file:`,
/// `external:`) se ignora como antes.
///
/// `content`/`target`/`mode`/`uid`/`gid` usan
/// [`deserialize_present_non_null`]: ausente → `None`; presente válido →
/// `Some`; presente `null`/`~` explícito → error de parseo (fail-closed
/// histórico restaurado tras la auditoría del reviewer). `source` conserva
/// el `Option` plano (ver la doc del helper).
#[derive(Debug, Deserialize, Default)]
struct ConfigDetail {
    #[serde(default, deserialize_with = "deserialize_present_non_null")]
    content: Option<String>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default, deserialize_with = "deserialize_present_non_null")]
    target: Option<String>,
    #[serde(default, deserialize_with = "deserialize_present_non_null")]
    mode: Option<ModeValue>,
    #[serde(default, deserialize_with = "deserialize_present_non_null")]
    uid: Option<UidGid>,
    #[serde(default, deserialize_with = "deserialize_present_non_null")]
    gid: Option<UidGid>,
}

/// Deserializador para campos presentes pero no nulos.
///
/// Con `#[serde(default)]` + `Option<T>`, un `null`/`~` explícito se
/// deserializa como `None` (igual que ausente), y perdemos el fail-closed
/// previo (p. ej. `content: null` debe dar error, no omitirse; `mode: null`,
/// error, no default). Este helper distingue “ausente” (no se invoca; lo
/// resuelve `#[serde(default)]` → `None`) de “presente y válido”
/// (`Some(T)`), y rechaza `null`/`~` explícito en `visit_none`/`visit_unit`.
///
/// Se aplica a `content`/`target`/`mode`/`uid`/`gid` de [`ConfigDetail`]:
/// son los campos donde el comportamiento histórico era fail-closed ante
/// null. `source` queda fuera a propósito: `null` → `None` ya falla al
/// validar “sin source”, y en top-level `source: null` se ignoraba como
/// antes. Las colecciones en blanco (`configs:`/`services:`) y servicios
/// vacíos tampoco usan este helper: son vacíos, no errores (ver
/// [`ComposeDoc`]).
fn deserialize_present_non_null<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Present<T>(std::marker::PhantomData<T>);

    impl<'de, T> de::Visitor<'de> for Present<T>
    where
        T: Deserialize<'de>,
    {
        type Value = Option<T>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("un valor presente no nulo (o ausencia del campo)")
        }

        fn visit_none<E>(self) -> Result<Self::Value, E>
        where
            E: de::Error,
        {
            Err(E::custom(
                "null explícito no permitido: omitir el campo para usar el valor por defecto",
            ))
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E>
        where
            E: de::Error,
        {
            Err(E::custom(
                "null explícito no permitido: omitir el campo para usar el valor por defecto",
            ))
        }

        fn visit_some<D2>(self, deserializer: D2) -> Result<Self::Value, D2::Error>
        where
            D2: Deserializer<'de>,
        {
            T::deserialize(deserializer).map(Some)
        }
    }

    deserializer.deserialize_option(Present(std::marker::PhantomData))
}

/// `mode` de compose como string o número, normalizado por
/// [`parse_octal_mode`] a la representación interna (octal ya decodificado).
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum ModeValue {
    Text(String),
    Number(u64),
}

/// `uid`/`gid` de compose como string o número, normalizado por
/// [`parse_u32`] a entero decimal sin signo.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum UidGid {
    Text(String),
    Number(u64),
}

/// Servicio reducido a sus entradas `configs:`.
#[derive(Debug, Deserialize, Default)]
struct ServiceDef {
    #[serde(default)]
    configs: Option<Vec<ConfigEntry>>,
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

/// Resuelve el `(dir del stack, fichero compose)` a partir de los labels del
/// contenedor (issue #229), sin variables de entorno.
///
/// Cadena (la primera que resuelve gana):
/// 1. label `com.docker.compose.project.working_dir`, si el directorio existe y
///    contiene un compose reconocible ([`COMPOSE_FILE_NAMES`]);
/// 2. directorio padre de la primera entrada de
///    `com.docker.compose.project.config_files`, si contiene un compose.
///
/// `Ok(None)` si el contenedor no tiene labels de compose.
///
/// Cuando no resuelve, la causa sigue esta precedencia:
/// 1. `NoComposeFile` si algún directorio evaluado existía pero no contenía un
///    compose (el problema es el fichero, aunque otro candidato faltara);
/// 2. `DirectoryMissing` si ningún directorio evaluado existía (label obsoleto o
///    root no montado);
/// 3. `NoParent` si no hubo ni directorio que evaluar (entrada de
///    `config_files` sin padre o `config_files` sin entradas utilizables).
pub fn resolve_stack_compose(
    labels: &HashMap<String, String>,
) -> Result<Option<ResolvedCompose>, ComposeConfigsError> {
    let config_files = labels
        .get(LABEL_COMPOSE_CONFIG_FILES)
        .map(String::as_str)
        .filter(|v| !v.trim().is_empty());
    let working_dir = labels
        .get(LABEL_COMPOSE_WORKING_DIR)
        .map(String::as_str)
        .filter(|v| !v.trim().is_empty());
    if config_files.is_none() && working_dir.is_none() {
        return Ok(None);
    }

    let mut tried = Vec::new();
    let mut saw_missing_dir = false;
    let mut saw_dir_without_compose = false;
    let mut saw_no_parent = false;

    // 1. working_dir.
    if let Some(wd) = working_dir {
        let dir = PathBuf::from(wd);
        if dir.is_dir() {
            if let Some(file) = find_compose_file(&dir) {
                return Ok(Some(ResolvedCompose {
                    project: required_project(labels)?,
                    dir,
                    file,
                }));
            }
            saw_dir_without_compose = true;
            tried.push(format!("{wd}: sin compose reconocible"));
        } else {
            saw_missing_dir = true;
            tried.push(format!("{wd}: directorio inexistente"));
        }
    }

    // 2. directorio padre de la primera entrada de config_files.
    if let Some(entries) = config_files {
        match entries.split(',').map(str::trim).find(|e| !e.is_empty()) {
            Some(entry) => match Path::new(entry).parent() {
                Some(parent) if !parent.as_os_str().is_empty() => {
                    if parent.is_dir() {
                        if let Some(file) = find_compose_file(parent) {
                            return Ok(Some(ResolvedCompose {
                                project: required_project(labels)?,
                                dir: parent.to_path_buf(),
                                file,
                            }));
                        }
                        saw_dir_without_compose = true;
                        tried.push(format!("{entry}: dir padre sin compose reconocible"));
                    } else {
                        saw_missing_dir = true;
                        tried.push(format!("{entry}: directorio padre inexistente"));
                    }
                }
                _ => {
                    saw_no_parent = true;
                    tried.push(format!("{entry}: sin directorio padre"));
                }
            },
            None => {
                // `config_files` no vacío tras trim pero sin ninguna entrada
                // utilizable (p. ej. `","` o `" , "`): no hay entrada de la
                // que derivar un directorio padre.
                saw_no_parent = true;
                tried.push(format!("{entries}: sin entrada utilizable"));
            }
        }
    }

    // Precedencia: si algún directorio existía (aunque sin compose) el problema
    // es de fichero; si ninguno existía, el label apunta fuera del contenedor;
    // y si no hubo ni directorio que comprobar, la entrada no tenía padre.
    let cause = if saw_dir_without_compose {
        StackResolveCause::NoComposeFile
    } else if saw_missing_dir {
        StackResolveCause::DirectoryMissing
    } else if saw_no_parent {
        StackResolveCause::NoParent
    } else {
        // Defensivo: sin labels se devolvió `Ok(None)` y cada intento fija al
        // menos una flag, así que hoy es inalcanzable; si se añadiera un camino
        // nuevo sin flag, un diagnóstico genérico (dir ausente) es preferible a
        // un `panic!`.
        StackResolveCause::DirectoryMissing
    };

    Err(ComposeConfigsError::StackNotResolved {
        project: labels
            .get(LABEL_COMPOSE_PROJECT)
            .cloned()
            .unwrap_or_default(),
        tried: tried.join("; "),
        cause,
    })
}

/// Mensaje accionable de [`ComposeConfigsError::StackNotResolved`] según la
/// causa (issue #232).
///
/// - `DirectoryMissing`: presenta **las dos** causas posibles (label obsoleto o
///   root no montado) y cómo distinguirlas; el redeploy no es la única acción.
/// - `NoComposeFile`: lista los nombres probados y no menciona montajes.
/// - `NoParent`: identifica la entrada de `config_files` que falló.
fn stack_not_resolved_message(project: &str, tried: &str, cause: &StackResolveCause) -> String {
    match cause {
        StackResolveCause::DirectoryMissing => format!(
            "no se pudo localizar el compose del stack '{project}': el directorio del label \
             no existe dentro del contenedor de alloy ({tried}). Causas posibles: (1) label \
             obsoleto: el path ya no existe en el host; (2) root no montado: el path existe en \
             el host pero no está montado en el contenedor de alloy. Para distinguirlas, \
             comprueba los mounts del contenedor (`docker inspect alloy` → Mounts) y la \
             existencia del fichero desde dentro (`docker exec alloy test -e <path>`). Si el \
             label es realmente obsoleto, redeploya el stack para reescribir sus labels de \
             compose o siembra un manifest cacheado"
        ),
        StackResolveCause::NoComposeFile => format!(
            "no se pudo localizar el compose del stack '{project}': el directorio existe dentro \
             del contenedor pero no contiene ninguno de los nombres probados ({tried}). \
             Nombres probados: {}. Redeploya el stack para reescribir sus labels de compose o \
             siembra un manifest cacheado",
            COMPOSE_FILE_NAMES.join(", ")
        ),
        StackResolveCause::NoParent => format!(
            "no se pudo localizar el compose del stack '{project}': una entrada de \
             'com.docker.compose.project.config_files' no tiene directorio padre utilizable \
             ({tried}). Cada entrada del label debe ser un path absoluto con directorio padre; \
             redeploya el stack para reescribir sus labels de compose o siembra un manifest \
             cacheado"
        ),
    }
}

/// Resumen puro (sin daemon) de cuántos contenedores compose resuelven su
/// compose, para el diagnóstico de arranque (issue #232).
///
/// Un label set sin labels de compose (`Ok(None)`) no cuenta como contenedor
/// compose. Los prefijos de muestra son el directorio padre del directorio de
/// stack del label (el root de stacks esperado), únicos y como máximo 3.
///
/// Cualquier `Err` cuenta como no resuelto, incluido `MissingLabel`: un
/// contenedor cuyo compose **sí** se localiza pero al que le falta el label
/// `com.docker.compose.project` también fallaría al recrear (no se puede
/// cachear por proyecto), así que el WARN no debe leerse como «compose no
/// encontrado» sino como «este contenedor no es recreable con seguridad».
pub fn summarize_unresolved(labels: &[HashMap<String, String>]) -> UnresolvedSummary {
    let mut compose_containers = 0;
    let mut unresolved = 0;
    let mut sample_prefixes: Vec<String> = Vec::new();
    for set in labels {
        match resolve_stack_compose(set) {
            Ok(Some(_)) => compose_containers += 1,
            Ok(None) => {}
            Err(_) => {
                // Incluye `MissingLabel` (compose localizable sin label de
                // proyecto): la recreación también fallaría.
                compose_containers += 1;
                unresolved += 1;
                if sample_prefixes.len() < 3 {
                    if let Some(prefix) = unresolved_prefix(set) {
                        if !sample_prefixes.contains(&prefix) {
                            sample_prefixes.push(prefix);
                        }
                    }
                }
            }
        }
    }
    UnresolvedSummary {
        compose_containers,
        unresolved,
        sample_prefixes,
    }
}

/// Root de stacks esperado según los labels de un contenedor no resuelto: el
/// directorio padre de su directorio de stack (`working_dir` o el padre de la
/// primera entrada de `config_files`).
fn unresolved_prefix(labels: &HashMap<String, String>) -> Option<String> {
    let stack_dir = labels
        .get(LABEL_COMPOSE_WORKING_DIR)
        .map(String::as_str)
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            labels
                .get(LABEL_COMPOSE_CONFIG_FILES)
                .and_then(|entries| entries.split(',').map(str::trim).find(|e| !e.is_empty()))
                .and_then(|entry| Path::new(entry).parent())
                .map(Path::to_path_buf)
                .filter(|p| !p.as_os_str().is_empty())
        })?;
    let prefix = stack_dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(&stack_dir);
    Some(prefix.display().to_string())
}

/// Mensaje del `WARN` único de arranque, o `None` si no hay nada que avisar
/// (todos resuelven o no hay contenedores compose).
pub fn startup_unresolved_warning(summary: &UnresolvedSummary) -> Option<String> {
    if summary.unresolved == 0 {
        return None;
    }
    let prefixes = if summary.sample_prefixes.is_empty() {
        "ninguno".to_string()
    } else {
        summary.sample_prefixes.join(", ")
    };
    Some(format!(
        "stacks compose sin resolver al arrancar: {}/{} sin resolver; prefijos de label no \
         resueltos: {prefixes}. Montajes esperados: cada root de stacks al mismo path que en el \
         host; si usas Dockge, el root de stacks de tu instalación accesible en /opt/stacks \
         dentro de alloy (remapeo del path interno de Dockge)",
        summary.unresolved, summary.compose_containers
    ))
}

/// Diagnóstico de arranque: emite **un único** `WARN` si hay contenedores
/// compose en marcha cuyo compose no es localizable. Recibe los label sets ya
/// recolectados (sin daemon) y devuelve el resumen calculado.
pub fn warn_unresolved_stacks(labels: &[HashMap<String, String>]) -> UnresolvedSummary {
    let summary = summarize_unresolved(labels);
    if let Some(message) = startup_unresolved_warning(&summary) {
        tracing::warn!(target: "alloy::updates::compose_configs", "{message}");
    }
    summary
}

/// Primer fichero compose reconocible dentro de `dir`, probando
/// [`COMPOSE_FILE_NAMES`] en orden.
fn find_compose_file(dir: &Path) -> Option<PathBuf> {
    COMPOSE_FILE_NAMES
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file())
}

/// Label `com.docker.compose.project` obligatorio para cachear por proyecto.
fn required_project(labels: &HashMap<String, String>) -> Result<String, ComposeConfigsError> {
    labels
        .get(LABEL_COMPOSE_PROJECT)
        .cloned()
        .filter(|p| !p.is_empty())
        .ok_or(ComposeConfigsError::MissingLabel {
            label: LABEL_COMPOSE_PROJECT,
            files_label: LABEL_COMPOSE_CONFIG_FILES,
        })
}

/// Calcula el plan de ficheros inline a materializar en el contenedor nuevo.
///
/// Devuelve una lista **vacía** (no-op) si el contenedor no es de compose. Si
/// `resolved` está presente, los targets y el `content:` de fallback se leen
/// del compose; si no, se usan los `cached` (manifest por proyecto). Sin
/// ninguna de las dos fuentes, fail-closed.
pub fn plan_inline_configs(
    labels: &HashMap<String, String>,
    service: &str,
    resolved: Option<&ResolvedCompose>,
    cached: Option<&[ConfigTarget]>,
) -> Result<Vec<InlineConfigFile>, ComposeConfigsError> {
    let has_compose_labels = labels.contains_key(LABEL_COMPOSE_CONFIG_FILES)
        || labels.contains_key(LABEL_COMPOSE_WORKING_DIR);
    if !has_compose_labels {
        return Ok(Vec::new());
    }
    if service.is_empty() {
        return Err(ComposeConfigsError::MissingLabel {
            label: LABEL_COMPOSE_SERVICE,
            files_label: LABEL_COMPOSE_CONFIG_FILES,
        });
    }
    if let Some(resolved) = resolved {
        match plan_from_compose(labels, service, resolved)? {
            // Servicio presente en el compose (con o sin configs inline).
            Some(files) => return Ok(files),
            // Servicio ausente del compose: no vaciar el cache; si lo hay, se
            // materializa desde el manifest; si no, fail-closed.
            None => {
                if let Some(cached) = cached {
                    return plan_from_cache(cached);
                }
                return Err(ComposeConfigsError::NoComposeSource {
                    project: labels
                        .get(LABEL_COMPOSE_PROJECT)
                        .cloned()
                        .unwrap_or_default(),
                });
            }
        }
    }
    if let Some(cached) = cached {
        return plan_from_cache(cached);
    }
    Err(ComposeConfigsError::NoComposeSource {
        project: labels
            .get(LABEL_COMPOSE_PROJECT)
            .cloned()
            .unwrap_or_default(),
    })
}

/// Valida un target inline: absoluto y sin `..`/`.`.
///
/// Se aplica tanto a los targets del compose como a los del manifest cacheado
/// (un cache manipulado no debe poder escribir fuera de la ruta esperada).
fn validate_target(target: &str) -> Result<(), ComposeConfigsError> {
    if !target.starts_with('/') {
        return Err(ComposeConfigsError::InvalidTarget {
            target: target.to_string(),
        });
    }
    if Path::new(target).components().any(|c| {
        matches!(
            c,
            std::path::Component::ParentDir | std::path::Component::CurDir
        )
    }) {
        return Err(ComposeConfigsError::InvalidTarget {
            target: target.to_string(),
        });
    }
    Ok(())
}

/// Plan desde el manifest cacheado (sin contenido: el contenido viene del
/// contenedor antiguo). Valida cada target igual que el camino compose.
fn plan_from_cache(cached: &[ConfigTarget]) -> Result<Vec<InlineConfigFile>, ComposeConfigsError> {
    cached
        .iter()
        .map(|target| {
            validate_target(&target.target)?;
            Ok(InlineConfigFile {
                target: PathBuf::from(&target.target),
                content: None,
                mode: target.mode,
                uid: target.uid,
                gid: target.gid,
            })
        })
        .collect()
}

/// Serializa los targets de un plan para el manifest cacheado (sin contenido).
pub fn manifest_from_plan(plan: &[InlineConfigFile]) -> Vec<ConfigTarget> {
    plan.iter()
        .map(|file| ConfigTarget {
            target: file.target.display().to_string(),
            mode: file.mode,
            uid: file.uid,
            gid: file.gid,
        })
        .collect()
}

/// Deserializa el `targets_json` de un manifest cacheado.
pub fn parse_manifest(targets_json: &str) -> Result<Vec<ConfigTarget>, ComposeConfigsError> {
    serde_json::from_str(targets_json).map_err(|e| ComposeConfigsError::Parse {
        path: "<manifest>".to_string(),
        message: e.to_string(),
    })
}

/// Plan a partir del compose resuelto (targets + `content:` interpolado).
///
/// `Ok(None)` si el servicio no existe en el compose (para distinguirlo de un
/// servicio presente sin configs inline, que es `Ok(Some(vec![]))`).
fn plan_from_compose(
    labels: &HashMap<String, String>,
    service: &str,
    resolved: &ResolvedCompose,
) -> Result<Option<Vec<InlineConfigFile>>, ComposeConfigsError> {
    let files = compose_files(labels, resolved);
    let merged = read_and_merge(&files)?;
    let error_path = resolved.file.display().to_string();

    // Entradas `configs:` del servicio, fusionadas por `source` (last-wins).
    let Some(entries) = merged
        .services
        .get(service)
        .and_then(|s| s.configs.as_ref())
    else {
        // Servicio ausente (o sin `configs:`): distinguimos ambos casos.
        return if merged.services.contains_key(service) {
            Ok(Some(Vec::new()))
        } else {
            Ok(None)
        };
    };
    let mut by_source: BTreeMap<String, ServiceConfigEntry> = BTreeMap::new();
    for raw in entries {
        let entry =
            parse_service_config_entry(raw).map_err(|message| ComposeConfigsError::Parse {
                path: error_path.clone(),
                message,
            })?;
        by_source.insert(entry.source.clone(), entry);
    }

    let env = load_stack_env(&resolved.dir)?;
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
            path: error_path.clone(),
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
        validate_target(&target)?;
        // Dos sources con el mismo target son un conflicto que compose
        // rechazaría: fail-closed en vez de un orden de materialización arbitrario.
        if !targets_seen.insert(target.clone()) {
            return Err(ComposeConfigsError::Parse {
                path: error_path.clone(),
                message: format!("target '{target}' duplicado entre configs distintas"),
            });
        }
        let interpolated = interpolate(&content, &env)?;
        plan.push(InlineConfigFile {
            target: PathBuf::from(target),
            content: Some(interpolated.into_bytes()),
            mode: entry.mode.unwrap_or(DEFAULT_CONFIG_MODE),
            uid: entry.uid.unwrap_or(0),
            gid: entry.gid.unwrap_or(0),
        });
    }
    Ok(Some(plan))
}

/// Ficheros a mergear: el compose resuelto primero y, después, las entradas
/// existentes de `config_files` (same-path mounts ⇒ paths absolutos válidos).
fn compose_files(labels: &HashMap<String, String>, resolved: &ResolvedCompose) -> Vec<PathBuf> {
    let mut files = vec![resolved.file.clone()];
    if let Some(entries) = labels.get(LABEL_COMPOSE_CONFIG_FILES) {
        for entry in entries.split(',').map(str::trim).filter(|e| !e.is_empty()) {
            let path = PathBuf::from(entry);
            if path != resolved.file && path.is_file() && !files.contains(&path) {
                files.push(path);
            }
        }
    }
    files
}

/// Lee y fusiona, en orden, los ficheros compose dados.
///
/// Merge simplificado: mapa top-level `configs` last-wins; `configs` del
/// servicio se fusionan por `source` last-wins.
fn read_and_merge(files: &[PathBuf]) -> Result<MergedCompose, ComposeConfigsError> {
    let mut configs: BTreeMap<String, ConfigEntry> = BTreeMap::new();
    let mut services: BTreeMap<String, ServiceDef> = BTreeMap::new();
    let options = compose_yaml_options();
    for path in files {
        let text = std::fs::read_to_string(path).map_err(|e| ComposeConfigsError::Io {
            path: path.display().to_string(),
            source: e,
        })?;
        let doc: ComposeDoc =
            serde_saphyr::from_str_with_options(&text, options.clone()).map_err(|e| {
                ComposeConfigsError::Parse {
                    path: path.display().to_string(),
                    message: e.to_string(),
                }
            })?;
        let (doc_configs, doc_services) = doc.into_parts();
        for (k, v) in doc_configs {
            configs.insert(k, v);
        }
        for (k, v) in doc_services {
            services.insert(k, v);
        }
    }
    Ok(MergedCompose { configs, services })
}

/// Extrae el `content:` inline de una definición top-level de config.
///
/// - `Ok(None)` para `file:`, `external: true`, strings simples, nulos u
///   otras formas sin `content:` (fuera de scope: se saltan sin abortar,
///   conservando el comportamiento actual).
/// - La forma no-string de `content:` queda rechazada en la deserialización
///   tipada (fail-closed) porque `ConfigDetail.content` es `Option<String>`.
fn inline_content(def: &ConfigEntry) -> Result<Option<String>, String> {
    match def {
        ConfigEntry::Detail(detail) => Ok(detail.content.clone()),
        // String simple o valor en blanco: sin `content:` inline.
        ConfigEntry::Name(_) | ConfigEntry::Empty(()) => Ok(None),
    }
}

/// Parsea una entrada `configs:` de un servicio (corta o larga).
///
/// `Err` con un mensaje descriptivo si la entrada es inválida o si
/// `mode`/`uid`/`gid` no se pueden interpretar (fail-closed, sin fallback
/// silencioso a defaults).
fn parse_service_config_entry(raw: &ConfigEntry) -> Result<ServiceConfigEntry, String> {
    match raw {
        // Sintaxis corta: `- name`.
        ConfigEntry::Name(name) => Ok(ServiceConfigEntry {
            source: name.clone(),
            target: None,
            mode: None,
            uid: None,
            gid: None,
        }),
        ConfigEntry::Detail(detail) => {
            let source = detail
                .source
                .as_deref()
                .ok_or("entrada 'configs' sin 'source' válido")?
                .to_string();
            // `target` ya se deserializó como Option<String>; su presencia con
            // tipo no-string habría fallado antes en la deserialización tipada.
            let target = detail.target.clone();
            let mode = match &detail.mode {
                None => None,
                Some(v) => Some(parse_octal_mode(v).ok_or_else(|| {
                    format!("'mode' inválido ({v:?}): se esperaba octal (p. ej. 0400)")
                })?),
            };
            let uid = match &detail.uid {
                None => None,
                Some(v) => Some(
                    parse_u32(v)
                        .ok_or_else(|| format!("'uid' inválido ({v:?}): entero decimal"))?,
                ),
            };
            let gid = match &detail.gid {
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
        // `~`/null/omitido: no es una entrada de servicio válida.
        ConfigEntry::Empty(()) => {
            Err("entrada 'configs' no reconocida (se esperaba nombre o mapa)".to_string())
        }
    }
}

/// Interpreta un `mode` de compose como octal (convención documentada de
/// compose, p. ej. `mode: 0400`, que YAML parsea como entero decimal 400).
///
/// Con `serde-saphyr` + `leading_zero_numbers_as_strings`, `0440` llega como
/// `Text("0440")` y `440` como `Number(440)`. En ambos casos la
/// representación textual se reinterpreta como octal (igual que antes), por
/// lo que `440` → `0o440` (288) y `"0440"` → `0o440`. El prefijo `0o` se
/// acepta por si el valor llega ya en notación YAML 1.2 explícita.
fn parse_octal_mode(v: &ModeValue) -> Option<u32> {
    let text = match v {
        ModeValue::Number(n) => n.to_string(),
        ModeValue::Text(s) => s.trim().trim_start_matches("0o").to_string(),
    };
    u32::from_str_radix(&text, 8).ok()
}

/// Parsea un `uid`/`gid` de compose (entero YAML o string decimal).
fn parse_u32(v: &UidGid) -> Option<u32> {
    match v {
        UidGid::Number(n) => u32::try_from(*n).ok(),
        UidGid::Text(s) => s.trim().parse().ok(),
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
pub fn build_tar(files: &[MaterializedFile]) -> Result<Vec<u8>, ComposeConfigsError> {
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

    /// Resuelve el stack por labels y planifica (camino compose localizable).
    fn plan_with(labels: &HashMap<String, String>) -> Vec<InlineConfigFile> {
        let resolved = resolve_stack_compose(labels).expect("resolver ok");
        plan_inline_configs(labels, SERVICE, resolved.as_ref(), None).expect("plan ok")
    }

    /// Primer error del camino resolver→plan (resolver gana si falla).
    fn plan_err(labels: &HashMap<String, String>) -> ComposeConfigsError {
        match resolve_stack_compose(labels) {
            Err(e) => e,
            Ok(resolved) => {
                plan_inline_configs(labels, SERVICE, resolved.as_ref(), None).unwrap_err()
            }
        }
    }

    fn cached_targets() -> Vec<ConfigTarget> {
        vec![ConfigTarget {
            target: "/app/config.json".to_string(),
            mode: 0o644,
            uid: 0,
            gid: 0,
        }]
    }

    // ── Detección ────────────────────────────────────────────

    #[test]
    fn detect_should_return_empty_plan_when_no_compose_labels() {
        let plan = plan_inline_configs(&HashMap::new(), SERVICE, None, None).expect("sin plan");
        assert!(plan.is_empty(), "sin labels compose no hay nada que hacer");
    }

    #[test]
    fn detect_should_return_empty_plan_when_service_has_no_inline_configs() {
        let (_root, labels) = stack_fixture(&[(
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
        let plan = plan_with(&labels);
        assert!(plan.is_empty(), "configs con file: están fuera de scope");
    }

    #[test]
    fn detect_should_return_empty_plan_when_service_has_no_configs_key() {
        let (_root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
services:
  web:
    image: alpine
",
        )]);
        assert!(plan_with(&labels).is_empty());
    }

    #[test]
    fn detect_short_syntax_should_plan_target_slash_name_with_default_mode() {
        let (_root, labels) = stack_fixture(&[(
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
        let plan = plan_with(&labels);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].target, PathBuf::from("/appconf"));
        assert_eq!(plan[0].mode, 0o400);
        assert_eq!(plan[0].uid, 0);
        assert_eq!(plan[0].gid, 0);
        assert_eq!(plan[0].content.as_deref(), Some(&b"hello"[..]));
    }

    #[test]
    fn detect_long_syntax_should_respect_target_mode_uid_gid() {
        let (_root, labels) = stack_fixture(&[(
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
        let plan = plan_with(&labels);
        assert_eq!(plan[0].target, PathBuf::from("/etc/app/app.yaml"));
        assert_eq!(plan[0].mode, 0o440);
        assert_eq!(plan[0].uid, 1000);
        assert_eq!(plan[0].gid, 1000);
    }

    #[test]
    fn detect_long_syntax_should_accept_decimal_mode_and_numeric_uid_gid() {
        let (_root, labels) = stack_fixture(&[(
            "compose.yaml",
            r#"
configs:
  appconf:
    content: 'x'
services:
  web:
    image: alpine
    configs:
      - source: appconf
        mode: 440
        uid: "1000"
        gid: 1000
"#,
        )]);
        let plan = plan_with(&labels);
        assert_eq!(
            plan[0].mode, 0o440,
            "mode decimal 440 se interpreta como octal"
        );
        assert_eq!(plan[0].uid, 1000);
        assert_eq!(plan[0].gid, 1000);
    }

    #[test]
    fn detect_top_level_string_entry_should_be_ignored_without_content() {
        // Forma `configs: { simple: mi-config }`: sin `content:` inline, la
        // entrada se conserva como nombre sin detalle y no genera plan.
        let (_root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  simple: mi-config
services:
  web:
    image: alpine
    configs:
      - simple
",
        )]);
        assert!(
            plan_with(&labels).is_empty(),
            "una entrada top-level en string simple no tiene content inline"
        );
    }

    #[test]
    fn detect_should_treat_empty_service_configs_as_no_configs() {
        let (_root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  appconf:
    content: 'x'
services:
  web:
    image: alpine
    configs:
",
        )]);
        assert!(plan_with(&labels).is_empty());
    }

    #[test]
    fn detect_should_treat_empty_top_level_configs_as_no_configs() {
        let (_root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
services:
  web:
    image: alpine
",
        )]);
        assert!(plan_with(&labels).is_empty());
    }

    #[test]
    fn paths_should_fail_closed_on_service_entry_without_source() {
        let (_root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  appconf:
    content: 'x'
services:
  web:
    image: alpine
    configs:
      - target: /x.txt
",
        )]);
        let err = plan_err(&labels);
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    // ── Null explícito presente ≠ ausente (fail-closed, pre-migración) ──

    #[test]
    fn paths_should_fail_closed_on_null_top_level_content() {
        let (_root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  appconf:
    content: null
services:
  web:
    image: alpine
    configs:
      - appconf
",
        )]);
        let err = plan_err(&labels);
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    #[test]
    fn paths_should_fail_closed_on_null_service_target() {
        let (_root, labels) = stack_fixture(&[(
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
        target: null
",
        )]);
        let err = plan_err(&labels);
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    #[test]
    fn paths_should_fail_closed_on_null_service_mode() {
        let (_root, labels) = stack_fixture(&[(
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
        mode: null
",
        )]);
        let err = plan_err(&labels);
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    #[test]
    fn paths_should_fail_closed_on_null_service_uid() {
        let (_root, labels) = stack_fixture(&[(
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
        uid: null
",
        )]);
        let err = plan_err(&labels);
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    #[test]
    fn paths_should_fail_closed_on_null_service_gid() {
        let (_root, labels) = stack_fixture(&[(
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
        gid: null
",
        )]);
        let err = plan_err(&labels);
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    #[test]
    fn paths_should_fail_closed_on_null_tilde_top_level_content() {
        // `~` es el mismo null explícito que `null`: también fail-closed.
        let (_root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  appconf:
    content: ~
services:
  web:
    image: alpine
    configs:
      - appconf
",
        )]);
        let err = plan_err(&labels);
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    // Decisión consciente post-migración (ver docs/): la deserialización
    // tipada valida TODO el documento; una def top-level NO referenciada con
    // campo mal tipado hace fallar el parseo completo (Parse), en vez de
    // ignorarse como con `serde_yaml::Value` + lookup perezoso.
    #[test]
    fn paths_should_fail_closed_on_unreferenced_non_string_top_level_content() {
        let (_root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  other:
    content: 1234
services:
  web:
    image: alpine
",
        )]);
        let err = plan_err(&labels);
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    // Decisión consciente post-migración (ver docs/ + compose_yaml_options):
    // `DuplicateKeyPolicy::LastWins` conserva el last-wins de `serde_yaml` en
    // mapas (nombres de config/servicio). Dentro de un mapping de detalle,
    // la deserialización tipada vía enum `#[serde(untagged)]` hace que
    // saphyr rechace la clave duplicada como `Parse` (fail-closed), más
    // estricto que el `Value` DOM perezoso anterior. Se acepta esta rigidez.
    #[test]
    fn paths_should_fail_closed_on_duplicate_detail_field() {
        let (_root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
configs:
  appconf:
    content: 'uno'
    content: 'dos'
services:
  web:
    image: alpine
    configs:
      - appconf
",
        )]);
        let err = plan_err(&labels);
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    // ── Resolución por labels de compose ─────────────────────

    #[test]
    fn resolve_should_return_none_without_compose_labels() {
        let resolved = resolve_stack_compose(&HashMap::new()).expect("sin labels");
        assert!(resolved.is_none(), "sin labels compose no hay stack");
    }

    #[test]
    fn resolve_should_use_working_dir_when_it_contains_compose() {
        let (_root, labels) = stack_fixture(&[("compose.yaml", "services: {}\n")]);
        let resolved = resolve_stack_compose(&labels)
            .expect("resolver")
            .expect("working_dir resoluble");
        assert_eq!(resolved.project, PROJECT);
        assert_eq!(
            resolved.dir,
            PathBuf::from(labels.get(LABEL_COMPOSE_WORKING_DIR).expect("wd"))
        );
        assert_eq!(
            resolved.file.file_name().and_then(|n| n.to_str()),
            Some("compose.yaml")
        );
    }

    #[test]
    fn resolve_should_use_config_files_parent_when_working_dir_missing() {
        let root = TempDir::new().expect("tempdir");
        let dir = root.path().join("webs").join("martaprat.es");
        std::fs::create_dir_all(&dir).expect("dir");
        let file = dir.join("compose.yml");
        std::fs::write(&file, "services: {}\n").expect("compose");
        let labels = HashMap::from([
            (
                LABEL_COMPOSE_CONFIG_FILES.to_string(),
                file.display().to_string(),
            ),
            (LABEL_COMPOSE_PROJECT.to_string(), "martaprat".to_string()),
        ]);
        let resolved = resolve_stack_compose(&labels)
            .expect("resolver")
            .expect("config_files resoluble");
        assert_eq!(resolved.dir, dir);
        assert_eq!(resolved.file, file);
    }

    #[test]
    fn resolve_should_detect_compose_yml() {
        let (_root, labels) = stack_fixture(&[("compose.yml", "services: {}\n")]);
        let resolved = resolve_stack_compose(&labels)
            .expect("resolver")
            .expect("compose.yml detectable");
        assert_eq!(
            resolved.file.file_name().and_then(|n| n.to_str()),
            Some("compose.yml")
        );
    }

    #[test]
    fn resolve_should_fall_back_to_config_files_when_working_dir_has_no_compose() {
        let root = TempDir::new().expect("tempdir");
        let wd = root.path().join("proj");
        std::fs::create_dir_all(&wd).expect("wd");
        let outside = root.path().join("otro").join("compose.yaml");
        std::fs::create_dir_all(outside.parent().expect("padre")).expect("dir");
        std::fs::write(&outside, "services: {}\n").expect("compose");
        let labels = HashMap::from([
            (
                LABEL_COMPOSE_WORKING_DIR.to_string(),
                wd.display().to_string(),
            ),
            (
                LABEL_COMPOSE_CONFIG_FILES.to_string(),
                outside.display().to_string(),
            ),
            (LABEL_COMPOSE_PROJECT.to_string(), PROJECT.to_string()),
        ]);
        let resolved = resolve_stack_compose(&labels)
            .expect("resolver")
            .expect("fallback a config_files");
        assert_eq!(resolved.dir, outside.parent().expect("padre"));
    }

    #[test]
    fn resolve_should_fail_closed_on_obsolete_label_without_cache() {
        let labels = HashMap::from([
            (
                LABEL_COMPOSE_WORKING_DIR.to_string(),
                "/opt/stacks/matrix".to_string(),
            ),
            (
                LABEL_COMPOSE_CONFIG_FILES.to_string(),
                "/opt/stacks/matrix/compose.yaml".to_string(),
            ),
            (LABEL_COMPOSE_PROJECT.to_string(), "matrix".to_string()),
        ]);
        let err = resolve_stack_compose(&labels).expect_err("label obsoleto");
        assert!(
            matches!(err, ComposeConfigsError::StackNotResolved { .. }),
            "label obsoleto sin cache debe ser fail-closed: {err:?}"
        );
        let msg = err.to_string();
        assert!(
            msg.contains("/opt/stacks/matrix"),
            "diagnóstico con el path inexistente: {msg}"
        );
        assert!(
            msg.to_lowercase().contains("redeploy"),
            "diagnóstico con sugerencia de redeploy: {msg}"
        );
    }

    #[test]
    fn detect_should_fail_closed_when_service_label_missing() {
        let (_root, labels) = stack_fixture(&[("compose.yaml", "services: {}")]);
        let err = plan_inline_configs(&labels, "", None, None).unwrap_err();
        assert!(
            matches!(err, ComposeConfigsError::MissingLabel { .. }),
            "service vacío con config_files presente debe fallar: {err:?}"
        );
    }

    // ── Manifest cacheado ────────────────────────────────────

    fn cached_labels() -> HashMap<String, String> {
        HashMap::from([
            (
                LABEL_COMPOSE_WORKING_DIR.to_string(),
                "/opt/stacks/matrix".to_string(),
            ),
            (
                LABEL_COMPOSE_CONFIG_FILES.to_string(),
                "/opt/stacks/matrix/compose.yaml".to_string(),
            ),
            (LABEL_COMPOSE_PROJECT.to_string(), "matrix".to_string()),
            (LABEL_COMPOSE_SERVICE.to_string(), SERVICE.to_string()),
        ])
    }

    #[test]
    fn plan_should_use_cached_manifest_when_compose_is_not_localizable() {
        let labels = cached_labels();
        let plan = plan_inline_configs(&labels, SERVICE, None, Some(&cached_targets()))
            .expect("plan desde cache");
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].target, PathBuf::from("/app/config.json"));
        assert_eq!(plan[0].mode, 0o644);
        assert_eq!(plan[0].uid, 0);
        assert_eq!(plan[0].gid, 0);
        assert!(
            plan[0].content.is_none(),
            "el cache no persiste contenido: debe venir del contenedor"
        );
    }

    #[test]
    fn plan_should_fail_closed_without_compose_and_without_cache() {
        let labels = cached_labels();
        let err = plan_inline_configs(&labels, SERVICE, None, None).expect_err("sin fuente");
        assert!(
            matches!(err, ComposeConfigsError::NoComposeSource { .. }),
            "{err:?}"
        );
    }

    #[test]
    fn plan_should_use_cache_when_service_is_missing_from_compose() {
        // Compose localizable pero SIN el servicio del label: no debe vaciar el
        // cache; se materializa desde el manifest existente.
        let (_root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
services:
  otro:
    image: alpine
",
        )]);
        let resolved = resolve_stack_compose(&labels)
            .expect("resolver")
            .expect("compose localizable");
        let plan = plan_inline_configs(&labels, SERVICE, Some(&resolved), Some(&cached_targets()))
            .expect("servicio ausente ⇒ cache");
        assert_eq!(plan.len(), 1, "no debe vaciarse el cache");
        assert_eq!(plan[0].target, PathBuf::from("/app/config.json"));
        assert!(plan[0].content.is_none(), "contenido desde el contenedor");
    }

    #[test]
    fn plan_should_fail_closed_when_service_is_missing_and_no_cache() {
        let (_root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
services:
  otro:
    image: alpine
",
        )]);
        let resolved = resolve_stack_compose(&labels)
            .expect("resolver")
            .expect("compose localizable");
        let err = plan_inline_configs(&labels, SERVICE, Some(&resolved), None)
            .expect_err("servicio ausente sin cache ⇒ fail-closed");
        assert!(
            matches!(err, ComposeConfigsError::NoComposeSource { .. }),
            "{err:?}"
        );
    }

    #[test]
    fn plan_should_fail_closed_on_relative_cached_target() {
        let labels = cached_labels();
        let targets = vec![ConfigTarget {
            target: "etc/app.json".to_string(),
            mode: 0o644,
            uid: 0,
            gid: 0,
        }];
        let err = plan_inline_configs(&labels, SERVICE, None, Some(&targets))
            .expect_err("target relativo cacheado");
        assert!(
            matches!(err, ComposeConfigsError::InvalidTarget { .. }),
            "target relativo del cache debe ser fail-closed: {err:?}"
        );
    }

    #[test]
    fn plan_should_fail_closed_on_parent_dir_cached_target() {
        let labels = cached_labels();
        let targets = vec![ConfigTarget {
            target: "/../etc/app.json".to_string(),
            mode: 0o644,
            uid: 0,
            gid: 0,
        }];
        let err = plan_inline_configs(&labels, SERVICE, None, Some(&targets))
            .expect_err("target con '..' cacheado");
        assert!(
            matches!(err, ComposeConfigsError::InvalidTarget { .. }),
            "target con '..' del cache debe ser fail-closed: {err:?}"
        );
    }

    #[test]
    fn manifest_should_round_trip_targets_from_plan() {
        let (_root, labels) = stack_fixture(&[(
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
        let plan = plan_with(&labels);
        let manifest = manifest_from_plan(&plan);
        assert_eq!(
            manifest,
            vec![ConfigTarget {
                target: "/etc/app/app.yaml".to_string(),
                mode: 0o440,
                uid: 1000,
                gid: 1000,
            }]
        );
        let json = serde_json::to_string(&manifest).expect("json");
        let back: Vec<ConfigTarget> = serde_json::from_str(&json).expect("parse");
        assert_eq!(back, manifest);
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
        let (_root, labels) = stack_fixture(&[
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
        let plan = plan_with(&labels);
        assert_eq!(
            plan[0].content.as_deref(),
            Some(&b"token=abc missing= escaped=${LITERAL} defaulted=x"[..])
        );
    }

    #[test]
    fn interpolate_should_treat_missing_env_file_as_empty() {
        let (_root, labels) = stack_fixture(&[(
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
        let plan = plan_with(&labels);
        assert_eq!(plan[0].content.as_deref(), Some(&b"-${LIT}"[..]));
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
    fn resolve_should_fail_closed_when_no_compose_is_findable() {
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
        let err = resolve_stack_compose(&labels).expect_err("sin compose");
        assert!(
            matches!(err, ComposeConfigsError::StackNotResolved { .. }),
            "{err:?}"
        );
    }

    #[test]
    fn paths_should_fail_closed_on_relative_target() {
        let (_root, labels) = stack_fixture(&[(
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
        let err = plan_err(&labels);
        assert!(
            matches!(err, ComposeConfigsError::InvalidTarget { .. }),
            "'..' en el target debe ser fail-closed: {err:?}"
        );
    }

    #[test]
    fn paths_should_fail_closed_on_invalid_mode_uid_gid() {
        let (_root, labels) = stack_fixture(&[(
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
        let err = plan_err(&labels);
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    #[test]
    fn paths_should_fail_closed_on_non_string_content() {
        let (_root, labels) = stack_fixture(&[(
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
        let err = plan_err(&labels);
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    #[test]
    fn paths_should_fail_closed_on_duplicated_targets() {
        let (_root, labels) = stack_fixture(&[(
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
        let err = plan_err(&labels);
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    // ── Resolución de rutas ──────────────────────────────────

    #[test]
    fn paths_should_resolve_working_dir_into_stacks_dir() {
        let (_root, labels) = stack_fixture(&[(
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
        let plan = plan_with(&labels);
        // Se leyó <stacks_dir>/proj/compose.yaml (el fichero escrito en el
        // working_dir host), lo que prueba la resolución host→contenedor.
        assert_eq!(plan[0].content.as_deref(), Some(&b"resuelto"[..]));
        assert_eq!(plan[0].target, PathBuf::from("/etc/vector/vector.yaml"));
    }

    #[test]
    fn paths_should_merge_multiple_files_last_wins() {
        let (_root, labels) = stack_fixture(&[
            (
                "compose.yaml",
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
        let plan = plan_with(&labels);
        assert_eq!(plan.len(), 1);
        assert_eq!(
            plan[0].content.as_deref(),
            Some(&b"de-b"[..]),
            "last-wins entre ficheros"
        );
    }

    #[test]
    fn paths_should_merge_service_configs_by_source_last_wins() {
        let (_root, labels) = stack_fixture(&[(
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
        let plan = plan_with(&labels);
        assert_eq!(plan.len(), 1, "misma source → last-wins");
        assert_eq!(plan[0].target, PathBuf::from("/b.txt"));
    }

    #[test]
    fn paths_should_fail_closed_on_unparsable_compose() {
        let (_root, labels) = stack_fixture(&[("compose.yaml", ":\n  - [roto")]);
        let err = plan_err(&labels);
        assert!(matches!(err, ComposeConfigsError::Parse { .. }), "{err:?}");
    }

    #[test]
    fn paths_should_fail_closed_on_missing_config_def() {
        let (_root, labels) = stack_fixture(&[(
            "compose.yaml",
            r"
services:
  web:
    image: alpine
    configs:
      - fantasma
",
        )]);
        let err = plan_err(&labels);
        assert!(
            matches!(err, ComposeConfigsError::MissingConfigDef { .. }),
            "{err:?}"
        );
    }

    // ── Diagnóstico de resolución (change compose-configs-diagnostic) ──

    /// Labels de un contenedor compose cuyo `working_dir` y `config_files`
    /// apuntan a un directorio que no existe (dentro del contenedor de alloy).
    fn missing_dir_labels(dir: &str, project: &str) -> HashMap<String, String> {
        HashMap::from([
            (LABEL_COMPOSE_WORKING_DIR.to_string(), dir.to_string()),
            (
                LABEL_COMPOSE_CONFIG_FILES.to_string(),
                format!("{dir}/compose.yaml"),
            ),
            (LABEL_COMPOSE_PROJECT.to_string(), project.to_string()),
            (LABEL_COMPOSE_SERVICE.to_string(), SERVICE.to_string()),
        ])
    }

    /// Captura los logs emitidos durante `f` con el nivel mínimo indicado.
    fn capture_logs<F: FnOnce()>(max: tracing::Level, f: F) -> String {
        use std::io::Write;
        use std::sync::{Arc, Mutex};

        #[derive(Clone, Default)]
        struct Buffer(Arc<Mutex<Vec<u8>>>);

        impl Write for Buffer {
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

        impl<'a> tracing_subscriber::fmt::writer::MakeWriter<'a> for Buffer {
            type Writer = Buffer;

            fn make_writer(&'a self) -> Self::Writer {
                self.clone()
            }
        }

        let buffer = Buffer::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(buffer.clone())
            .with_max_level(max)
            .finish();
        tracing::subscriber::with_default(subscriber, f);
        let bytes = buffer.0.lock().expect("buffer de log").clone();
        String::from_utf8(bytes).expect("log en UTF-8")
    }

    #[test]
    fn resolve_should_classify_directory_missing_when_label_dir_absent() {
        let root = TempDir::new().expect("tempdir");
        let dir = root.path().join("no-existe");
        let labels = missing_dir_labels(&dir.display().to_string(), "matrix");
        let err = resolve_stack_compose(&labels).expect_err("dir ausente");
        match err {
            ComposeConfigsError::StackNotResolved { cause, .. } => {
                assert_eq!(cause, StackResolveCause::DirectoryMissing);
            }
            other => panic!("se esperaba StackNotResolved: {other:?}"),
        }
    }

    #[test]
    fn resolve_should_classify_no_compose_file_when_dir_exists_without_compose() {
        let root = TempDir::new().expect("tempdir");
        let dir = root.path().join(PROJECT);
        std::fs::create_dir_all(&dir).expect("dir");
        let labels = HashMap::from([
            (
                LABEL_COMPOSE_WORKING_DIR.to_string(),
                dir.display().to_string(),
            ),
            (
                LABEL_COMPOSE_CONFIG_FILES.to_string(),
                dir.join("compose.yaml").display().to_string(),
            ),
            (LABEL_COMPOSE_PROJECT.to_string(), PROJECT.to_string()),
        ]);
        let err = resolve_stack_compose(&labels).expect_err("dir sin compose");
        match err {
            ComposeConfigsError::StackNotResolved { cause, .. } => {
                assert_eq!(cause, StackResolveCause::NoComposeFile);
            }
            other => panic!("se esperaba StackNotResolved: {other:?}"),
        }
    }

    #[test]
    fn resolve_should_classify_no_parent_when_config_files_entry_has_no_parent() {
        let labels = HashMap::from([
            (
                LABEL_COMPOSE_CONFIG_FILES.to_string(),
                "compose.yaml".to_string(),
            ),
            (LABEL_COMPOSE_PROJECT.to_string(), PROJECT.to_string()),
        ]);
        let err = resolve_stack_compose(&labels).expect_err("sin padre");
        match err {
            ComposeConfigsError::StackNotResolved { cause, .. } => {
                assert_eq!(cause, StackResolveCause::NoParent);
            }
            other => panic!("se esperaba StackNotResolved: {other:?}"),
        }
    }

    #[test]
    fn resolve_should_classify_no_parent_when_config_files_has_no_usable_entry() {
        // `config_files` no vacío tras trim pero sin ninguna entrada utilizable:
        // el fallo es de la entrada (sin padre), no del directorio del label.
        let labels = HashMap::from([
            (LABEL_COMPOSE_CONFIG_FILES.to_string(), ",".to_string()),
            (LABEL_COMPOSE_PROJECT.to_string(), PROJECT.to_string()),
        ]);
        let err = resolve_stack_compose(&labels).expect_err("sin entrada utilizable");
        match err {
            ComposeConfigsError::StackNotResolved { cause, tried, .. } => {
                assert_eq!(cause, StackResolveCause::NoParent);
                assert!(
                    !tried.is_empty(),
                    "tried debe detallar el fallo, no quedar vacío"
                );
            }
            other => panic!("se esperaba StackNotResolved: {other:?}"),
        }
    }

    #[test]
    fn resolve_should_prefer_no_compose_file_over_missing_config_files_dir() {
        // Precedencia de causas mixtas: un directorio evaluado sin compose pesa
        // más que un directorio ausente, y `tried` recoge ambas comprobaciones.
        let root = TempDir::new().expect("tempdir");
        let wd = root.path().join(PROJECT);
        std::fs::create_dir_all(&wd).expect("wd sin compose");
        let missing = root.path().join("fuera").join("compose.yaml");
        let labels = HashMap::from([
            (
                LABEL_COMPOSE_WORKING_DIR.to_string(),
                wd.display().to_string(),
            ),
            (
                LABEL_COMPOSE_CONFIG_FILES.to_string(),
                missing.display().to_string(),
            ),
            (LABEL_COMPOSE_PROJECT.to_string(), PROJECT.to_string()),
        ]);
        let err = resolve_stack_compose(&labels).expect_err("causas mixtas");
        match err {
            ComposeConfigsError::StackNotResolved { cause, tried, .. } => {
                assert_eq!(cause, StackResolveCause::NoComposeFile);
                assert!(
                    tried.contains(&wd.display().to_string()),
                    "tried debe recoger el working_dir evaluado: {tried}"
                );
                assert!(
                    tried.contains(&missing.display().to_string()),
                    "tried debe recoger el config_files evaluado: {tried}"
                );
            }
            other => panic!("se esperaba StackNotResolved: {other:?}"),
        }
    }

    #[test]
    fn display_directory_missing_should_name_both_causes_and_checks() {
        let err = ComposeConfigsError::StackNotResolved {
            project: "matrix".to_string(),
            tried: "/opt/stacks/matrix: directorio inexistente".to_string(),
            cause: StackResolveCause::DirectoryMissing,
        };
        let msg = err.to_string();
        assert!(msg.contains("label obsoleto"), "causa 1: {msg}");
        assert!(msg.contains("no montado"), "causa 2: {msg}");
        assert!(
            msg.contains("mounts"),
            "debe indicar comprobar los mounts: {msg}"
        );
        assert!(
            msg.contains("docker exec"),
            "debe indicar la comprobación desde dentro: {msg}"
        );
        assert!(
            msg.contains("/opt/stacks/matrix"),
            "debe nombrar el path inexistente: {msg}"
        );
    }

    #[test]
    fn display_no_compose_file_should_list_four_names_without_mounts() {
        let err = ComposeConfigsError::StackNotResolved {
            project: PROJECT.to_string(),
            tried: "/srv/proj: sin compose reconocible".to_string(),
            cause: StackResolveCause::NoComposeFile,
        };
        let msg = err.to_string();
        assert!(
            msg.contains(&COMPOSE_FILE_NAMES.join(", ")),
            "debe listar los cuatro nombres probados y en orden: {msg}"
        );
        let lower = msg.to_lowercase();
        assert!(
            !lower.contains("mount") && !lower.contains("montaje") && !lower.contains("montado"),
            "NoComposeFile no debe hablar de montajes: {msg}"
        );
    }

    #[test]
    fn display_no_parent_should_name_cause_and_failing_entry() {
        let err = ComposeConfigsError::StackNotResolved {
            project: PROJECT.to_string(),
            tried: "compose.yaml: sin directorio padre".to_string(),
            cause: StackResolveCause::NoParent,
        };
        let msg = err.to_string();
        assert!(msg.contains("directorio padre"), "{msg}");
        assert!(msg.contains("compose.yaml"), "entrada que falló: {msg}");
        assert!(msg.contains("config_files"), "label implicado: {msg}");
    }

    #[test]
    fn summarize_should_report_five_of_five_unresolved() {
        let labels: Vec<HashMap<String, String>> = (0..5)
            .map(|i| missing_dir_labels(&format!("/opt/stacks/proj{i}"), &format!("proj{i}")))
            .collect();
        let summary = summarize_unresolved(&labels);
        assert_eq!(summary.compose_containers, 5);
        assert_eq!(summary.unresolved, 5);
        assert_eq!(summary.sample_prefixes, vec!["/opt/stacks".to_string()]);
    }

    #[test]
    fn summarize_should_count_one_of_three_when_two_resolve() {
        let (_root_a, labels_a) = stack_fixture(&[("compose.yaml", "services: {}\n")]);
        let (_root_b, labels_b) = stack_fixture(&[("compose.yaml", "services: {}\n")]);
        let unresolved = missing_dir_labels("/opt/stacks/matrix", "matrix");
        let summary = summarize_unresolved(&[labels_a, labels_b, unresolved]);
        assert_eq!(summary.compose_containers, 3);
        assert_eq!(summary.unresolved, 1);
        assert_eq!(summary.sample_prefixes, vec!["/opt/stacks".to_string()]);
    }

    #[test]
    fn summarize_should_ignore_containers_without_compose_labels() {
        let summary = summarize_unresolved(&[HashMap::new(), HashMap::new()]);
        assert_eq!(summary.compose_containers, 0);
        assert_eq!(summary.unresolved, 0);
        assert!(summary.sample_prefixes.is_empty());
    }

    #[test]
    fn summarize_should_cap_distinct_prefixes_at_three() {
        let labels: Vec<HashMap<String, String>> = (0..5)
            .map(|i| missing_dir_labels(&format!("/srv/root{i}/proj"), &format!("proj{i}")))
            .collect();
        let summary = summarize_unresolved(&labels);
        assert_eq!(summary.unresolved, 5);
        assert_eq!(
            summary.sample_prefixes.len(),
            3,
            "prefijos: {:?}",
            summary.sample_prefixes
        );
        let unique: std::collections::HashSet<&String> = summary.sample_prefixes.iter().collect();
        assert_eq!(
            unique.len(),
            3,
            "prefijos distintos: {:?}",
            summary.sample_prefixes
        );
    }

    #[test]
    fn startup_warn_should_be_single_with_count_prefixes_and_mount_mapping() {
        let labels: Vec<HashMap<String, String>> = (0..5)
            .map(|i| missing_dir_labels(&format!("/opt/stacks/proj{i}"), &format!("proj{i}")))
            .collect();
        let logged = capture_logs(tracing::Level::WARN, || {
            warn_unresolved_stacks(&labels);
        });
        assert_eq!(
            logged.lines().filter(|line| line.contains("WARN")).count(),
            1,
            "un único WARN: {logged}"
        );
        assert!(logged.contains("5/5 sin resolver"), "{logged}");
        assert!(logged.contains("/opt/stacks"), "{logged}");
        assert!(
            logged.contains("prefijos de label no resueltos: /opt/stacks"),
            "debe listar los prefijos de label: {logged}"
        );
        assert!(
            logged.contains("mismo path que en el host"),
            "debe indicar el mapeo genérico al mismo path que en el host: {logged}"
        );
        assert!(
            logged.contains("si usas Dockge"),
            "debe indicar el remapeo de Dockge como destino genérico: {logged}"
        );
        assert!(
            !logged.contains("/home/"),
            "el WARN no debe citar paths absolutos de un home concreto: {logged}"
        );
    }

    #[test]
    fn startup_warn_should_be_silent_when_all_resolve() {
        let (_root, labels) = stack_fixture(&[("compose.yaml", "services: {}\n")]);
        let logged = capture_logs(tracing::Level::WARN, || {
            warn_unresolved_stacks(&[labels]);
        });
        assert!(!logged.contains("WARN"), "sin WARN: {logged}");
    }

    #[test]
    fn startup_warn_should_be_silent_without_compose_containers() {
        let logged = capture_logs(tracing::Level::WARN, || {
            warn_unresolved_stacks(&[HashMap::new()]);
        });
        assert!(!logged.contains("WARN"), "sin WARN: {logged}");
    }
}
