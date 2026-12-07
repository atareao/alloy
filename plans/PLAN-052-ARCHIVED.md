# PLAN-052 — Higiene OpenSpec: completar los `## Purpose` pendientes

- **Issue:** [#293](https://github.com/atareao/alloy/issues/293)
- **Change OpenSpec:** `openspec/changes/spec-purpose-hygiene/` (schema `spec-driven`, `skip_specs: true`)
- **Rama:** `feature/spec-purpose-hygiene` (desde `develop`)
- **Tipo:** documentación / higiene. Cero código de producción.
- **Fecha:** 2026-12-06

## Objetivo

Eliminar los cinco `## Purpose` que quedaron con el placeholder
`TBD - created by archiving change <change>. Update Purpose after archive.` al archivar sus
changes, para que el índice `openspec/specs/` sea legible sin abrir cada spec.

## Contexto

Detectado en la higiene posterior a #284 y anotado en `HANDOFF.md`. El archivador de OpenSpec
no puede redactar el propósito de una capability: solo deja el placeholder. Cinco specs lo
arrastran.

## Alcance

Rellenar `## Purpose` (2–4 líneas) en:

| Fichero | Change de origen | Qué debe decir |
|---|---|---|
| `openspec/specs/updates/spec.md` | `update-history-retention` | Capability agregada del módulo `updates`: histórico y retención, poda automática/manual, garantías de recreación (rollback al backup, stop idempotente); remite a las dos sub-capabilities. |
| `openspec/specs/updates/compose-inline-configs/spec.md` | `compose-inline-configs` | Preservación de configs/secrets inline de Compose al recrear: fuente del contenido, targets, interpolación, stack no resoluble. |
| `openspec/specs/updates/remote-digest-resolve/spec.md` | `issue-225` | Resolución de digests remotos: progreso inicial, listado/concurrencia acotados, plazo global y reintentos, credenciales por registry. |
| `openspec/specs/auth/startup-config/spec.md` | `fail-fast-oidc-secret` | Validación fail-fast de la config OIDC en arranque y por qué no hay fallback a JWT simple. |
| `openspec/specs/frontend/brand-assets/spec.md` | `pwa-icons` | Set de assets de marca, dimensiones, maskable y coherencia HTML/manifest/public. |

## Fuera de alcance

- Modificar requirements o scenarios (contrato congelado).
- Cambiar `backend/`, `frontend/`, tests, API o runtime.
- Regenerar los Purpose de forma automática desde los changes archivados.

## Tareas

1. `openspec new change spec-purpose-hygiene` + `proposal.md` + `tasks.md` + `skip_specs: true`.
2. RED: `rg -c "TBD - created by archiving change" openspec/specs/` → 5; guardar `sha256` de la sección `## Requirements` de cada spec como baseline.
3. GREEN: redactar los cinco Purpose.
4. Verificación: `rg` sin resultados, `openspec validate --all` 61/61, hashes de requirements idénticos al baseline, `git diff --stat` limitado a 5 ficheros y `git diff -U0` sin líneas fuera de `## Purpose`.
5. Commit `📝 docs(openspec): completa los Purpose pendientes de cinco specs (#293)`, push y PR a `develop`.
6. Tras merge: `openspec archive spec-purpose-hygiene --yes` en commit aparte; borrar el directorio del change si no lo limpia. Renombrar este plan a `PLAN-052-ARCHIVED.md`.

## Criterios de aceptación

- [ ] `rg "TBD - created by archiving change" openspec/specs/` no devuelve nada.
- [ ] `openspec validate --all` → 61 passed, 0 failed.
- [ ] Los `sha256` de la sección `## Requirements` coinciden con el baseline en las cinco specs.
- [ ] Diff de 5 ficheros, solo sección `## Purpose`, sin `.rs`/`.ts`/`.tsx` tocados.

## Riesgos

- **Bajo.** Ningún gate de compilación o test se ve afectado. El único riesgo es tocar un
  requirement por accidente al editar el bloque: lo cubre la comparación de hashes del punto 4.
- El hook `openspec/require-proposal.sh` no se dispara (no hay cambios `.rs`/`.ts`), pero el
  change proposal existe igualmente para dejar traza en el historial de specs.
