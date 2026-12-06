# Tasks: ci-version-sync-guard

## 1. RED — tests antes de la implementación
- [x] 1.1 Crear `scripts/tests/check-version-sync.test.sh` con fixtures en `mktemp -d`: helper que monta un repo falso (`git init`, ficheros, `git commit`, `git tag`) y ejecuta el guard sobre él.
- [x] 1.2 Casos: feliz (sin tag/igual al tag/por delante), Cargo.toml ≠ `.vampus.yml`, CHANGELOG ≠ versión, patrón `replaces` huérfano, fichero de `replaces` ausente, versión por detrás del tag.
- [x] 1.3 Ejecutar `scripts/tests/check-version-sync.test.sh` → **ROJO** (el script aún no existe; salida esperada: fallo en todos los casos).

## 2. GREEN — implementación mínima
- [x] 2.1 `scripts/check-version-sync.sh <repo-root>` (default `.`) con `set -euo pipefail`.
- [x] 2.2 Parseo: `sed -n 's/^current_version:[[:space:]]*//p'` sobre `.vampus.yml`; `awk` sobre `[package]` de `backend/Cargo.toml`; primera `^## \[` de `CHANGELOG.md`.
- [x] 2.3 Regla `replaces`: recorrer pares `file:`/`pattern:`, sustituir `{{current_version}}`, `grep -qE`.
- [x] 2.4 Regla de tags: `git tag --merged HEAD -l 'v[0-9]*'`, filtrar `vX.Y.Z`, máximo semver numérico (`sort -V`), comparar contra `current_version`.
- [x] 2.5 Mensajes accionables: cada fallo imprime fichero, valores y qué hacer; exit 1. `--help` con uso.
- [x] 2.6 Re-ejecutar la suite → **VERDE**.

## 3. REFACTOR
- [x] 3.1 `shellcheck scripts/check-version-sync.sh scripts/tests/check-version-sync.test.sh` sin avisos (si está disponible).
- [x] 3.2 `chmod +x` a ambos; sin `set -x` permanente, sin rutas absolutas al repo real.
- [x] 3.3 Comprobar que el guard pasa sobre el repo real: `scripts/check-version-sync.sh .` → exit 0.

## 4. Cableado en CI
- [x] 4.1 Job `version-sync` en `.github/workflows/ci.yml` (`checkout` con `fetch-depth: 0`, `fetch-tags: true`; ejecuta el script).
- [x] 4.2 Paso del guard en `release-prepare.yml` antes de `Install vampus`/`Bump version` (el checkout ya trae tags).
- [x] 4.3 `actionlint` en verde sobre ambos workflows.
- [x] 4.4 `python3 -c "import yaml,sys; [yaml.safe_load(open(f)) for f in sys.argv[1:]]"` sobre los dos YAML (parseo válido).

## 5. Documentación y cierre
- [x] 5.1 `docs/release-automation.md`: sustituir la «Nota — sincronía de versión» manual por la referencia al guard y a los comandos de arreglo.
- [x] 5.2 `openspec validate --all` → 62 passed (la nueva capability `ci/version-sync` no se añade hasta archivar; el change debe validar).
- [x] 5.3 Commit `👷 ci(release): añade guard de sincronía de versión (#296)`, push y PR a `develop`.
- [x] 5.4 Tras merge (commit → archive): `openspec archive ci-version-sync-guard --yes`, renombrar `plans/PLAN-053.md` → `-ARCHIVED`.
