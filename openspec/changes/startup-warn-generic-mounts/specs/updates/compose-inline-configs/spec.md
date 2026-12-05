## MODIFIED Requirements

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
