# PLAN-048 — Migrar el toolchain a Node 26 (LTS) y `@types/node` 26

**Issue:** #275
**Rama:** `feature/node-26` (desde `develop`)
**OpenSpec change:** `openspec/changes/node-26/` (proposal + deltas `frontend/deps` y `ci/frontend-verification`)
**Estado:** completado — merge `a62cc57` (#276) y change archivado como `2026-12-06-node-26`

## Objetivo

Alinear el toolchain del frontend con la LTS vigente de Node (26 «Lithium», LTS desde 2026-10-28) en
los tres puntos que mantiene el guard de CI, subir `@types/node` a la serie 26 y no cambiar ningún
comportamiento de la aplicación.

## Estado de partida (verificado)

| Punto | Hoy | Destino |
|---|---|---|
| `Dockerfile` (`frontend-builder`) | `docker.io/library/node:24-alpine` | `docker.io/library/node:26-alpine` |
| `frontend/package.json` → `engines.node` | `^24.15` | `^26.14` |
| `frontend/package.json` → `@types/node` | `^24.13.2` | `^26.6.11` (última 26.x publicada) |
| Base del stage `runtime` | `alpine:3.23` | sin cambios (solo se copia `dist`) |
| `packageManager` (pnpm) | `pnpm@11.21.0` | sin cambios |

Guard de CI existente (`.github/workflows/ci.yml`, step *Check Node version consistency*): compara el
major de `engines.node` con el del `FROM … node:` del `Dockerfile` y falla si difieren. Además
`actions/setup-node` usa `node-version-file: frontend/package.json`, así que `engines.node` es la
fuente única de verdad.

## Compatibilidad verificada (engines reales de las dependencias instaladas)

- `antd` 6.7.2 — no declara `engines`.
- `vite` 8.4.1 — `^20.19.0 || >=22.12.0`.
- `vitest` 5.1.2 — `^22.12.0 || ^24.0.0 || >=26.0.0`.
- `jsdom` 31.0.1 — `^22.22.2 || ^24.15.0 || >=26.0.0`.
- `pnpm` 11.21.0 — `>=18.*`.
- `typescript` 7.0.2 — `>=16.20.0`.

## Tareas (TDD)

### RED
1. Reproducir el guard de CI en local exigiendo major **26**; debe **fallar** con el estado actual
   (engines 24 / Dockerfile 24).

### GREEN
2. `Dockerfile`: `node:24-alpine` → `node:26-alpine`.
3. `frontend/package.json`: `engines.node` → `^26.14` y `@types/node` → `^26.6.11`.
4. `pnpm install` en `frontend/` para regenerar `pnpm-lock.yaml` (solo `@types/node`);
   con Node 24 local usar `--config.engine-strict=false`.
5. Guard reproducido en local → verde (26 == 26).
6. `pnpm exec tsc -b`, `pnpm run test` (>= 239 tests), `pnpm run lint`, `pnpm run build` → 0.
7. `pnpm install --frozen-lockfile` → 0 sin modificar el lockfile.

### REFACTOR / documentación
8. `docs/frontend-deps.md`: `@types/node` en la serie 26 y `engines.node ^26.14`.
9. `docs/frontend-ci-verification.md`: tabla de versiones y referencias al doc de Node.
10. `docs/ci-node-26.md` (nuevo) en sustitución de `docs/ci-node-24.md`.
11. `HANDOFF.md`: tarea 1 hecha, tarea 2 pendiente.

### Verificación final
12. CI verde: jobs `test`, `frontend` y `docker-build` (musl).
13. Commits gitmoji (`⬆️ deps(node): …`, `📝 docs(node): …`), PR a `develop`.
14. `openspec archive node-26 --yes` y comprobar que `openspec/changes/node-26/` desaparece.

## Riesgos

- **Máquinas locales con Node 24** no satisfacen `engines.node ^26.14`: `pnpm` puede rechazar la
  instalación si `engine-strict` está activo. Mitigación: `--config.engine-strict=false` en local; CI
  instala Node 26 desde `engines.node`.
- **Caché de CI**: `setup-node` cachea por `pnpm-lock.yaml`; el bump de `@types/node` invalida la caché
  una vez (coste puntual, no fallo).
- **Alpine del stage frontend** pasa de 3.24 a 3.25 en la imagen `26-alpine`; no afecta al binario
  porque solo se consume `dist/`.
- Si `@types/node` 26 introduce tipos de API que no existen en el runtime declarado, `tsc -b` lo
  detectará: en ese caso se ajusta el código de tooling, no se baja la serie.

## Fuera de alcance

- `pnpm` 11 → 12.
- Serie 27 de `@types/node` (sin LTS alineada).
- Stage `runtime` y cualquier cambio de comportamiento en backend o UI.
- Pendientes de `HANDOFF.md`: higiene de planes (PLAN-047) y smoke test en co1.
