# PLAN-001: Update Dependencies & Resolve Issue #225

## Goal
- Update `cookie` crate from 0.18.1 to 0.18.3 in backend.
- Merge PR #224 (dependabot bump) after verification.
- Investigate and fix Issue #225: `check` command appears stuck on container pull ("0 / 0 — 🔍 Verificando..."), and confusion between two `alloy.container` quadlet files (none works).

## Scope / Non-goals
- Do NOT downgrade `alloy` crate from 0.33.1 to 0.32.0 unless PR #224 requires it.
- Do NOT delete PLAN-036-ARCHIVED.md or compose-inline-configs spec unless intentional cleanup.
- Do NOT modify OIDC flow or session cookie signing.
- Preserve existing behavior for inline compose config materialization.

## Milestones
- [ ] Analyze PR #224 diff thoroughly (files listed below).
- [ ] Verify CI status (frontend/pass, test/pass, workflow/pass already checked).
- [ ] Decide merge/reject for PR #224.
- [ ] Investigate Issue #225 logs: auth_middleware SSE handler for /api/stream.
- [ ] Fix `check` command stall (likely lock waiting on container pull).
- [ ] Clarify which `alloy.container` file is correct vs `alloy.container.example`.
- [ ] Implement fix(s); re-run CI/tests.
- [ ] Create `.approved` marker for PR #224 once approved.
- [ ] Archive/delete obsolete files (PLAN-036-ARCHIVED, old spec) only if confirmed intentional.

## Files Changed in PR #224
- `backend/Cargo.toml` (alloy 0.33.1 → 0.32.0)
- `backend/Cargo.lock` (cookie 0.18.1 → 0.18.3; alloy 0.33.1 → 0.32.0)
- `.vampus.yml` (current_version 0.33.1 → 0.32.0)
- `CHANGELOG.md` (entries removed)
- `deploy/co1.compose.example.yaml` (remove DEFAULT_ROLLBACK_ON_FAILURE: "true", remove ALLOY_COMPOSE_STACKS_DIR line)
- `openspec/changes/archive/2026-12-01-compose-inline-configs/.approved` (rename)
- `openspec/changes/archive/2026-12-01-compose-inline-configs/proposal.md` (rename)
- `openspec/changes/archive/2026-12-01-compose-inline-configs/specs/updates/compose-inline-configs/spec.md` (delete)
- `plans/PLAN-035-ARCHIVED.md` → `plans/PLAN-035.md`
- `plans/PLAN-036-ARCHIVED.md` (deleted)

## Tasks
- [ ] Review PR #224 diff thoroughly.
- [ ] Verify CI checks (done: frontend pass, test pass, workflows pass).
- [ ] Assess risk of removing `DEFAULT_ROLLBACK_ON_FAILURE: "true"` and `ALLOY_COMPOSE_STACKS_DIR`.
- [ ] Determine if alloy version bump 0.33.1→0.32.0 is intentional or accidental.
- [ ] Check git log for recent compose-inline-configs work (PLAN-035 archive).
- [ ] Investigate auth_middleware SSE handler logs.
- [ ] Reproduce Issue #225: run `gh check` or equivalent, observe hang.
- [ ] Identify which of `alloy.container` / `alloy.container.example` mounts correctly.
- [ ] Implement fix(s).
- [ ] After fixes, re-run CI and tests.
- [ ] Create `.approved` marker for PR #224 once approved.
- [ ] Archive/delete obsolete files (PLAN-036-ARCHIVED, old spec) only if confirmed intentional.

## Risks / Open Questions
- Why did dependabot bump `alloy` down? Is it a regression?
- Does removing `DEFAULT_ROLLBACK_ON_FAILURE=true` weaken rollback safety?
- Which quadlet file is the canonical one?
- Is the `check` command supposed to process pulls silently?

## Related
- PR #222 (compose-inline-configs)
- Issue #222 (previous)
- docs/compose-inline-configs.md
- `alloy.container` vs `alloy.container.example`

## Current State (from gh commands)
- PR #224: OPEN, author dependabot, no reviewers, no auto-merge.
- CI: frontend pass, test pass, workflows pass.
- Issue #225: open, user reports `check` hangs on container pull, sees only "🔄 Revisando y actualizando containers..." and "0 / 0 — 🔍 Verificando...", confusion between two quadlet files.