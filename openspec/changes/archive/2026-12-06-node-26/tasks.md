# Tasks — node-26

## RED

- [x] Reproducir el guard de CI en local exigiendo major **26** (grep de `engines.node` y de
      `^FROM .*node:` en `Dockerfile`): confirmar que **falla** hoy (24 vs 26) con el código actual.

## GREEN

- [x] `Dockerfile`: `node:24-alpine` → `node:26-alpine`.
- [x] `frontend/package.json`: `engines.node` `^24.15` → `^26.14`; `@types/node` `^24.13.2` → `^26.6.11`.
- [x] `pnpm install` en `frontend/` para actualizar `pnpm-lock.yaml` (solo `@types/node`).
      Local con Node 24: usar `--config.engine-strict=false`.
- [x] Guard de CI reproducido en local → **verde** (26 == 26).
- [x] `pnpm exec tsc -b` → 0.
- [x] `pnpm run test` → 0 con **>= 239** tests.
- [x] `pnpm run lint` → 0.
- [x] `pnpm run build` → 0.
- [x] `pnpm install --frozen-lockfile` → 0 sin modificar el lockfile.

## REFACTOR / docs

- [x] `docs/frontend-deps.md`: serie 26 de `@types/node` y `engines.node ^26.14`.
- [x] `docs/frontend-ci-verification.md`: tabla de versiones y notas de `ci-node-24`.
- [x] `docs/ci-node-26.md` (nuevo) y retirar/redirigir `docs/ci-node-24.md`.
- [x] `HANDOFF.md`: marcar la tarea 1 como hecha y dejar la tarea 2 como pendiente.

## Verificación final

- [x] CI: jobs `test`, `frontend` y `docker-build` (musl) verdes en la PR.
- [x] Commits gitmoji (`⬆️ deps(node): …` + `📝 docs(node): …`), PR a `develop`.
- [x] `openspec archive node-26 --yes` y comprobar que `openspec/changes/node-26/` desaparece.
