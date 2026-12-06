# Spec Delta

## ADDED Requirements

### Requirement: Parar un contenedor ya parado no interrumpe la recreación
La recreación de una imagen MUST tratar como éxito el intento de parar un contenedor que ya está detenido (respuesta 304 del daemon mapeada a `AlreadyStopped`), de forma que un contenedor parado antes de la actualización SHALL poder recrearse sin error.

#### Scenario: Recreate de un contenedor parado
- **GIVEN** un contenedor detenido creado desde `alpine` cuyo engine responde 304 a `POST /containers/{id}/stop`
- **WHEN** se ejecuta `stop_container` sobre él
- **THEN** la llamada devuelve `Ok(())`
- **AND** la recreación continúa en lugar de abortar con `AppError::Docker`

#### Scenario: Un stop que falla de verdad sigue siendo error
- **GIVEN** un contenedor en ejecución cuyo engine devuelve 500 al intentar pararlo
- **WHEN** se ejecuta `stop_container` sobre él
- **THEN** se devuelve `AppError::Docker` con el nombre del contenedor