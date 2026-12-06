# Change: completar los `## Purpose` pendientes en cinco specs archivadas

## Why
Cinco capabilities archivadas conservan el placeholder que genera el archivador de OpenSpec:

```
## Purpose
TBD - created by archiving change <change>. Update Purpose after archive.
```

El `Purpose` es la primera cosa que lee quien consulta `openspec/specs/` para saber si una
capability le concierne. Un `TBD` obliga a leer los requirements enteros para deducirlo y deja
el índice de specs con cinco huecos. Quedó pendiente tras #284 y arrastrado en el handoff del
2026-12-06.

## What Changes
- Rellenar el `## Purpose` de estas cinco specs con 2–4 líneas (qué capability es, qué garantiza,
  por qué existe):
  - `openspec/specs/updates/spec.md` (archivado desde `update-history-retention`)
  - `openspec/specs/updates/compose-inline-configs/spec.md`
  - `openspec/specs/updates/remote-digest-resolve/spec.md` (`issue-225`)
  - `openspec/specs/auth/startup-config/spec.md` (`fail-fast-oidc-secret`)
  - `openspec/specs/frontend/brand-assets/spec.md` (`pwa-icons`)
- `openspec/specs/updates/spec.md` queda además como spec «paraguas» del módulo `updates`; su
  Purpose resume la capability agregada y enlaza mentalmente a las sub-capabilities.

## Impact
- Affected specs: `updates`, `updates/compose-inline-configs`, `updates/remote-digest-resolve`,
  `auth/startup-config`, `frontend/brand-assets` (solo la sección `## Purpose`).
- Affected code: ninguna. Cero cambios en `backend/src/`, `frontend/src/`, tests, API o runtime.
- Sin delta de requirements: no se añade, modifica ni elimina ningún requirement ni scenario.
  El cambio es exclusivamente prosa de cabecera.
- Riesgo: nulo en runtime; el único gate es `openspec validate --all` y la comprobación de que
  ningún requirement cambia (diff limitado a las líneas del `## Purpose`).

## Alternatives considered
- Dejar los `TBD` y documentarlo como deuda aceptada: rechazada, cuesta 2 minutos por spec y
  degrada la navegabilidad del índice.
- Reescribir los requirements al pasar: rechazada, mezclaría higiene documental con cambios de
  contrato y exigiría TDD sin necesidad.
- Regenerarlos desde los changes archivados automáticamente: rechazada, el archivador no tiene
  información para redactar el propósito; solo puede dejar el placeholder.
