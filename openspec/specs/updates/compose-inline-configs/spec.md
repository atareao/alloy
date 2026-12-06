# updates/compose-inline-configs Specification

## Purpose
Define cómo la recreación de un contenedor conserva los ficheros que Docker Compose inyecta desde el propio YAML (`configs`/`secrets` inline) cuando el contenedor se reemplaza: qué contenido se usa, de dónde salen los targets, cómo se interpolan las variables y qué ocurre si el stack no es resoluble. Existe porque el rootfs del contenedor nuevo está vacío y sin esta materialización la recreación perdería configuración que el compose no vuelve a escribir.

## Requirements

### Requirement: Recreación SHALL preservar los configs inline de Compose

La recreación SHALL seguir materializando cada fichero inline en el rootfs del contenedor nuevo ANTES de arrancarlo. La **fuente del contenido** pasa a ser, por orden: (1) el fichero descargado del contenedor antiguo, (2) la interpolación del `content:` del compose. Los **targets** se obtienen del compose resuelto o, si no es localizable, del manifest cacheado por `project`.

#### Scenario: Contenedor sin Compose

- **GIVEN** un contenedor sin el label `com.docker.compose.project.config_files`
- **WHEN** se recrea
- **THEN** no se materializa ningún fichero y el flujo es idéntico al actual (spec-copy del inspect)

#### Scenario: Stack de Compose sin configs inline

- **GIVEN** un contenedor de compose cuyo servicio no referencia ningún `configs` top-level con `content:`
- **WHEN** se recrea
- **THEN** no se materializa ningún fichero y el flujo es idéntico al actual

#### Scenario: Stack con configs inline

- **GIVEN** un contenedor de compose cuyo servicio referencia un `configs` top-level definido con `content:`
- **WHEN** se recrea
- **THEN** el fichero existe en el contenedor nuevo en el `target` configurado (por defecto `/<name>`)
- **AND** el contenido es el del fichero del contenedor antiguo (o el `content:` interpolado si no se pudo descargar)
- **AND** el modo del fichero es el real del contenedor antiguo (o el `mode` del compose si hubo que interpolar)
- **AND** los directorios padre del `target` existen en el contenedor nuevo

### Requirement: Interpolación de variables en content

La materialización SHALL interpolar el `content:` inline con el fichero `.env` del stack (situado en el `working_dir` del proyecto), con la semántica: `$VAR` y `${VAR}` se sustituyen por el valor (cadena vacía si no está definido); `${VAR:-def}` y `${VAR-def}` usan `def` como valor por defecto; `${VAR:?}` y `${VAR:?err}` fallan si `VAR` no está definida; `$$` produce un `$` literal. La fuente de valores es exclusivamente el `.env` del stack (el entorno de alloy no participa).

#### Scenario: Interpolación básica

- **GIVEN** un `content:` con `${VALET_TOKEN}` y el `.env` del stack definiendo `VALET_TOKEN=abc`
- **WHEN** se materializa el fichero
- **THEN** el contenido contiene `abc` en lugar de `${VALET_TOKEN}`

#### Scenario: Variable no definida sin default

- **GIVEN** un `content:` con `${NO_EXISTE}`
- **WHEN** se materializa el fichero
- **THEN** se sustituye por cadena vacía (sin error)

#### Scenario: Default y escape

- **GIVEN** un `content:` con `${A:-x}`, `${B-y}` y `$$HOME`
- **WHEN** se materializa con un `.env` que define `B=2`
- **THEN** el resultado contiene `x`, `2` y `$HOME` literal

#### Scenario: Error obligatorio

- **GIVEN** un `content:` con `${TOKEN:?obligatoria}` y `TOKEN` sin definir en `.env`
- **WHEN** se materializa el fichero
- **THEN** la materialización falla (fail-closed)

### Requirement: Rollback por digest coherente con la materialización

El rollback (`rollback_to_digest`) SHALL usar el mismo mecanismo de recreación, de modo que un rollback de un contenedor con configs inline también materialice los ficheros antes de arrancar.

#### Scenario: Rollback con configs inline

- **GIVEN** un contenedor de compose con configs inline que falla la guarda de arranque
- **WHEN** la guarda ejecuta el rollback por digest
- **THEN** el contenedor de rollback tiene los ficheros inline materializados antes de arrancar

