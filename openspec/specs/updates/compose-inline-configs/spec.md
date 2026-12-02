# updates/compose-inline-configs Specification

## Purpose
TBD - created by archiving change compose-inline-configs. Update Purpose after archive.

## Requirements

### Requirement: Recreación SHALL preservar los configs inline de Compose

La recreación de un contenedor (`recreate_container`) SHALL detectar si pertenece a un stack de Docker Compose con definiciones `configs:` inline (top-level `configs.<name>` con `content:`) mediante los labels del contenedor (`com.docker.compose.project.config_files`, `com.docker.compose.project.working_dir`, `com.docker.compose.service`), y SHALL materializar cada fichero inline en el rootfs del contenedor nuevo ANTES de arrancarlo, de modo que el contenido observable del contenedor recreado sea equivalente al creado por `docker compose up`.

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
- **AND** el contenido es el `content:` interpolado según la regla de interpolación
- **AND** el modo del fichero es el `mode` del compose si está definido, si no `0400`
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

### Requirement: Materialización fail-closed con rollback al contenedor anterior

Si un contenedor tiene `configs` inline y la materialización falla (variable `ALLOY_COMPOSE_STACKS_DIR` sin configurar, ficheros compose no accesibles o no resolubles, error de parseo o de interpolación, error de subida al engine), la recreación SHALL abortarse ANTES de arrancar el contenedor nuevo: se elimina el contenedor nuevo, se restaura el contenedor anterior con su nombre original y se arranca; `recreate_container` SHALL devolver error y el desenlace SHALL quedar registrado en `update_history` como fallo.

#### Scenario: Sin ALLOY_COMPOSE_STACKS_DIR

- **GIVEN** un contenedor de compose con configs inline y `ALLOY_COMPOSE_STACKS_DIR` sin configurar
- **WHEN** se intenta recrear
- **THEN** el contenedor nuevo no llega a arrancar y se elimina
- **AND** el contenedor original recupera su nombre y sigue corriendo con su imagen anterior
- **AND** la recreación devuelve error (registrado en `update_history`)

#### Scenario: Error de subida al engine

- **GIVEN** un contenedor de compose con configs inline y un error al subir el tar (engine no disponible)
- **WHEN** se materializa
- **THEN** aplica el mismo fail-closed del escenario anterior

### Requirement: Rollback por digest coherente con la materialización

El rollback (`rollback_to_digest`) SHALL usar el mismo mecanismo de recreación, de modo que un rollback de un contenedor con configs inline también materialice los ficheros antes de arrancar.

#### Scenario: Rollback con configs inline

- **GIVEN** un contenedor de compose con configs inline que falla la guarda de arranque
- **WHEN** la guarda ejecuta el rollback por digest
- **THEN** el contenedor de rollback tiene los ficheros inline materializados antes de arrancar

### Requirement: Configuración de la raíz de stacks

La ruta raíz de los stacks de Dockge dentro del contenedor de alloy SHALL configurarse con la variable de entorno opcional `ALLOY_COMPOSE_STACKS_DIR`. Las rutas host de los labels (`config_files`, `working_dir`) SHALL resolverse como `<ALLOY_COMPOSE_STACKS_DIR>/<project label>/<ruta relativa a working_dir>`; una entrada de `config_files` no resoluble bajo esa regla aborta la materialización (fail-closed).

#### Scenario: Resolución de ruta

- **GIVEN** `ALLOY_COMPOSE_STACKS_DIR=/stacks`, labels `working_dir=/home/lorenzo/docker/dockge/stacks/vector`, `config_files=/home/lorenzo/docker/dockge/stacks/vector/compose.yaml` y project `vector`
- **WHEN** se resuelve el compose file
- **THEN** se lee `/stacks/vector/compose.yaml`

#### Scenario: Ruta no resoluble

- **GIVEN** una entrada de `config_files` apuntando fuera de `working_dir`
- **WHEN** se resuelve
- **THEN** la materialización falla (fail-closed)

### Requirement: Compose multi-file con merge simplificado

Si `config_files` contiene varios ficheros, SHALL parsearlos en orden y fusionarlos: el mapa top-level `configs` se fusiona con prioridad al último fichero, y los `configs` del servicio se fusionan por `source` con prioridad al último. Es un comportamiento simplificado documentado (no cubre todas las reglas de merge de compose).

#### Scenario: Dos ficheros

- **GIVEN** `config_files=a.yaml,b.yaml` donde `b.yaml` redefine el `content` de una config
- **WHEN** se materializa
- **THEN** se usa el `content` de `b.yaml`
