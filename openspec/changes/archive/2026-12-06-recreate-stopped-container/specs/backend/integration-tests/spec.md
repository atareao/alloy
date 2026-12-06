# backend/integration-tests Specification

## Purpose
Definir el contrato de la suite de tests del backend: los tests unitarios MUST poder
ejecutarse en cualquier entorno sin daemon de contenedores, y los tests que necesitan
Podman/Docker MUST ser explícitamente opt-in, de forma que nunca produzcan falsos verdes
ni fallos espurios.

## MODIFIED Requirements

### Requirement: `cargo test` sin daemon de contenedores
`cargo test` en `backend/` MUST completar con éxito (exit 0) en un entorno sin socket de Podman ni de Docker, y MUST reportar como `ignored` todos los tests que requieren daemon.
Ningún test que requiera daemon MUST contarse como `passed` cuando no se ha ejecutado.

#### Scenario: Máquina sin Podman

- **Given** un entorno sin `DOCKER_HOST` y sin socket de Podman en `XDG_RUNTIME_DIR` ni en `/run/podman`
- **When** se ejecuta `cargo test` en `backend/`
- **Then** la suite termina con exit 0
- **And** el resumen no muestra fallos
- **And** los 17 tests de integración aparecen como `ignored` (16 antes de este cambio; el gate de CI exige >= 12)

#### Scenario: Ejecución por defecto no toca el daemon

- **Given** un entorno con Podman en marcha
- **When** se ejecuta `cargo test` en `backend/`
- **Then** los tests marcados como integración no se ejecutan

## ADDED Requirements

### Requirement: Cobertura opt-in del stop idempotente
Los tests de integración MUST incluir un caso marcado `#[ignore]` que verifique que parar un contenedor ya detenido devuelve `Ok(())`, y MUST NOT contarse como `passed` cuando se ejecuta `cargo test` por defecto.

#### Scenario: El stop idempotente no se ejecuta por defecto

- **Given** un entorno sin socket de Podman accesible
- **When** se ejecuta `cargo test` por defecto
- **Then** el test de stop idempotente no se ejecuta y permanece `ignored`

#### Scenario: Ejecución explícita con daemon disponible

- **Given** un daemon de contenedores accesible
- **When** se ejecuta `just test-integration` o `cargo test -- --ignored`
- **Then** los tests de integración se ejecutan, provisionan sus propios fixtures y terminan con éxito