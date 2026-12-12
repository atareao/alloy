# backend/dependencies Specification

## Purpose
Mantener las dependencias del backend sobre implementaciones **mantenidas y soportadas**, sin cambios de
comportamiento observables:

- el parseo YAML (`config.yaml` de alloy y `configs:` inline de los stacks compose) sobre una implementación
  mantenida, preservando la semántica de deserialización y los mensajes de error;
- el cliente del Docker Engine (`bollard`) actualizado, conservando el spec-copy de `recreate_container`
  y sin convertir fallos de deserialización en listas vacías silenciosas.

## Requirements

### Requirement: Los `configs:` inline de compose MUST parsearse igual

El parseo de los `configs:` top-level con `content:` inline MUST producir los mismos
`ServiceConfigEntry` que con `serde_yaml` 0.10, incluyendo `mode` octal, `uid`/`gid` como
string o número, y entradas en forma de string simple. La deserialización MUST usar targets
tipados de `serde-saphyr` (no un árbol dinámico `Value`).

#### Scenario: Config inline con mapping y mode octal

- **Given** un `compose.yaml` con `configs: { vector_config: { content: "a: 1", mode: 0440 } }`
- **When** se ejecuta `parse_stack_configs`
- **Then** se obtiene una entrada con contenido `"a: 1"` y modo `0o440`

#### Scenario: Config inline en forma de string simple

- **Given** un `compose.yaml` con `configs: { simple: mi-config }`
- **When** se ejecuta `parse_stack_configs`
- **Then** se obtiene una entrada de nombre `mi-config` sin detalle

#### Scenario: `uid`/`gid` como string o número

- **Given** un `compose.yaml` con `configs: { c: { source: s, uid: "1000", gid: 1000 } }`
- **When** se ejecuta `parse_stack_configs`
- **Then** la entrada conserva `uid` como `"1000"` y `gid` como `1000`

#### Scenario: YAML malformado falla como Parse

- **Given** un `compose.yaml` con YAML inválido en la sección `configs:`
- **When** se ejecuta `parse_stack_configs`
- **Then** devuelve `ComposeConfigsError::Parse` con el mensaje del parser YAML

### Requirement: `config.yaml` MUST leerse sin cambios

La carga de configuración desde `config.yaml` MUST mantener el comportamiento actual: fichero ausente → valores por defecto; YAML inválido → valores por defecto (best-effort).

#### Scenario: config.yaml válido

- **Given** un `config.yaml` con `port: 8080`
- **When** se carga la configuración
- **Then** `Config.port == 8080`

### Requirement: La suite MUST quedar verde sin cambios de comportamiento

`cargo test` MUST pasar los 751 tests existentes (incluidos los 54 de `updates/compose_configs.rs` y 11 de `config.rs`) y `just check` MUST quedar limpio.

#### Scenario: Suite completa tras la migración

- **Given** la dependencia migrada
- **When** se ejecuta `cargo test` y `just check`
- **Then** todos los tests pasan y no hay warnings de clippy

### Requirement: La migración de bollard MUST preservar el spec-copy de `recreate_container`

`recreate_container` MUST seguir creando el contenedor nuevo con la misma imagen, `env`, `cmd`, `labels`, `host_config` y configuración de red que el contenedor inspeccionado, aunque `bollard` 0.22 haya sustituido `container::Config<T>` por `models::ContainerCreateBody`. La conversión MUST estar cubierta por un test que corra en CI (no `#[ignore]`).

#### Scenario: Recreate de un contenedor preserva el create body

- **Given** un contenedor con `image`, `env`, `cmd`, `labels`, `host_config` (restart policy, log config) y una red en `network_settings.networks`
- **When** se ejecuta `recreate_container`
- **Then** el `ContainerCreateBody` enviado al daemon conserva todos esos campos y `networking_config.endpoints_config` apunta a la misma red

### Requirement: Los listados MUST registrar los fallos en vez de silenciarlos

