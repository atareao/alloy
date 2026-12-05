# Tasks: example-image-latest

## Cambio

- [x] `deploy/co1.compose.example.yaml`: `image:` → `:latest`.
- [x] Quitar «Versión actual desplegada: 0.28.0`.
- [x] Reformular el bloque CLAVE: ejemplo con `:latest`; en producción pin `:X.Y.Z`.

## Verificación

- [x] `rg -n "0\.28\.0" deploy/` sin resultados.
- [x] `docker compose -f deploy/co1.compose.example.yaml config -q` (o `podman-compose config`) valida el YAML (con un `.env` de ejemplo o `--no-interpolate` si aplica).

## Cierre

- [x] PR a `develop` (`📝 docs(deploy): ...`, `Closes #250`); archivar change y plan.
