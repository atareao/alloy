## ADDED Requirements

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
