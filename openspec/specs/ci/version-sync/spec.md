# ci/version-sync Specification

## Purpose
El release de Alloy declara su versión en tres sitios —`.vampus.yml`, `[package]` de
`backend/Cargo.toml` y la primera entrada de `CHANGELOG.md`— y la publica como tag `vX.Y.Z`.
Esta capability especifica el guard `scripts/check-version-sync.sh`, que corre en el PR y antes
del bump de release para detectar la deriva entre esos tres ficheros, un patrón `replaces` que
ya no casa con su fichero y una `current_version` por detrás del último tag publicado.

## Requirements

### Requirement: La versión de la app SHALL estar sincronizada en los tres ficheros que la declaran

`scripts/check-version-sync.sh` SHALL leer `current_version` de `.vampus.yml`, la `version` de la
sección `[package]` de `backend/Cargo.toml` y la primera entrada `## [X.Y.Z]` de `CHANGELOG.md`, y
SHALL fallar con exit 1 si los tres valores no son idénticos. El mensaje SHALL nombrar cada fichero
con el valor encontrado, de modo que el arreglo sea evidente sin abrir el script.

#### Scenario: Las tres fuentes coinciden

- **Given** un repo con `.vampus.yml:current_version: 0.35.1`
- **And** `backend/Cargo.toml` con `version = "0.35.1"` en `[package]`
- **And** `CHANGELOG.md` cuya primera entrada es `## [0.35.1] - 2026-12-06`
- **When** se ejecuta `scripts/check-version-sync.sh <repo>`
- **Then** termina con exit 0 y no imprime errores

#### Scenario: Cargo.toml va por delante de .vampus.yml (el fallo de 0.34.8)

- **Given** `.vampus.yml:current_version: 0.34.8`
- **And** `backend/Cargo.toml` con `version = "0.34.9"`
- **When** se ejecuta el guard
- **Then** termina con exit 1
- **And** el mensaje menciona `.vampus.yml` y `backend/Cargo.toml` con ambos valores

#### Scenario: El CHANGELOG ya anuncia otra versión

- **Given** `.vampus.yml` y `backend/Cargo.toml` en `0.35.1`
- **And** la primera entrada de `CHANGELOG.md` es `## [0.36.0]`
- **When** se ejecuta el guard
- **Then** termina con exit 1 y el mensaje nombra `CHANGELOG.md`

### Requirement: El guard SHALL verificar que los patrones de `replaces` siguen casando

Para cada entrada `replaces[]` de `.vampus.yml`, el guard SHALL comprobar que `file` existe y que
`pattern` (con `{{current_version}}` sustituido por la versión actual) casa al menos una línea del
fichero, interpretando el patrón como expresión regular POSIX.

#### Scenario: Patrón huérfano por un cambio de formato

- **Given** un `replaces` con `pattern: ^version\s*=\s*"{{current_version}}"$`
- **And** un `backend/Cargo.toml` que escribe `version = '0.35.1'` (comillas simples)
- **When** se ejecuta el guard
- **Then** termina con exit 1 y el mensaje indica que el patrón no casa en `backend/Cargo.toml`

#### Scenario: Fichero de un `replaces` desaparecido

- **Given** un `replaces` cuyo `file` no existe en el árbol de trabajo
- **When** se ejecuta el guard
- **Then** termina con exit 1 y el mensaje nombra el fichero ausente

### Requirement: La versión declarada SHALL NOT ir por detrás del último tag publicado

El guard SHALL comparar `current_version` con el mayor tag que case `vX.Y.Z` y sea alcanzable
desde `HEAD`, usando comparación semver numérica. Si `current_version` es **inferior**, SHALL
fallar con exit 1 indicando ambos valores y que la versión debe subirse antes de mergear. Si es
igual o superior, SHALL pasar: igualdad es el estado normal en `main` y `develop` tras un release.

#### Scenario: Versión por detrás de un tag existente

- **Given** `current_version: 0.34.8`
- **And** el tag `v0.34.9` alcanzable desde `HEAD`
- **When** se ejecuta el guard
- **Then** termina con exit 1
- **And** el mensaje dice que `0.34.8` está por detrás del tag `v0.34.9`

#### Scenario: Versión igual al último tag (post-release)

- **Given** `current_version: 0.35.1` y el tag `v0.35.1` en `HEAD`
- **When** se ejecuta el guard
- **Then** termina con exit 0

#### Scenario: Versión por delante de todos los tags (release pendiente)

- **Given** `current_version: 0.36.0` y el mayor tag `v0.35.1`
- **When** se ejecuta el guard
- **Then** termina con exit 0

### Requirement: CI SHALL ejecutar el guard en cada PR y push a develop y main

`.github/workflows/ci.yml` SHALL incluir un job que ejecute `scripts/check-version-sync.sh` con
historial completo y tags disponibles (`fetch-depth: 0`, `fetch-tags: true`), y SHALL hacerlo en
`pull_request` y `push` sobre `develop` y `main`, de modo que una deriva se detecte antes del merge.

#### Scenario: PR con la versión desincronizada

- **Given** un PR a `develop` cuyo diff deja `backend/Cargo.toml` por delante de `.vampus.yml`
- **When** corre CI
- **Then** el job del guard falla y el PR no es mergeable

### Requirement: El release SHALL abortar antes de taggear si el guard falla

`release-prepare.yml` SHALL ejecutar el guard **antes** del paso `vampus upgrade`, de modo que un
release nunca calcule bump ni cree tag sobre un estado de versión inconsistente.

#### Scenario: Guard en rojo durante el release

- **Given** un push a `main` donde `.vampus.yml` está por detrás del último tag
- **When** corre `release-prepare.yml`
- **Then** el job falla en el paso del guard
- **And** no se ejecuta `vampus upgrade` ni se crea ningún tag

### Requirement: El guard SHALL tener tests offline con fixtures

`scripts/tests/check-version-sync.test.sh` SHALL verificar el guard sobre fixtures creados en un
directorio temporal —incluye repos git con tags para la regla 4— sin red, sin daemon y sin escribir
en el repo real, y SHALL devolver exit distinto de cero si alguna aserción falla.

#### Scenario: Suite de fixtures en verde

- **Given** el repo sin modificar
- **When** se ejecuta `scripts/tests/check-version-sync.test.sh`
- **Then** recorre caso feliz y los seis escenarios de fallo del guard
- **And** termina con exit 0 sin haber tocado el árbol de trabajo
