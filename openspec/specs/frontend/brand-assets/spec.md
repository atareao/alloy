# frontend/brand-assets Specification

## Purpose
TBD - created by archiving change pwa-icons. Update Purpose after archive.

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