### Requirement: Compose multi-file con merge simplificado

Si `config_files` contiene varios ficheros, SHALL parsearlos en orden y fusionarlos: el mapa top-level `configs` se fusiona con prioridad al último fichero, y los `configs` del servicio se fusionan por `source` con prioridad al último. Es un comportamiento simplificado documentado (no cubre todas las reglas de merge de compose).

#### Scenario: Dos ficheros

- **GIVEN** `config_files=a.yaml,b.yaml` donde `b.yaml` redefine el `content` de una config
- **WHEN** se materializa
- **THEN** se usa el `content` de `b.yaml`

### Requirement: Resolución del directorio del stack por labels de compose

La recreación SHALL resolver el directorio del stack compose **por contenedor** a partir de los labels de compose, sin variables de entorno ni label propio. El directorio resuelto SHALL contener un fichero compose reconocible. Cuando no se resuelva, el error SHALL indicar la causa (`DirectoryMissing`, `NoComposeFile` o `NoParent`) y SHALL distinguir «no existe dentro del contenedor» (label obsoleto o root no montado) de «existe pero no contiene compose».

Cadena de resolución (primera que resuelva gana):

1. label `com.docker.compose.project.working_dir`, **solo si** el directorio existe y contiene un compose reconocible.
2. directorio padre de la primera entrada de `com.docker.compose.project.config_files`, **solo si** contiene un compose reconocible.

Detección de fichero dentro de un directorio: se prueban en orden `compose.yaml`, `compose.yml`, `docker-compose.yaml`, `docker-compose.yml`.

Los roots de stacks SHALL montarse en alloy al **mismo path** que en el host. Cuando los stacks los gestione Dockge, SHALL existir además el remapeo del root de stacks de esa instalación a `/opt/stacks` (Dockge escribe labels con su propio path interno), pero el path concreto es responsabilidad de cada despliegue: la documentación y los mensajes de alloy NO SHALL citar paths absolutos de un home concreto. Un label realmente obsoleto (path inexistente incluso con el remapeo) no se puede resolver dinámicamente: se corrige redeployando el stack (lo que reescribe los labels) o, si ya existe cache de targets, se usa el cache.

Contrato (firma propuesta):

```rust
/// Resuelve el (dir del stack, fichero compose) para un contenedor.
/// `Ok(None)` si el contenedor no es de compose (sin labels compose).
pub fn resolve_stack_compose(
    labels: &HashMap<String, String>,
) -> Result<Option<ResolvedCompose>, ComposeConfigsError>;

pub struct ResolvedCompose {
    pub project: String,
    pub dir: PathBuf,
    pub file: PathBuf,
}
```

#### Scenario: Resolución por working_dir

- **GIVEN** un contenedor con label `working_dir=<root-del-stack>/vector` que contiene `compose.yaml`
- **WHEN** se resuelve el stack
- **THEN** se usa ese directorio y se lee `<root-del-stack>/vector/compose.yaml`

#### Scenario: Resolución por config_files cuando falta working_dir

- **GIVEN** un contenedor sin label `working_dir` pero con `config_files=<root-del-stack>/webs/martaprat.es/compose.yml`
- **WHEN** se resuelve el stack
- **THEN** se usa el directorio padre `<root-del-stack>/webs/martaprat.es` y se detecta `compose.yml`

#### Scenario: Fichero compose.yml (no .yaml)

- **GIVEN** un directorio de stack que contiene `compose.yml` pero no `compose.yaml`
- **WHEN** se resuelve
- **THEN** se detecta `compose.yml` como fichero compose del stack

#### Scenario: Label obsoleto sin cache

- **GIVEN** un contenedor cuyo label `working_dir` apunta a un directorio que no existe dentro del contenedor (label obsoleto o root no montado), sin `config_files` resoluble y sin manifest cacheado
- **WHEN** se resuelve el stack
- **THEN** la recreación falla en fail-closed con la causa `DirectoryMissing`
- **AND** el diagnóstico indica el path inexistente, las dos posibles causas y cómo distinguirlas

#### Scenario: Directorio existente sin compose

