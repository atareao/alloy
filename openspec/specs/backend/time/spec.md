# backend/time Specification

## Purpose
TBD - created by archiving change migrate-chrono-to-jiff. Update Purpose after archive.

## Requirements

### Requirement: La zona horaria configurable MUST resolver zonas IANA con fallback a UTC

La aplicación MUST resolver la zona horaria configurada (`TIMEZONE`) como un identificador
IANA (p. ej. `Europe/Madrid`, `America/New_York`). Una cadena vacía, no inicializada o
inválida MUST degradar a UTC registrando un `tracing::warn!` con el valor y el error,
sin panickear.

#### Scenario: Zona IANA válida

- **Given** la zona configurada `Europe/Madrid`
- **When** se inicializa el módulo de zona horaria
- **Then** las operaciones de fecha/hora se calculan en esa zona

#### Scenario: Zona vacía o inválida degrada a UTC

- **Given** la zona configurada vacía o `Not/AZone`
- **When** se inicializa el módulo de zona horaria
- **Then** el offset de `now()` es `+00:00`
- **And** se emite un `tracing::warn!` (solo en el caso inválido no vacío)

### Requirement: Los formateos de fecha/hora MUST preservar el formato observable

`now_formatted()` MUST producir `YYYY-MM-DDTHH:MM:SS±HH:MM` en la zona configurada
(offset con dos puntos). `now_time_formatted()` MUST producir `HH:MM:SS`. La abreviatura
de zona (`timezone_abbr()`) MUST corresponder a la abreviatura vigente en el instante
actual (p. ej. `UTC`, `CEST`, `EST`).

#### Scenario: Formato ISO con offset

- **Given** la zona `UTC`
- **When** se invoca `now_formatted()`
- **Then** el resultado casa con `^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}[+-]\d{2}:\d{2}$`

#### Scenario: Abreviatura de zona

- **Given** la zona `UTC`
- **When** se invoca `timezone_abbr()`
- **Then** el resultado es `UTC`

### Requirement: El cálculo de próxima ejecución cron MUST usar expresiones de 5 campos en la zona configurada

`next_cron_time(expr)` MUST aceptar expresiones cron de **5 campos**
(`minuto hora día-del-mes mes día-de-semana`) y devolver la próxima ocurrencia
estrictamente posterior a "ahora", formateada como `YYYY-MM-DDTHH:MM:SS±HH:MM` en la
zona configurada. Una expresión inválida MUST devolver `None` sin panickear.
`is_valid_cron(expr)` MUST rechazar vacío/whitespace, cualquier expresión que no tenga
exactamente 5 campos y cualquier expresión que no parsee.

#### Scenario: Próxima ocurrencia válida

- **Given** la zona `UTC` y la expresión `0 * * * *`
- **When** se invoca `next_cron_time("0 * * * *")`
- **Then** devuelve un string ISO con offset, no `None`

#### Scenario: Expresión inválida devuelve None

- **Given** la expresión vacía `""`
- **When** se invoca `next_cron_time("")`
- **Then** devuelve `None`

#### Scenario: Validación de 5 campos

- **Given** las expresiones `0 6 * * *` (válida), `not a cron` y `0 0 6 * * *` (6 campos)
- **When** se invoca `is_valid_cron` sobre cada una
- **Then** solo la primera devuelve `true`

### Requirement: La aritmética de zona MUST ser correcta a través de transiciones DST

El cálculo de próximas ejecuciones MUST respetar las reglas DST de la zona configurada:
un salto de hora MUST reflejarse en el offset del resultado devuelto.

#### Scenario: Próxima ejecución tras un cambio de hora

- **Given** una zona con DST y una expresión horaria que cruza la transición
- **When** se calcula la próxima ocurrencia alrededor del cambio
- **Then** el offset del string devuelto coincide con el vigente tras la transición

### Requirement: La semántica DOM∧DOW del cron MUST preservarse

Cuando los campos día-del-mes (DOM) y día-de-semana (DOW) están **ambos** restringidos, una
fecha MUST coincidir con **ambos** (AND), preservando la semántica previa del scheduler
(`cron` 0.17). El parseo usado por `next_cron_time`, `is_valid_cron` y el matching del
scheduler MUST configurarse explícitamente en modo DOM∧DOW.

#### Scenario: DOM y DOW ambos restringidos exigen coincidencia doble

- **Given** la expresión `0 6 13 * 1` (día 13 **y** lunes)
- **When** se evalúa una fecha que es día 13 pero no lunes, o lunes pero no día 13
- **Then** NO coincide
- **And** solo coincide una fecha que sea a la vez día 13 y lunes
