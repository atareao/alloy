# Tasks

## 1. Baseline y dependencias

- [ ] 1.1 Fijar el baseline verde: `cd backend && cargo test dependency_hygiene` y `cargo test config` deben pasar antes de tocar nada
- [ ] 1.2 Sustituir en `backend/Cargo.toml` `serde_yaml = { package = "serde_yaml_ng", version = "0.10" }` por `serde-saphyr` 3 (solo deserialización) y verificar que `cargo build` resuelve sin `serde_yaml_ng` ni `unsafe-libyaml` en `Cargo.lock` (`rg '^name = "(serde_yaml_ng|serde_yaml|unsafe-libyaml)"' backend/Cargo.lock` vacío)

## 2. Migración de config.rs (RED → GREEN)

- [ ] 2.1 Adaptar la carga de `config.yaml` en `backend/src/config.rs` a `serde_saphyr::from_str::<Config>` conservando el comportamiento best-effort (fichero ausente → defaults; YAML inválido → defaults) y verificar `cargo test config` verde
- [ ] 2.2 Ajustar/ampliar los tests de caracterización de `config.rs` (config válido, ausente, inválido) que fijen la semántica observable

## 3. Migración de compose_configs.rs (RED → GREEN)

- [ ] 3.1 Definir en `backend/src/updates/compose_configs.rs` los targets tipados para los `configs:` inline (enum de entrada string/mapping + struct de detalle con `content`/`source`/`target`/`mode`/`uid`/`gid`) y deserializar con `serde_saphyr`
- [ ] 3.2 Preservar la semántica observable: `mode` como octal (`0440` → `0o440`), `uid`/`gid` como string o número, entrada en forma de string simple; verificar los tests de `updates/compose_configs.rs` verdes
- [ ] 3.3 Verificar que YAML malformado en `configs:` devuelve `ComposeConfigsError::Parse` con el mensaje del parser

## 4. Tests de higiene de dependencias

- [ ] 4.1 Reescribir `yaml_dependency_is_serde_yaml_ng` como `yaml_dependency_is_serde_saphyr`: Cargo.toml declara `serde-saphyr` 3; lock contiene `serde-saphyr` y no `serde_yaml_ng`/`serde_yaml`/`unsafe-libyaml`
- [ ] 4.2 Reescribir `yaml_semantics_are_preserved` contra los targets tipados, preservando las aserciones observables (escalar, secuencia, `mode` octal, `uid` string, `gid` número, YAML malformado → Err)

## 5. Documentación

- [ ] 5.1 Escribir `docs/migracion-serde-yaml-saphyr.md` (qué es, ficheros, cómo funciona, decisión serde-saphyr, follow-ups) enlazando al issue #317

## 6. Verificación integrada

- [ ] 6.1 Ejecutar `cd backend && cargo test` (suite completa) y `just check` (fmt + clippy `-D warnings`) y verificar todo verde
- [ ] 6.2 Ejecutar `cargo audit` y verificar ausencia de RUSTSEC-2024-0449
- [ ] 6.3 Verificar `Cargo.lock` sin `serde_yaml_ng`, `serde_yaml` ni `unsafe-libyaml`