Los estados de contenedor son enums cerrados en `bollard` 0.22; un valor desconocido emitido por un daemon MUST NOT traducirse en una lista vacía sin rastro. Los call-sites de listado MUST registrar el error con `tracing::warn!` (operación + error) antes de degradar a lista vacía.

#### Scenario: Estado desconocido en el daemon

- **Given** que la deserialización de un `ContainerSummary` falla
- **When** se listan contenedores para la UI o el scheduler
- **Then** se emite un `tracing::warn!` con el error y la operación degrada a lista vacía, sin panickear

### Requirement: Las dependencias de fecha/hora MUST ser implementaciones mantenidas y sin advisories asociados

`backend/Cargo.toml` MUST declarar la fecha/hora sobre `jiff` y el parseo cron sobre una
implementación que no arrastre `chrono` (p. ej. `croner` con feature `jiff`).
`Cargo.lock` MUST NOT contener `chrono` ni `chrono-tz`, y `cargo audit` MUST NOT reportar
RUSTSEC-2026-0543 ni RUSTSEC-2026-0555.

#### Scenario: Lockfile sin chrono

- **Given** el `Cargo.toml` migrado a `jiff`/`croner`
- **When** se ejecuta `cargo build --locked` y se inspecciona `Cargo.lock`
- **Then** no aparece ninguna entrada `name = "chrono"` ni `name = "chrono-tz"`

#### Scenario: Audit limpio de los advisories objetivo

- **Given** el lockfile migrado
- **When** se ejecuta `cargo audit`
- **Then** no se reporta RUSTSEC-2026-0543 ni RUSTSEC-2026-0555

### Requirement: La migración de fecha/hora MUST NOT cambiar el comportamiento observable

La migración MUST NOT alterar los formatos de fecha/hora expuestos en la API HTTP,
notificaciones o exportaciones, ni la semántica de zonas/DST. La suite completa MUST
quedar verde y `just check` limpio.

#### Scenario: Suite completa tras la migración

- **Given** las dependencias migradas
- **When** se ejecuta `cargo test` y `just check`
- **Then** todos los tests pasan sin warnings de clippy

### Requirement: El parseo YAML MUST usar `serde-saphyr` sin `unsafe-libyaml`

`backend/Cargo.toml` MUST declarar el parseo YAML sobre `serde-saphyr` (3.x). Ningún módulo de
`backend/src/` MUST depender de `serde_yaml`, `serde_yaml_ng` ni `unsafe-libyaml`. `Cargo.lock`
MUST NOT contener `serde_yaml_ng`, `serde_yaml` ni `unsafe-libyaml`, y `cargo audit` MUST NOT
reportar RUSTSEC-2024-0449.

#### Scenario: Lockfile sin unsafe-libyaml

- **Given** el `Cargo.toml` migrado a `serde-saphyr`
- **When** se ejecuta `cargo build --locked` y se inspecciona `Cargo.lock`
- **Then** no aparece ninguna entrada `name = "serde_yaml_ng"`, `name = "serde_yaml"` ni
  `name = "unsafe-libyaml"`

#### Scenario: Audit limpio del advisory objetivo

- **Given** el lockfile migrado
- **When** se ejecuta `cargo audit`
- **Then** no se reporta RUSTSEC-2024-0449

### Requirement: La carga de `config.yaml` MUST conservar el comportamiento best-effort

La carga de `config.yaml` MUST mantener el comportamiento actual sobre `serde-saphyr`: fichero
ausente → valores por defecto; YAML inválido → valores por defecto, sin panickear.

#### Scenario: config.yaml válido

- **Given** un `config.yaml` con `port: 8080`
- **When** se carga la configuración
- **Then** `Config.port == 8080`

#### Scenario: config.yaml ausente o inválido

- **Given** que `config.yaml` no existe o contiene YAML inválido
- **When** se carga la configuración
- **Then** se devuelven los valores por defecto sin error
