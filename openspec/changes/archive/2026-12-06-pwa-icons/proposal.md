# Proposal: pwa-icons

**Issue:** #278 — feat(brand): adoptar el nuevo set de iconos y favicon como identidad por defecto
**Fecha:** 2026-12-06
**Estado:** propuesto (pendiente de aprobación)

## Why

En `frontend/public/` hay un set de iconos nuevo (favicon, apple-touch-icon 180×180,
android-chrome 192/512) y un `manifest.json` reescrito, pero el cambio está a medias: `index.html`
sigue apuntando a los cinco assets viejos, `App.tsx:465` usa `/icon-48x48.png` y el manifest ya
referencia `/android-chrome-*`. Cinco de esos assets viejos están borrados en el árbol, así que **el
logo del header y el del login quedan rotos** (imágenes 404) si esto se despliega tal cual.

No hay ninguna comprobación en CI que detecte una referencia a un asset público inexistente: `vite
build` copia `public/` sin validar las rutas del HTML ni de los componentes.

## What Changes

1. **Set nuevo como identidad por defecto, con nombres convencionales:**
   `android-chrome-192x192.png` → `icon-192x192.png`, `android-chrome-512x512.png` →
   `icon-512x512.png`; se conservan `favicon.ico` y `apple-touch-icon.png` (180×180); se eliminan
   `icon-48x48.png`, `icon-512x512.jpg` e `icon-1000x1000.png`.
2. **`frontend/index.html`**: `favicon.ico` (`sizes="any"`), `icon-192x192.png` e `icon-512x512.png`
   como `rel="icon"`, `apple-touch-icon` → `/apple-touch-icon.png` (180×180), `og:image` →
   `/icon-512x512.png` (mismo nombre, contenido nuevo) y `meta theme-color` → `#0d1117`, coherente
   con el `theme_color` del manifest.
3. **`frontend/src/App.tsx`**: el logo del header pasa de `/icon-48x48.png` a `/icon-192x192.png`
   (se mantiene el tamaño renderizado de 28×28).
4. **`frontend/public/manifest.json`**: `src` de los dos iconos a los nombres convencionales; se
   mantiene el resto de lo reescrito (`name`, `description`, `scope`, `orientation`, colores).
5. **`docs/reference.md`**: la imagen del login ya no es `icon-512x512.jpg`.
6. **Test de regresión** en `frontend/src/`: todo icono referenciado desde `manifest.json`, `App.tsx`
   y `LoginScreen.tsx` debe existir entre los assets de `frontend/public/`.

## Impact

- **Specs afectados:** `frontend/brand-assets` (nueva capability).
- **Ficheros:** `frontend/public/` (5 borrados, 4 altas/renombrados), `frontend/index.html`,
  `frontend/src/App.tsx`, `frontend/public/manifest.json`, `docs/reference.md`, un test nuevo.
- **Riesgo:** bajo y contenido al frontend estático; el único riesgo real es dejar una referencia
  colgando, que es justo lo que cubre el test nuevo.
- **Sin cambios de backend**, de layout ni de la identidad visual más allá del set de iconos.

## Out of Scope

- Regenerar un 48×48 a partir del arte nuevo: el header usa el 192 escalado a 28×28.
- `purpose: "maskable"` en el manifest (requiere arte con zona segura verificada).
- Cambiar el logo grande del login (solo se reapunta al mismo nombre).