- **GIVEN** un directorio de stack accesible que no contiene ninguna de las cuatro variantes de compose
- **WHEN** se resuelve
- **THEN** el diagnóstico indica la causa `NoComposeFile`
- **AND** lista los cuatro nombres probados

### Requirement: Manifest de targets cacheado por proyecto

La recreación SHALL persistir por `project` la lista de targets inline resueltos (`target`, `mode`, `uid`, `gid`) en SQLite cuando el compose sea localizable. Si en una recreación posterior el compose **no** es localizable (label obsoleto, fichero movido), SHALL usarse el manifest cacheado para conocer los targets (evitando fail-closed por ruta perdida). El contenido NO se cachea: se obtiene siempre del contenedor (ver siguiente requirement).

Contrato (esquema):

```sql
CREATE TABLE IF NOT EXISTS compose_config_manifests (
    project      TEXT PRIMARY KEY,
    dir          TEXT NOT NULL DEFAULT '',
    targets_json TEXT NOT NULL DEFAULT '[]',
    updated_at   TEXT NOT NULL DEFAULT (datetime('now'))
);
```

#### Scenario: Compose perdido pero manifest cacheado

- **GIVEN** un `project` con manifest cacheado `[{target:"/app/config.json",mode:644,uid:0,gid:0}]` y el compose ya no localizable
- **WHEN** se recrea
- **THEN** se preserva `/app/config.json` usando el manifest cacheado (contenido desde el contenedor) y la recreación tiene éxito

#### Scenario: Compose localizable refresca el cache

- **GIVEN** un `project` con manifest cacheado y el compose localizable con un config nuevo añadido
- **WHEN** se recrea
- **THEN** se recomputan los targets desde el compose y se actualiza el manifest cacheado

### Requirement: Contenido y metadatos desde el contenedor en marcha

