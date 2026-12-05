# PLAN-037 — Digest para registries privados/autenticados (#236)

**Issue:** [#236](https://github.com/atareao/alloy/issues/236)
**Change OpenSpec:** `openspec/changes/registry-auth-digest/`
**Fecha:** 2026-12-05
**Estado:** cerrado. PR #237/#238, release v0.34.2, desplegado en co1 y E2E OK
(resolución vía daemon; el config digest quedó en DEGRADED y se corrigió en #240/PLAN-038).

## Objetivo

Que `check_remote_digest` resuelva el digest remoto en registries que exigen autenticación
(Gitea Container Registry), tanto por HTTP (token exchange con Basic auth) como por daemon
(`/distribution` con `DockerCredentials`), leyendo credenciales de las fuentes estándar de
Docker. Sin variables de entorno obligatorias, sin labels y sin UI.

## Alcance

- Nuevo `backend/src/updates/registry_auth.rs`.
- Cambios en `backend/src/updates/digest.rs` (`fetch_token`, `authenticated_manifest`,
  `fetch_manifest_with_auth`, `fetch_manifest_digests`, `inspect_registry_image`).
- Doc `docs/registry-auth-digest.md` + nota en `docs/deploy-co1.md`.
- Fuera: `credsStore`/`credHelpers`, `identitytoken`, config.yaml `registries:`, UI.

## Tareas

Las tareas RED → GREEN → REFACTOR están en `openspec/changes/registry-auth-digest/tasks.md`.

## Verificación

```
cd backend && cargo test && just check
```

Cierre: PR a `develop` (gitmoji + `Closes #236`), archivar el change y renombrar este plan a
`plans/PLAN-037-ARCHIVED.md`.
