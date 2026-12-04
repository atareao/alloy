# Tasks: cookie crate 0.18.1 → 0.18.3

## SDD Phase
- [ ] Create change proposal (`openspec new change cookie-update-0183`) ✓
- [ ] Write `proposal.md` with intent, scope, impact analysis ✓
- [ ] Write spec delta in `specs/auth/session/spec.md` ✓
- [ ] **Await explicit user approval** (create `.approved` marker)

## TDD Phase (Red-Green-Refactor)

### RED — Baseline Tests
- [ ] Run `cd backend && cargo test` — confirm all tests pass (baseline)
- [ ] Run `cd backend && cargo check` — confirm no type errors
- [ ] Run `cd backend && cargo clippy -- -D warnings` — confirm no warnings

### GREEN — Minimal Implementation
- [ ] Update `backend/Cargo.toml`: `cookie = "0.18"` → `cookie = "0.18.3"` (or keep `"0.18"` and run `cargo update -p cookie`)
- [ ] Run `cd backend && cargo update -p cookie` — update `Cargo.lock`
- [ ] Run `cd backend && cargo test` — all tests must pass
- [ ] Run `cd backend && cargo check` — no type errors
- [ ] Run `cd frontend && pnpm run build` — frontend builds (no changes expected)

### REFACTOR — Clean & Consolidate
- [ ] Run `cd backend && cargo clippy -- -D warnings` — zero warnings
- [ ] Run `cd backend && cargo fmt --check` — formatting OK
- [ ] Run `cd frontend && pnpm exec tsc -b` — type check OK
- [ ] Run `cd frontend && pnpm run lint` — lint OK

## Archive Phase
- [ ] Run `openspec archive cookie-update-0183 --yes`
- [ ] Verify `openspec/changes/cookie-update-0183/` is removed
- [ ] Verify spec merged into `openspec/specs/auth/session/spec.md` (if applicable)

## Verification
- [ ] Manual smoke test: login → navigate → logout → verify session behavior
- [ ] Confirm Dependabot alert #78 is resolved (auto-closes on merge)
