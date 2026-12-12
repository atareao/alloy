# Changelog
## [0.36.10] - 2026-12-12

### Documentation

- *(openspec)* Proposal migración serde_yaml_ng → serde-saphyr (#317)
- *(openspec)* Archivar change serde-saphyr y plan 061 (#317)

### Refactor

- *(yaml)* Migrar serde_yaml_ng → serde-saphyr (#317)
## [0.36.9] - 2026-12-12

### Documentation

- *(openspec)* Marcar release v0.36.8 en tasks archivadas (#315) (#320)
- *(openspec)* Archivar change migrate-chrono-to-jiff y PLAN-060 (#316) (#322)

### Miscellaneous Tasks

- Release v0.36.9

### Refactor

- *(deps)* Migrar chrono/chrono-tz/cron a jiff/croner (#321)
## [0.36.8] - 2026-12-12

### Miscellaneous Tasks

- Release v0.36.8

### Other

- *(backend)* Eliminar crates yanked y actualizar chrono (#318)
## [0.36.7] - 2026-12-11

### Documentation

- *(openspec)* Archivar change deps-serde-json-security

### Miscellaneous Tasks

- Release v0.36.7

### Other

- *(backend)* Subir serde_json a 1.0.157 (RUSTSEC)
## [0.36.6] - 2026-12-11

### Bug Fixes

- *(auth)* Refrescar JWKS ante rotación de clave del IdP y TTL de caché
- *(auth)* Acotar y coalescer el refetch de JWKS

### Documentation

- Archive PLAN-054 (fix false positive updates)
- *(openspec)* Archivar change jwks-key-rotation
- *(openspec)* Marcar tarea 5.2 del change jwks-key-rotation (#304)
- *(plans)* Archivar PLAN-055 (jwks key rotation) (#304)
- *(openspec)* Archivar change jwks-ttl-rotation-test
- *(openspec)* Archivar change jwks-refetch-rate-limit

### Miscellaneous Tasks

- Release v0.36.6

### Testing

- *(jwks)* Cubrir TTL vencido con rotación de clave servida
## [0.36.5] - 2026-12-10

### Bug Fixes

- *(updates)* Eliminate false positive updates using image_id as primary reference

### Documentation

- *(openspec)* Completa los Purpose pendientes de cinco specs (#293) (#294)
- *(openspec)* Archiva spec-purpose-hygiene (#293) (#295)
- *(openspec)* Archiva ci-version-sync-guard y cierra PLAN-053 (#296) (#298)
- *(ci)* Documenta el guard de sincronía de versión (#296) (#299)

### Miscellaneous Tasks

- *(release)* Añade guard de sincronía de versión (#296) (#297)
- Release v0.36.5
## [0.36.4] - 2026-12-07

### Miscellaneous Tasks

- *(openspec)* Post-archive cleanup of login-page-bg-fix leftovers
- Release v0.36.4
## [0.36.3] - 2026-12-07

### Miscellaneous Tasks

- *(openspec)* Archive login-page-bg-fix, login-screen-bg, add-registry-auth-env
- Release v0.36.3
## [0.36.2] - 2026-12-07

### Bug Fixes

- *(ui)* Login page background follows theme (full-viewport)

### Miscellaneous Tasks

- Release v0.36.2
## [0.36.1] - 2026-12-07

### Documentation

- *(registry-auth)* Add ALLOY_REGISTRY_AUTH_JSON config examples to deploy docs

### Miscellaneous Tasks

- Release v0.36.1
## [0.36.0] - 2026-12-07

### Documentation

- *(changelog)* Add 0.35.3 entry for registry-auth env var feature

### Miscellaneous Tasks

- Release v0.36.0
## [0.35.3] - 2026-12-07

### Miscellaneous Tasks

- Release v0.35.3
## [0.35.2] - 2026-12-07

### Miscellaneous Tasks

- Release v0.35.2

### Other

- Sync develop → main (0.35.2) (#300)
## [0.35.1] - 2026-12-06

### Bug Fixes

- *(backend)* Negocia la versión de la API de Docker al arrancar (#290)

### Documentation

- *(openspec)* Archiva docker-api-version-negotiation (#291)

### Miscellaneous Tasks

- Release v0.35.1
## [0.35.0] - 2026-12-06

### Bug Fixes

- *(release)* Alinear .vampus.yml con la versión 0.34.9 (#287)

### Documentation

- *(openspec)* Archiva deps-rust-2026-12 y cierra PLAN-046 (#271)
- *(openspec)* Archiva lint-all-targets (#274)
- *(openspec)* Archiva node-26 (#277)
- *(openspec)* Archiva pwa-icons (#280)
- *(openspec)* Archiva pwa-icons-maskable (#283)

### Features

- *(brand)* Adoptar el nuevo set de iconos y favicon como identidad por defecto (#279)
- *(brand)* Añadir icono maskable de 512 para Android (#282)

### Miscellaneous Tasks

- *(clippy)* Lintea también los targets de test (--all-targets) (#273)
- Release v0.35.0

### Other

- Merge v0.34.9 into develop
- *(node)* Migrar toolchain a Node 26 (LTS) y @types/node 26 (#276)

### Testing

- *(containers)* Cubrir el stop idempotente y archivar el PLAN raíz (#285)
## [0.34.9] - 2026-12-06

### Bug Fixes

- *(auth)* Restas saturantes en expiración de sesión (#262)

### Documentation

- *(openspec)* Archiva jsonwebtoken-12 (#255)
- *(plans)* Archiva planes obsoletos de cookie (#228, #78)
- *(openspec)* Archiva fail-fast-oidc-secret (#260)
- *(openspec)* Archiva hmac-key-cache (#261)
- *(openspec)* Archiva saturating-expiry (#262)

### Features

- *(config)* Abortar arranque si OIDC_CLIENT_SECRET está vacío

### Miscellaneous Tasks

- Update Cargo.lock for v0.34.9

### Other

- V0.34.9

### Refactor

- *(auth)* Claves HMAC cacheadas en AppState (#261)
## [0.34.8] - 2026-12-05

### Miscellaneous Tasks

- Release v0.34.8

### Other

- *(backend)* Bump jsonwebtoken 10 → 12 (#255)
## [0.34.7] - 2026-12-05

### Miscellaneous Tasks

- Release v0.34.7

### Other

- *(backend)* Bump cookie 0.18.1 → 0.18.3 (security fix, Dependabot #78)
## [0.34.6] - 2026-12-05

### Documentation

- *(deploy)* Ejemplo con :latest en vez de 0.28.0 (#250)
- *(openspec)* Archiva example-image-latest (#250)

### Miscellaneous Tasks

- Release v0.34.6
## [0.34.5] - 2026-12-05

### Documentation

- *(openspec)* Archiva generic-host-paths (#246)

### Miscellaneous Tasks

- Release v0.34.5
## [0.34.4] - 2026-12-05

### Bug Fixes

- *(compose)* WARN de arranque sin paths personales (#239)

### Documentation

- *(openspec)* Archiva registry-auth-challenge-parse (#240)
- *(openspec)* Archiva startup-warn-generic-mounts (#239)

### Miscellaneous Tasks

- Release v0.34.4
## [0.34.3] - 2026-12-05

### Bug Fixes

- *(digest)* Parsea realm y service del challenge (RFC 7235) (#240) (#241)

### Miscellaneous Tasks

- Release v0.34.3
## [0.34.2] - 2026-12-05

### Bug Fixes

- *(digest)* Resuelve el digest remoto en registries autenticados (#236) (#237)

### Documentation

- *(changelog)* Añade entrada v0.34.1 con fix #230
- *(openspec)* Archiva registry-auth-digest (#236)

### Miscellaneous Tasks

- Release v0.34.2
## [0.34.1] - 2026-12-05

### Bug Fixes

- *(updates)* Rollback en recreate_container ante fallo de inspect/create tras stop+rename

### Documentation

- *(readme)* Actualiza features y badge de tests
## [0.34.0] - 2026-12-04

### Documentation

- *(deploy)* Corrige el mapeo de roots de stacks (labels internos de Dockge)
- *(deploy)* Quadlet y README con los roots de stacks read-only
- *(plans)* Archiva PLAN-036 y actualiza sus referencias

### Features

- *(updates)* Resolución por labels y contenido desde contenedor para configs inline de compose
- *(updates)* Diagnóstico de resolución de stacks (causa + WARN al arranque)

### Miscellaneous Tasks

- Release v0.34.0
## [0.33.2] - 2026-12-03

### Bug Fixes

- *(updates)* Evitar cuelgue de check con progreso inicial y timeouts (#225) (#226)

### Miscellaneous Tasks

- Release v0.33.2
## [0.33.1] - 2026-12-02

### Miscellaneous Tasks

- Add DEFAULT_ROLLBACK_ON_FAILURE env var to co1 stack definition per PLAN-036 follow-up
- Release v0.33.1
## [0.33.0] - 2026-12-02

### Documentation

- *(sdd)* Archivar change compose-inline-configs + PLAN-035 → ARCHIVED (#222)

### Features

- Prepare co1 stack deployment and plan #222 follow-ups (PLAN-036)

### Miscellaneous Tasks

- Release v0.33.0
## [0.32.0] - 2026-12-02

### Documentation

- *(sdd)* Consolidar delta ui/config-page y archivar change + PLAN-034 (#221)
- *(compose-inline-configs)* Proposal SDD + PLAN-035 para issue #222
- *(compose-inline-configs)* Documentación, limitaciones y tasks del change (#222)

### Features

- *(updates)* Recreate compose-aware que preserva los configs inline de compose (#222)

### Miscellaneous Tasks

- Release v0.32.0

### Testing

- *(compose-inline-configs)* Verificación final PLAN-035 en verde (#222)
## [0.31.1] - 2026-11-23

### Documentation

- *(openspec)* Archivar change update-history-retention

### Features

- *(updates)* Retención configurable de update_history
- *(ux)* Dashboard sin paginación, historial pageSize 10, config tabs verticales

### Miscellaneous Tasks

- Release v0.31.1

### Other

- Bump version to 0.31.0
- V0.31.0
## [0.30.0] - 2026-11-23

### Bug Fixes

- *(backend)* Resolver total e items de /api/history en una transacción (#208)
- *(db)* Aplicar PRAGMAs por conexión y verificar WAL (#210)
- *(pre-commit)* Añadir orden commit→archive al mensaje de error del hook (#212)
- *(pre-commit)* Añadir orden commit→archive al mensaje de error del hook (#212)

### Documentation

- *(openspec)* Higiene de specs — Purpose real y RFC 2119
- *(openspec)* Archivar change openspec-specs-hygiene
- *(plan)* Archivar PLAN-030
- *(pre-commit-hook)* Documentar la trampa commit → archive (#206)
- *(openspec)* Archivar change db-connection-pragmas (#210)
- *(openspec)* Completar Purpose de backend/db-connection (#210)
- *(plans)* Actualizar PLAN-033 con el estado del PR #214 (#210)
- *(openspec)* Archivar pre-commit-error-hint y planes completados (#212, #208, #210)
- *(plans)* Archivar planes completados PLAN-001..006

### Features

- *(db)* Add PRAGMA busy_timeout=5000, foreign_keys=ON per connection + tests for issue #210

### Miscellaneous Tasks

- *(openspec)* Archivar change pre-commit-hook-sdd-trap
- *(openspec)* Archivar change update-history-toctou
- Release v0.30.0

### Other

- Develop → main
## [0.29.1] - 2026-11-22

### Miscellaneous Tasks

- Deja de trackear HANDOFF.md y lo añade a .gitignore
- *(agents)* Deja claro que HANDOFF.md nunca se commitea
- Release v0.29.1
## [0.29.0] - 2026-11-22

### Documentation

- *(release)* HANDOFF y deploy-co1 a v0.28.0
- *(openspec)* Propuesta SDD de paginación del histórico (#197)
- *(handoff)* Cierra la feature del histórico paginado (#197)

### Features

- *(history)* Paginación y filtros del histórico de actualizaciones (#197)

### Miscellaneous Tasks

- *(plans)* Archiva el plan 029 (histórico paginado, #197)
- Release v0.29.0
## [0.28.0] - 2026-11-22

### Documentation

- *(release)* Actualiza HANDOFF y deploy-co1 a v0.27.0 tras verificar la CSP
- *(lint)* Documenta la política de cero warnings de oxlint (#189)
- *(handoff)* Cierra los follow-ups #188, #189 y #190

### Features

- *(ui)* Imagen del contenedor con elipsis, tooltip y fallback en InspectModal (#188)

### Miscellaneous Tasks

- Release v0.28.0

### Other

- *(frontend)* Deduplica @ant-design/cssinjs a 2.1.2 (#190)
## [0.27.0] - 2026-11-22

### Bug Fixes

- *(updates)* Aplica los overrides de la guarda de la política por defecto (#155)

### Documentation

- *(handoff)* Release v0.26.0 publicado (cola 148/149/150)
- *(handoff)* Co1 redeployado a v0.26.0
- *(openspec)* Propose fix-static-path-traversal + PLAN-010 (#164)
- *(openspec)* Archiva fix-static-path-traversal + PLAN-010 (#164)
- *(handoff)* #164 resuelto (PR #165); backlog #155-#164
- *(handoff)* Añade #166 (ellipsis + paginación) al backlog
- *(handoff)* Menciona #166 en el orden sugerido
- *(openspec)* Propose apply-default-guard-overrides + PLAN-011 (#155)
- *(openspec)* Archiva apply-default-guard-overrides + PLAN-011 (#155)
- *(handoff)* #155 resuelto (PR #167); siguiente #156
- *(deploy)* Pincha la versión de co1 y corrige el procedimiento (#156)
- *(handoff)* #156 en curso (PR #168) → siguiente #157
- *(openspec)* Archiva pin-deploy-co1-version + PLAN-012 (#156)
- *(handoff)* #156 repo cerrado (PR #168 + archive); pendiente ops co1
- *(openspec)* Propose decompose-config-page + PLAN-013 (#157)
- *(openspec)* Doc de la feature + tareas marcadas (#157)
- *(openspec)* Archiva decompose-config-page + PLAN-013 (#157)
- *(handoff)* #157 resuelto (PR #169 + archive); siguiente #158
- *(openspec)* Archiva settings-lock-scope + PLAN-014 + handoff (#158)
- *(openspec)* Archiva backend-hardening + PLAN-015 + handoff (#159)
- *(handoff)* Relevo de sse-token-auth (#159 punto 4)
- *(readme)* Actualiza stack, SQLite y tests (#160)
- *(handoff)* Cierra #160/#161/#162 y fase 1 de #163

### Features

- *(containers)* Paginación y filtrado en servidor del listado (#166)

### Miscellaneous Tasks

- *(cache)* Rust-cache y cache buildx en CI/release (#161)
- *(docs)* Actualiza HANDOFF con el cierre del backlog de deuda
- Release v0.27.0

### Other

- *(frontend)* Parches y menores sin cruzar majors (#163)
- *(frontend)* Majors vitest 5, jsdom 31, TypeScript 7 y jest-dom 8 (#163)

### Performance

- *(backend)* No retener settings.lock() durante db_pool.get().await
- *(backend)* Suelta el guard de update_history antes de la pool (#170)

### Refactor

- *(ui)* Descompone ConfigPage en Cards y hooks (#157)
- *(lint)* Elimina warnings react(set-state-in-effect) y activa --deny-warnings (#179)

### Styling

- *(frontend)* Elipsis real con tooltip en el nombre, estado y progreso de la fila (#166)

### Testing

- *(frontend)* Tests colocados de Dashboard y Container* (#162)
## [0.26.0] - 2026-11-21

### Documentation

- *(openspec)* Propose expose-guard-defaults-api + PLAN-007 (#148)
- *(openspec)* Archiva expose-guard-defaults-api en specs
- *(openspec)* Propose expose-check-interval-ui + PLAN-008 (#149)
- *(openspec)* Archiva expose-check-interval-ui en specs
- *(openspec)* Propose harden-cron-client-validation + PLAN-009 (#150)
- *(openspec)* Archiva harden-cron-client-validation en specs
- *(plans)* Archiva PLAN-007/008/009 (148/149/150 completados)
- *(handoff)* Estado tras cola 148/149/150

### Features

- *(updates)* Expone los defaults de la guarda por API (#148)
- *(ui)* Permite editar el intervalo de comprobación (check_interval_ms) en segundos (#149)
- *(ui)* Endurece la validación cliente del cron y arregla el preset Cada domingo (#150)

### Miscellaneous Tasks

- Release v0.26.0

### Testing

- *(ui)* Estabiliza el race del error de cron con la revisión desactivada (#141)
## [0.25.0] - 2026-11-21

### Documentation

- *(openspec)* Add update-rollback-guard change proposal (specs, design, tasks)
- *(openspec)* Finalize update-rollback-guard spec, design, tasks and feature doc
- *(openspec)* Archiva update-rollback-guard en specs
- *(openspec)* Propose persist-terminal-update-state + PLAN-001 (#130)
- *(openspec)* Archiva persist-terminal-update-state en specs
- *(openspec)* Propose clear-suppression-manual-update + PLAN-002 (#132)
- *(openspec)* Archiva clear-suppression-manual-update en specs
- *(openspec)* Propose reconcile-update-defaults + PLAN-003 (#135)
- *(openspec)* Archiva reconcile-update-defaults en specs
- *(openspec)* Propose validate-cron-on-put + PLAN-004 (#137)
- *(openspec)* Archiva validate-cron-on-put en specs
- *(openspec)* Propose expose-update-defaults-api + PLAN-005 (#139)
- *(openspec)* Archiva expose-update-defaults-api en specs
- *(openspec)* Propose validate-cron-client-ui + PLAN-006 (#141)
- *(openspec)* Archiva validate-cron-client-ui en specs
- *(readme)* Añade --group-add al ejemplo podman run (#143)
- *(deploy)* Documenta el redeploy de co1 (Dockge) (#145)

### Features

- *(updates)* Add start health guard with retries, digest rollback and terminal state
- *(ui)* Surface update guard settings, policy overrides and new history states
- *(updates)* Persiste estados terminales y restaura guards al arrancar (#130)
- *(updates)* Limpia supresión en intervención manual masiva (#132)
- *(updates)* Unifica los defaults de cron, timeout y check-interval (#135)
- *(updates)* Valida la expresión cron al guardar e importar la config (#137)
- *(updates)* Expone los defaults por API y elimina su hardcodeo en la UI (#139)
- *(ui)* Valida el cron en el formulario y normaliza inputs de 6 campos (#141)

### Miscellaneous Tasks

- Release v0.25.0

### Testing

- *(ui)* Estabiliza la precarga asíncrona en ConfigPage.test.tsx (#134)
## [0.24.7] - 2026-11-20

### Bug Fixes

- *(ui)* El resumen del check manual muestra contadores reales (#127)

### Documentation

- *(openspec)* Archiva manual-check-summary en specs

### Miscellaneous Tasks

- Release v0.24.7
## [0.24.6] - 2026-11-20

### Bug Fixes

- *(notifications)* Usa el endpoint v3 de Matrix y codifica el room ID

### Documentation

- *(openspec)* Archiva matrix-v3-endpoint en notifications

### Miscellaneous Tasks

- Release v0.24.5
- Release v0.24.6

### Other

- V0.24.5
## [0.24.4] - 2026-11-14

### Bug Fixes

- *(build)* Elimina el entrypoint y restaura los grupos suplementarios

### Documentation

- *(openspec)* Archiva remove-container-entrypoint en build/container-identity

### Miscellaneous Tasks

- Release v0.24.4
## [0.24.3] - 2026-11-14

### Bug Fixes

- *(dev)* Corrige el contador del hook pre-commit y lo versiona

### Documentation

- *(openspec)* Archiva change integration-test-fixtures
- *(openspec)* Archiva change pre-commit-hook-fix
- *(openspec)* Archiva change release-archive-dead-branch

### Miscellaneous Tasks

- Release v0.24.3

### Refactor

- *(ci)* Elimina la rama else muerta (7z) de release.yml

### Testing

- *(backend)* Hermiza los tests de integración con fixtures efímeros
## [0.24.2] - 2026-11-14

### Bug Fixes

- *(frontend)* Aísla la suite de tests del teardown intermitente de antd/jsdom

### Documentation

- *(openspec)* Archiva change integration-test-isolation
- *(openspec)* Archiva change frontend-teardown-flake
- *(openspec)* Archiva change cargo-lock-sync
- *(openspec)* Archiva change dockerfile-pnpm-single-source
- *(openspec)* Archiva change release-sc2086

### Miscellaneous Tasks

- *(ci)* Sincroniza y vigila el lockfile de Rust
- *(ci)* Deriva la versión de pnpm del Dockerfile desde packageManager
- *(ci)* Comilla $GITHUB_ENV en release.yml y vigila actionlint en CI
- Release v0.24.2

### Testing

- *(backend)* Aísla los tests de integración del ciclo de `cargo test`
## [0.24.1] - 2026-11-13

### Documentation

- *(openspec)* Archiva change ci-node-24

### Miscellaneous Tasks

- *(toolchain)* Actions a Node 24 y Node unificado en la LTS 24
- Release v0.24.1
## [0.24.0] - 2026-11-13

### Bug Fixes

- *(notifications)* El indicador "configurado" refleja la capacidad real de envío
- *(build)* Identidad UID/GID configurable en build y runtime

### Documentation

- *(openspec)* Archivar change valet-notifier
- *(openspec)* Archivar change valet-a11y
- *(openspec)* Archivar change notify-fanout-lock
- *(openspec)* Archivar change redact-notification-secrets
- *(openspec)* Archivar change redact-export-secrets
- *(openspec)* Archivar change notification-cards-a11y
- *(openspec)* Archivar change notify-configured-consistency
- Adelgaza AGENTS.md y extrae arquitectura/referencia a docs/
- *(openspec)* Archiva el change pnpm-single-package-manager
- Documenta la verificación del frontend en CI
- *(openspec)* Archiva el change frontend-ci-verification
- *(openspec)* Archiva change telegram-topic-id

### Features

- *(notifications)* Notificador Valet (ingesta + tarjeta de configuración)
- Merge feature/valet-notifier into develop
- *(ui)* Nombre accesible en los controles de la tarjeta Valet
- Merge feature/valet-a11y into develop
- Merge feature/notify-fanout-lock into develop
- Merge feature/redact-notification-secrets into develop
- Merge feature/redact-export-secrets into develop
- Merge feature/notification-cards-a11y into develop
- Merge feature/notify-configured-consistency into develop
- *(notifications)* Soporte de Topic ID en Telegram

### Miscellaneous Tasks

- *(release)* Bump con gitmoji, trigger con token válido, sync a develop y quitar publish roto
- Corrige la rama objetivo de los PR (development → develop)
- Verifica el frontend en cada PR
- *(release)* Dispara Release con PAT y elimina el dispatch roto
- Release v0.24.0

### Performance

- *(notifications)* No retener el lock de Settings durante el fan-out
## [0.23.10] - 2026-11-13

### Documentation

- Añado licencia MIT

### Miscellaneous Tasks

- Release v0.23.10
## [0.23.9] - 2026-11-07

### Bug Fixes

- *(deps)* Parchear dependencias transitivas vulnerables (Dependabot)
- *(backend)* Permitir clippy::result_large_err en handlers axum

### Documentation

- *(openspec)* Archivar change clippy-result-large-err

### Miscellaneous Tasks

- Release v0.23.9
## [0.23.8] - 2026-10-12

### Bug Fixes

- *(updates)* Migrar stacks y update-check a la API Bollard
- *(workers)* Endurecer update-check (sin unwraps y anti-bucle Pull degradado)

### Documentation

- *(openspec)* Archivar change scheduler-reliability

### Features

- *(realtime)* SSE-first con stream único /api/stream

### Miscellaneous Tasks

- Release v0.23.8
## [0.23.7] - 2026-09-30

### Bug Fixes

- *(build)* Excluir frontend/node_modules del contexto Docker

### Documentation

- *(openspec)* Archivar change dockerignore-node-modules

### Miscellaneous Tasks

- Release v0.23.7
## [0.23.6] - 2026-09-30

### Miscellaneous Tasks

- Release v0.23.6
## [0.23.5] - 2026-09-30

### Miscellaneous Tasks

- Release v0.23.5

### Other

- *(deps)* Bump undici from 7.29.0 to 7.30.0 in /frontend
## [0.23.4] - 2026-09-30

### Documentation

- *(openspec)* Archivar change pull-cache-digest

### Features

- *(updates)* Evitar pulls redundantes en política Pull

### Miscellaneous Tasks

- Release v0.23.4
## [0.23.3] - 2026-09-30

### Bug Fixes

- *(updates)* Comprobar updates por tag y no pinnear Config.Image

### Documentation

- *(openspec)* Archivar change digest-pinned-refs

### Miscellaneous Tasks

- Release v0.23.3
## [0.23.2] - 2026-09-23

### Bug Fixes

- Sync batchProgress with progress.checked in state polling callback
- Sync batchProgress with progress.checked in state polling callback

### Miscellaneous Tasks

- Release v0.23.2

### Other

- V0.23.1
## [0.23.1] - 2026-09-22

### Bug Fixes

- Detect batch completion when progress resets to default (#65)

### Miscellaneous Tasks

- Release v0.23.1
## [0.23.0] - 2026-09-22

### Bug Fixes

- *(auth)* Skip sliding session headers on SSE responses to prevent buffering

### Features

- *(sse)* Replace 3 SSE connections with single multiplexed /api/stream endpoint
- Replace SSE/WebSocket with GET /api/state long-polling endpoint
- Implement long-polling redesign with BatchProgress and Notify pattern
- Implement long-polling redesign with BatchProgress and Notify pattern

### Miscellaneous Tasks

- Release v0.23.0

### Other

- V0.23.0
## [0.22.3] - 2026-09-21

### Miscellaneous Tasks

- Release v0.22.3

### Other

- V0.23.0
## [0.22.2] - 2026-09-21

### Documentation

- Update AGENTS.md with project state + add openspec specs

### Features

- Update reliability - digest comparison, pull by digest, cancel support
- [**breaking**] Migrate Mantine to Ant Design + live progress feedback

### Miscellaneous Tasks

- Release v0.22.2

### Other

- V0.22.0
## [0.22.1] - 2026-09-13

### Miscellaneous Tasks

- Release v0.22.1
## [0.22.0] - 2026-09-13

### Bug Fixes

- Avoid redundant pulls when digest is unchanged
- Preserve fallback for missing local digest

### Features

- Reuse stored remote digest for update checks

### Miscellaneous Tasks

- Release v0.22.0

### Other

- Avoid redundant image pulls

### Styling

- Apply rustfmt to preexisting backend diffs
## [0.21.18] - 2026-09-07

### Bug Fixes

- Container update reliability - digest comparison, pull by digest, pass digest to recreate
- Container update reliability - digest comparison, pull by digest, pass digest to recreate

### Miscellaneous Tasks

- Release v0.21.18
## [0.21.17] - 2026-09-06

### Features

- Reorganize ConfigPage into tabs with info tab
- Live progress feedback with polling fallback
- Live progress feedback, ConfigPage tabs, build fixes

### Miscellaneous Tasks

- Fix Docker build (build.rs, pnpm)
- Bump version to 0.21.15
- Release v0.21.17
## [0.21.16] - 2026-09-06

### Miscellaneous Tasks

- Release v0.21.16
## [0.21.15] - 2026-09-06

### Miscellaneous Tasks

- Release v0.21.15
## [0.21.14] - 2026-09-06

### Bug Fixes

- Add polling fallback for progress updates when SSE fails
- Add polling fallback for progress updates when SSE fails

### Miscellaneous Tasks

- Release v0.21.14
## [0.21.13] - 2026-09-06

### Miscellaneous Tasks

- Release v0.21.13

### Other

- Add backend tracing log to SSE updates handler
- Add backend tracing log to SSE updates handler
## [0.21.12] - 2026-09-06

### Miscellaneous Tasks

- Release v0.21.12

### Other

- Add visible SSE debug panel and aggressive logging
- Add visible SSE debug panel and aggressive logging
## [0.21.11] - 2026-09-05

### Miscellaneous Tasks

- Add debug counter to BatchProgress and error logging to SSE handler
- Add debug counter and SSE error logging
- Release v0.21.11
## [0.21.10] - 2026-09-05

### Bug Fixes

- SSE onerror should not redirect on transient errors, only on session expiry
- SSE onerror should not redirect on transient errors

### Miscellaneous Tasks

- Release v0.21.10
## [0.21.9] - 2026-09-05

### Miscellaneous Tasks

- Add logging to debug UpdateProgress delivery during check phase
- Add logging to debug UpdateProgress delivery
- Release v0.21.9
## [0.21.8] - 2026-09-05

### Bug Fixes

- Send UpdateProgress events during check phase for live UX feedback
- Send UpdateProgress events during check phase for live UX feedback

### Miscellaneous Tasks

- Release v0.21.8
## [0.21.7] - 2026-09-05

### Bug Fixes

- Copy build.rs into Docker build container

### Miscellaneous Tasks

- Release v0.21.7
## [0.21.6] - 2026-09-05

### Bug Fixes

- Replace corepack with npm install -g pnpm in Dockerfile

### Features

- Reorganize ConfigPage into tabs with info tab (version, build date, repo)
- Reorganize ConfigPage into tabs with info tab

### Miscellaneous Tasks

- Release v0.21.6
## [0.21.5] - 2026-09-05

### Bug Fixes

- Replace corepack with npm install -g pnpm in Dockerfile

### Miscellaneous Tasks

- Release v0.21.5
## [0.21.4] - 2026-09-05

### Features

- Keep container table visible during batch updates with per-row progress
- Live progress log and real-time counters during batch updates
- UX improvements for batch updates

### Miscellaneous Tasks

- Release v0.21.4
## [0.21.3] - 2026-09-05

### Bug Fixes

- Redirect to login on any 401, not just session_expired
- Redirect to login on any 401, not just session_expired

### Miscellaneous Tasks

- Release v0.21.3
## [0.21.2] - 2026-09-05

### Bug Fixes

- Preserve host_config and networking_config on container recreate
- Preserve host_config and networking_config on container recreate

### Miscellaneous Tasks

- Release v0.21.2
## [0.21.1] - 2026-08-31

### Bug Fixes

- *(update)* Progressive retries, docker-daemon-first auth, suppress duplicate notifications

### Miscellaneous Tasks

- Release v0.21.1
## [0.21.0] - 2026-08-30

### Bug Fixes

- Parse Www-Authenticate realm for private registries; fix isSuccess for update-check status
- Merge update-check-digest-fix into develop
- Merge history-status-tooltip into develop
- *(scheduler)* Use recreate_container instead of restart_container for PullRestart policy
- Merge batch-state-persist-across-tabs into develop
- *(scheduler)* Use last_remote_digest from DB + Docker daemon fallback for registry auth (#48)

### Features

- Make notify_events toggle functional per container
- *(db)* Add last_remote_digest tracking and check_interval_ms setting
- *(updates)* Add token cache, rate-limit semaphore, and 429 retry for digest checks
- *(auth)* Deduplicate session expiry logs from concurrent connections

### Miscellaneous Tasks

- Bump version to 0.20.6
- Fix formatting for pre-commit compliance
- Sync Cargo.lock after release merge
- Bump version to 0.20.8
- Fix formatting
- Sync Cargo.lock after release merge
- Release v0.21.0

### Other

- Merge v0.20.1 into develop
- Merge v0.20.6 into develop
- Merge v0.20.8 into develop
- Merge develop into main (v0.20.8 + backlog)

### Refactor

- *(updates)* Extract check_and_apply_all and apply_single_policy from background loop
## [0.20.8] - 2026-08-29

### Miscellaneous Tasks

- Release v0.20.8
## [0.20.7] - 2026-08-29

### Bug Fixes

- Persist batch state across tab switches and after logout/login
- Batch-state-persist-across-tabs
## [0.20.6] - 2026-08-27

### Miscellaneous Tasks

- Release v0.20.6
## [0.20.6] - 2026-08-27

### Bug Fixes

- *(history)* Add tooltip to status badge showing action details and result
- History-status-tooltip
## [0.20.5] - 2026-08-27

### Miscellaneous Tasks

- Release v0.20.5
## [0.20.4] - 2026-08-27

### Bug Fixes

- Parse Www-Authenticate realm for private registries; fix isSuccess for update-check status
- Update-check-digest-fix

### Miscellaneous Tasks

- Resolve Cargo.lock after main merge
- Bump version to 0.20.4
## [0.20.3] - 2026-08-26

### Bug Fixes

- *(admin)* Use notify_events from request body on policy update
- *(admin)* Use notify_events from request body on policy update

### Miscellaneous Tasks

- Release v0.20.3
## [0.20.2] - 2026-08-26

### Miscellaneous Tasks

- Release v0.20.2
## [0.20.1] - 2026-08-26

### Features

- Make notify_events toggle functional per container
- Merge feature/notify-events-toggle into develop

### Miscellaneous Tasks

- Bump version to 0.19.0
- Merge release v0.19.0 into develop
- Bump version to 0.19.1
- Bump version to 0.20.1

### Other

- V0.20.1
## [0.20.0] - 2026-08-26

### Miscellaneous Tasks

- Release v0.20.0
## [0.19.0] - 2026-08-26

### Bug Fixes

- HistoryPage status colors for all status strings
- HistoryPage status colors for all status strings (#41)

### Features

- Configurable pull timeout + registry-aware digest improvements (#40)
- Registry-aware check_remote_digest with ImageRef struct
- Remove_old_image after updates + cleanup_worker for dangling images
- Registry-aware digest check + dangling image cleanup (#42)
- Registry push target, digest resolution fix, progress cleanup
- Registry push target, digest resolution fix, progress cleanup (#44)

### Miscellaneous Tasks

- Merge main into develop after v0.17.5
- Merge main into develop after HistoryPage status colors fix
- Rustfmt formatting + clippy fixes
- Merge main into develop after registry-aware digest + cleanup
- Remove dead auto_update_worker module
- Remove dead auto_update_worker module (#43)
- Merge main into develop after removing dead auto_update_worker
- Bump version to 0.18.0
- Release v0.18.0
- Bump version to 0.19.0
## [0.17.5] - 2026-08-26

### Bug Fixes

- Refresh history and config after update completes

### Features

- Add configurable pull timeout setting
- Use pull timeout, prune dangling images, and improve update pipeline

### Miscellaneous Tasks

- Merge main into develop after v0.17.4
- Sync Cargo.lock version to 0.17.4
## [0.17.4] - 2026-08-23

### Bug Fixes

- Redirect to OIDC login when session expires
- Merge session-expiry-redirect into develop

### Features

- Add tracing logs to image update checks + fix check_all redundant Docker calls (#38)

### Miscellaneous Tasks

- Merge main into develop after v0.18.0 release and auto-logout (#37)
- Merge main into develop after v0.17.2
- Merge main into develop to align branches
- Bump version to 0.17.4

### Other

- V0.17.4 (#39)
## [0.17.3] - 2026-08-23

### Miscellaneous Tasks

- Release v0.17.3
## [0.17.2] - 2026-08-19

### Miscellaneous Tasks

- Release v0.17.2
## [0.18.1] - 2026-08-19

### Bug Fixes

- Redirect to OIDC login when session expires
- Session-expiry-redirect

### Features

- Implement automatic session logout with idle timeout and sliding refresh (#37)
## [0.17.1] - 2026-07-27

### Miscellaneous Tasks

- Release v0.17.1
## [0.18.0] - 2026-07-27

### Bug Fixes

- Mobile stack grid — expanded stacks span full row without overflow
- Digest verification before pull, prune_images per policy, pull timeout, update_check_worker default 24h cron
- Auto_update_worker tight loop — sleep en vez de interval.tick()
- Populate old_digest and new_digest in update history entries
- Evaluate cron expression in local timezone instead of UTC
- Round cron check time to start of minute (fix tick timing mismatch)

### Features

- Add cron preset for daily at 4:00
- *(update-check)* Show last/next check times based on cron config

### Miscellaneous Tasks

- Fix clippy warnings (unused results, dead_code lint)

### Other

- V0.17.0
- V0.18.0

### Refactor

- Remove env-var config overrides, simplify notifications to Settings-only
- Deadpool-sqlite, extract common helpers, split DashboardPage, mobile stack grid
- Remove auto-update, unify update system under update-check cron
## [0.17.0] - 2026-07-18

### Bug Fixes

- Remove duplicate dashboard notifications rendered in App.tsx and DashboardPage

### Features

- Dashboard UI refinements (#12)
- Container logs SSE streaming with live viewer modal

### Miscellaneous Tasks

- Release v0.17.0

### Other

- 0.16.0 (#13)

### Styling

- Mobile dashboard refinements, theme in ConfigPage, update docs (#14)
## [0.16.0] - 2026-07-18

### Bug Fixes

- Extraer PolicyActionButton a componente independiente, añadir política global
- Extraer PolicyActionButton a componente externo, eliminar import no usado

### Features

- Per-container update policies, default policy config, Matrix notifications on state changes
- Merge feature/container-policy-notifications into develop

### Other

- V0.16.0
## [0.15.0] - 2026-07-17

### Features

- Update-check cron, policy per container, navegación 3 vistas, eliminar CheckConfigPage

### Miscellaneous Tasks

- Bump version to 0.15.0

### Other

- Merge v0.14.0 into develop
- V0.15.0
## [0.14.0] - 2026-07-17

### Bug Fixes

- Sse-state-persistence
- Switch stopPropagation on monitoring toggle in dashboard header
- Merge switch stopPropagation
- Merge main into develop (switch stopPropagation)

### Features

- Stack menu táctil con botón en móvil y reorden de acciones
- Menú containers táctil con botón en móvil, reorden de acciones
- *(dashboard-persistence)* Dashboard redesign, backend persistence refactor, SQLite db module
- Merge dashboard-persistence into develop
- *(monitoring)* Per-container monitoring toggle with Switch in dashboard
- Merge monitoring-toggle into develop
- Remove AlertsPage — monitoring consolidado en Dashboard
- Update-check cron + políticas de actualización por contenedor
- Merge feature/remove-alerts-page into develop

### Miscellaneous Tasks

- Bump version to 0.14.0

### Other

- Merge v0.11.0 into develop
- V0.11.0
- V0.12.0
- V0.13.0
- V0.14.0
## [0.11.0] - 2026-07-15

### Bug Fixes

- Merge frontend-build-fixes into develop
- Permisos data/, persistencia settings, rutas config y eliminacion StacksPage
- Merge matrix-settings-persistence into develop
- Anadir tracing al flujo de alertas y notificaciones para diagnosticar fallos
- Merge alerts-tracing into develop
- Notify_* ignora respuestas HTTP 4xx/5xx (errores silenciosos)
- Merge notify-http-status into develop
- Persistencia de estado SSE del dashboard al cambiar de pestaña
- Persistencia de estado SSE del dashboard al cambiar de pestaña
- Merge sse-state-persistence into develop
- Token visible, Matrix r0, dangling filter, cache en App

### Features

- Merge feature/fix/token-matrix-dangling-cache into develop

### Miscellaneous Tasks

- Bump version to 0.10.1
- Bump version to 0.11.0
## [0.10.4] - 2026-07-14

### Bug Fixes

- Notify_* ignora respuestas HTTP 4xx/5xx (errores silenciosos)
- Notify-http-status
## [0.10.3] - 2026-07-14

### Bug Fixes

- Anadir tracing al flujo de alertas y notificaciones para diagnosticar fallos
- Alerts-tracing
## [0.10.2] - 2026-07-14

### Bug Fixes

- Permisos data/, persistencia settings, rutas config y eliminacion StacksPage
- Matrix-settings-persistence
## [0.10.1] - 2026-07-14

### Bug Fixes

- Build frontend - searchQuery state faltante y scrollArea en Modal
- Frontend-build-fixes
## [0.10.0] - 2026-07-14

### Features

- Export/import de configuración
- Stacks management, image prune, webhooks y refactor de submodulos
- Merge feature/stacks-prune-webhooks into develop

### Miscellaneous Tasks

- Bump version to 0.10.0
- Update Cargo.lock for v0.10.0

### Other

- Merge v0.9.0 into develop
- V0.10.0
## [0.9.0] - 2026-07-13

### Bug Fixes

- Restaurar ContainerImport en events.rs para tests

### Features

- Tests masivos, vista de imágenes y filtros en dashboard
- Merge feature/tests-images-dashboard into develop

### Miscellaneous Tasks

- Resolve Cargo.lock merge conflict
- Bump version to 0.9.0

### Other

- V0.8.0
- V0.9.0

### Styling

- Cargo fmt y fix clippy
## [0.8.0] - 2026-07-13

### Features

- Add search filter and column sorting to dashboard
- Merge feature/search-sort-dashboard into develop

### Miscellaneous Tasks

- Bump version to 0.8.0
- Update lockfile and vampus config for 0.8.0

### Other

- Merge v0.7.0 into develop
## [0.7.0] - 2026-07-13

### Bug Fixes

- Merge auto-update-pull-check into develop
- Gf-publish and gf-hotfix-publish use {{var}} instead of

### Features

- Remove redundant Stack column from dashboard table
- Merge feature/remove-stack-column into develop

### Miscellaneous Tasks

- Bump version to 0.7.0

### Other

- Align main with develop (cargo fmt)
- V0.7.0

### Styling

- Cargo fmt
## [0.6.1] - 2026-07-13

### Bug Fixes

- Unificar autenticación frontend a cookies de sesión OIDC
- Auto-update worker - check digest before pulling images
- Auto-update worker - check digest before pulling images

### Documentation

- Actualizar todo.md con el estado real del proyecto

### Miscellaneous Tasks

- Fase 1 limpieza - eliminar terminal.rs, mover health_h a main.rs
- Fase 2 limpieza - mover config/history handlers a sus módulos
- Fase 3 limpieza - extraer persistence.rs de workers.rs

### Other

- Merge v0.6.0 into develop
## [0.6.0] - 2026-07-12

### Bug Fixes

- Merge fix-update-icon-persistence into develop
- Mostrar siempre nombre de imagen en lugar de hash sha256
- Recuperar nombre de imagen via inspect_container cuando Docker devuelve sha256

### Features

- Tareas programadas con soporte para stacks y notificaciones
- Fase 2 - rollback en tareas programadas

### Miscellaneous Tasks

- Bump version to 0.6.0

### Other

- Merge v0.5.1 into develop
- V0.6.0
## [0.5.2] - 2026-07-12

### Bug Fixes

- Has_update nunca se limpia tras check/update
- Fix-update-icon-persistence
## [0.5.1] - 2026-07-12

### Bug Fixes

- Detección precisa de actualizaciones + iconos PWA

### Miscellaneous Tasks

- Bump version to 0.5.1
- Regenerate Cargo.lock for v0.5.1

### Other

- Merge v0.5.0 into develop
- Merge develop into main
- V0.5.1
## [0.5.0] - 2026-07-11

### Bug Fixes

- Remove unused config state variable from ConfigPage
- Show user name instead of UUID in header

### Features

- Add Settings types and FILE_SETTINGS constant
- Add Settings to AppState with JSON persistence
- Add PUT /api/config endpoint with settings-aware handler
- Workers and notifications are settings-aware
- Rewrite ConfigPage with Telegram, Matrix and Auto-update controls

### Miscellaneous Tasks

- Bump version to 0.5.0

### Other

- Merge v0.4.0 into develop
- Merge develop into main
- V0.5.0
## [0.4.0] - 2026-07-11

### Features

- Improve dashboard update flow and container menus
- Merge feature/smart-update into develop

### Miscellaneous Tasks

- Bump version to 0.4.0

### Other

- Merge v0.3.0 into develop
- Merge develop into main
- V0.4.0
## [0.3.0] - 2026-07-11

### Features

- Responsive UI with mobile card views
- Merge feature/responsive-ui into develop

### Miscellaneous Tasks

- Bump version to 0.3.0

### Other

- Merge v0.2.0 into develop
- V0.3.0
## [0.2.0] - 2026-07-11

### Bug Fixes

- Update jsonwebtoken 9 -> 10 with rust_crypto + commit Cargo.lock
- Use standard OIDC state parameter instead of custom state_id

### Documentation

- Add GIT_FLOW.md and gitflow recipes to justfile

### Features

- Merge feature/oidc-only-auth into develop
- Massive cleanup and simplification
- Merge cleanup-and-simplify into develop

### Miscellaneous Tasks

- Add alloy.container.example and stop tracking alloy.container with secrets

### Other

- V0.2.0
- V0.2.0
## [0.1.1] - 2026-07-11

### Bug Fixes

- Update jsonwebtoken 9 -> 10 with rust_crypto + commit Cargo.lock
## [0.1.0] - 2026-07-11

### Features

- Implement PocketID OIDC as the only authentication method
- Implement PocketID OIDC as the only authentication method

### Miscellaneous Tasks

- Initial project setup with .gitignore
