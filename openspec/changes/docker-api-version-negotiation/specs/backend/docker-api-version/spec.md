# backend/docker-api-version Specification

## Purpose
Garantizar que el cliente del Docker Engine que usa Alloy hable la versión de API que el daemon
soporta, sin fijar una constante que rompa flotas con daemons más antiguos que el cliente.

## ADDED Requirements

### Requirement: El cliente MUST negociar la versión de la API con el daemon

Al arrancar, Alloy MUST construir el cliente de Docker y MUST negociar la versión de la API con el
daemon (`Docker::negotiate_version`) antes de usarlo. Ninguna petición MUST emitirse con una versión
de API superior a la que expone el daemon. La versión negociada MUST registrarse en un log `INFO`.

#### Scenario: Daemon con API máxima anterior al cliente

- **Given** un daemon que expone API `1.52` y un cliente cuyo valor por defecto es `1.57`
- **When** arranca Alloy
- **Then** el cliente queda negociado a `1.52`
- **And** `list_containers` responde 200 y no aparece ningún `client version ... is too new`
- **And** se registra un `INFO` con la versión negociada

#### Scenario: Daemon moderno

- **Given** un daemon que expone API `>= 1.57`
- **When** arranca Alloy
- **Then** el cliente mantiene `1.57` como versión de trabajo

#### Scenario: DOCKER_HOST unix o http

- **Given** `DOCKER_HOST=unix:///var/run/docker.sock` (o `tcp://host:2375`)
- **When** arranca Alloy
- **Then** la negociación usa ese transporte y no el socket local por defecto

#### Scenario: La negociación falla

- **Given** un daemon inalcanzable o una respuesta `/version` sin `ApiVersion`
- **When** arranca Alloy
- **Then** el proceso termina con exit code 1
- **And** se registra un `ERROR` que menciona la negociación de la versión de la API de Docker

### Requirement: La cobertura del daemon real MUST ser opt-in

Los tests que necesitan un daemon MUST estar marcados `#[ignore]` y MUST verificar que
`list_containers` funciona con la API negociada, de forma que `cargo test` siga siendo verde en
máquinas sin socket.

#### Scenario: Máquina sin daemon

- **Given** un entorno sin `DOCKER_HOST` y sin socket de Podman
- **When** se ejecuta `cargo test`
- **Then** la suite termina con exit 0 y los tests de daemon aparecen como `ignored`

#### Scenario: Daemon disponible

- **Given** un daemon accesible
- **When** se ejecuta `cargo test -- --ignored`
- **Then** el test de negociación ejecuta `list_containers` contra el daemon y comprueba que la
  versión del cliente no supera la del servidor
