# Tasks — pwa-icons-maskable

## RED

- [x] Ampliar `frontend/src/brand-assets.test.ts`: (a) `icon-512-maskable.png` debe estar entre los
      assets; (b) el manifest debe tener exactamente una entrada 512 `purpose: "any"` y otra
      `purpose: "maskable"`, y fallar si aparece `purpose: "any maskable"`. Comprobar que **falla**
      hoy (no existe el fichero ni la entrada).

## GREEN

- [x] Generar `frontend/public/icon-512-maskable.png` con el comando documentado (Pillow): lienzo
      512×512 opaco `#EB4BF4`, arte escalado al 79 % (lado 404) centrado.
- [x] Verificar geometría: radio máx. del contenido ≤ 204,8 px y 0 píxeles con alfa < 250.
- [x] `frontend/public/manifest.json`: entrada `maskable` para `/icon-512-maskable.png`; la de
      `/icon-512x512.png` se queda en `"any"`.
- [x] Test de `brand-assets` en verde.
- [x] `pnpm exec tsc -b`, `pnpm run test`, `pnpm run lint`, `pnpm run build` → 0.

## REFACTOR / docs

- [x] `docs/ci-node-26.md`… no aplica: añadir la receta de regeneración del maskable en
      `docs/brand-assets.md` (nuevo) o en `docs/reference.md`, con el comando exacto y los umbrales.
- [x] `HANDOFF.md`: nota del cambio.

## Verificación final

- [x] CI verde (`test`, `frontend`, `docker-build`).
- [x] Commits gitmoji, PR a `develop`.
- [x] `openspec archive pwa-icons-maskable --yes` y comprobar limpieza del change dir.
