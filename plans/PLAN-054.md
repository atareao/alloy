# PLAN-054: Fix False Positive Update Detection for alloy/traefik

**Issue:** #301

## Overview

Fix spurious "pending update" status for containers that are already running the latest image version. Containers like `alloy` and `traefik` were showing `has_update = true` even when their local `image_id` matched the remote `config_digest`, because the persisted `last_remote_digest` in the database was stale.

## Root Cause

The `last_remote_digest` column stores the last verified remote config digest. However:
1. After a degraded resolution, `persist_last_remote_digest_after_recreate` inspects the running container — but if inspect fails, it returned early without persisting anything, leaving the old (stale) value.
2. The scheduler's `check_and_apply_all` loads `last_remote_digest` from DB and uses it as `local_ref` for `needs_update()`. If stale, it compares wrong baseline → false positive.
3. The manual update handler (`update_container_h`) has the same issue: it loads `last_remote_digest` from DB as fallback.

## Files Modified

- `backend/src/workers/scheduler.rs` - `compute_update_decision` now uses `image_id` as primary reference
- `backend/src/updates/handlers.rs` - `update_container_h` uses `image_id` as primary reference; removed dead code `apply_policies_background`; fixed import consistency
- `backend/src/updates/registry_auth.rs` - Fixed clippy warnings (empty line after doc comment, unused variable)

## Tasks

- [x] **Test**: `needs_update` with `image_id` matching remote → returns `false`
- [x] **Test**: Scheduler reseeds `last_remote_digest` when it diverges from `image_id`
- [x] **Test**: Manual update handler returns `already-up-to-date` when `image_id` matches remote
- [x] **Test**: `persist_last_remote_digest_after_recreate` always persists valid config digest
- [x] **Test**: Degraded resolution + inspect failure → logs error but doesn't corrupt DB
- [x] **Integration**: Full scheduler cycle with stale `last_remote_digest` → no false positive
- [x] **Integration**: Manual update on up-to-date container → no pull/recreate
- [x] **Verification**: `cargo test` (761 passed)
- [x] **Verification**: `cargo clippy -- -D warnings` (clean)
- [x] **Verification**: `cargo fmt --check` (clean)
- [x] **GitHub Issue**: Created #301
- [x] **OpenSpec Archive**: Change proposal archived (manual cleanup after archive tool failure)

## Acceptance Criteria

1. ✅ `alloy` and `traefik` (or any container) with current `image_id` = remote `config_digest` show `has_update = false`
2. ✅ History table shows `old_digest == new_digest` only when a real update occurred
3. ✅ `last_remote_digest` in DB always matches the running container's `image_id` after any successful recreate
4. ✅ No regression: containers with genuine updates still detected and processed correctly