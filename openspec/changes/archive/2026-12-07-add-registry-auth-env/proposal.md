# Proposal

## Why

Add support for a direct environment variable `ALLOY_REGISTRY_AUTH_JSON` to provide registry authentication credentials without needing Docker secrets, file mounts, or `DOCKER_CONFIG`. This simplifies deployment on systems where Podman secrets or bind mounts are inconvenient.

## What Changes

- Add support for `ALLOY_REGISTRY_AUTH_JSON` environment variable in `backend/src/updates/registry_auth.rs`
- The env var should contain valid Docker config JSON: `{"auths":{"<host>":{...}}}`
- The env var should be checked FIRST in `credentials_for_registry()`, taking priority over `DOCKER_CONFIG`, `~/.docker/config.json`, `/root/.docker/config.json`, and the Podman secret

## Capabilities

### Modified Capabilities

- `updates/registry-auth`: Add new env var source `ALLOY_REGISTRY_AUTH_JSON` in credentials resolution order

## Impact

- `backend/src/updates/registry_auth.rs` — add env var check in `credentials_for_registry()`
- No breaking changes; new opt-in feature
- Docs: `docs/deploy-co1.md`, `docs/registry-auth-digest.md`

