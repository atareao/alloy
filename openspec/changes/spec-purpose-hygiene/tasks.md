# Tasks: spec-purpose-hygiene

> Change documental: `skip_specs: true`. No hay código de producción, así que el ciclo
> RED/GREEN se cumple con la comprobación de texto como test: primero el comando que falla
> hoy, luego la edición, luego el mismo comando en verde.

## 0. Preparación
- [ ] 0.1 `git checkout develop && git pull --ff-only && git checkout -b feature/spec-purpose-hygiene`
- [ ] 0.2 `touch openspec/changes/spec-purpose-hygiene/.approved` (tras aprobación del usuario)

## 1. RED — fijar el fallo
- [ ] 1.1 Baseline: `rg "TBD - created by archiving change" openspec/specs/ -g '*.md' | wc -l` → **5**
- [ ] 1.2 Anotar el hash de requirements/scenarios de las cinco specs para probar después que no cambian:
      `for f in <las 5>; do sed -n '/^## Requirements/,$p' "$f" | sha256sum; done` → guardar en `/tmp/opencode/purpose-baseline.txt`

## 2. GREEN — redactar los cinco Purpose
- [ ] 2.1 `openspec/specs/updates/spec.md` — propósito del módulo agregado `updates` (histórico, retención, aplicación)
- [ ] 2.2 `openspec/specs/updates/compose-inline-configs/spec.md` — preservar configs inline al recrear
- [ ] 2.3 `openspec/specs/updates/remote-digest-resolve/spec.md` — resolución de digest remoto con progreso
- [ ] 2.4 `openspec/specs/auth/startup-config/spec.md` — validación fail-fast de la configuración OIDC al arranque
- [ ] 2.5 `openspec/specs/frontend/brand-assets/spec.md` — set de iconos/favicon de marca
- [ ] 2.6 Verificar: `rg "TBD - created by archiving change" openspec/specs/ -g '*.md'` → **sin resultados**
- [ ] 2.7 Verificar que ningún requirement cambió: recomputar los `sha256sum` del paso 1.2 y comparar con el baseline

## 3. REFACTOR / validación
- [ ] 3.1 `openspec validate --all` → 61/61 (sigue habiendo 61 capabilities, ninguna nueva)
- [ ] 3.2 Confirmar que el diff solo toca las cinco `spec.md` y únicamente la sección `## Purpose`:
      `git diff --stat` y revisión de hunks
- [ ] 3.3 Sin cambios en `backend/` ni `frontend/`: `git status --porcelain` no debe listar `.rs`/`.ts`/`.tsx`

## 4. Cierre
- [ ] 4.1 Commit `📝 docs(openspec): completa los Purpose pendientes de cinco specs (#293)`
- [ ] 4.2 Push de la rama y PR a `develop` (squash, referencia al issue #293)
- [ ] 4.3 Tras merge: `openspec archive spec-purpose-hygiene --yes` en commit aparte y borrar el directorio del change si no lo limpia
- [ ] 4.4 `docs/` no aplica (no hay feature de runtime); anotar el cierre en el issue #293 y en `HANDOFF.md`
