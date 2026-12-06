# Tasks — pwa-icons

## RED

- [x] Escribir el test de regresión (manifest + App + LoginScreen → assets existentes en
      `frontend/public/` vía `import.meta.glob`), comprobar que pasa hoy y que **falla** en cuanto se
      borra `icon-48x48.png` (referenciado por `App.tsx`), antes de reapuntar.

## GREEN

- [x] Renombrar `android-chrome-192x192.png` → `icon-192x192.png` y
      `android-chrome-512x512.png` → `icon-512x512.png`; conservar `favicon.ico` y
      `apple-touch-icon.png`; borrar `icon-48x48.png`, `icon-512x512.jpg`, `icon-1000x1000.png`.
- [x] `frontend/public/manifest.json`: `src` a `/icon-192x192.png` y `/icon-512x512.png`.
- [x] `frontend/index.html`: `favicon.ico` (`sizes="any"`), `icon-192x192.png`, `icon-512x512.png`,
      `apple-touch-icon` → `/apple-touch-icon.png` (`sizes="180x180"`), `og:image` →
      `/icon-512x512.png`, `meta theme-color` → `#0d1117`.
- [x] `frontend/src/App.tsx`: logo del header → `/icon-192x192.png` (28×28 renderizado).
- [x] Test de regresión en verde.
- [x] `pnpm exec tsc -b`, `pnpm run test`, `pnpm run lint`, `pnpm run build` → 0.
- [x] `rg` sin referencias a `icon-48x48`, `icon-512x512.jpg`, `icon-1000x1000` ni `android-chrome-`.

## REFACTOR / docs

- [x] `docs/reference.md`: imagen del login → `icon-512x512.png`.
- [x] `HANDOFF.md`: nota de la tarea.

## Verificación final

- [x] CI verde (`test`, `frontend`, `docker-build`).
- [x] Commits gitmoji, PR a `develop`.
- [x] `openspec archive pwa-icons --yes` y comprobar limpieza del change dir.
