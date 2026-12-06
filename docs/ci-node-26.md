# ci-node-26

## Qué es

Puesta al día del toolchain de CI/release (issue
[#275](https://github.com/atareao/alloy/issues/275)):
1. **LTS vigente:** Node 26 «Lithium» es LTS desde 2026-10-28, superando a Node 24 (mantenimiento 2026-10-20).
2. **Node unificado en la LTS 26:** `Dockerfile`, `frontend/package.json` y `.github/workflows/ci.yml` usan Node 26 como fuente única de verdad.
3. **Guard de consistencia** en CI que impide volver a divergir.

## Ficheros implicados

- `.github/workflows/ci.yml` — steps *Check Node version consistency* y *Set up Node* (lockfile).
- `Dockerfile` — stage `frontend-builder` sobre `node:26-alpine`.
- `frontend/package.json` — `engines.node: "^26.14"` (fuente única de verdad).

## Cómo funciona

### Fuente única de verdad de la versión de Node
`frontend/package.json` declara `"engines": { "node": "^26.14" }`. El job `frontend` de `ci.yml` usa `node-version-file: frontend/package.json`, y `actions/setup-node` lee `engines.node`.

### Guard de consistencia
Un `FROM` de Docker **no puede** leer `package.json`, así que el tag del stage `frontend-builder` es una declaración aparte. El job `frontend` ejecuta un paso previo al setup de Node:

```bash
PKG_MAJOR=$(grep -oE '"node"[[:space:]]*:[[:space:]]*"\^?[0-9]+' frontend/package.json | grep -oE '[0-9]+$')
DOCKER_MAJOR=$(grep -oE '^FROM .*node:[0-9]+' Dockerfile | grep -oE '[0-9]+$')
[ "$PKG_MAJOR" = "$DOCKER_MAJOR" ] || exit 1
```

Si alguien sube el `Dockerfile` a `node:25-alpine` sin tocar `engines.node` (o al revés), el job falla con `::error::Node desalineado`.

### Versiones de actions
Se elige la **mayor mínima** con Node 26, no la última disponible, para minimizar cambios de comportamiento.

| Action | Antes | Ahora | Runtime |
|---|---|---|---|
| `actions/checkout` | v4 | **v5** | node26 |
| `actions/upload-artifact` | v4 | **v6** | node26 |
| `actions/download-artifact` | v4 | **v7** | node26 |
| `actions/setup-node` | v4 | **v5** | node26 |
| `pnpm/action-setup` | v4 | **v5** | node26 |
| `docker/login-action` | v3 | **v4** | node26 |
| `docker/build-push-action` | v6 | **v7** | node26 |
| `softprops/action-gh-release` | v2 | **v3** | composite |

Las actions **composite** se dejan como estaban.

## Configuración

Para cambiar de LTS en el futuro hay que tocar **dos** sitios (el guard lo exige):
1. `frontend/package.json` → `engines.node`.
2. `Dockerfile` → tag del stage `frontend-builder`.

## Cómo habilitar / desplegar

- Se aplica al mergear; no requiere despliegue.
- **Verificación en PR**: el job `frontend` de `ci.yml` valida las actions nuevas, la lectura de `engines.node` y el guard.
- **Verificación del pipeline de release**: `actionlint` + comprobación de que los refs existen (API de GitHub) + el siguiente release real.

## Decisiones

- **Mayor mínima con Node 26** (design D1): menos superficie de cambio en un pipeline sin cobertura de PR.
- **`engines.node` como fuente única** (D2): mismo principio que `packageManager` para pnpm; descartado `.nvmrc` por ser una cuarta ubicación.
- **Guard en CI** (D3/D4): convierte la alineación en algo verificable.
- **Composite intactas** (D5).

## Follow-ups

- `release.yml`/`release-prepare.yml` quedan sin ejercitar hasta el próximo release real.