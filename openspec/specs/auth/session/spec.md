# auth/session Specification

## Purpose
This capability covers server-side session expiry enforcement: rejecting idle sessions and sessions past their maximum duration, handling invalid or missing tokens gracefully, and marking the session cookie `Secure`. It guarantees that stale sessions cannot keep accessing the API and that session cookies follow secure transport rules.

## Requirements

### Requirement: auth_me enforces session idle timeout
The `/api/auth/me` endpoint MUST reject sessions whose idle time exceeds `session_idle_timeout_minutes` by returning HTTP 401 with `session_expired: true`.

#### Scenario: Active session returns authenticated
- **Given** a valid session cookie with `last_active` within idle timeout and `iat` within max duration
- **When** `GET /api/auth/me` is called
- **Then** the response is `200 OK` with `authenticated: true`
- **And** the response includes `session.idle_remaining_secs > 0`
- **And** the response includes `session.session_remaining_secs > 0`

#### Scenario: Session rejected after idle timeout
- **Given** a valid session cookie with `last_active` set to 31 minutes ago
- **And** `session_idle_timeout_minutes` is 30
- **When** `GET /api/auth/me` is called
- **Then** the response is `401 Unauthorized`
- **And** `body.session_expired` is `true`
- **And** `body.detail` contains "inactivity timeout"

### Requirement: auth_me enforces session max duration
The `/api/auth/me` endpoint MUST reject sessions whose total lifetime exceeds `session_max_duration_hours` by returning HTTP 401 with `session_expired: true`.

#### Scenario: Session rejected after max duration
- **Given** a valid session cookie with `iat` set to 25 hours ago
- **And** `session_max_duration_hours` is 24
- **When** `GET /api/auth/me` is called
- **Then** the response is `401 Unauthorized`
- **And** `body.session_expired` is `true`
- **And** `body.detail` contains "maximum duration"

### Requirement: auth_me handles invalid or missing tokens gracefully
The `/api/auth/me` endpoint MUST return `200 OK` with `authenticated: false` (not a 401) for invalid, malformed, or absent session tokens.

#### Scenario: Invalid token returns unauthenticated
- **Given** a malformed or tampered session cookie
- **When** `GET /api/auth/me` is called
- **Then** the response is `200 OK` with `authenticated: false`
- **And** `session_expired` is not present

#### Scenario: No cookie returns unauthenticated
- **Given** no session cookie
- **When** `GET /api/auth/me` is called
- **Then** the response is `200 OK` with `authenticated: false`

### Requirement: La cookie de sesión MUST marcarse `Secure`

La cookie `session` creada tras un login OIDC MUST marcarse `Secure` (además de `HttpOnly` y
`SameSite=Lax`), de modo que el navegador solo la envíe por HTTPS. Para desarrollo local servido
por HTTP plano MUST poder desactivarse explícitamente mediante la variable de entorno
`ALLOW_INSECURE_COOKIES=1` (por defecto **activado**, es decir, cookie `Secure`).

#### Scenario: Producción (por defecto)

- **Given** el servidor sin `ALLOW_INSECURE_COOKIES`
- **When** se completa el login y se emite la cookie `session`
- **Then** la cabecera `Set-Cookie` incluye `Secure`, `HttpOnly` y `SameSite=Lax`

#### Scenario: Desarrollo local en HTTP

- **Given** el servidor con `ALLOW_INSECURE_COOKIES=1`
- **When** se emite la cookie `session`
- **Then** la cabecera `Set-Cookie` incluye `HttpOnly` y `SameSite=Lax` pero NO `Secure`

### Requirement: cookie crate dependency SHALL be 0.18.3

The `cookie` crate dependency SHALL be version 0.18.3 (security update from 0.18.1).

#### Scenario: Dependency version verified

- **GIVEN** the backend `Cargo.toml` and `Cargo.lock`
- **WHEN** checking the `cookie` crate version
- **THEN** it SHALL be 0.18.3
- **AND** all existing auth/session tests pass without modification

### Requirement: The session HMAC secret MUST NOT be empty

Session JWTs and SSE tickets SHALL only be signed or verified with a non-empty HMAC secret.

- Signing a session token or an SSE ticket with an empty secret MUST fail without emitting a token, and the issuing endpoint MUST respond `500`.
- Verifying a session token or an SSE ticket with an empty secret MUST reject the request with `401`.
- No JWT SHALL be signed or verified with an empty HMAC key.

#### Scenario: Valid secret keeps session and SSE flows working

- **GIVEN** a non-empty `OIDC_CLIENT_SECRET`
- **WHEN** a login completes and `GET /api/auth/me` and `GET /api/auth/sse-token` are called
- **THEN** the session cookie is issued
- **AND** both endpoints respond `200 OK`

#### Scenario: Empty secret fails closed when issuing tokens

- **GIVEN** an empty session HMAC secret
- **WHEN** a session token or an SSE ticket is about to be signed
- **THEN** the signing fails and no token is produced
- **AND** the issuing endpoint responds `500`

#### Scenario: Empty secret rejects validation

- **GIVEN** an empty session HMAC secret
- **WHEN** a session cookie or an SSE ticket is validated
- **THEN** the request is rejected with `401`
- **AND** no claim of the rejected token is trusted

#### Scenario: Empty HMAC key is rejected by construction

- **GIVEN** an empty byte sequence as HMAC secret
- **WHEN** an encoding or decoding key is built from it
- **THEN** the construction returns an error
- **AND** it does not produce a usable key
