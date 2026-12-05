# PLAN-038 — Parseo correcto del challenge de registry (#240)

**Issue:** [#240](https://github.com/atareao/alloy/issues/240)
**Change OpenSpec:** `openspec/changes/registry-auth-challenge-parse/`
**Fecha:** 2026-12-05
**Estado:** cerrado. PR #241/#242, release v0.34.3, desplegado en co1; E2E OK
(`OK manifest_digest=... config_digest=...`, sin DEGRADED); change archivado.

## Objetivo

Que `authenticated_manifest` use el `realm` y el `service` reales del header
`Www-Authenticate` (p. ej. Gitea: `service="container_registry"`), eliminando el
`DEGRADED` que queda tras #236.

## Alcance

- `backend/src/updates/digest.rs`: `Challenge`, `parse_challenge`, `token_url_for`.
- Tests unitarios puros y E2E en co1.
- Doc en `docs/registry-auth-digest.md`.

## Verificación

```
cd backend && cargo test && just check
curl -X POST https://alloy.territoriolinux.es/api/check-update/<container>   # Resolved
```

Cierre: PR a `develop`, archivar el change y renombrar este plan a `PLAN-038-ARCHIVED.md`.