Para cada target inline, el contenido del fichero SHALL obtenerse descargándolo del contenedor antiguo vía archive API (`download_from_container`), preservando el `mode`/`uid`/`gid` reales del fichero, y SHALL subirse al contenedor nuevo (`upload_to_container`) ANTES del `start`. Si la descarga de un target falla, SHALL recurrirse a la interpolación del `content:` del compose (comportamiento de #222) para ese target.

#### Scenario: Contenido desde el contenedor

- **GIVEN** un contenedor antiguo con `/app/config.json` materializado (mode `644`)
- **WHEN** se recrea
- **THEN** el contenedor nuevo contiene `/app/config.json` con el mismo contenido y `mode` `644` (el real, no el `0444` declarado en compose)

#### Scenario: Fallback a interpolación si no hay fichero

- **GIVEN** un target cuyo fichero no se puede descargar del contenedor antiguo y el compose sí es localizable
- **WHEN** se recrea
- **THEN** el contenido se obtiene interpolando el `content:` del compose con el `.env` del stack

#### Scenario: Ni descarga ni interpolación

- **GIVEN** un target sin fichero descargable y sin `content:` interpolable
- **WHEN** se recrea
- **THEN** la recreación falla en fail-closed (rollback al backup)

### Requirement: Fail-closed con rollback al backup

La recreación SHALL abortar ANTES de arrancar el contenedor nuevo (eliminar el nuevo, restaurar el backup con su nombre original y arrancarlo; `recreate_container` devuelve `Err` y el desenlace queda en `update_history` como fallo) **solo** cuando:

- hay configs inline y no se localiza el compose **ni** existe manifest cacheado para el `project`, o
- para algún target no se obtiene contenido (ni por descarga del contenedor ni por interpolación del compose), o
- falla la subida del fichero al engine.

Un label obsoleto o un nombre de fichero distinto (`compose.yml`) ya **no** son motivo de fail-closed mientras la resolución o el cache resuelvan el stack.

#### Scenario: Sin resolución ni cache

- **GIVEN** un contenedor de compose con configs inline, sin compose localizable y sin manifest cacheado
- **WHEN** se intenta recrear
- **THEN** el contenedor nuevo no llega a arrancar y se elimina
- **AND** el contenedor original recupera su nombre y sigue corriendo con su imagen anterior
- **AND** la recreación devuelve error (registrado en `update_history`)

#### Scenario: Error de subida al engine

- **GIVEN** un contenedor de compose con configs inline y un error al subir el tar (engine no disponible)
- **WHEN** se materializa
- **THEN** aplica el mismo fail-closed del escenario "Sin resolución ni cache"

### Requirement: Diagnóstico de stacks compose no resolubles

La resolución SHALL exponer la **causa** del fallo y SHALL existir un resumen puro (sin daemon) sobre una lista de label sets; al arrancar, alloy SHALL emitir un único `WARN` si hay contenedores de compose en marcha cuyo compose no es localizable, y SHALL permanecer silencioso en caso contrario.

Contrato (firma propuesta):

```rust
/// Causa concreta del fallo de resolución.
pub enum StackResolveCause {
    /// El directorio del label no existe dentro del contenedor (label obsoleto
    /// o root no montado: el mensaje presenta ambas posibilidades).
    DirectoryMissing,
    /// El directorio existe pero no contiene un compose reconocible.
    NoComposeFile,
    /// La entrada de `config_files` no tiene directorio padre utilizable.
    NoParent,
}

/// Resumen de resolución sobre un conjunto de contenedores.
pub struct UnresolvedSummary {
    /// Contenedores con labels de compose inspeccionados.
    pub compose_containers: usize,
    /// Cuántos de ellos no resuelven su compose.
    pub unresolved: usize,
    /// Hasta 3 prefijos distintos de labels no resueltos (para el WARN).
    pub sample_prefixes: Vec<String>,
}

/// Clasifica los labels SIN tocar el daemon ni el filesystem más allá de
/// comprobar directorios/ficheros.
pub fn summarize_unresolved(labels: &[HashMap<String, String>]) -> UnresolvedSummary;
```

El `WARN` de arranque SHALL incluir `unresolved/compose_containers`, los prefijos de muestra y una indicación genérica del mapeo de montaje esperado: cada root de stacks al mismo path que en el host y, si se usa Dockge, su root de stacks accesible en `/opt/stacks` dentro de alloy. El mensaje NO SHALL contener paths absolutos de un home concreto (p. ej. `/home/<usuario>/...`). Si `compose_containers == 0` o `unresolved == 0`, NO SHALL emitirse.

#### Scenario: Arranque con stacks sin resolver

- **GIVEN** 5 contenedores en marcha con labels de compose y ninguno resoluble
- **WHEN** alloy arranca
- **THEN** emite un único `WARN` con `5/5 sin resolver` y hasta 3 prefijos de label
- **AND** el `WARN` incluye la indicación genérica del mapeo de montaje esperado

#### Scenario: WARN sin paths personales

- **GIVEN** cualquier conjunto de contenedores de compose sin resolver
- **WHEN** alloy emite el `WARN` de arranque
- **THEN** el mensaje no contiene ningún path absoluto que empiece por `/home/`
- **AND** menciona `/opt/stacks` solo como destino del remapeo de Dockge, sin citar el origen concreto

#### Scenario: Arranque con todo resuelto

- **GIVEN** contenedores de compose cuyos compose se localizan todos
- **WHEN** alloy arranca
- **THEN** no se emite ningún `WARN` de stacks no resueltos

#### Scenario: Arranque sin contenedores de compose

- **GIVEN** ningún contenedor con labels de compose
- **WHEN** alloy arranca
- **THEN** no se emite ningún `WARN` de stacks no resueltos

#### Scenario: Mensaje de directorio inexistente

- **GIVEN** un contenedor cuyo label `working_dir` apunta a `/opt/stacks/matrix`, que no existe dentro del contenedor de alloy
- **WHEN** se resuelve el stack y no hay cache
- **THEN** el error indica la causa `DirectoryMissing`
- **AND** nombra las dos posibles causas (label obsoleto **o** root no montado)
- **AND** incluye cómo comprobarlo: mounts del contenedor y existencia del fichero desde dentro del contenedor

#### Scenario: Mensaje de directorio sin compose

- **GIVEN** un contenedor cuyo `working_dir` existe pero sin ningún compose reconocible
- **WHEN** se resuelve el stack
- **THEN** el error indica la causa `NoComposeFile`
- **AND** lista los nombres probados (`compose.yaml`, `compose.yml`, `docker-compose.yaml`, `docker-compose.yml`)
