# PLAN-053 — Guard de CI contra la deriva de versión

- **Issue:** [#296](https://github.com/atareao/alloy/issues/296)
- **Change OpenSpec:** `openspec/changes/ci-version-sync-guard/` (capability nueva `ci/version-sync`)
- **Rama:** `feature/ci-version-sync-guard` (desde `develop`)
- **Tipo:** CI + scripting. Sin runtime.
- **Fecha:** 2026-12-06

## Objetivo

Que una divergencia entre `.vampus.yml`, `backend/Cargo.toml` y `CHANGELOG.md` —o una versión
por detrás de un tag ya publicado— se detecte en el PR, no cuando `release-prepare.yml` intenta
crear un tag existente y deja `main` sin release.

## Contexto

Fallo real del 2026-12-06: commit manual `bd03bfc` subió `Cargo.toml`/`CHANGELOG.md` a 0.34.9 y
dejó `.vampus.yml` en 0.34.8; el bot taggeó `v0.34.8` → `fatal: tag 'v0.34.8' already exists`
(run 47638326409). #287 lo documentó, pero `ci.yml` solo valida Node y pnpm.

## Invariantes que impone el guard

1. `.vampus.yml:current_version` == `[package].version` de `backend/Cargo.toml`.
2. `.vampus.yml:current_version` == primera `## [X.Y.Z]` de `CHANGELOG.md`.
3. Cada `replaces[].pattern` casa al menos una línea de su `file`.
4. `current_version` >= mayor tag `vX.Y.Z` alcanzable desde `HEAD` (igualdad válida).

## Artefactos

| Fichero | Cambio |
|---|---|
| `scripts/check-version-sync.sh` | nuevo; bash estricto, sin red/daemon, mensajes accionables |
| `scripts/tests/check-version-sync.test.sh` | nuevo; fixtures en `mktemp -d` con repos git y tags |
| `.github/workflows/ci.yml` | job `version-sync` (push + PR, `fetch-depth: 0`, `fetch-tags: true`) |
| `.github/workflows/release-prepare.yml` | paso del guard antes de `vampus upgrade` |
| `docs/release-automation.md` | la nota manual pasa a referenciar el guard |

## Método (TDD)

1. RED: suite de fixtures que falla porque el script no existe.
2. GREEN: script mínimo que pasa los seis escenarios.
3. REFACTOR: `shellcheck` (v0.11.0 disponible) + `chmod +x` + guard verde sobre el repo real.
4. Cableado en CI y `actionlint` + parseo YAML.
5. Commits gitmoji, PR a `develop`, y tras merge: `openspec archive ci-version-sync-guard` en commit aparte.

## Criterios de aceptación

- [x] Guard exit 0 sobre el estado actual del repo (`current_version` 0.35.1, tag `v0.35.1`).
- [x] Fixture Cargo.toml 0.34.9 / `.vampus.yml` 0.34.8 → exit 1 nombrando ambos.
- [x] Fixture `current_version` 0.34.8 / tag `v0.34.9` → exit 1 «por detrás del último tag».
- [x] Suite de tests verde y sin tocar el árbol de trabajo.
- [x] `ci.yml` ejecuta el guard en PR y push; `release-prepare.yml` antes del bump.
- [x] `actionlint` y `openspec validate` en verde.

## Riesgos

- **Guard demasiado estricto.** La regla 4 solo falla si la versión va por detrás de un tag; nunca
  por ir por delante. Cualquier duda en un PR queda resuelta subiendo `current_version`.
- **Tags ausentes en CI.** Sin `fetch-depth: 0` la regla 4 es ciega: por eso el job los pide
  explícitamente y el release ya los trae.
- **Parseo YAML con sed/awk.** Aceptable: `.vampus.yml` es un fichero de formato fijo de 4 líneas;
  se mitiga con la comprobación de patrón huérfano (regla 3), que detecta cambios de formato.
