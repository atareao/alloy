# frontend/deps Specification — delta

## MODIFIED Requirements

### Requirement: Las dependencias del frontend SHALL actualizarse a parches/menores

`frontend/package.json` y `frontend/pnpm-lock.yaml` MUST quedar con las versiones indicadas en el proposal. Este change SÍ sube de major: `vitest` a la serie 5, `jsdom` a la 31, `typescript` a la 7.0 y `@testing-library/jest-dom` a la 8.

#### Scenario: Actualización dentro de rango

- **GIVEN** `frontend/package.json`
- **WHEN** se revisan las dependencias
- **THEN** `vitest` es `^5.1.1`, `jsdom` es `^31.0.1`, `typescript` es `~7.0.2`, `@testing-library/jest-dom` es `^8.0.0`
- **AND** `@types/node` sigue en la serie 26

### Requirement: Los majors del frontend SHALL actualizarse

`frontend/package.json` MUST declarar `vitest` en la serie 5, `jsdom` en la 31, `typescript` en la 7 y `@testing-library/jest-dom` en la 8. MUST declarar `@testing-library/dom` como devDependency. `@types/node` MUST permanecer en la serie 26.

#### Scenario: Versiones objetivo

- **GIVEN** `frontend/package.json`
- **WHEN** se revisan las dependencias
- **THEN** `vitest` es `^5.1.1`, `jsdom` es `^31.0.1`, `typescript` es `~7.0.2`, `@testing-library/jest-dom` es `^8.0.0`
- **AND** `@testing-library/dom` figura en devDependencies
- **AND** `@types/node` sigue en la serie 26

### Requirement: La alineación de Node SHALL mantenerse

`engines.node` MUST exigir al menos la versión 26.14 y MUST seguir siendo coherente con el major 26 del Dockerfile. El major declarado MUST ser el de la LTS vigente según el calendario oficial de Node.

#### Scenario: Node alineado

- **GIVEN** `frontend/package.json` y el `Dockerfile`
- **WHEN** se comparan los majors de Node
- **THEN** ambos son 26

#### Scenario: Node 26 es la LTS vigente

- **GIVEN** el calendario de releases de Node (`nodejs/Release`)
- **WHEN** se revisa la línea 26 «Lithium»
- **THEN** figura como LTS desde 2026-10-28 con soporte hasta 2029-04-30

## ADDED Requirements

### Requirement: El toolchain SHALL declarar `@types/node` en la serie del runtime

`frontend/package.json` MUST declarar `@types/node` en la misma serie mayor que `engines.node`, y el
lockfile MUST resolver una versión de esa serie.

#### Scenario: Tipos y runtime en la misma serie

- **GIVEN** `frontend/package.json` con `engines.node: ^26.14`
- **WHEN** se resuelve `@types/node` en `frontend/pnpm-lock.yaml`
- **THEN** la versión resuelta es `26.x`
