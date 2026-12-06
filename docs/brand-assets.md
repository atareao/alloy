# Assets de marca (iconos y favicon)

## Qué es

El conjunto de iconos con el que Alloy se presenta fuera de la propia app: pestaña del navegador,
pantalla de inicio, instalación como PWA y tarjetas sociales. Vive entero en `frontend/public/` y se
sirve tal cual desde la raíz (`/`), sin pasar por el bundler.

| Fichero | Tamaño | Uso |
|---|---|---|
| `favicon.ico` | 16/32/48 | pestaña del navegador (`sizes="any"`) |
| `icon-192x192.png` | 192×192 | PWA, logo del header (`App.tsx`, renderizado a 28×28) |
| `icon-512x512.png` | 512×512 | PWA, login (`LoginScreen.tsx`), `og:image`, README |
| `icon-512-maskable.png` | 512×512 | icono adaptativo de Android |
| `apple-touch-icon.png` | 180×180 | pantalla de inicio de iOS |
| `manifest.json` | — | nombre, colores y declaración de iconos |

## Cómo funciona

`frontend/index.html` declara el favicon, los dos PNG y el `apple-touch-icon`, y enlaza el manifest.
`manifest.json` declara los iconos con propósitos **separados**:

```json
{ "src": "/icon-512x512.png",      "sizes": "512x512", "type": "image/png", "purpose": "any" },
{ "src": "/icon-512-maskable.png", "sizes": "512x512", "type": "image/png", "purpose": "maskable" }
```

- `any`: el icono se usa tal cual; el lanzador lo coloca en su contenedor con forma y fondo.
- `maskable`: el sistema recorta con la máscara que quiera (círculo, squircle, gota…) y solo
  garantiza visible el **círculo central del 80 %** del lienzo (radio 204,8 px en 512). El diseño
  debe ser *full-bleed* (fondo a sangre) y con el motivo dentro de esa zona.

`theme_color` del manifest y `<meta name="theme-color">` de `index.html` deben declarar el mismo
valor (`#0d1117`).

## Regenerar el icono maskable

El maskable se deriva de `icon-512x512.png`: lienzo opaco con el color dominante del arte a sangre y
el arte escalado y centrado. La escala **79 %** (lado 404 px) es el máximo que mantiene todo el
contenido dentro de la zona segura; a 80 % el antialias deja píxeles fuera y a 85 % se salen 14 361.

Desde `frontend/public/`, con Python 3 + Pillow:

```python
from PIL import Image

src = Image.open("icon-512x512.png").convert("RGBA")
BG = (235, 75, 244, 255)            # color dominante del arte (#EB4BF4)
side = round(512 * 0.79)            # 404
canvas = Image.new("RGBA", (512, 512), BG)
art = src.resize((side, side), Image.LANCZOS)
off = (512 - side) // 2
canvas.alpha_composite(art, (off, off))
canvas.save("icon-512-maskable.png")
```

Verificación (los tres criterios deben cumplirse):

1. 512×512.
2. Ningún píxel con alfa < 250.
3. Radio máximo, respecto al centro (255.5, 255.5), de los píxeles opacos cuyo color difiere del
   fondo (tolerancia 26 por canal) ≤ 204,8 px.

Resultado actual: 0 semitransparentes, radio máximo 202,5 px, 0 píxeles fuera de la zona segura.

## Decisiones

- **Propósitos separados, nunca `"any maskable"`**: una entrada combinada obliga a Android a recortar
  como maskable un arte pensado para verse entero. El test de `brand-assets` lo prohíbe.
- **Dos iconos de 512 en vez de uno**: `any` conserva el encuadre actual para quien no use máscaras;
  `maskable` da el icono adaptativo.
- **El 192 se queda en `any`**: Android toma el 512 para el icono de lanzador.
- **Sin check geométrico en CI**: exigiría un decodificador PNG con acceso a píxeles (o Pillow en el
  runner). El test de vitest cubre el cableado (fichero presente, propósitos, `sizes`) y la geometría
  se verifica con la receta de arriba al regenerar.

## Cómo habilitar / desplegar

Nada que habilitar: al ser estáticos de `frontend/public/`, el `pnpm run build` los copia a `dist/` y
la imagen Docker los sirve. Tras cambiar un icono, los clientes con PWA instalada pueden seguir
viendo el anterior hasta reinstalar (sin service worker propio, el impacto es el cache HTTP normal).

## Follow-ups

- Generar un maskable de 192 si algún fabricante lo empieza a preferir sobre el 512.
- Optimizar el maskable con `oxipng`/`pngquant` (~150 kB) si molesta en el build.
- `og:image` sigue siendo el 512 `any`; si se quiere una tarjeta social específica, añadir
  `og:image` propio con el arte centrado.
