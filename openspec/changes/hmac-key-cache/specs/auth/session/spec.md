## ADDED Requirements

### Requirement: La construcción de la clave HMAC MUST tener un único punto

`hmac_encoding_key(secret: &str) -> Option<EncodingKey>` y `hmac_decoding_key(secret: &str) -> Option<DecodingKey>` MUST ser las únicas funciones de producción que invocan `EncodingKey::from_secret` / `DecodingKey::from_secret`. Devolverán `None` si el secreto está vacío o solo espacios.

#### Scenario: Secreto válido produce claves

- **Given** el secreto `"secreto-valido"`
- **When** se invocan `hmac_encoding_key` y `hmac_decoding_key`
- **Then** ambas devuelven `Some(_)`

#### Scenario: Secreto vacío o en blanco no produce claves

- **Given** el secreto `""` y el secreto `"   "`
- **When** se invocan `hmac_encoding_key` y `hmac_decoding_key`
- **Then** ambas devuelven `None`

#### Scenario: Ningún otro punto de producción construye la clave

- **When** se busca `from_secret` en `backend/src` excluyendo los tests
- **Then** solo aparece dentro de `hmac_encoding_key` y `hmac_decoding_key`

### Requirement: Las claves HMAC MUST cachearse en AppState

`AppState` MUST contener un `Arc<SessionKeys>` construido una vez a partir de la configuración al arrancar, y los handlers MUST usar esas claves cacheadas en lugar de invocar `from_secret` por request. El middleware MUST recibir `Arc<SessionKeys>` por extensiones del request, no el secreto en claro.

#### Scenario: Claves presentes con secreto válido

- **Given** un `AppState` construido con un secreto válido
- **When** se inspecciona `state.session_keys`
- **Then** `encoding` y `decoding` son `Some(_)`

#### Scenario: Claves ausentes con secreto vacío

- **Given** un `AppState` construido con `oidc_client_secret = Some("")`
- **When** se inspecciona `state.session_keys`
- **Then** `encoding` y `decoding` son `None`

### Requirement: El contrato de secreto vacío MUST mantenerse

Con `SessionKeys` vacío (secreto en blanco), emitir una sesión o un ticket SSE MUST responder `500` y validar una sesión o un ticket MUST responder `401`.

#### Scenario: Emisión falla en cerrado

- **Given** un `AppState` con secreto vacío
- **When** se completa un login o se pide `GET /api/auth/sse-token`
- **Then** la respuesta es `500`

#### Scenario: Validación falla en cerrado

- **Given** un `AppState` con secreto vacío
- **When** se llama a `GET /api/auth/me` o a `GET /api/stream?token=...`
- **Then** la respuesta es `401`

#### Scenario: Flujo normal intacto

- **Given** un `AppState` con secreto válido
- **When** se completa el login y se llaman `/api/auth/me` y `/api/auth/sse-token`
- **Then** las respuestas son `200 OK` y la sesión deslizante se refresca igual que antes