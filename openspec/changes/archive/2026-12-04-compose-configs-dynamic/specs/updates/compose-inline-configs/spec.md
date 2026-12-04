# Spec Delta: updates/compose-inline-configs — compose-configs-dynamic

## REMOVED Requirements

### Requirement: Configuración de la raíz de stacks

Eliminada. La resolución ya no usa variables de entorno (`ALLOY_COMPOSE_STACKS_DIR`, `ALLOY_COMPOSE_PATHS`) ni label propio (`alloy.compose.path`). Se sustituye por resolución a partir de los labels de compose (`working_dir`, `config_files`) con montaje de los roots al **mismo path** que en el host, más el cache de targets (ver requirements añadidos).

### Requirement: Materialización fail-closed con rollback al contenedor anterior

Eliminada y reemplazada por "Fail-closed con rollback al backup", que ajusta las condiciones de aborto al nuevo modelo de resolución (sin variables de entorno).

## ADDED Requirements

### Requirement: Resolución del directorio del stack por labels de compose

La recreación SHALL resolver el directorio del stack compose **por contenedor** a partir de los labels de compose, sin variables de entorno ni label propio. El directorio resuelto SHALL contener un fichero compose reconocible.

Cadena de resolución (primera que resuelva gana):

1. label `com.docker.compose.project.working_dir`, **solo si** el directorio existe y contiene un compose reconocible.
2. directorio padre de la primera entrada de `com.docker.compose.project.config_files`, **solo si** contiene un compose reconocible.

Detección de fichero dentro de un directorio: se prueban en orden `compose.yaml`, `compose.yml`, `docker-compose.yaml`, `docker-compose.yml`.

Los roots de stacks SHALL montarse en alloy al **mismo path** que en el host (p. ej. `/opt/stacks:ro`, `/home/lorenzo/docker:ro`) para que los paths de los labels sean válidos dentro del contenedor. Un label obsoleto (path inexistente) no se puede resolver dinámicamente: se corrige redeployando el stack (lo que reescribe los labels) o, si ya existe cache de targets, se usa el cache.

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

- **GIVEN** un contenedor con label `working_dir=/home/lorenzo/docker/dockge/stacks/vector` que contiene `compose.yaml`
- **WHEN** se resuelve el stack
- **THEN** se usa ese directorio y se lee `/home/lorenzo/docker/dockge/stacks/vector/compose.yaml`

#### Scenario: Resolución por config_files cuando falta working_dir

- **GIVEN** un contenedor sin label `working_dir` pero con `config_files=/home/lorenzo/docker/webs/martaprat.es/compose.yml`
- **WHEN** se resuelve el stack
- **THEN** se usa el directorio padre `/home/lorenzo/docker/webs/martaprat.es` y se detecta `compose.yml`

#### Scenario: Fichero compose.yml (no .yaml)

- **GIVEN** un directorio de stack que contiene `compose.yml` pero no `compose.yaml`
- **WHEN** se resuelve
- **THEN** se detecta `compose.yml` como fichero compose del stack

#### Scenario: Label obsoleto sin cache

- **GIVEN** un contenedor cuyo `working_dir` apunta a `/opt/stacks/matrix` (inexistente en alloy), sin `config_files` resoluble y sin manifest cacheado
- **WHEN** se resuelve el stack
- **THEN** la recreación falla en fail-closed con un diagnóstico que indica el path inexistente y sugiere redeployar el stack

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

## MODIFIED Requirements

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
