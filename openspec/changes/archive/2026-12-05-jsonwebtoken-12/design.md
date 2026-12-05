# Design: jsonwebtoken-12

## Context

`jsonwebtoken` 10.4.0 (feature `rust_crypto`) es la única entrada de `rsa` 0.9.10 en el grafo (verificado con `cargo tree -i rsa`). La 12.0.0 (2026-11-13) declara `rsa` 0.10, `hmac` 0.13, `sha2` 0.11, `p256`/`p384` 0.14 y `ed25519-dalek` 3, con MSRV 1.88 y edition 2024. Entorno: rustc 1.97 local, CI `dtolnay/rust-toolchain@stable`, imagen `rust:alpine3.23`.

API usada por Alloy y estado en 12.0.0 (verificado compilando y ejecutando un probe contra 12.0.0 en /tmp):

| API | v10 | v12 |
|---|---|---|
| `EncodingKey::from_secret` / `DecodingKey::from_secret` | `Self` | `Result<Self>` (error si el secreto HMAC está vacío) |
| `crypto::rust_crypto::DEFAULT_PROVIDER` + `CryptoProvider::install_default()` | `Result<(), &'static Self>` | `Result<(), &'static Self>` (sin cambios) |
| `DecodingKey::from_rsa_raw_components` | `Self` | `Self` |
| `Validation::{new, default, set_issuer, set_audience, set_required_spec_claims}` y campos `validate_exp`/`leeway` | — | sin cambios |
| `encode`, `decode`, `Header`, `errors::Error` | — | sin cambios |

`state.rs` (JWKS/RS256) y `main.rs` no requieren cambios.

## Goals / Non-Goals

Goals:
- compilar y pasar la suite completa con `jsonwebtoken` 12.0.0 y `rsa 0.10.x`;
- fallar en cerrado si el secreto HMAC de sesión está vacío;
- conservar el contrato de sesión y tickets SSE (cookies, TTLs, claims, refresco deslizante).

Non-Goals:
- añadir validación de arranque para `OIDC_CLIENT_SECRET` vacío (hoy solo se exige presencia; el fallo queda por petición y como follow-up opcional);
- cambiar de backend criptográfico (seguimos con `rust_crypto`, no `aws_lc_rs`);
- tocar `cookie`, rutas, frontend o el esquema de claims.

## Decisions

1. **12.0.0, no 11.x.** La serie 11 sigue sobre `rsa` 0.9, así que no cierra la alerta. Se asume el salto de dos majors upstream, mitigado por el probe de API y por la suite de auth.
2. **Mantener `rust_crypto`.** Es el feature ya usado; `aws_lc_rs` añadiría toolchain C/CMake al build alpine.
3. **Error de clave = fallo de configuración en emisión.** Al construir las claves para emitir sesión o ticket, el `Err` se propaga al mapeo existente (500). En validación, el `Err` se mapea a 401, porque no hay token verificable. Nunca se loguea el secreto.
4. **Sin `unwrap()`/`expect()` nuevos en producción.** Los `Result` se propagan con `?` o `map_err` a las respuestas ya definidas.
5. **El test de secreto vacío invierte su contrato:** ahora afirma `Err` al construir la clave, alineado con el comportamiento upstream y con el fail-closed.

## Risks / Trade-offs

- [Posibles cambios de validación de claims en v12 (`sub`/`iss`/`aud`, extensiones críticas)] → la suite de auth (≈40 tests) más el smoke OIDC real lo cubren.
- [Nuevas rustcrypto pueden alargar el build o fallar en musl/alpine] → verificar `cargo build` en CI y el build de imagen dentro del PR.
- [`cargo tree -i rsa` podría mostrar un `rsa` duplicado si otra dep lo introduce] → comprobar el árbol tras el bump; hoy solo entra por `jsonwebtoken`.
- [Coexistencia de `sha2` 0.10/0.11 u otras transitivas] → aceptable; el criterio es `rsa >= 0.10.0` y compatibilidad de la API usada.

## Migration Plan

1. Rama `feature/jsonwebtoken-12`; bump en `Cargo.toml`; `cargo update -p jsonwebtoken --precise 12.0.0`.
2. Adaptar `auth.rs` y tests; `cargo test` y `just check` en verde.
3. PR a `develop`; el merge a `main` dispara `release-prepare` (vampus) y el build de imagen.
4. Redeploy en co1 y smoke: login OIDC (JWKS), `/api/auth/me`, `/api/auth/sse-token`, `/api/stream?token=`, logout.
5. Rollback: revertir el PR (vuelve a 10.4.0); no hay migración de datos.

## Open Questions

Ninguna que cambie el alcance. La validación de arranque del secreto vacío queda como follow-up opcional fuera de este cambio.
