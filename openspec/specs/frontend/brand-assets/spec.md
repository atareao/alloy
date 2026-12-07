# frontend/brand-assets Specification

## Purpose
Fija el set de assets de marca del frontend —iconos PWA (incluido el maskable de 512), favicon y apple-touch-icon— y la coherencia entre los ficheros de `frontend/public/`, el HTML y el manifest. Existe para que cada referencia a un icono resuelva a un asset existente con las dimensiones y los propósitos declarados, y para que un asset huérfano o mal dimensionado no pase desapercibido.

## Requirements

### Requirement: Los iconos y el favicon SHALL usar el set por defecto

`frontend/public/` MUST contener exactamente estos assets de marca: `icon-192x192.png` (192×192),
`icon-512x512.png` (512×512), `apple-touch-icon.png` (180×180) y `favicon.ico`. MUST NOT contener
`icon-48x48.png`, `icon-512x512.jpg` ni `icon-1000x1000.png`.

#### Scenario: Assets de marca presentes y dimensiones correctas

- **GIVEN** `frontend/public/`
- **WHEN** se inspeccionan los assets de marca
- **THEN** existen `icon-192x192.png`, `icon-512x512.png`, `apple-touch-icon.png` y `favicon.ico`
- **AND** las dimensiones reales coinciden con las declaradas (192, 512 y 180)
- **AND** no existen `icon-48x48.png`, `icon-512x512.jpg` ni `icon-1000x1000.png`

### Requirement: Toda referencia a un icono SHALL resolver a un asset existente

Las referencias a iconos en `frontend/index.html`, `frontend/public/manifest.json`,
`frontend/src/App.tsx` y `frontend/src/components/LoginScreen.tsx` MUST apuntar a un fichero
existente en `frontend/public/`, y el `sizes` declarado en el manifest MUST coincidir con las
dimensiones reales del fichero.

#### Scenario: Referencias resueltas

- **GIVEN** el manifest, el HTML y los componentes
- **WHEN** se recogen todas las rutas de iconos declaradas
- **THEN** cada una corresponde a un fichero de `frontend/public/`
- **AND** el test de regresión de `frontend/src/` termina con éxito

#### Scenario: Un icono borrado sin reapuntar rompe el test

- **GIVEN** un componente que referencia `/icon-48x48.png` cuando ese fichero ya no existe
- **WHEN** se ejecuta la suite de vitest
- **THEN** el test de regresión falla señalando la ruta huérfana

### Requirement: La identidad SHALL ser coherente entre HTML y manifest

El `theme_color` del manifest y el `meta name="theme-color"` de `frontend/index.html` MUST declarar el
mismo valor.

#### Scenario: Colores alineados

- **GIVEN** `frontend/public/manifest.json` y `frontend/index.html`
- **WHEN** se comparan sus colores de tema
- **THEN** ambos son `#0d1117`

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
