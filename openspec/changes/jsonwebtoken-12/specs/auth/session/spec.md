## ADDED Requirements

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
