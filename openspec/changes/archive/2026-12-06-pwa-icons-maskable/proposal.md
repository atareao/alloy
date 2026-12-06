# Proposal: pwa-icons-maskable

**Issue:** #281 — feat(brand): añadir icono maskable (512) sin tocar el icono actual
**Fecha:** 2026-12-06
**Estado:** propuesto (pendiente de aprobación)

## Why

`frontend/public/manifest.json` declara los dos iconos con `purpose: "any"`. Es lo correcto para el
arte actual —medido: el 36 % de los píxeles opacos del 512 cae fuera de la zona segura maskable
(radio 204,8 px) y el contenido llega a los bordes—, pero deja a Android sin icono adaptativo: el
lanzador mete el icono en su contenedor con fondo y el resultado se ve pequeño y con relleno.

Declarar `maskable` sobre el arte actual no es una opción: obligaría al sistema a ampliarlo ~1,25× y
recortaría ~20 % por lado.

## What Changes

1. **Nuevo asset** `frontend/public/icon-512-maskable.png`: 512×512, **100 % opaco**, fondo
   `#EB4BF4` (color dominante del arte) a sangre, con el arte actual escalado al **79 %** (lado
   404 px) y centrado. `icon-512x512.png` no se toca.
2. **Manifest**: dos entradas de 512 — `"any"` (`/icon-512x512.png`) y `"maskable"`
   (`/icon-512-maskable.png`). Los 192 se quedan como están.
3. **Test** de `frontend/src/brand-assets.test.ts`: el maskable existe entre los assets y el manifest
   lo declara con `purpose: "maskable"` y `sizes: "512x512"`.

## Verificación geométrica (hecha antes de proponer)

Escalas probadas con Pillow sobre el 512 actual, midiendo el radio máximo del contenido no-fondo
sobre el nuevo lienzo opaco:

| escala | lado | radio máx. | píxeles fuera de la zona segura (204,8 px) |
|---|---|---|---|
| 85 % | 435 px | 218,7 px | 14 361 ❌ |
| 80 % | 410 px | 205,6 px | 751 (antialias) ❌ |
| **79 %** | **404 px** | **202,5 px** | **0** ✅ |

## Impact

- **Specs afectados:** `frontend/brand-assets` (requirements añadidos/modificados sobre maskable).
- **Ficheros:** `frontend/public/icon-512-maskable.png` (nuevo), `frontend/public/manifest.json`,
  `frontend/src/brand-assets.test.ts`, `docs/` (nota de regeneración).
- **Riesgo:** bajo y contenido al frontend estático. El icono `any` no cambia, así que un cliente que
  ignore `maskable` ve exactamente lo mismo que hoy.
- **Efecto visual esperado:** en Android el icono adaptativo se verá con el arte reducido al 79 %
  dentro de la máscara; es el comportamiento normal de un maskable (la zona segura es el 80 %).

## Out of Scope

- Regenerar el arte, tocar `icon-192x192.png` o `apple-touch-icon.png`.
- Añadir un maskable de 192 (Android usa el de 512 para el icono de lanzador).
- Automatizar la comprobación geométrica en CI: requeriría un decodificador PNG con acceso a píxeles
  o Pillow en el runner; el test de vitest cubre el cableado y la geometría se verifica con el
  comando documentado.
