# Design

## Decisión: `serde-saphyr` 3 en lugar de `serde_yaml_ng`

- `serde-saphyr` 3.0.0 (crates.io) se construye sobre `saphyr`, parser YAML 1.2 en Rust puro
  **sin** `unsafe-libyaml`. Elimina RUSTSEC-2024-0449.
- Es un deserializador **tipado**: no construye un árbol de valores abstractos y **no** expone
  un tipo `Value`. Esto obliga a sustituir `serde_yaml::Value` por targets tipados.
- Alternativa descartada: `noyalib` (0.0.x, pre-1.0, ecosistema inmaduro).

## Semántica de `configs:` inline

`compose_configs.rs` parseaba `configs:` a `BTreeMap<String, serde_yaml::Value>` y luego
inspeccionaba variantes (`String`, `Mapping`) y campos (`content`, `source`, `target`, `mode`,
`uid`, `gid`) manualmente. Con `serde-saphyr` se modela con:

- `enum ConfigEntry { Name(String), Detail(ConfigDetail) }` con `#[serde(untagged)]`.
- `struct ConfigDetail { content: Option<String>, source: Option<String>, target: Option<String>, mode: Option<ModeValue>, uid: Option<UidGid>, gid: Option<UidGid> }`.
- `ModeValue` y `UidGid` como tipos que aceptan string **o** número (`#[serde(untagged)]`),
  normalizados a la representación interna actual.

La semántica observable se mantiene porque `parse_octal_mode` ya reinterpreta tanto `"0440"`
como `440` a `0o440` (288), independientemente de cómo resuelva `serde-saphyr` el escalar.

## Riesgos

- `serde-saphyr` rechaza por defecto colecciones «en blanco» (`~`/`null`) donde `serde_yaml`
  aceptaba vacío. Verificar con los tests de `compose_configs.rs`; si aparece, ajustar con
  `Options` (`null_as_string`) o modelado tipado.
- Diferencias en el mensaje de error del parser: el requisito solo exige `ComposeConfigsError::Parse`
  con el mensaje del parser, no un texto literal, así que no debe romper.

## Contrato (firma propuesta)

```rust
// backend/src/updates/compose_configs.rs
pub fn parse_stack_configs(text: &str, path: &Path) -> Result<Vec<ServiceConfigEntry>, ComposeConfigsError>;

// backend/src/config.rs
// serde_saphyr::from_str::<Config>(&text)
```
