# Tasks: compose-configs-diagnostic

## RED — tests que fallan

- [x] `StackResolveCause`: `resolve_stack_compose` devuelve `DirectoryMissing`
      cuando el dir del label no existe, `NoComposeFile` cuando existe sin
      compose, y `NoParent` cuando `config_files` no tiene padre utilizable.
- [x] `Display` de `StackNotResolved`: con `DirectoryMissing` incluye las dos
      causas («label obsoleto» y «no montado») y las comprobaciones de mounts;
      con `NoComposeFile` lista los cuatro nombres y NO menciona mounts.
- [x] `summarize_unresolved`: 5 label sets sin resolver → `5/5`; 2 de 3
      resueltos → `1/3`; sin labels compose → `0/0` y sin prefijos; prefijos
      únicos limitados a 3.
- [x] `WARN` de arranque: hay contenedores sin resolver → 1 `WARN` con el
      recuento y el mapeo de montaje; todo resuelto o sin compose → 0 `WARN`
      (test con `tracing` subscriber o con el helper puro, sin daemon).

## GREEN — implementación mínima

- [x] `backend/src/updates/compose_configs.rs`: `StackResolveCause`, campo
      `cause` en `StackNotResolved`, mensajes por causa y
      `summarize_unresolved`/`UnresolvedSummary`.
- [x] `backend/src/main.rs`: al arrancar, recolectar los labels de los
      contenedores en marcha y emitir el `WARN` único si procede.
- [x] `cd backend && cargo test` y `cd backend && just check` en verde.

## REFACTOR

- [x] Limpieza, sin `unwrap`/`expect` en rutas de producción, cero warnings.

## Verificación y cierre

- [x] `docs/compose-inline-configs.md`: sección de diagnóstico (tabla causa →
      comprobación → acción).
- [x] `openspec validate compose-configs-diagnostic --strict` OK.
- [ ] `@rust-reviewer` y fixes.
- [ ] `openspec archive compose-configs-diagnostic --yes` + cleanup del directorio.
