# PLAN-061 — Migrar `serde_yaml_ng` → `serde-saphyr` (RUSTSEC-2024-0449)

- **Issue:** #317
- **Rama:** `feature/migrate-serde-yaml-saphyr`
- **Change OpenSpec:** `openspec/changes/migrate-serde-yaml-to-saphyr/`
- **Estado:** pendiente de aprobación del spec (SDD)

## Objetivo

Eliminar el único warning `unmaintained` de `cargo audit` (RUSTSEC-2024-0449, `unsafe-libyaml`
sin parche, repo archivado) sustituyendo `serde_yaml`/`serde_yaml_ng` 0.10 por `serde-saphyr` 3
(parser YAML 1.2 en Rust puro sobre `saphyr`), sin cambios observables en la deserialización.

## Alcance

- `backend/Cargo.toml` / `Cargo.lock`: alta de `serde-saphyr` 3; baja de `serde_yaml_ng`.
- `backend/src/config.rs`: carga de `config.yaml` con `serde_saphyr::from_str::<Config>`.
- `backend/src/updates/compose_configs.rs`: sustituir el árbol dinámico `serde_yaml::Value` por
  targets tipados (enum de entrada string/mapping + struct de detalle) — `serde-saphyr` no
  expone `Value`.
- `backend/tests/dependency_hygiene.rs`: actualizar los dos tests YAML.

## No-objetivos

- No cambiar contratos de la API HTTP ni de la UI.
- No migrar otras dependencias.

## Tareas (SDD → TDD)

1. **Baseline**: `cargo test dependency_hygiene` y `cargo test config` verdes antes de tocar nada.
2. **Dependencias**: swap en `Cargo.toml`; `Cargo.lock` sin `serde_yaml_ng`/`serde_yaml`/`unsafe-libyaml`.
3. **config.rs** (RED→GREEN): migrar carga best-effort + tests de caracterización.
4. **compose_configs.rs** (RED→GREEN): targets tipados; preservar `mode` octal, `uid`/`gid`
   string|número, entrada string simple, y `ComposeConfigsError::Parse` en YAML malformado.
5. **dependency_hygiene.rs**: `yaml_dependency_is_serde_saphyr` + `yaml_semantics_are_preserved`.
6. **Docs**: `docs/migracion-serde-yaml-saphyr.md`.
7. **Verificación**: `cargo test` (suite completa), `just check`, `cargo audit` sin RUSTSEC-2024-0449.

## Criterios de aceptación

- [ ] `cargo audit` sin RUSTSEC-2024-0449.
- [ ] `Cargo.lock` sin `serde_yaml_ng`, `serde_yaml` ni `unsafe-libyaml`.
- [ ] `yaml_semantics_are_preserved` y suite completa verdes.
- [ ] `just check` (fmt + clippy `-D warnings`) limpio.
- [ ] Sin cambios observables en `config.yaml` ni en los `configs:` inline de compose.

## Verificación

- `cd backend && cargo test`
- `cd backend && just check`
- `cd backend && cargo audit`
