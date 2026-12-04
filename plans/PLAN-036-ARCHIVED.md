# PLAN-036 — Implementation Plan

> ⚠️ **Superado por #229 (2026-12-04).** `ALLOY_COMPOSE_STACKS_DIR` ya no existe y el mount `/stacks:ro` es incorrecto: los labels de Dockge apuntan a `/opt/stacks/<project>` (path interno de Dockge). Mapeo vigente en `docs/compose-inline-configs.md` (sección despliegue): `/home/lorenzo/docker:/home/lorenzo/docker:ro` + `/home/lorenzo/docker/dockge/stacks:/opt/stacks:ro`. No requiere redeploy de `matrix`.

## Goals
- Deploy the alloy stack on co1 repository infrastructure with a read-only mount at `/home/lorenzo/docker/dockge/stacks:/stacks:ro` and environment variable `ALLOY_COMPOSE_STACKS_DIR=/stacks` so that vector/quantum/matrix/hookbridge updates succeed.
- Ensure the deployment does not break existing functionality and that the stack can be installed via `qctl install --stacks-root ~/.config/containers/available`.
- Verify the environment variable is correctly propagated and that `recreate_container` works end‑to‑end with inline compose configs.
- Prepare release steps (version bump, tag) and close issue #222 after release.
- Implement the four follow‑up items (default_rollback_on_failure, FailedStopped semantics, docker logs observability, config preservation marker) via separate change proposals.

## Architectural Map
- The alloy stack provides a `PUT /containers/{id}/archive` endpoint; `recreate_container` reads compose‑inline configs from labels, interpolates `${VAR}` using the stack’s `.env`, and archives the container tarball.
- Stack definition lives in `/home/lorenzo/docker/dockge/stacks/alloy.yml` (read‑only mount).
- The environment variable is set in the container’s environment section, pointing to the mounted directory.
- Deployment adds the stack to the co1 repo’s stack directory and makes it discoverable by `qctl`.
- No source code changes are required; only stack configuration and environment are modified.

## Technical Tasks

### TDD
- Run existing test suites (`cargo test` for Rust, `pnpm test` for React) to confirm green status after stack addition. No new tests required.

### Audit
- Execute `@rust-reviewer` on the stack YAML and related config files to verify syntax, permissions, and absence of secret exposure.
- Execute `@react-reviewer` on any UI changes that might be affected by the new environment variable.

### Deployment
1. Ensure `/home/lorenzo/docker/dockge/stacks` directory exists and is owned by the runner user.
2. Create/modify `alloy.yml` in that directory with the current layout (superseded #229): a read-only mount `/home/lorenzo/docker:/home/lorenzo/docker:ro` plus the Dockge remap `/home/lorenzo/docker/dockge/stacks:/opt/stacks:ro`. **No** environment variable (removed).
3. Run `qctl install --stacks-root ~/.config/containers/available` to make the stack available.
4. Verify installation with `qctl status --stacks ~/.config/containers/available/alloy`.

### Release
1. Merge `develop` into `main` (if not already) and trigger the release workflow.
2. Bump version in `Cargo.toml` (and `package.json` if applicable), create a Git tag, and push.
3. Run CI release pipeline to publish the new version.

### Follow‑ups (each requires its own change proposal)
- [ ] **Follow‑up #1 — `default_rollback_on_failure` config flag**: SDD proposal created (`openspec/changes/default-rollback-on-failure/`), awaiting user approval. When approved: TDD RED→GREEN→REFACTOR → archive.
- [ ] **Follow‑up #2 — `FailedStopped` semantics**: requires its own change proposal.
- [ ] **Follow‑up #3 — observability in `docker logs`**: requires its own change proposal.
- [ ] **Follow‑up #4 — "configs preserved" marker**: requires its own change proposal.

## Deliverables
- Updated stack definition file `alloy.yml` with correct mount and env var.
- Documentation update in `docs/compose-inline-configs.md` describing the new env var and stack deployment steps.
- Verification checklist: `just check`, `cargo test`, `qctl install`, manual test of `recreate_container` with inline configs.
- Release notes and closure of issue #222.

