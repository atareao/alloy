# Tasks: registry-auth-challenge-parse

## RED — tests que fallan

- [x] `test_parse_challenge_bearer_prefix`: header real de Gitea → realm y service correctos.
- [x] `test_parse_challenge_without_scheme`: sin prefijo → mismo resultado (compatibilidad).
- [x] `test_parse_challenge_without_service`: `service = None`.
- [x] `test_parse_challenge_basic`: `Basic realm="..."` → realm con el texto, service `None`, sin panic.
- [x] `test_token_url_for_uses_challenge_service`: usa `container_registry`; sin service cae a `<host>`.
- [x] `test_parse_challenge_quoted_values_with_commas`: valor con coma dentro de comillas no se parte.
- [x] Regresión: los tests de `authenticated_manifest`/`fetch_manifest_digests` de #236 siguen verdes.

## GREEN — implementación mínima

- [x] `parse_challenge` + `Challenge` en `digest.rs`; `parse_realm` como envoltorio o eliminado.
- [x] `token_url_for` con `&Challenge`; `authenticated_manifest` usa ambos.
- [x] `cargo test` y `just check` en verde.

## REFACTOR

- [x] Sin duplicar el bucle de parseo; sin `unwrap()`; clippy `-D warnings` limpio.
- [x] Doc-comment del parser con el formato RFC 7235 aceptado.

## Revisión y cierre

- [x] `@rust-reviewer` sobre el diff.
- [x] `docs/registry-auth-digest.md`: nota de challenge por pares y `service` del header.
- [ ] E2E en co1: `POST /api/check-update/<container>` sobre imagen de `gitea.territoriolinux.es` → `Resolved` (sin WARN `DEGRADED`).
- [ ] PR a `develop` (`🐛 fix(digest): ...`, `Closes #240`).
