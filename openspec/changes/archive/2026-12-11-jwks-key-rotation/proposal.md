# Proposal

## Why

Tras **rotar la clave de firma** del IdP OIDC (Pocket ID v3), Alloy rechaza todos los logins con `Token validation failed: no matching JWK found for token` **hasta reiniciar el contenedor**. La causa es que `JwtValidator` (backend/src/state.rs) cachea las JWKS en memoria **solo cuando están vacías**: no hay TTL ni refetch ante un `kid` desconocido, así que una rotación de clave del IdP deja al proceso validando contra la clave antigua para siempre. Reproducido en dos instancias; reiniciar lo arregla pero es un *workaround*. Issue [#304](https://github.com/atareao/alloy/issues/304).

## What Changes

- `JwtValidator::validate_token` refresca las JWKS ante un `kid` desconocido en la cabecera JWS y reintenta la validación **una sola vez**.
- `JwtValidator` cachea las JWKS con **TTL**: si la caché está caducada, la refresca antes de validar (TTL por defecto 15 min, configurable).
- La caché guarda el `kid` de cada clave para poder compararlo con el `kid` del token.
- Se conserva el **auto-fetch inicial** (caché vacía → fetch en primer uso) y el `fetch_jwks()` invocado desde `main` al arrancar.
- Sin cambios en el flujo OIDC, la firma/validación de sesión, la API ni los códigos de estado.

## Capabilities

### New Capabilities

- `auth/jwks`: ciclo de vida de las JWKS del issuer OIDC en `JwtValidator` (cache en memoria, caducidad por TTL y refresco ante `kid` desconocido), de modo que la rotación de clave del IdP no rompa el login.

### Modified Capabilities

(ninguna)

## Impact

- Código: `backend/src/state.rs` (`JwtValidator` únicamente).
- Tests: unitarios (extracción de `kid`, decisión de refresco, TTL) + integración con un servidor JWKS local (axum) sirviendo `.well-known/jwks.json`.
- Sin cambios: `backend/src/auth.rs`, `backend/src/main.rs`, frontend, configuración, API pública.
