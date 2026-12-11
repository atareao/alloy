## MODIFIED Requirements

### Requirement: Las JWKS cacheadas MUST caducar por TTL y refrescarse perezosamente

`JwtValidator` MUST registrar el instante de la última `fetch_jwks()` y MUST considerar la caché caducada cuando transcurre el TTL configurado. `validate_token` MUST refrescar las JWKS antes de validar cuando la caché esté caducada. El TTL MUST ser configurable; el valor por defecto MUST ser 15 minutos. La caducidad por TTL y el refresco por `kid` desconocido MUST combinarse: una caché caducada se refresca una sola vez aunque el `kid` del token sea nuevo, y el resultado del refresco MUST ser el que se use para validar.

#### Scenario: Caché fresca no refresca

- **GIVEN** un validador con TTL de 60 s y una caché obtenida hace 10 s
- **WHEN** se invoca `validate_token(token)` con un `kid` conocido
- **THEN** no llama a `fetch_jwks()`

#### Scenario: Caché caducada refresca

- **GIVEN** un validador con TTL de 60 s y una caché obtenida hace más de 60 s
- **WHEN** se invoca `validate_token(token)`
- **THEN** llama a `fetch_jwks()` antes de validar
- **AND** valida el token con las claves nuevas

#### Scenario: Caché caducada con rotación de clave servida

- **GIVEN** un validador con TTL corto cuya caché contiene solo la clave de `kid` `"old"` y fue obtenida antes del TTL
- **AND** el issuer ha rotado su JWKS y ahora publica solo la clave de `kid` `"new"`
- **AND** un token firmado con la clave de `kid` `"new"`
- **WHEN** se invoca `validate_token(token)`
- **THEN** detecta la caché caducada, llama a `fetch_jwks()` exactamente una vez y valida el token con la clave `"new"` devolviendo sus claims
- **AND** no realiza refetch adicional por el `kid` nuevo (la caducidad y el `kid` desconocido no suman dos fetch)
- **AND** la caché queda con la clave `"new"`
