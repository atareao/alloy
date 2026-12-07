# auth/startup-config Specification

## Purpose
Gobierna la validación de la configuración OIDC en el arranque: detectar ajustes obligatorios ausentes o en blanco, abortar el proceso en ese caso y no alterar los valores ni el flujo OIDC normal. Existe porque Alloy no tiene fallback a JWT simple: arrancar con OIDC incompleto produce un servidor que sirve HTTP pero no puede autenticar a nadie, un fallo silencioso peor que no arrancar.

## Requirements

### Requirement: El helper MUST detectar ajustes OIDC ausentes o en blanco

`Config::missing_required_oidc(&self) -> Vec<&'static str>` MUST devolver los nombres de los ajustes OIDC obligatorios cuyo valor sea `None`, cadena vacía o solo espacios, en el orden fijo `OIDC_ISSUER_URL`, `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET`, `OIDC_REDIRECT_URL`. Con todos presentes y no vacíos MUST devolver un vector vacío.

#### Scenario: Secreto vacío se detecta

- **Given** una `Config` con `OIDC_ISSUER_URL`, `OIDC_CLIENT_ID` y `OIDC_REDIRECT_URL` válidos
- **And** `oidc_client_secret = Some("")`
- **When** se invoca `missing_required_oidc()`
- **Then** el resultado es exactamente `["OIDC_CLIENT_SECRET"]`

#### Scenario: Secreto solo con espacios se detecta

- **Given** una `Config` con los otros tres ajustes OIDC válidos
- **And** `oidc_client_secret = Some("   ")`
- **When** se invoca `missing_required_oidc()`
- **Then** el resultado es exactamente `["OIDC_CLIENT_SECRET"]`

#### Scenario: Configuración completa no reporta nada

- **Given** una `Config` con los cuatro ajustes OIDC presentes y no vacíos
- **When** se invoca `missing_required_oidc()`
- **Then** el resultado es un vector vacío

#### Scenario: Ausencia total enumera las cuatro variables en orden

- **Given** una `Config` sin ningún ajuste OIDC
- **When** se invoca `missing_required_oidc()`
- **Then** el resultado es `["OIDC_ISSUER_URL", "OIDC_CLIENT_ID", "OIDC_CLIENT_SECRET", "OIDC_REDIRECT_URL"]`

### Requirement: El arranque MUST abortar si falta configuración OIDC

`main` MUST consultar `Config::missing_required_oidc()` antes del discovery OIDC y, si la lista no está vacía, registrar un `error!` que nombre las variables afectadas y terminar con `std::process::exit(1)`.

#### Scenario: Arranque aborta con secreto vacío

- **Given** un proceso arrancado con `OIDC_CLIENT_SECRET=""` y el resto de ajustes OIDC válidos
- **When** se ejecuta el binario
- **Then** el proceso termina con código 1
- **And** el log de error menciona `OIDC_CLIENT_SECRET`
- **And** no se intenta el discovery OIDC ni se construye el estado de la aplicación

#### Scenario: Arranque correcto sin cambios

- **Given** los cuatro ajustes OIDC presentes y no vacíos
- **When** se ejecuta el binario
- **Then** la validación de arranque no reporta nada y el arranque continúa como hoy

### Requirement: El chequeo MUST NOT alterar valores ni el flujo OIDC

El helper MUST ser de solo lectura: no MUST recortar, sustituir ni almacenar los valores de configuración, y `Config::oidc_client_secret()` MUST conservar su `expect` como defensa. El flujo OIDC, la firma/validación de sesión y la API MUST permanecer sin cambios.

#### Scenario: Valores no se normalizan

- **Given** una `Config` cargada con `oidc_client_secret = Some(" secreto ")`
- **When** se invoca `missing_required_oidc()` y después `oidc_client_secret()`
- **Then** el helper no reporta el ajuste
- **And** `oidc_client_secret()` devuelve el valor original sin recortar
