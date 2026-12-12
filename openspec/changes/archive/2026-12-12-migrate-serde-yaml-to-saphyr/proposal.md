# Proposal

## Why

`cargo audit` reporta RUSTSEC-2024-0449 (`unsafe-libyaml`, crate sin mantenimiento y repositorio
archivado) como **único** warning `unmaintained` restante. Llega de forma transitiva vía
`serde_yaml_ng` 0.10 — la última versión publicada —, que `backend/Cargo.toml` declara con
rename como `serde_yaml`. No existe versión parcheada de `unsafe-libyaml`, así que la única
salida es cambiar de parser YAML.

## What Changes

- Sustituir `serde_yaml = { package = "serde_yaml_ng", version = "0.10" }` por `serde-saphyr` 3
  (deserializador YAML tipado sobre `saphyr`, Rust seguro, sin `unsafe-libyaml`).
- Migrar los dos call-sites: `backend/src/config.rs` (carga de `config.yaml`) y
  `backend/src/updates/compose_configs.rs` (parseo de los `configs:` inline de los stacks
  compose).
- Eliminar el uso del árbol dinámico `serde_yaml::Value` en `compose_configs.rs`: `serde-saphyr`
  es tipado y **no** expone un `Value`. Se sustituye por targets de deserialización tipados
  (enum de entrada string/mapping + struct de detalle) que preservan la semántica observable
  (`mode` octal, `uid`/`gid` como string o número, entradas en forma de string simple).
- **BREAKING (interno)**: los imports `serde_yaml::...` desaparecen. No hay cambio de contrato
  en la API HTTP ni en la UI.
- Actualizar `backend/tests/dependency_hygiene.rs`: el test de higiene pasa a exigir
  `serde-saphyr` y la ausencia de `serde_yaml_ng`/`unsafe-libyaml`; el test de semántica YAML
  se reescribe contra los targets tipados preservando las mismas aserciones observables.

## Capabilities

### Modified Capabilities

- `backend/dependencies`: el parseo YAML deja de apoyarse en `serde_yaml_ng`/`unsafe-libyaml` y
  pasa a `serde-saphyr`, sin advisory RUSTSEC-2024-0449 y sin cambios observables en la
  deserialización de `config.yaml` ni de los `configs:` inline.

## Impact

- **Dependencias**: `backend/Cargo.toml` — alta de `serde-saphyr` 3 (deserialización), baja de
  `serde_yaml`/`serde_yaml_ng`. `backend/Cargo.lock` sin `serde_yaml_ng`, `serde_yaml` ni
  `unsafe-libyaml`.
- **Código**: `backend/src/config.rs`, `backend/src/updates/compose_configs.rs`,
  `backend/tests/dependency_hygiene.rs`.
- **API/UI**: sin cambios observables (mismos valores por defecto, mismos `ServiceConfigEntry`,
  mismos mensajes de error de parseo).
- **Verificación**: `cargo audit` sin RUSTSEC-2024-0449; suite completa verde; `just check`
  limpio.
- **Issue**: #317.
