# Stop idempotente en la recreación de contenedores
## Qué es
Desde bollard 0.22 el daemon responde 304 a `POST /containers/{id}/stop` cuando el contenedor ya está detenido, y la librería lo mapea a `Ok(StopContainerResult::AlreadyStopped)`. Por eso `stop_container` es idempotente: parar dos veces no es un error. Antes de 0.22 ese 304 llegaba como `Err` y abortaba la recreación con `AppError::Docker`.

## Ficheros implicados
- `backend/src/containers.rs` — `stop_container` (mapea el 304 a `Ok(())`) y el test `containers::tests::test_integration_stop_container_es_idempotente_sobre_un_contenedor_parado`.
- `backend/src/updates/engine.rs` — comentario del mismo comportamiento en la abstracción del engine para `recreate_container`.
- `openspec/specs/updates/spec.md` — requirement «Parar un contenedor ya parado no interrumpe la recreación».
- `openspec/specs/backend/integration-tests/spec.md` — contrato de los tests opt-in que requieren daemon.

## Cómo funciona
1. `recreate_container` para el contenedor antiguo antes de retag/recreate.
2. Si ya estaba parado (guarda en estado `failed-stopped`, parada manual previa), el daemon devuelve 304.
3. `stop_container` descarta ese caso con `map(|_| ())`; cualquier otro error sigue siendo `AppError::Docker`.
4. La recreación continúa hasta completar el ciclo normal.

## Cómo ejecutarlo
- Sin daemon: `cd backend && cargo test` deja el test como `ignored` (gate de CI: >= 12 tests ignored; hoy 17).
- Con daemon: `just test-integration` o `cargo test stop_container_es_idempotente -- --ignored`.
- Configuración: ninguna. No hay flags ni variables de entorno nuevas.

## Decisiones
- No se toca `stop_container`: la idempotencia la aporta bollard 0.22; el cambio solo la documenta y la cubre con un test.
- El test es de integración `#[ignore]` porque necesita pull del fixture `alpine` y daemon real, igual que los otros 16.
- El conteo «12 tests ignored» del spec archivado era obsoleto: el valor real medido con el comando de CI (`cargo test -- --ignored --list`) era 16 y pasa a 17.

## Follow-ups
- Smoke test real en `co1` contra Docker de producción (segunda tarea pendiente del HANDOFF) para validar rustls/aws-lc-rs con las CAs del host.
- Vigilar `cookie` 0.19 estable (rompe `Display` de `Cookie` en `auth.rs`).
- Cuatro specs arrastran un `## Purpose` con `TBD - created by archiving change ...` (`updates`, `updates/compose-inline-configs`, `updates/remote-digest-resolve`, `auth/startup-config`, `frontend/brand-assets`): fuera del alcance de #284, pero conviene reescribirlos en un change de higiene de specs.