# Change: guard de CI contra la deriva de versión y el tag repetido

## Why
El 2026-12-06 el release de 0.35.0 no llegó a publicarse: un commit manual (`bd03bfc`) subió
`backend/Cargo.toml` y `CHANGELOG.md` a 0.34.9 **sin tocar `.vampus.yml`**, que se quedó en
0.34.8. `release-prepare.yml` lee la versión de `.vampus.yml` y hace `git tag vX`, así que
intentó taggear `v0.34.8`, ya existente: `fatal: tag 'v0.34.8' already exists` (run 47638326409).

La versión vive en tres sitios (`.vampus.yml`, `backend/Cargo.toml`, `CHANGELOG.md`) y el
bump solo escribe en el primero; nada impide que diverjan, y cuando divergen el fallo aparece
tarde —después de mergear a `main`, con el pipeline de release roto y `main` sin release—. El
repo ya tiene guards equivalentes para Node y pnpm en `ci.yml`; falta el de la app.

## What Changes
- Nuevo `scripts/check-version-sync.sh <repo-root>` (bash `set -euo pipefail`, sin red ni daemon)
  que comprueba cuatro invariantes y falla con exit 1 y un mensaje accionable que nombra fichero
  y valores:
  1. `.vampus.yml:current_version` == `version` de la sección `[package]` de `backend/Cargo.toml`.
  2. `.vampus.yml:current_version` == primera entrada `## [X.Y.Z]` de `CHANGELOG.md`.
  3. Cada `replaces[].pattern` de `.vampus.yml` casa al menos una línea de su `file` (un patrón
     huérfano significa que el próximo bump no sincronizará nada).
  4. `current_version` no es inferior al mayor tag `vX.Y.Z` alcanzable desde `HEAD`
     (comparación semver numérica). Igualdad es válida: en `main`/`develop` tras un release la
     versión coincide con el último tag.
- Job `version-sync` en `.github/workflows/ci.yml` que lo ejecuta en push y PR a `develop` y
  `main` con `fetch-depth: 0` y `fetch-tags: true` (la regla 4 necesita los tags).
- Paso fail-fast en `release-prepare.yml` **antes** de `vampus upgrade`: si el guard falla, no se
  calcula bump ni se crea tag.
- `scripts/tests/check-version-sync.test.sh`: suite de fixtures en `$TMPDIR` (repo git temporal con
  tags) que cubre caso feliz y cada uno de los cuatro fallos, sin tocar el repo real.
- `docs/release-automation.md`: sustituir la nota manual de sincronía por la referencia al guard.

## Impact
- Affected specs: `ci/version-sync` (nueva capability). No modifica `ci/release-automation`
  (sigue siendo el contrato del flujo de release; el guard es un paso previo).
- Affected code: `scripts/check-version-sync.sh` (nuevo), `scripts/tests/check-version-sync.test.sh`
  (nuevo), `.github/workflows/ci.yml`, `.github/workflows/release-prepare.yml`,
  `docs/release-automation.md`.
- Sin cambios en `backend/src/`, `frontend/` ni en el contrato de la API.
- Riesgo operativo: un guard demasiado estricto bloquearía PRs legítimos. Mitigación: la regla 4
  solo falla si la versión va **por detrás** de un tag (nunca si va por delante), y hay tests de
  caso feliz con el estado real del repo.

## Alternatives considered
- Añadir la comprobación solo a `release-prepare.yml`: rechazada, el fallo se detectaría ya en
  `main`, con el release roto; el objetivo es detectarlo en el PR.
- Usar `vampus` como fuente de verdad y eliminar `Cargo.toml` del bump: rechazada, el `replaces`
  es precisamente lo que mantiene el lockfile y el crate coherentes.
- Regenerar `CHANGELOG.md` en CI para evitar divergencia: rechazada, obligaría a commitear desde
  el PR job y no detectaría una versión ya taggeada.
