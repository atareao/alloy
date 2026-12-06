# PLAN-049 — Nuevo set de iconos y favicon como identidad por defecto

**Issue:** #278
**Rama:** `feature/pwa-icons` (desde `develop`, con #277 mergeado)
**OpenSpec change:** `openspec/changes/pwa-icons/` (nueva capability `frontend/brand-assets`)
**Estado:** completado — merge `19167c8` (#279) y change archivado como `2026-12-06-pwa-icons`

> Numeración: `PLAN-047` está reservado por el handoff para la higiene de planes (mover el `PLAN.md`
> de la raíz a `plans/PLAN-047-ARCHIVED.md`), por eso este plan usa `049`.

## Objetivo

Convertir el set de iconos nuevo de `frontend/public/` en la identidad por defecto de la app —incluido
el favicon— sin dejar ninguna referencia a un asset borrado.

## Estado de partida (verificado)

En el árbol hay un cambio a medias, hecho por el usuario:

- Añadidos: `favicon.ico` (16/32/48), `apple-touch-icon.png` (180×180),
  `android-chrome-192x192.png` (192×192), `android-chrome-512x512.png` (512×512).
- Borrados: `icon-48x48.png`, `icon-192x192.png`, `icon-512x512.png`, `icon-512x512.jpg`,
  `icon-1000x1000.png`.
- `manifest.json` reescrito: `name`/`description` nuevos, `scope`, `orientation`, `theme_color` y
  `background_color` a `#0d1117`, iconos a `/android-chrome-*`.

Referencias que hoy quedan colgando:

| Fichero | Referencia | Estado |
|---|---|---|
| `frontend/index.html` (4 líneas) | `/icon-48x48.png`, `/icon-192x192.png`, `/icon-512x512.png` | **roto** |
| `frontend/src/App.tsx:465` | `/icon-48x48.png` (28×28) | **roto** |
| `frontend/src/components/LoginScreen.tsx:18` | `/icon-512x512.png` (512×512) | **roto** |
| `README.md:2` | `./frontend/public/icon-512x512.png` | **roto** |
| `docs/reference.md:26` | `icon-512x512.jpg` | desactualizado |

`vite build` no valida estas rutas: copia `public/` tal cual, así que el fallo solo se vería en el
navegador (404).

## Decisiones

1. **Nombres convencionales en vez de `android-chrome-*`**: se renombra el arte nuevo a
   `icon-192x192.png` y `icon-512x512.png`. Así `README.md`, `LoginScreen.tsx` y el `og:image` siguen
   funcionando sin tocarlos, y el diff se lee como «iconos reemplazados en su sitio».
2. **Se conserva `favicon.ico` y `apple-touch-icon.png`** con sus nombres estándar.
3. **Se elimina `icon-48x48.png`**: el header lo renderiza a 28×28 y el 192 escalado da más nitidez en
   pantallas HiDPI.
4. **`theme-color` alineado a `#0d1117`** en `index.html` para no contradecir el manifest.
5. **Test de regresión sin `node:fs`**: `frontend/tsconfig.app.json` declara `types: ["vite/client"]`
   a propósito (ver `docs/frontend-test-isolation.md`), así que se enumeran los assets con
   `import.meta.glob("/public/*", { eager: true })` y el manifest se importa como JSON.

## Tareas (TDD)

### RED
1. Test de regresión nuevo en `frontend/src/`: recoge rutas de iconos de `manifest.json`, de
   `App.tsx` y de `LoginScreen.tsx` (render o constante) y comprueba que existen entre los assets de
   `public/`. Debe pasar hoy y **fallar** justo después de borrar `icon-48x48.png` y antes de
   reapuntar `App.tsx`.

### GREEN
2. `git mv` del arte nuevo a los nombres convencionales; borrar los restos viejos.
3. `manifest.json`: `src` → `/icon-192x192.png`, `/icon-512x512.png`.
4. `index.html`: favicon, iconos 192/512, apple-touch-icon 180, `og:image`, `theme-color`.
5. `App.tsx`: logo → `/icon-192x192.png`.
6. Test de regresión en verde.
7. `pnpm exec tsc -b`, `pnpm run test`, `pnpm run lint`, `pnpm run build` → 0.
8. `rg` sin `icon-48x48`, `icon-512x512.jpg`, `icon-1000x1000`, `android-chrome-` en código/docs.

### REFACTOR / docs
9. `docs/reference.md`: imagen del login → `icon-512x512.png`.
10. `HANDOFF.md`: anotar la tarea y retirar la nota de «cambios ajenos en `frontend/public/`» una vez
    commiteados.

### Verificación final
11. CI verde (`test`, `frontend`, `docker-build`).
12. Commits gitmoji (`✨ feat(brand): …`, `📝 docs(brand): …`), PR a `develop`.
13. `openspec archive pwa-icons --yes` y comprobar que `openspec/changes/pwa-icons/` desaparece.

## Riesgos

- **Cache de navegador/PWA**: iconos homónimos con contenido nuevo. Los clientes con service worker
  pueden mantener el icono viejo hasta reinstalar; no hay SW propio, así que el impacto es el cache
  HTTP normal.
- **`og:image`**: sigue siendo `/icon-512x512.png`; si el crawler cacheó la versión anterior, la
  miniatura tardará en refrescar.
- **`apple-touch-icon` 180×180**: es el tamaño recomendado por iOS; no requiere 192.
- El test de regresión depende de `import.meta.glob`, que vitest transforma igual que vite; si en el
  futuro se cambia el pipeline, el test es lo primero que hay que revisar.

## Fuera de alcance

- Generar un 48×48 nuevo, `purpose: "maskable"`, rediseño de marca o cambios de layout.
- El logo grande del login (solo se reapunta el `src`).
