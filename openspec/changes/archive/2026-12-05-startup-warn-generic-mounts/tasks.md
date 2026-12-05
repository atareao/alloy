# Tasks: startup-warn-generic-mounts

## RED — tests que fallan

- [x] `startup_warn_reports_unresolved_stacks` (existente, ~2232): deja de afirmar
      `/home/lorenzo/docker/dockge/stacks:/opt/stacks:ro` y afirma el texto genérico
      (`mismo path que en el host`, `/opt/stacks` como destino del remapeo).
- [x] Nuevo assert en el mismo test: el mensaje **no** contiene `/home/`
      (falla hoy con el path del autor).
- [x] Regresión: `startup_warn_should_be_silent_when_all_resolve` y el resto de tests
      de `compose_configs` siguen verdes.

## GREEN — implementación mínima

- [x] `startup_unresolved_warning` (~465): sustituir el path personal del remapeo por
      una indicación genérica (root de stacks de Dockge → `/opt/stacks` dentro de alloy).
- [x] `cargo test` y `just check` (fmt + clippy `-D warnings`) en verde.

## REFACTOR

- [x] Sin `unwrap()` nuevos; mensaje en una sola línea lógica sin fragmentos huérfanos.
- [x] Doc-comment de `startup_unresolved_warning` sin paths de ejemplo personales.

## Revisión y cierre

- [x] `@rust-reviewer` sobre el diff.
- [x] Docs: revisar que ninguna doc cite `/home/lorenzo/docker/dockge/stacks`.
- [x] PR a `develop` (`🐛 fix(compose): ...`, `Closes #239`).
