# Tasks: generic-host-paths

## RED/GREEN (tests)

- [x] `backend/src/db.rs`: fixture `compose_manifest_upsert_get_delete` con
      `/srv/stacks/matrix`; assert coherente.
- [x] `cargo test compose_manifest_upsert_get_delete` verde y suite completa verde.
- [x] `just check` (fmt + clippy `-D warnings`) limpio.

## Docs/ejemplo

- [x] `deploy/co1.compose.example.yaml`: paths neutros + comentario del mapeo
      (mismo path que en el host; Dockge → `/opt/stacks`).
- [x] `docs/compose-inline-configs.md` neutralizado (sin paths de home, ejemplos
      con `<root-de-stacks>`/`/srv/stacks`, remite a `docs/deploy-co1.md`).
- [x] `rg -n "home/lorenzo" backend/src deploy/*.example.yaml docs/compose-inline-configs.md` sin resultados.

## Cierre

- [x] PR a `develop` (`🧹 chore(...)`, `Closes #246`); archivar change y plan.
