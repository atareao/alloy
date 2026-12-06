# frontend/brand-assets Specification — delta

## ADDED Requirements

### Requirement: SHALL existir un icono maskable de 512

`frontend/public/icon-512-maskable.png` MUST existir, medir 512×512 y ser **totalmente opaco** (ningún
píxel con alfa menor que 250). Su contenido no-fondo MUST caber dentro del círculo central de radio
204,8 px (el 80 % del lienzo), que es la zona segura de las máscaras de Android. El fichero
`frontend/public/icon-512x512.png` MUST permanecer inalterado.

#### Scenario: El maskable respeta la zona segura

- **GIVEN** `frontend/public/icon-512-maskable.png`
- **WHEN** se calcula el radio máximo de los píxeles opacos cuyo color difiere del fondo `#EB4BF4`
- **THEN** ese radio es menor o igual a 204,8 px
- **AND** no hay ningún píxel con alfa menor que 250

#### Scenario: El icono `any` no se toca

- **GIVEN** `frontend/public/icon-512x512.png`
- **WHEN** se compara con la versión anterior del cambio `pwa-icons`
- **THEN** el fichero es idéntico

### Requirement: El manifest SHALL declarar ambos propósitos

`frontend/public/manifest.json` MUST declarar dos entradas de 512×512: una con `purpose: "any"`
apuntando a `/icon-512x512.png` y otra con `purpose: "maskable"` apuntando a
`/icon-512-maskable.png`. MUST NOT declarar un único icono con `purpose: "any maskable"`.

#### Scenario: Propósitos separados

- **GIVEN** el array `icons` del manifest
- **WHEN** se filtran las entradas de 512×512
- **THEN** hay exactamente una con `purpose: "any"` y otra con `purpose: "maskable"`
- **AND** cada una apunta a un fichero existente en `frontend/public/`

#### Scenario: Un solo icono con propósito combinado es un fallo

- **GIVEN** un manifest con una entrada `purpose: "any maskable"`
- **WHEN** se ejecuta el test de `brand-assets`
- **THEN** el test falla indicando que los propósitos deben ir separados

### Requirement: El test SHALL cubrir el cableado del icono maskable

`frontend/src/brand-assets.test.ts` MUST comprobar que el maskable existe entre los assets públicos y
que el manifest lo declara con `purpose: "maskable"`.

#### Scenario: Cableado verificado

- **GIVEN** la suite de vitest del frontend
- **WHEN** se ejecuta `pnpm run test`
- **THEN** el test del maskable pasa
- **AND** si se borra el fichero o se cambia el `purpose`, el test falla
