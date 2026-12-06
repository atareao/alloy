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

### Requirement: La construcción de la clave HMAC MUST tener un único punto

`hmac_encoding_key(secret: &str) -> Option<EncodingKey>` y `hmac_decoding_key(secret: &str) -> Option<DecodingKey>` MUST ser las únicas funciones de producción que invocan `EncodingKey::from_secret` / `DecodingKey::from_secret`. Devolverán `None` si el secreto está vacío o solo espacios.

#### Scenario: Secreto válido produce claves

- **Given** el secreto `"secreto-valido"`
- **When** se invocan `hmac_encoding_key` y `hmac_decoding_key`
- **Then** ambas devuelven `Some(_)`

#### Scenario: Secreto vacío o en blanco no produce claves

- **Given** el secreto `""` y el secreto `"   "`
- **When** se invocan `hmac_encoding_key` y `hmac_decoding_key`
- **Then** ambas devuelven `None`

#### Scenario: Ningún otro punto de producción construye la clave

- **When** se busca `from_secret` en `backend/src` excluyendo los tests
- **Then** solo aparece dentro de `hmac_encoding_key` y `hmac_decoding_key`

### Requirement: Las claves HMAC MUST cachearse en AppState

`AppState` MUST contener un `Arc<SessionKeys>` construido una vez a partir de la configuración al arrancar, y los handlers MUST usar esas claves cacheadas en lugar de invocar `from_secret` por request. El middleware MUST recibir `Arc<SessionKeys>` por extensiones del request, no el secreto en claro.

#### Scenario: Claves presentes con secreto válido

- **Given** un `AppState` construido con un secreto válido
- **When** se inspecciona `state.session_keys`
- **Then** `encoding` y `decoding` son `Some(_)`

#### Scenario: Claves ausentes con secreto vacío

- **Given** un `AppState` construido con `oidc_client_secret = Some("")`
- **When** se inspecciona `state.session_keys`
- **Then** `encoding` y `decoding` son `None`

### Requirement: El contrato de secreto vacío MUST mantenerse

Con `SessionKeys` vacío (secreto en blanco), emitir una sesión o un ticket SSE MUST responder `500` y validar una sesión o un ticket MUST responder `401`.

#### Scenario: Emisión falla en cerrado

- **Given** un `AppState` con secreto vacío
- **When** se completa un login o se pide `GET /api/auth/sse-token`
- **Then** la respuesta es `500`

#### Scenario: Validación falla en cerrado

- **Given** un `AppState` con secreto vacío
- **When** se llama a `GET /api/auth/me` o a `GET /api/stream?token=...`
- **Then** la respuesta es `401`

#### Scenario: Flujo normal intacto

- **Given** un `AppState` con secreto válido
- **When** se completa el login y se llaman `/api/auth/me` y `/api/auth/sse-token`
- **Then** las respuestas son `200 OK` y la sesión deslizante se refresca igual que antes

### Requirement: Las restas de expiración MUST ser saturantes

Todo cálculo de tiempo transcurrido o remanente en las comprobaciones de expiración de sesión MUST usar `saturating_sub`, de modo que un `iat`/`last_active` posterior a `now` se trate como tiempo transcurrido cero en lugar de desbordar.

#### Scenario: Timestamps futuros no expiran la sesión

- **Given** un `SessionClaims` firmado válidamente con `last_active` e `iat` diez minutos en el futuro
- **When** se llama a `GET /api/auth/me`
- **Then** la respuesta es `200 OK` con `authenticated: true`
- **And** `idle_remaining_secs` y `session_remaining_secs` son mayores que cero
- **And** el proceso no panickea

#### Scenario: Timestamps futuros no disparan el refresco deslizante

- **Given** un `SessionClaims` con `last_active` en el futuro e `iat` en el futuro
- **When** una petición atraviesa el middleware
- **Then** no se refresca la cookie (`now.saturating_sub(last_active) == 0` no supera el umbral)
- **And** el proceso no panickea

#### Scenario: Tokens con tiempos normales no cambian

- **Given** un token con `iat` y `last_active` en el pasado dentro de los límites
- **When** se valida la sesión
- **Then** el comportamiento es idéntico al actual (200 mientras no se supere idle/max)

### Requirement: No MUST quedar restas no saturantes en producción

Las restas de timestamps en `backend/src/auth.rs` fuera de los tests MUST usar `saturating_sub`.

#### Scenario: Revisión estática

- **When** se busca `now - claims.` en `backend/src/auth.rs` excluyendo tests
- **Then** no hay resultados
