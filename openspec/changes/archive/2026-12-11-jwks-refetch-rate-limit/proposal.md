# Proposal: acotar y coalescer el refetch de JWKS

## Why

`JwtValidator::validate_token` refresca las JWKS cuando `needs_refresh` es
cierto. La condición «`kid` desconocido» la controla el **cliente** (viene en la
cabecera JWS sin verificar), de modo que cualquier petición con un `kid`
inventado provoca un `fetch_jwks()` saliente al IdP. Con tráfico hostil esto es
una amplificación: un atacante sin credenciales puede inundar de peticiones el
endpoint JWKS del IdP y consumir la conexión/CPU del backend.

Además, no hay coalescencia: N peticiones concurrentes con el mismo `kid` nuevo
lanzan N fetches simultáneos (estampida), justo en el pico de logins tras una
rotación.

Issue: #308. Follow-up de #304 (PR #305) y #306 (PR #307).

## What Changes

- `JwtValidator` gana un **gate de single-flight** (`tokio::sync::Mutex<()>`):
  solo un refresco en vuelo. Tras adquirirlo se **re-evalúa** la necesidad de
  refresco (double-check), de modo que las peticiones que esperaban usan la
  caché ya actualizada y no repiten fetch.
- **Throttle por ventana**: todo refresco disparado desde `validate_token`
  registra su instante. Un refresco motivado por `kid` desconocido sobre una
  caché **fresca** solo se permite si no hubo otro dentro de
  `min_refetch_interval` (por defecto **5 s**); dentro de la ventana se valida
  contra la caché y se devuelve `no matching JWK found for token` sin fetch.
- `min_refetch_interval` es inyectable (`with_limits(ttl, min_refetch_interval)`);
  `with_ttl` conserva el valor por defecto. No se añaden variables de entorno.
- La caducidad por TTL **no** queda bloqueada por el throttle: la caché
  caducada siempre se refresca (como mucho una vez por TTL).
- `fetch_jwks()` público (arranque en `main`) **no** arma el throttle, para no
  penalizar el primer login tras un arranque reciente.

Sin cambios en: códigos de estado, validación RS256/issuer/audience/exp, flujo
OIDC, firma de sesión.

## Impact

- Código: `backend/src/state.rs` (`JwtValidator`, `validate_token`).
- Specs: `auth/jwks` (requirement de refresco modificada + requirement nueva de
  coalescencia/throttle).
- Docs: `docs/jwks-key-rotation.md` (ventana, trade-off y tests).
- Trade-off explícito: durante una rotación real, si el primer intento cae
  dentro de la ventana de 5 s, el login puede fallar y reintentarse con éxito
  ≤5 s después. A cambio, el peor caso de fetch saliente queda acotado a 1 por
  ventana y proceso.
