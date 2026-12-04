# Proposal: compose-configs-diagnostic

**Fecha:** 2026-12-04
**Estado:** propuesto (pendiente de aprobación)
**Modifica:** capability `updates/compose-inline-configs`
**Issue:** [#232 — diagnóstico engañoso al resolver el compose de un stack](https://github.com/atareao/alloy/issues/232)
**Relacionado:** #229 / PR #231 (resolución por labels), #222 (configs inline)

## Why

Desde #229, alloy resuelve el compose de cada stack a partir de los labels del
contenedor. El fallo de **configuración** de ese modelo, sin embargo, se reporta
con un mensaje que induce a la acción equivocada.

Caso real (co1, 2026-12-04): el compose de alloy **no montaba ningún root de
stacks**. Ningún contenedor de compose resolvía y el error decía «Redeploya el
stack para reescribir sus labels de compose». Redeployar **no arregla** un
montaje ausente: el label es correcto — lo que falta es el acceso al fichero.
Y en co1 los labels `/opt/stacks/<project>` **no** son obsoletos: son el path
interno de Dockge (`./stacks:/opt/stacks`), que en el host es
`/home/lorenzo/docker/dockge/stacks/<project>`.

Consecuencias:

- El operador aplica la acción equivocada (redeploy) y el problema persiste.
- Sin aviso al arrancar, la mala configuración es invisible hasta que falla una
  recreación con `configs:` inline, con riesgo de crash-loop (ver #222).

## What Changes

1. **Clasificar la causa** en `resolve_stack_compose`:
   - `DirectoryMissing` — el directorio del label no existe **dentro del
     contenedor** (puede ser un label obsoleto **o** la falta del montaje
     read-only; el mensaje SHALL presentar ambas causas).
   - `NoComposeFile` — el directorio existe pero no contiene un compose
     reconocible (se listan los nombres probados).
   - `NoParent` — la entrada de `config_files` no tiene directorio padre
     utilizable.
2. **Mensaje accionable**: el `Display` de `StackNotResolved` incluye la causa,
   los paths probados y, **sólo** cuando la causa es `DirectoryMissing`, la pista
   de montaje con dos comprobaciones concretas (mounts del contenedor y
   existencia del fichero desde dentro). La sugerencia de redeploy se mantiene,
   pero deja de ser la única acción y deja de aparecer cuando no aplica.
3. **Diagnóstico al arranque** (una sola vez, `WARN`): contar los contenedores en
   marcha con labels de compose y cuántos resuelven; si alguno no resuelve,
   emitir un `WARN` con el recuento (`M/N sin resolver`), hasta 3 prefijos
   distintos de labels no resueltos y el mapeo de montaje esperado. Sin ruido si
   todos resuelven o si no hay contenedores de compose.
4. **Docs**: `docs/compose-inline-configs.md` gana una sección de diagnóstico con
   la tabla causa → comprobación → acción.

## Impact

- **Specs:** `updates/compose-inline-configs` (1 ADDED + 1 MODIFIED).
- **Código:**
  - `backend/src/updates/compose_configs.rs` — `StackResolveCause`, nuevo campo
    `cause` en `StackNotResolved`, mensaje por causa, helper puro
    `summarize_unresolved(&[HashMap<String, String>]) -> UnresolvedSummary`.
  - `backend/src/main.rs` (arranque) — listar contenedores (bollard ya
    disponible), recolectar sus labels y emitir el `WARN` con el resumen.
- Sin cambios en la resolución, el fail-closed ni el cache: es diagnóstico.
- Sin variables de entorno ni labels nuevos.

## Out of Scope

- Auto-reparación de labels realmente obsoletos (follow-up de #229).
- Detectar que un root está montado «en otro path» (indecidible desde dentro del
  contenedor sin heurísticas frágiles).
- Endpoint de diagnóstico por API (posible follow-up).