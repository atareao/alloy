# ci-version-sync-guard

Guard de CI que detecta la deriva de versión antes de que rompa un release. Issue: #296.
Change archivado: `openspec/changes/archive/2026-12-06-ci-version-sync-guard/`.
Spec: `openspec/specs/ci/version-sync/spec.md`.

## Qué es

`scripts/check-version-sync.sh` verifica, en cada PR y antes del bump de release, que la versión de
la aplicación está declarada de forma coherente en los tres sitios que la contienen, que los
patrones de sustitución de `.vampus.yml` siguen casando con su fichero y que la versión no va por
detrás del último tag publicado.

## Problema que resuelve

El release de **v0.34.8** falló con:

```
fatal: tag 'v0.34.8' already exists
```

Causa: un bump manual (`bd03bfc`) subió `backend/Cargo.toml` y `CHANGELOG.md` a 0.34.9 pero dejó
`.vampus.yml` en 0.34.8. `Prepare Release` leyó `.vampus.yml`, intentó crear un tag ya existente y
el pipeline murió. El fallo se detectaba **en el release**, no en el PR que lo introducía.

## Las cuatro reglas

| # | Invariante | Fallo típico |
|---|---|---|
| 1 | `current_version` de `.vampus.yml` == `version` de `[package]` en `backend/Cargo.toml` | bump parcial |
| 2 | `current_version` == primera entrada `## [X.Y.Z]` de `CHANGELOG.md` | CHANGELOG olvidado |
| 3 | Cada `replaces[].pattern` de `.vampus.yml` casa ≥1 línea de su `file` | refactor que rompe el patrón |
| 4 | `current_version` no es menor que el mayor tag `vX.Y.Z` del repo | release sin bump manual |

La comparación de versiones es numérica por componente (`version_lt`), no lexicográfica: `0.9.10` es
mayor que `0.9.9`. Con `set -euo pipefail` y sin `eval`: los patrones se aplican con `grep -E` sobre
ficheros, nunca se ejecutan.

## Uso

```bash
scripts/check-version-sync.sh              # repo-root = directorio actual
scripts/check-version-sync.sh /ruta/repo  # raíz explícita
```

- **exit 0** — `✔ versión sincronizada: X.Y.Z (último tag vX.Y.Z)`.
- **exit 1** — lista cada problema con `fichero: valor esperado / valor real`.

La regla 4 necesita historia y tags: en CI el checkout usa `fetch-depth: 0` + `fetch-tags: true`. Si
no hay tags accesibles la regla se omite en silencio (no produce falsos positivos en clones shallow).

## Integración en CI/CD

| Sitio | Cuándo | Efecto |
|---|---|---|
| `.github/workflows/ci.yml` → job **Sincronía de versión** | cada PR y push a `develop`/`main` | bloquea el PR |
| `.github/workflows/release-prepare.yml` → paso previo al bump | `Prepare Release` | aborta antes de tocar `Cargo.toml`/tag |

## Ficheros implicados

- `scripts/check-version-sync.sh` — el guard.
- `scripts/tests/check-version-sync.test.sh` — 9 fixtures (repo sandbox en `mktemp`, sin tocar el árbol real).
- `.github/workflows/ci.yml`, `.github/workflows/release-prepare.yml` — invocación.
- `.vampus.yml`, `backend/Cargo.toml`, `CHANGELOG.md` — las tres fuentes de verdad.
- `docs/release-automation.md` — nota de sincronía de versión (procedimiento de arreglo).

## Cómo se prueba

```bash
bash scripts/tests/check-version-sync.test.sh   # 9/9
bash scripts/check-version-sync.sh             # estado real del repo
```

Cubre: deriva Cargo.toml/`.vampus.yml`, deriva CHANGELOG, patrón `replaces` roto, versión por
detrás del tag, ficheros ausentes/YAML ilegible y el camino feliz.

## Decisiones

- **Script bash y no job inline**: reutilizable en local (`just`/pre-push) y testeable con fixtures.
- **Fallar ruidosamente con fichero y valores**: el mensaje dice qué tocar, no solo que algo falla.
- **No bumpea nada**: el guard es de solo lectura; el bump sigue siendo del pipeline de release.
- **Regla 4 tolerante sin tags**: evita romper clones shallow o CI sin `fetch-tags`.

## Follow-ups

- Cruzar la rama con `.vampus.yml` en pre-push local (evita un ciclo de CI).
- Vigilar `actions/checkout` si se cambia `fetch-depth` en otros jobs.
