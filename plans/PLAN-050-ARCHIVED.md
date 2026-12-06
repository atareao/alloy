# PLAN-050 — Icono maskable (512) para PWA/Android

**Issue:** #281
**Rama:** `feature/pwa-icons-maskable` (desde `develop`)
**OpenSpec change:** `openspec/changes/pwa-icons-maskable/` (delta sobre `frontend/brand-assets`)
**Estado:** completado — merge `b53e7c4` (#282) y change archivado como `2026-12-06-pwa-icons-maskable`

> `PLAN-047` sigue reservado por el handoff para la higiene de planes.

## Objetivo

Añadir `icon-512-maskable.png` para que Android tenga icono adaptativo, **sin tocar** `icon-512x512.png`
ni el 192 ni el de iOS.

## Por qué hacía falta

El manifest declara ambos iconos como `"any"`. Medido sobre el 512 actual: 78,6 % del lienzo opaco,
contenido hasta el borde y **36 % de los píxeles opacos fuera de la zona segura maskable** (radio
204,8 px), así que declararlo `maskable` haría que Android ampliase el icono ~1,25× y recortase ~20 %
por lado.

## Receta verificada

Lienzo 512×512 opaco con el color dominante del arte (`#EB4BF4`), arte actual escalado y centrado:

| escala | lado | radio máx. del contenido | píxeles fuera de la zona segura |
|---|---|---|---|
| 85 % | 435 px | 218,7 px | 14 361 ❌ |
| 80 % | 410 px | 205,6 px | 751 (antialias) ❌ |
| **79 %** | **404 px** | **202,5 px** | **0** ✅ |

Comando de referencia (Pillow, ejecutado desde `frontend/public/`):

```python
from PIL import Image
src = Image.open("icon-512x512.png").convert("RGBA")
BG = (235, 75, 244, 255)
side = round(512 * 0.79)          # 404
canvas = Image.new("RGBA", (512, 512), BG)
art = src.resize((side, side), Image.LANCZOS)
off = (512 - side) // 2
canvas.alpha_composite(art, (off, off))
canvas.save("icon-512-maskable.png")
```

Y la verificación: ningún píxel con alfa < 250 y radio máximo de los píxeles opacos que difieren del
fondo ≤ 204,8 px.

## Archivos

| Fichero | Acción |
|---|---|
| `frontend/public/icon-512-maskable.png` | nuevo |
| `frontend/public/manifest.json` | entrada `purpose: "maskable"` |
| `frontend/src/brand-assets.test.ts` | casos de maskable y de propósitos separados |
| `docs/reference.md` o `docs/brand-assets.md` | receta de regeneración |

`icon-512x512.png` **no se modifica**.

## Tareas (TDD)

### RED
1. Ampliar `brand-assets.test.ts`: el maskable debe existir entre los assets; el manifest debe tener
   una entrada 512 `"any"` y otra `"maskable"`, y fallar si aparece `purpose: "any maskable"`.
   Ejecutar y capturar el fallo (hoy no existe ni el fichero ni la entrada).

### GREEN
2. Generar `icon-512-maskable.png` con la receta.
3. Verificar geometría (alfa y radio ≤ 204,8 px).
4. `manifest.json`: dos entradas de 512 con propósitos separados.
5. `pnpm exec tsc -b`, `pnpm run test`, `pnpm run lint`, `pnpm run build` → 0.

### REFACTOR / docs
6. Documentar la receta y los umbrales.
7. `HANDOFF.md`: nota del cambio.

### Verificación final
8. CI verde (`test`, `frontend`, `docker-build`).
9. Commits gitmoji, PR a `develop`.
10. `openspec archive pwa-icons-maskable --yes` y comprobar limpieza del change dir.

## Riesgos

- **Efecto visual:** el arte se verá al 79 % dentro de la máscara; es lo normal en maskable. Los
  clientes que ignoren `maskable` siguen viendo el icono actual sin cambios.
- **PNG con alfa:** si el escalado deja bordes semitransparentes, se compone sobre el lienzo opaco
  (ya previsto); el criterio es 0 píxeles con alfa < 250.
- **Duplicación de arte:** el maskable ocupa ~150 kB. Asumible; si molesta, se puede optimizar con
  `oxipng`/`pngquant` sin cambiar geometría.

## Fuera de alcance

- Regenerar el arte original, tocar el 192 o `apple-touch-icon.png`.
- Maskable de 192.
- Comprobación geométrica automática en CI (requeriría decodificador PNG en el runner); el test de
  vitest cubre el cableado y la geometría se verifica con el comando documentado.
