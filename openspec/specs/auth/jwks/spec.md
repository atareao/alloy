# auth/jwks Specification

## Purpose
Define el ciclo de vida de las JWKS del issuer OIDC en `JwtValidator`: cache en memoria, caducidad por TTL y refresco ante un `kid` no reconocido, de modo que una rotación de clave del IdP no rompa el login hasta reiniciar el proceso.

## Requirements

### Requirement: El validador MUST refrescar las JWKS ante un `kid` desconocido

Al validar un token, `JwtValidator::validate_token` MUST leer el `kid` de la cabecera JWS. Si el `kid` está presente y no coincide con ninguna clave cacheada, MUST invocar `fetch_jwks()` como máximo una vez (sujeto al throttle y al single-flight de la requirement de coalescencia) y reintentar la validación una única vez con las claves nuevas. Si tras el refresco el `kid` sigue sin coincidir, MUST devolver error (`no matching JWK found for token`) sin reintentos adicionales.

#### Scenario: Rotación de clave — kid nuevo se resuelve sin reinicio

- **GIVEN** una caché de JWKS con una única clave de `kid` `"old"`
- **AND** un token firmado con una clave de `kid` `"new"` que el issuer ya publica en su JWKS
- **WHEN** se invoca `validate_token(token)`
- **THEN** detecta que `"new"` no está en caché
- **AND** llama a `fetch_jwks()` una vez
- **AND** valida el token con éxito devolviendo sus claims

#### Scenario: kid desconocido tras el refresco devuelve error

- **GIVEN** una caché con `kid` `"old"`
- **AND** un token con `kid` `"unknown"` que el JWKS del issuer no publica
- **WHEN** se invoca `validate_token(token)`
- **THEN** refresca una vez y falla con `no matching JWK found for token`
- **AND** no realiza más de un refresco

#### Scenario: kid conocido no dispara refresco

- **GIVEN** una caché fresca que contiene la clave de `kid` `"known"`
- **AND** un token firmado con esa clave
- **WHEN** se invoca `validate_token(token)`
- **THEN** valida el token sin llamar a `fetch_jwks()`

#### Scenario: Token sin kid mantiene la iteración sobre la caché

- **GIVEN** una caché fresca con claves válidas
- **AND** un token cuya cabecera no incluye `kid`
- **WHEN** se invoca `validate_token(token)`
- **THEN** intenta la validación contra las claves cacheadas sin exigir refresco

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

### Requirement: El validador MUST conservar el auto-fetch inicial y NOT alterar el arranque ni el flujo OIDC

Con la caché vacía, `validate_token` MUST seguir obteniendo las JWKS en el primer uso. `fetch_jwks()` MUST seguir siendo público e invocado desde `main` al arrancar. El flujo OIDC, la firma/validación de sesión y los códigos de estado MUST permanecer sin cambios.

#### Scenario: Caché vacía auto-fetch en primer uso

- **GIVEN** un `JwtValidator` recién construido con caché vacía
- **AND** un JWKS accesible en el issuer
- **WHEN** se invoca `validate_token(token)`
- **THEN** obtiene las JWKS y valida el token

#### Scenario: fetch_jwks sigue disponible para el arranque

- **GIVEN** el arranque de `main`
- **WHEN** se llama a `jwt_validator.fetch_jwks()`
- **THEN** la llamada compila y funciona como hoy (misma firma pública)

### Requirement: El validador MUST coalescer y acotar los refrescos de JWKS

`JwtValidator` MUST garantizar que no hay más de un `fetch_jwks()` en vuelo a la vez (single-flight). Tras adquirir el gate de refresco, MUST re-evaluar la necesidad de refresco con el estado actual de la caché antes de lanzar el fetch, de modo que las peticiones concurrentes que esperaban no repitan el trabajo ya hecho.

Todo refresco disparado desde `validate_token` MUST registrar su instante. Un refresco motivado por un `kid` desconocido sobre una caché no caducada MUST permitirse como máximo una vez por ventana de `min_refetch_interval` (por defecto 5 s). Dentro de la ventana, `validate_token` MUST NOT invocar `fetch_jwks()` y MUST devolver `no matching JWK found for token` si el `kid` no está en caché.

La caducidad por TTL MUST NOT quedar bloqueada por el throttle: una caché caducada MUST refrescarse aunque la ventana esté activa. `fetch_jwks()` invocado directamente (arranque) MUST NOT armar el throttle.

`min_refetch_interval` MUST ser configurable por constructor; el valor por defecto MUST ser 5 s.

#### Scenario: Validaciones concurrentes con kid desconocido comparten un único refresco

- **GIVEN** una caché fresca con `kid` `"old"` y el JWKS del issuer publicando solo `"old"`
- **AND** N validaciones concurrentes de tokens con `kid` `"attacker-N"` distinto cada una
- **WHEN** todas invocan `validate_token` a la vez
- **THEN** el servidor JWKS recibe exactamente un hit
- **AND** todas devuelven `no matching JWK found for token`

#### Scenario: Kid desconocido dentro de la ventana no repite el refresco

- **GIVEN** un refresco por `kid` desconocido ya realizado hace menos de `min_refetch_interval`
- **AND** la caché no ha caducado
- **WHEN** llega otro token con otro `kid` desconocido
- **THEN** `validate_token` no invoca `fetch_jwks()`
- **AND** devuelve `no matching JWK found for token`

#### Scenario: Ventana vencida permite reintentar el refresco

- **GIVEN** el último refresco desde `validate_token` ocurrió hace más de `min_refetch_interval`
- **AND** la caché contiene `"old"` y el issuer ahora publica `"new"`
- **WHEN** se valida un token con `kid` `"new"`
- **THEN** invoca `fetch_jwks()`, valida con éxito y la caché queda con `"new"`

#### Scenario: El refresco por TTL no queda bloqueado por el throttle

- **GIVEN** una caché caducada por TTL y un refresco previo dentro de la ventana
- **WHEN** se valida cualquier token
- **THEN** invoca `fetch_jwks()` antes de validar

#### Scenario: El fetch del arranque no arma el throttle

- **GIVEN** un validador cuyo `fetch_jwks()` fue invocado directamente al arrancar
- **WHEN** se valida un token con un `kid` que el issuer publica pero aún no estaba cacheado
- **THEN** se permite el refresco de rotación (no se trata como dentro de la ventana)
