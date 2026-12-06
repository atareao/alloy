# Proposal: node-26

**Issue:** #275 — chore(deps): migrar toolchain a Node 26 (LTS) y `@types/node` 26
**Fecha:** 2026-12-06
**Estado:** propuesto (pendiente de aprobación)

## Why

Node 26 «Lithium» es la LTS vigente desde **2026-10-28** (mantenimiento 2027-10-20, EOL 2029-04-30);
Node 24 «Krypton» entró en mantenimiento el **2026-10-20**. El spec `ci/frontend-verification` exige
que el major de Node sea **la LTS vigente**, y hoy el repo declara 24 en los tres puntos que el guard
de CI mantiene alineados (`Dockerfile`, `engines.node`, `node-version-file`).

Además `@types/node` está clavado en la serie 24: los tipos de la API de Node que usamos en tests y
tooling no describen el runtime objetivo, y el spec `frontend/deps` fija por escrito esa serie, así
que no se puede subir sin un delta de spec.

Compatibilidad verificada contra los `engines` reales declarados por las dependencias instaladas:

| paquete | versión | `engines.node` |
|---|---|---|
| antd | 6.7.2 | *(no declara)* |
| vite | 8.4.1 | `^20.19.0 \|\| >=22.12.0` |
| vitest | 5.1.2 | `^22.12.0 \|\| ^24.0.0 \|\| >=26.0.0` |
| jsdom | 31.0.1 | `^22.22.2 \|\| ^24.15.0 \|\| >=26.0.0` |
| pnpm | 11.21.0 | `>=18.*` |

Vitest y jsdom listan `>=26.0.0` de forma explícita; el resto admiten 26 sin condición.

## What Changes

1. **`Dockerfile`** — stage `frontend-builder`: `node:24-alpine` → `node:26-alpine` (tag `26.14-alpine`,
   ya publicado en Docker Hub).
2. **`frontend/package.json`** — `engines.node`: `^24.15` → `^26.14` (sigue siendo la fuente única de
   verdad: CI la lee con `node-version-file` y el guard compara el major contra el `Dockerfile`).
3. **`frontend/package.json`** — `@types/node`: `^24.13.2` → `^26.6.11`; regenerar
   `frontend/pnpm-lock.yaml`.
4. **Docs** — actualizar `docs/frontend-deps.md`, `docs/frontend-ci-verification.md` y sustituir
   `docs/ci-node-24.md` por `docs/ci-node-26.md` con la justificación de LTS y el guard.
5. **Nada de código de aplicación.** Ni backend ni componentes React.

## Impact

- **Specs afectados:** `frontend/deps` (serie de `@types/node` y alineación de Node),
  `ci/frontend-verification` (escenarios que citan el major 24).
- **Ficheros:** `Dockerfile` (1 línea), `frontend/package.json` (2 campos), `frontend/pnpm-lock.yaml`,
  3 documentos.
- **Riesgo:** bajo. El único stage afectado es el build del frontend; el stage `runtime` sigue en
  `alpine:3.23` y solo copia `dist`, así que la imagen final no cambia de base.
- **Riesgo operativo local:** las máquinas con Node 24 no satisfacen `engines.node ^26.14`; `pnpm`
  puede rechazar la instalación si `engine-strict` está activo. Mitigación: verificación local con
  `--config.engine-strict=false` y la verificación normativa en CI, que instala Node 26 vía
  `node-version-file`.

## Out of Scope

- Subir `@types/node` a 27 (no existe serie estable alineada con una LTS).
- `pnpm` 11 → 12 (cambio independiente; `packageManager` no se toca aquí).
- Migrar el stage `runtime` a otra base.
- El `cookie` 0.19-rc y el resto de pendientes anotados en `HANDOFF.md`.
