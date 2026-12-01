# ui/config-page Specification

## Purpose
Esta capability describe la descomposición de `ConfigPage` en un orquestador delgado, con la validación de cron en un módulo puro y el estado compartido en un hook, preservando el comportamiento observable de la página.

## Requirements

### Requirement: ConfigPage como orquestador delgado

`ConfigPage` MUST limitarse a orquestar la página: renderizar las pestañas (`Tabs`), las alertas de error/éxito de nivel superior y componer las Cards. MUST NOT contener el estado de formulario por dominio ni los handlers de red por dominio.

#### Scenario: Composición de la página

- **Given** la página de Configuración renderizada
- **When** se inspecciona su árbol de componentes
- **Then** muestra 3 pestañas: `Notificaciones`, `Actualizaciones` e `Información`
- **And** cada card (Telegram, Matrix, Valet, Revisión de actualizaciones, Política por defecto, Información de la aplicación, Tema, Exportar/Importar) es un componente en `src/components/`

#### Scenario: Tamaño del orquestador

- **Given** el fichero `src/components/ConfigPage.tsx`
- **When** se mide su tamaño
- **Then** es sustancialmente menor que el original (1698 líneas) y no contiene ningún handler `save*`

### Requirement: Validación de cron en un módulo puro

La validación y normalización de expresiones cron (`normalizeCron`, `isValidCronClient`, `cronErrorFor`, `CRON_FIELDS`, etc.) MUST vivir en un módulo puro sin estado ni dependencias de React, testeable de forma aislada.

#### Scenario: Validación aislada

- **Given** una expresión cron de entrada
- **When** se valida con el módulo puro
- **Then** devuelve el mismo resultado (válida/inválida y mensaje de error) que el comportamiento previo
- **And** el módulo no importa React

### Requirement: Estado compartido de la página en un hook

El estado compartido de la página (`saving`, `testing`, `error`, `success`, `activeTab`) y el auto-ocultado del mensaje de éxito MUST residir en un hook dedicado reutilizado por `ConfigPage` y sus hijos.

#### Scenario: Auto-ocultado del mensaje de éxito

- **Given** un guardado completado con éxito
- **When** transcurren 3 segundos
- **Then** el mensaje de éxito deja de mostrarse
- **And** no se produce `setState` tras desmontar el componente (el timer se limpia)

#### Scenario: Estado de guardado por clave

- **Given** un guardado en curso de un canal concreto
- **When** se consulta el estado de guardado
- **Then** se identifica por la misma clave previa (`"telegram"`, `"matrix"`, `"valet"`, `"update-check"`, `"default-policy"`)

### Requirement: Comportamiento observable preservado

Salvo la reorganización de Notificaciones y Actualizaciones en pestañas verticales, el resto de la página ConfigPage MUST NOT alterar su comportamiento observable. Las peticiones HTTP, conversiones y guardados MUST usar los mismos endpoints y métodos que antes (`PUT /api/config`, `PUT /api/update-check/config`, `PUT /api/update-policies/default`, `GET /api/config`, `GET /api/update-check/config`, `GET /api/update-check/defaults`, `GET /api/update-policies/default`, `POST /api/notifications/test`, `GET /api/admin/export`, `POST /api/admin/import`), y `check_interval_ms` MUST seguir convirtiéndose de ms a segundos al leer y de segundos a ms al guardar.

#### Scenario: Endpoints y conversiones invariantes

- **GIVEN** el guardado de cada dominio
- **WHEN** se inspecciona la petición HTTP emitida
- **THEN** usa el mismo endpoint y método que antes
- **AND** `check_interval_ms` se convierte igual que antes

#### Scenario: Suite actualizada en verde

- **GIVEN** `frontend/src/components/ConfigPage.test.tsx` actualizado a la nueva estructura de pestañas
- **WHEN** se ejecuta la suite
- **THEN** pasa al 100% en verde

### Requirement: Notificaciones y Actualizaciones SHALL usar pestañas verticales

La sección Notificaciones MUST presentar Telegram, Matrix y Valet como pestañas verticales (`Tabs tabPosition="left"`), y la sección Actualizaciones MUST presentar Revisión y Política como pestañas verticales. Los títulos, `aria-label` y placeholders de cada Card MUST permanecer sin cambios; cada Card MUST ser accesible desde su pestaña.

#### Scenario: Pestañas verticales en Notificaciones

- **GIVEN** el usuario en Config → Notificaciones
- **WHEN** se renderiza la sección
- **THEN** las pestañas Telegram, Matrix y Valet aparecen en disposición vertical (a la izquierda)
- **AND** la pestaña activa por defecto es Telegram

#### Scenario: Pestañas verticales en Actualizaciones

- **GIVEN** el usuario en Config → Actualizaciones
- **WHEN** se renderiza la sección
- **THEN** las pestañas Revisión y Política aparecen en disposición vertical (a la izquierda)
- **AND** la pestaña activa por defecto es Revisión

#### Scenario: Cambio entre pestañas internas

- **GIVEN** la sección Notificaciones abierta en Telegram
- **WHEN** el usuario pulsa la pestaña Matrix
- **THEN** se muestra el contenido de MatrixCard
- **AND** TelegramCard deja de estar visible
