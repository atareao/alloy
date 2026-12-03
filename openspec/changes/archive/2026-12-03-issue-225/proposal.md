# Proposal: Issue #225 — `check` command hangs on container pull ("0 / 0 — 🔍 Verificando...")

**Issue:** [#225] El comando `check` (bulk update containers) se cuelga en "0 / 0 — 🔍 Verificando..." durante un pull de contenedor, causando un crash-loop (~16 h en stacks Dockge).
**Fecha:** 2026-12-03
**Estado:** propuesto (pendiente de aprobación)

## Why

- **Síntoma:** Frontend `BatchProgress.tsx` muestra "🔄 Revisando y actualizando contenedores..." con estado "0 / 0 — 🔍 Verificando..." hasta que llega el primer evento SSE `update-progress`. Esto indica que el stream de progreso no emite ningún evento inicial.
- **Causa raíz probable:**
  - `check_and_apply_all` llama a `check_remote_digest_with_docker` por cada imagen.
  - `check_remote_digest_with_docker` → `fetch_token(client, token_url, repo, tag)` → consulta credenciales Docker/ghcr.io.
  - Existe un **semáforo de digests (`digest_semaphore`) limitando concurrencia a 4 peticiones registradas simultáneamente** (digest.rs:305).
  - Si hay múltiples workers o llamadas concurrentes, las esperas pueden bloquearse indefinidamente → `check_remote_digest_impl` retorna `Err`, `check_and_apply_all` continúa pero sin avanzar el progreso.
  - Además, `fetch_manifest_digests` puede fallar si la red/token está lenta o el registry responde lentamente.
- **Confusión previa:** Ya existía un fix para que `auth_middleware` no modifique headers de respuestas SSE (commit 2026-09-21-sse-header-fix), pero el hang persiste.

## What Changes

1. **Endpoint `GET /api/stream?token=...`** ya funciona; el hang es en el *pull* de imágenes (digest remote).
2. **Aumentar límite del semáforo de digests** de 4 a 8 para permitir más peticiones concurrentes de `resolve_remote_digest`.
3. **Reintentos con backoff** en `fetch_token` y `fetch_manifest_digests` ante error HTTP (429, timeout).
4. **Timeout global** para `check_remote_digest_impl` (por ejemplo, 30 segundos) para evitar bloqueos eternos.
5. **Nueva ruta `/api/admin/settings/default-rollback-on-failure`?** No, esta propuesta solo afecta `updates/digest.rs` y `handlers.rs`.

## Impact

- **Specs afectados:** nuevo capability `updates/remote-digest-resolve`.
- **Código afectado:**
  - `backend/src/updates/digest.rs` — añadir reintentos + timeout, aumentar semáforo.
  - `backend/src/updates/handlers.rs` — posible ajuste en `check_and_apply_all` para manejar errores de digest.
- **Despliegue:** Rollout gradual (canary) en co1 primero.

## Out of Scope

- Semántica `FailedStopped`, observabilidad en `docker logs`, marca "configs preserved" (ya en otros follow-ups).

