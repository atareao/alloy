# Spec Delta: auth/session — cookie crate 0.18.1 → 0.18.3

## ADDED Requirements

### Requirement: cookie crate dependency SHALL be 0.18.3

The `cookie` crate dependency SHALL be version 0.18.3 (security update from 0.18.1).

#### Scenario: Dependency version verified

- **GIVEN** the backend `Cargo.toml` and `Cargo.lock`
- **WHEN** checking the `cookie` crate version
- **THEN** it SHALL be 0.18.3
- **AND** all existing auth/session tests pass without modification

## MODIFIED Requirements

All existing requirements from `openspec/specs/auth/session/spec.md` remain valid and unchanged:
- auth_me enforces session idle timeout
- auth_me enforces session max duration
- auth_me handles invalid or missing tokens gracefully
- La cookie de sesión MUST marcarse `Secure`

## Security Impact

The 0.18.3 update fixes a nonce-reuse vulnerability in **private (encrypted) cookies** after process fork. Alloy uses signed cookies for sessions, so the direct impact is limited, but the update is required for defense-in-depth and alert clearance.

## Out of Scope

- Upgrade to `cookie` 0.19.x (breaking changes: Rust 2024, MSRV 1.87, `time` removal, API redesign)
- Changes to OIDC flow, JWT validation, or session storage
- Frontend modifications
