# backend/dependencies — Delta

## REMOVED Requirements

### Requirement: El parseo YAML MUST usar una implementación mantenida e import-compatible

**Reason**: El requirement prescribía `serde_yaml = { package = "serde_yaml_ng", version = "0.10" }`
y la inmutabilidad de los imports `serde_yaml::...`. Ambas cosas desaparecen al migrar a
`serde-saphyr`, que no expone ni el mismo nombre de crate ni un árbol dinámico `Value`. Se
sustituye por el requirement añadido «El parseo YAML MUST usar `serde-saphyr` sin
`unsafe-libyaml`».

## MODIFIED Requirements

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

## ADDED Requirements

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
