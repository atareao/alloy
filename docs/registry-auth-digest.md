# registry-auth-digest

Resolución del **digest remoto** de una imagen con credenciales de registry
(`backend/src/updates/digest.rs` + `backend/src/updates/registry_auth.rs`).

## Qué es

Antes de recrear un contenedor, Alloy resuelve el digest remoto (`manifest` +
`config`) para detectar actualizaciones reales. Con registries públicos
funcionaba de forma anónima; esta feature añade:

- Credenciales por host desde `DOCKER_CONFIG`, `$HOME/.docker/config.json`,
  `/root/.docker/config.json` y el secreto Podman
  `/run/secrets/alloy-registry-auth`.
- Intercambio de token autenticado (Basic) en `fetch_token`.
- Una única cadena `authenticated_manifest` reutilizada por todos los puntos de
  entrada (probe → 401/403 → challenge → token → retry Bearer).
- `to_docker_credentials` para la inspección vía daemon.

## Ficheros implicados

- `backend/src/updates/registry_auth.rs` — resolución de credenciales
  (`canonical_host`, `parse_docker_config_auths`, `credentials_for_registry`,
  `to_docker_credentials`).
- `backend/src/updates/digest.rs` — `fetch_token`, `authenticated_manifest`,
  `token_url_for`, `fetch_manifest_digests`, `endpoint_base`.

## Cómo funciona

`check_remote_digest_impl` resuelve las credenciales **una vez por host**
(`registry_auth::credentials_for_registry(&registry_host)` en `digest.rs`) y las
propaga a las tres ramas. La secuencia común de una resolución autenticada es:

1. **Resolver credenciales por host** — `credentials_for_registry` recorre las
   fuentes en orden (ver *Configuración*) y devuelve la primera que contenga el
   host; si ninguna, `None` y el flujo sigue anónimo.
2. **Probe del manifiesto** — `GET {base}/v2/{repo}/manifests/{ref}` sin auth
   (`fetch_manifest`).
3. **Challenge** — si el probe devuelve `401`/`403`, `authenticated_manifest`
   lee `Www-Authenticate`, extrae `realm` (`parse_realm`) y construye el
   `token_url` con `token_url_for` (cae a `{base}/token` si falta `realm`).
4. **Token Basic** — `fetch_token` pide el token al `token_url` con
   `Authorization: Basic base64(user:password)` si hay creds (anónimo si no),
   con reintentos ante `429`/error de red (backoff 2/4/8 s) y caché de 5 min
   cuya key incluye `token_url`+`repo`+**usuario** (nunca el password).
5. **Retry Bearer** — se reintenta el manifiesto con `Authorization: Bearer
   <token>`; si fracasa, se devuelve un error accionable.

Qué ocurre por rama (`registry_host`):

- **`docker.io`** — `token_url` fijo a `auth.docker.io`; `fetch_token` con creds
  y `fetch_manifest_digests` contra `registry-1.docker.io` con token y creds
  (por si el manifiesto de plataforma vuelve a pedir auth).
- **`ghcr.io`** — análogo, con `token_url` fijo a `https://ghcr.io/token`.
- **`other`** (p. ej. `gitea.territoriolinux.es`) — primero **el daemon**:
  `inspect_registry_image(tag_ref, to_docker_credentials(creds, host))`, que
  inyecta `X-Registry-Auth`. Si el daemon da el manifest digest, el config
  digest se pide por HTTP con `fetch_manifest_digests` y, si falla, con
  `fetch_manifest_with_auth`. Si el daemon falla, se usa la ruta HTTP
  `fetch_manifest_with_auth` (probe → challenge → token → retry).
- **`Degraded`** — se mantiene cuando el daemon ya obtuvo el manifest digest
  pero **ninguna** de las dos rutas HTTP (plana y autenticada) pudo recuperar el
  config digest: se reutiliza el manifest digest como config digest y
  `classify_digest_outcome` lo registra como `WARN` una sola vez.

## Challenge HTTP (RFC 7235)

`parse_challenge` interpreta el header `Www-Authenticate` como lista de
`clave=valor`:

- Divide el header por comas **solo fuera de comillas**: un `,` dentro de un
  valor entrecomillado no parte el par. Una comilla sin cerrar no absorbe los
  pares posteriores (el segmento se corta en la siguiente coma) y el estado de
  comillas se resetea al cerrar cada segmento.
- Descarta el **esquema** inicial (`Bearer`, `Basic`) cuando el segmento empieza
  por `<scheme> ` y ese token no contiene `=`.
- Las **claves no distinguen mayúsculas** (`Realm`, `SERVICE`, … equivalen a
  `realm`, `service`), y los valores se aceptan **con o sin comillas**
  (`realm="https://…"` o `Basic realm=Registry`).
- Un valor vacío (`realm=""`) se trata como **ausente**: no se asigna
  `Some("")`, así que el fallback a `{base}/token` sigue aplicando.

`token_url_for` construye la URL del endpoint de token a partir de ese
`Challenge`:

- Usa el `realm` del header o, si falta, `{base}/token`.
- Usa el `service` del header (p. ej. el de Gitea es `container_registry`) o, si
  falta, el `<host>` del registry.
- Añade siempre `scope=repository:{repo}:pull` (el `scope` del header se ignora).
- `service` y `repo` se **percent-encodean** dejando intactos
  `A-Za-z0-9-._~:/`; el resto (espacio, `&`, `=`, `+`, `#`, `%`, `?`, comillas,
  `@`, `,`, `;`, …) se codifica.

Ejemplo real (Gitea):

```text
Bearer realm="https://gitea.territoriolinux.es/v2/token",service="container_registry",scope="*"
```

