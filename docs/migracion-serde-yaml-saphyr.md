# Migración `serde_yaml_ng` → `serde-saphyr`

## Qué es

Sustitución del parser YAML del backend (`serde_yaml_ng` 0.10, declarado con
rename como `serde_yaml`) por `serde-saphyr` 3, para eliminar el último
warning `unmaintained` de `cargo audit`:

- **RUSTSEC-2024-0449** (`unsafe-libyaml`, crate sin mantenimiento y
  repositorio archivado), que llegaba transitivamente vía `serde_yaml_ng`.

No hay cambios observables: la carga de `config.yaml` conserva su
comportamiento best-effort y el parseo de los `configs:` inline de compose
produce los mismos `ServiceConfigEntry`.

Cierra el [issue #317](https://github.com/atareao/alloy/issues/317).

## Ficheros implicados

- `backend/Cargo.toml` — baja `serde_yaml` (`package = "serde_yaml_ng"`),
  alta `serde-saphyr = { version = "3", default-features = false, features = ["deserialize"] }`.
- `backend/Cargo.lock` — sin `serde_yaml_ng`, `serde_yaml` ni
  `unsafe-libyaml`; con `serde-saphyr` 3.0.0.
- `backend/src/config.rs` — carga de `config.yaml` con
  `serde_saphyr::from_str` tras el helper `parse_config_yaml` (best-effort).
- `backend/src/updates/compose_configs.rs` — targets tipados para los
  `configs:` inline (sin árbol dinámico `Value`) y opciones de
  compatibilidad de parseo.
- `backend/tests/dependency_hygiene.rs` — `yaml_dependency_is_serde_saphyr`
  (manifiesto + lock sin crates retirados) y `yaml_semantics_are_preserved`
  contra targets tipados.
- `openspec/changes/migrate-serde-yaml-to-saphyr/` — propuesta, specs delta,
  design y tasks. **Plan:** `plans/PLAN-061.md`.

## Decisión: `serde-saphyr` 3

- `serde-saphyr` 3.0.0 se construye sobre `saphyr`, parser YAML 1.2 en Rust
  puro **sin** `unsafe-libyaml` (desaparece RUSTSEC-2024-0449 sin parche
  posible en la crate vieja).
- Es un deserializador **tipado**: no expone un tipo `Value`. Por eso el
  árbol dinámico `serde_yaml::Value` de `compose_configs.rs` se sustituye por
  targets tipados (recomendación del mantenedor para YAML polimórfico: enums
  Serde, no tags YAML).
- Solo hace falta deserializar (el código nunca serializa YAML): se declara
  `default-features = false` con `features = ["deserialize"]`. Ojo: declarar
  solo `default-features = false` deja la crate sin backend y no compila
  (`compile_error!` en su `lib.rs`).
- Alternativa descartada: `noyalib` (0.0.x, pre-1.0, ecosistema inmaduro).

## Cómo funciona

### `config.yaml` (`config.rs`)

`parse_config_yaml(text) -> Config` envuelve
`serde_saphyr::from_str::<Config>(text)` con `unwrap_or_default()`: fichero
ausente, vacío o YAML inválido → valores por defecto, sin panic (comportamiento
best-effort intacto; la precedencia de secretos/env de OIDC no cambia).

### `configs:` inline (`compose_configs.rs`)

`serde-saphyr` es tipado, así que la forma polimórfica se modela así:

- `ConfigEntry` (`#[serde(untagged)]`): `Name(String)` para la sintaxis corta
  (`- appconf`, `simple: mi-config`), `Detail(ConfigDetail)` para la larga
  (mapping), y `Empty(())` para el valor en blanco (`~`/`null`/omitido), que
  `serde_yaml` conservaba como `Value::Null` ignorado en top-level y
  rechazado como entrada de servicio.
- `ConfigDetail`: `content`/`source`/`target: Option<String>` y
  `mode: Option<ModeValue>`, `uid`/`gid: Option<UidGid>`, donde `ModeValue` y
  `UidGid` son enums untagged `Text(String) | Number(u64)`.
- La normalización a la representación interna **no cambia**:
  `parse_octal_mode` sigue reinterpretando los dígitos como octal (`0440` y
  `440` → `0o440` = 288; el prefijo `0o` también se acepta) y `parse_u32`
  sigue aceptando `uid`/`gid` como string o número decimal.
- `mode`/`uid`/`gid` inválidos en texto (p. ej. `mode: 'no-es-modo'`) siguen
  fallando en `parse_service_config_entry` con `ComposeConfigsError::Parse`,
  como antes. Los tipos no escalares mal colocados (`content: 1234`,
  `target: 123`, `uid: -1`, `mode: 440.0`) fallan ahora en la deserialización
  del documento, también con `ComposeConfigsError::Parse` (mensaje del
  parser): siguen siendo fail-closed. Matiz (decisión consciente, fijada por
  test): un campo mal tipado deja de depender de que la config esté
  referenciada para fallar (antes solo fallaba si se resolvía esa
  config/entrada — p. ej. una def top-level no referenciada con
  `content: 1234` ahora da `Parse`); en la práctica el resultado observable
  para compose válidos es idéntico, y ante un compose mal formado fallar es
  lo deseado (fail-closed).

### Opciones de compatibilidad (`compose_yaml_options`)

El parseo de compose usa `serde_saphyr::from_str_with_options` con dos
opciones pensadas justo para compatibilidad con `serde_yaml`:

- `leading_zero_numbers_as_strings: true` — un entero con ceros a la izquierda
  (`0440`) se conserva como **string**, como en `serde_yaml`. Sin esta
  opción, `serde-saphyr` lo infiere como `440.0` (float) y el enum untagged
  `String | u64` no casaría: el escenario principal (`mode: 0440` → `0o440`)
  fallaría. Con la opción, `0440` llega como `Text("0440")` y
  `parse_octal_mode` lo convierte a `0o440`, igual que antes.
- `duplicate_keys: DuplicateKeyPolicy::LastWins` — claves duplicadas a nivel
  de **mapa** (`configs:`/`services:`): gana la última, como en el `Mapping`
  de `serde_yaml` (por defecto `serde-saphyr` las rechaza). La opción es
  global; en un mapping de detalle deserializado vía enum `#[serde(untagged)]`
  la clave duplicada termina en `Parse` (fail-closed), más estricto que el
  DOM perezoso anterior. Se acepta esta rigidez (decisión consciente, fijada
  por test).

### Colecciones en blanco

`serde-saphyr` rechaza por defecto un mapping `configs:`/`services:` en
blanco (`null` u omitido) y el cuerpo vacío de un servicio (`web:`), donde
`serde_yaml` aceptaba vacío. Se conserva la semántica anterior envolviendo
los mapas en `Option<BTreeMap<…>>` (y cada servicio en
`Option<ServiceDef>`): en blanco → `None` → mapa vacío / servicio presente
sin entradas, normalizado en `ComposeDoc::into_parts`. El `configs:` de un
servicio en blanco ya resolvía a `None` vía `Option<Vec<…>>`.

### `null` explícito vs. campo ausente (fail-closed restaurado)

Con `#[serde(default)]` + `Option<T>` de serde, un `null`/`~` explícito se
deserializa como `None` igual que un campo ausente. Eso relajaba el
fail-closed previo en `content`/`target`/`mode`/`uid`/`gid` (`content: null`
se omitía en silencio; `mode/uid/gid/target: null` caían a defaults). Se
restaura con el deserializador `deserialize_present_non_null`: **ausente** →
`None` (default, como antes); **presente y `null`/`~`** → error de parseo
(fail-closed). `source` mantiene `Option` plano porque su `null` ya falla
en la validación “sin source”. Los vacíos de colección/servicio del apartado
anterior son un caso distinto y deliberado (vacío = nada, no error).

### Errores

YAML malformado (sintaxis) devuelve `ComposeConfigsError::Parse` con el
mensaje del parser de `serde-saphyr` en `read_and_merge` (el texto del
mensaje cambia respecto a `serde_yaml`; la variante y el fail-closed no).
`config.yaml` inválido sigue cayendo a defaults.

## Verificación

- `cargo test --test dependency_hygiene`: `yaml_dependency_is_serde_saphyr`
  (Cargo.toml declara `serde-saphyr` 3; lock sin `serde_yaml_ng`/`serde_yaml`/
  `unsafe-libyaml`) y `yaml_semantics_are_preserved` (escalar, secuencia,
  `mode` octal, `uid` string, `gid` número, YAML malformado → `Err`).
- Tests de `updates::compose_configs` y de `config` (caracterización previa,
  más casos nuevos: `mode` decimal desnudo, entrada top-level string simple,
  `configs:` en blanco a ambos niveles, entrada de servicio sin `source`).
- `cargo test` completo, `just check` (fmt + clippy `-D warnings`) y
  `cargo audit` sin RUSTSEC-2024-0449.

## Follow-ups

- Ninguno bloqueante. Si en el futuro se serializara YAML, habría que añadir
  el feature `serialize` de `serde-saphyr`.
- `serde-saphyr` 3 exige Rust ≥ 1.89 (el `rust-version = "1.85"` de
  `backend/Cargo.toml` queda por debajo del mínimo de la dependencia; el
  toolchain de CI es `stable`, así que no bloquea, pero conviene alinear el
  MSRV declarado cuando se toque por otro motivo).
