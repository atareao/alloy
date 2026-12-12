# security/dependency-hygiene Specification

## Purpose
Garantizar que los lockfiles de Alloy (`frontend/pnpm-lock.yaml`, `backend/Cargo.lock`) no
fijen dependencias con vulnerabilidades conocidas que ya tengan versión parcheada publicada, y
que el frontend use un único gestor de paquetes (pnpm), sin alterar el comportamiento de la
aplicación.

## Requirements

### Requirement: Sin regresión funcional

La actualización de dependencias del backend MUST NOT introducir cambios de comportamiento observables fuera de los descritos en `auth/session`. La suite de tests y el build MUST seguir en verde.

La verificación de este requirement se limita a los tests que no dependen de infraestructura: los tests de integración de `containers` que exigen un daemon Docker con los contenedores `alloy`/`oxinbox` en ejecución quedan fuera de su alcance.

#### Scenario: Backend en verde

- **Given** `backend/Cargo.lock` actualizado con `jsonwebtoken` 12 y `rsa` 0.10
- **When** se ejecuta `cargo test` y `cargo clippy -- -D warnings` en `backend/`
- **Then** compila sin warnings
- **And** la suite de tests unitarios pasa

#### Scenario: Frontend en verde

- **Given** `frontend/pnpm-lock.yaml` como único lockfile del frontend
- **When** se ejecuta `pnpm exec tsc -b`, `pnpm run test` y `pnpm run build` en `frontend/`
- **Then** type-check, tests y build pasan sin errores

#### Scenario: Build Docker consistente

- **Given** `frontend/package-lock.json` eliminado
- **When** el stage `frontend-builder` ejecuta `pnpm install --frozen-lockfile` y `pnpm run build`
- **Then** el build completa sin error de lockfile desincronizado
- **And** el contexto de build no declara la exclusión de ningún fichero inexistente

### Requirement: Lockfiles pnpm sin vulnerabilidades parcheables

Los lockfiles del proyecto (`frontend/pnpm-lock.yaml`, `backend/Cargo.lock`) MUST NOT fijar dependencias con advisory abierto de severidad `low`, `medium` o `high` cuando exista una versión parcheada dentro de un rango permitido por las dependencias que las introducen. El frontend MUST tener exactamente un lockfile, `frontend/pnpm-lock.yaml`. En particular:

