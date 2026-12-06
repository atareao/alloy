# Change: negociar la versión de la API de Docker al arrancar

## Why
`bollard` 0.22 (release 0.35.0) fija `API_DEFAULT_VERSION` en **1.57**. Contra daemons que exponen una
API máxima inferior —Docker 29.1.3 en `co1` expone **1.52**— toda petición falla con
`400 client version 1.57 is too new`: `list_containers` devuelve lista vacía y el stream de eventos
entra en bucle de reconexión. Alloy arranca y sirve HTTP 200, pero deja de ver contenedores.

El daemon y el cliente deben ponerse de acuerdo en la versión del protocolo; no se puede volver a
fijar una constante (`1.44` perdería campos ya usados, `1.57` rompe flotas antiguas).

## What Changes
- Nuevo módulo `backend/src/docker_client.rs` con `connect_docker(host: Option<String>)` que construye
  el cliente (`DOCKER_HOST` unix/http o socket local por defecto) y llama a `Docker::negotiate_version()`.
- `backend/src/main.rs` delega en ese helper y registra la versión negociada; un fallo de negociación
  aborta el arranque con log `ERROR` explícito (mismo patrón fail-fast que el fetch de JWKS, líneas 242-251).
- Tests opt-in `#[ignore]` (necesitan daemon) que verifican que `list_containers` responde 200 contra el
  daemon real y que la versión del cliente no supera la del servidor.

## Impact
- Affected specs: `backend/docker-api-version` (nuevo capability).
- Affected code: `backend/src/docker_client.rs` (nuevo), `backend/src/main.rs`.
- No cambia: endpoints, modelos, `backend/src/test_support.rs` (Podman acepta el cliente 1.57) ni
  `backend/src/updates/digest.rs`.
- Dependencia nueva: ninguna (API pública de bollard 0.22 ya presente).

## Alternatives considered
- Fijar `1.44` (valor por defecto de bollard 0.18): rechazada, congela el cliente y pierde campos
  (p. ej. `umask`) ya soportados por el código.
- Dejar las peticiones sin versión (comportamiento de `connect_with_local_defaults`): rechazada como
  único mecanismo, porque `bollard` no permite dessepinar un cliente construido con versión explícita y
  se pierde la trazabilidad de qué API se está usando.