→

```text
https://gitea.territoriolinux.es/v2/token?service=container_registry&scope=repository:atareao/preemer:pull
```

> [!note]
> Esta sección documenta la corrección del `DEGRADED` observado en el E2E de
> #236 (issue #240): el `service` del challenge ya no se pierde y el token se
> pide al `realm` con el `scope` correcto.

## Configuración

Sin variables de entorno **obligatorias**: sin credenciales el flujo sigue
anónimo (registries públicos) igual que antes.

- **`ALLOY_REGISTRY_AUTH_JSON`** *(opcional)*: variable de entorno con el JSON
  completo de Docker `{"auths":{"<host>":{...}}}`. Toma prioridad sobre todas
  las demás fuentes. Úsala para pasar credenciales directamente sin montar
  archivos ni usar secrets.

- **`DOCKER_CONFIG`** *(opcional)*: si apunta a un directorio, se lee
  `<DOCKER_CONFIG>/config.json`.
- **Orden exacto de fuentes** (`credentials_for_registry`; gana la primera con el
  host y las rutas duplicadas se descartan con `HashSet`):

  1. `ALLOY_REGISTRY_AUTH_JSON` *(variable de entorno)*: JSON completo
     `{"auths":{…}}`; tiene la máxima prioridad
  2. `$DOCKER_CONFIG/config.json`
  3. `$HOME/.docker/config.json`
  4. `/root/.docker/config.json`
  5. `/run/secrets/alloy-registry-auth` (secreto Podman, misma forma
     `{"auths":{…}}`; se consulta siempre al final)

- **Formato de cada entrada** (`auths.<host>`): `auth` en base64 de
  `user:token` **o** los campos explícitos `username`/`password`. Las claves de
  Docker Hub se canonicalizan (`index.docker.io`, `registry-1.docker.io` →
  `docker.io`).
- **NO soportado**: `credsStore`, `credHelpers` (no se invoca ningún helper de
  credenciales) ni `identitytoken`/`registrytoken` (se ignoran).

## Cómo habilitarlo en co1

En co1 el contenedor corre como el usuario **no-root `app`** (ver
[`docs/deploy-co1.md`](deploy-co1.md)). Por eso **`/root/.docker/config.json`
no sirve**: `app` no puede leerlo y, además, `docker login` en el host escribe
en el `$HOME` del usuario que lo ejecuta, no dentro del contenedor. **`docker
login` en el host no basta.**

### Opción 1: Variable de entorno directa (`ALLOY_REGISTRY_AUTH_JSON`)

En el `compose.yaml` del stack:

```yaml
services:
  alloy:
    environment:
      ALLOY_REGISTRY_AUTH_JSON: '{"auths":{"gitea.territoriolinux.es":{"auth":"<base64>"}}}'
```

Generar el valor `auth`:

```sh
printf 'usuario:token' | base64
```

### Opción 2: Docker secret

Montar las credenciales como **secreto** en `/run/secrets/alloy-registry-auth`,
legible por `app` (p. ej. fichero `0440` con el GID correcto, o el `0444` por
defecto de los secrets de compose). Alternativa: un `config.json` propio legible
por `app` y `DOCKER_CONFIG=/home/app/.docker`.

Contenido del secreto (una entrada por registry; forma `{"auths":{…}}`):

```json
{"auths":{"gitea.territoriolinux.es":{"auth":"<base64 user:token>"}}}
```

Generar el valor `auth`:

```sh
printf 'usuario:token' | base64
```

## Verificación

- `POST /api/update/<container>` sobre una imagen del registry de Gitea
  (`gitea.territoriolinux.es`) deja de devolver `token parse failed` y resuelve
  el digest.
- En los logs solo aparecen el **host** y el **usuario** (`registry_auth` →
  `debug!`, `fetch_token` → credenciales rechazadas con usuario); el **password
  nunca** se registra (el `Debug` de `RegistryCredentials` lo enmascara como
  `****`).

## Decisiones

- **Alias de Docker Hub**: `index.docker.io` y `registry-1.docker.io` se
  canonicalizan a `docker.io` (`canonical_host`) para casar las claves reales de
  `config.json` con el host efectivo.
- **WARN único**: si una fuente existe pero no parsea o la entrada es inservible,
  `credentials_for_registry` emite **un solo** `tracing::warn!` en toda la vida
  del proceso (guard `AtomicBool`); el caso "host ausente" sigue en `debug!`.
- **Caché de tokens**: la key incluye `token_url` + `repo` + **usuario** (no el
  password); una rotación de password reutiliza el token hasta 5 min.
- **`endpoint_base`**: en producción siempre `https://{host}`; el seam de
  esquema (`http://<addr>` para mocks axum) queda tras `#[cfg(test)]`.

## Tests y entorno

- `test_credentials_for_registry_reads_docker_config`: I/O real con
  `tempfile::tempdir` y `DOCKER_CONFIG`; verifica la precedencia sobre
  `/root/.docker/config.json`.
- `test_credentials_for_registry_secret_fallback`: solo se ejecuta si puede
  escribir `/run/secrets/alloy-registry-auth`. **En entornos sin ese permiso el
  test se auto-omite** (imprime `omitido: ...`) en lugar de falsear el
  resultado; nunca sobrescribe un secreto preexistente.

## Follow-ups

- `credsStore` / `credHelpers`: invocar el helper de credenciales configurado.
- `identitytoken`: flujo OAuth para registries que lo exigen.
- `registries:` en `config.yaml` (+ UI) para credenciales por instancia.
- Basic directa a `/v2/{repo}/manifests/{ref}` como atajo cuando el challenge no
  trae `realm`.