- `undici` MUST ser `>= 7.30.1` (introducida por `jsdom`).
- `vite` MUST ser `>= 8.1.6` (devDependency directa).
- `@vitest/mocker` MUST ser `>= 4.1.12` (introducida por `vitest`).
- `postcss` MUST ser `>= 8.5.23` (introducida por `vite`).
- `source-map-js` MUST ser `>= 1.2.2` (introducida por `postcss`/`css-tree`).
- `rustls` MUST ser `>= 0.23.46` (introducida por `bollard`/`reqwest`).
- `jsonwebtoken` MUST ser `>= 12.0.0` (dependencia directa del backend).
- `rsa` MUST ser `>= 0.10.0` (introducida por `jsonwebtoken`; advisory Dependabot #79).

#### Scenario: Auditoría pnpm limpia

- **Given** `frontend/pnpm-lock.yaml` como único lockfile del frontend
- **When** se ejecuta `pnpm audit` en `frontend/`
- **Then** el reporte no muestra vulnerabilidades abiertas
- **And** las versiones fijadas cumplen los mínimos anteriores

#### Scenario: Aviso Dependabot resuelto

- **Given** el estado tras el cambio
- **When** se consulta `gh api repos/atareao/alloy/dependabot/alerts`
- **Then** no quedan alertas en estado `open` para los paquetes listados
- **And** la alerta #79 (`rsa`) está cerrada

#### Scenario: Dependabot sigue versionando el frontend

- **Given** `frontend/package-lock.json` eliminado y `frontend/pnpm-lock.yaml` presente
- **When** Dependabot analiza el ecosistema `npm` de `/frontend`
- **Then** sigue detectando las dependencias declaradas en `frontend/package.json`
- **And** los avisos se resuelven contra `frontend/pnpm-lock.yaml`

#### Scenario: Backend sin rsa vulnerable

- **Given** `backend/Cargo.lock` tras el cambio
- **When** se ejecuta `cargo tree -i rsa`
- **Then** la versión de `rsa` es `>= 0.10.0`
- **And** el árbol ya no contiene `rsa` 0.9.x

### Requirement: Gestor de paquetes único en el frontend

El proyecto MUST usar pnpm como único gestor de paquetes del frontend. `frontend/` MUST
contener exactamente un lockfile (`pnpm-lock.yaml`) y MUST NOT contener `package-lock.json`
ni `yarn.lock`. `frontend/package.json` MUST declarar el campo `packageManager` con la misma
versión mayor que la que fija el stage `frontend-builder` del `Dockerfile`, de modo que el
entorno local y el de build no puedan divergir.

#### Scenario: Repositorio sin lockfile npm

- **Given** el árbol de trabajo en `frontend/`
- **When** se listan los lockfiles
- **Then** existe `pnpm-lock.yaml`
- **And** no existe `package-lock.json`

#### Scenario: Instalación reproducible

- **Given** `frontend/pnpm-lock.yaml` sincronizado con `frontend/package.json`
- **When** se ejecuta `pnpm install --frozen-lockfile`
- **Then** la instalación completa sin error
- **And** el lockfile no se modifica

#### Scenario: Versión de gestor coherente

- **Given** el campo `packageManager` de `frontend/package.json`
- **When** se compara con el pin de pnpm del stage `frontend-builder` del `Dockerfile`
- **Then** la versión mayor coincide
- **And** el lockfile es aceptado por esa versión con `--frozen-lockfile`

### Requirement: `serde_json` MUST estar parcheado frente a RUSTSEC-2026-0650

`backend/Cargo.lock` MUST resolver `serde_json >= 1.0.157`, versión que corrige
RUSTSEC-2026-0659, RUSTSEC-2026-0649 y RUSTSEC-2026-0650 (desborde de pila al
parsear `Value` de entrada no confiable). La suite de tests y el build MUST
seguir en verde, sin cambios de comportamiento observables.

#### Scenario: Lockfile con serde_json parcheado

- **GIVEN** `backend/Cargo.lock`
- **WHEN** se inspecciona la versión resuelta de `serde_json`
- **THEN** es `>= 1.0.157`

#### Scenario: Auditoría sin las RUSTSEC de serde_json

- **GIVEN** el estado tras el cambio
- **WHEN** se ejecuta `cargo audit` en `backend/`
- **THEN** no reporta RUSTSEC-2026-0659, RUSTSEC-2026-0649 ni RUSTSEC-2026-0650

#### Scenario: Sin regresión funcional

- **GIVEN** el lockfile actualizado
- **WHEN** se ejecuta `cargo test`, `cargo clippy -- -D warnings` y
  `cargo fmt -- --check`
- **THEN** todo pasa sin errores ni warnings

### Requirement: El lockfile MUST NOT fijar versiones yanked

`backend/Cargo.lock` MUST NOT resolver versiones retiradas (yanked) de sus
dependencias cuando exista una versión publicada no retirada dentro del rango
permitido. En particular, `serde` MUST ser `>= 1.0.230` y `ecdsa` MUST ser
`>= 0.17.1`. La suite de tests y el build MUST seguir en verde.

#### Scenario: serde no yanked

- **GIVEN** `backend/Cargo.lock`
- **WHEN** se inspecciona la versión resuelta de `serde`
- **THEN** es `>= 1.0.230` (1.0.229 está yanked)

#### Scenario: ecdsa no yanked

- **GIVEN** `backend/Cargo.lock`
- **WHEN** se inspecciona la versión resuelta de `ecdsa`
- **THEN** es `>= 0.17.1` (0.17.0 está yanked)

#### Scenario: audit sin warnings de yanked

- **GIVEN** el lockfile actualizado
- **WHEN** se ejecuta `cargo audit` en `backend/`
- **THEN** no reporta `serde`, `serde_core`, `serde_derive` ni `ecdsa` como yanked
