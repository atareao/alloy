# Proposal: registry-auth-challenge-parse

**Issue:** [#240 — parse_realm ignora el prefijo Bearer y token_url_for inventa el service](https://github.com/atareao/alloy/issues/240)
**Fecha:** 2026-12-05
**Estado:** propuesto (pendiente de aprobación)
**Capability:** `updates/remote-digest-resolve` (1 requirement MODIFIED)
**Plan:** `plans/PLAN-038.md`
**Origen:** defecto detectado en el E2E de #236 sobre v0.34.2 en co1.

## Why

La ruta del daemon ya resuelve el digest en Gitea, pero el **config digest** sigue degradando:

```
Www-Authenticate: Bearer realm="https://gitea.territoriolinux.es/v2/token",service="container_registry",scope="*"
realm=None  token_url=https://gitea.territoriolinux.es/token?service=gitea.territoriolinux.es&...
→ 404 Not Found → DEGRADED
```

`parse_realm` (`backend/src/updates/digest.rs:625`) exige que el fragmento empiece por `realm="`, pero el valor real empieza por `Bearer `. En `docker.io`/`ghcr.io` no se notó porque la URL va hardcodeada; en la rama `other` el fallback `https://<host>/token` existe en Docker Hub pero no en Gitea. Además `token_url_for` inventa `service=<registry_host>` en vez de usar el `service` anunciado (`container_registry`).

## What Changes

1. `parse_challenge(header) -> Challenge { realm: Option<String>, service: Option<String> }`: parsea pares `clave="valor"` ignorando el esquema (`Bearer`, `Basic`), trimea espacios y tolera ausencia de `service`.
2. `token_url_for(&Challenge, base, registry_host, repo)`: usa `challenge.realm` (o `{base}/token`) y `challenge.service` (o `registry_host` como fallback).
3. `parse_realm` queda como envoltorio de `parse_challenge(...).realm` o se elimina si no tiene otros usos.
4. Sin cambios de comportamiento para registries cuyo token está en `/token` ni para las ramas hardcodeadas.

## Impact

- Specs: `updates/remote-digest-resolve` — 1 requirement MODIFIED (`Manifiesto autenticado en cualquier registry`), repitiendo sus 3 escenarios y añadiendo los nuevos.
- Código: `backend/src/updates/digest.rs` (`parse_challenge`, `token_url_for`, `authenticated_manifest`) y tests.
- Docs: añadir el hallazgo (challenge por pares + `service` del header) a `docs/registry-auth-digest.md`.
- Sin cambios de despliegue, config ni frontend.

## Out of Scope

- `Basic` en `/v2/.../manifests` (seguimos autenticando sólo el intercambio de token; el challenge `Basic` sólo se ignora sin romper).
- Múltiples valores `WWW-Authenticate` simultáneos (Gitea manda Bearer y Basic; se usa el primero).
- Soporte de `scope` anunciado distinto del `repository:<repo>:pull`.