#!/bin/bash
# scripts/check-version-sync.sh — guard de sincronía de versión (issue #296)
# Uso: scripts/check-version-sync.sh [repo-root]
# Exit: 0 sincronizado · 1 discrepancia o configuración ilegible

set -uo pipefail

ROOT="${1:-.}"
if [[ "$ROOT" == "-h" || "$ROOT" == "--help" ]]; then
  echo "Uso: $0 [repo-root]"
  echo "Comprueba que .vampus.yml, backend/Cargo.toml y CHANGELOG.md declaran la misma"
  echo "versión, que los patrones de replaces casan y que la versión no va por detrás del último tag."
  exit 0
fi
if [[ ! -d "$ROOT" ]]; then
  echo "✖ el directorio '$ROOT' no existe"
  exit 1
fi
ROOT="$(cd "$ROOT" && pwd)"

VAMPUS="$ROOT/.vampus.yml"
CARGO="$ROOT/backend/Cargo.toml"
CHANGELOG="$ROOT/CHANGELOG.md"

problems=()
add_problem() { problems+=("$1"); }

# --- Regla 0: existencia ---
for f in "$VAMPUS" "$CARGO" "$CHANGELOG"; do
  [[ -f "$f" ]] || add_problem "falta ${f#"$ROOT"/} en el repositorio"
done
if (( ${#problems[@]} > 0 )); then
  printf '✖ %s\n' "${problems[@]}"
  echo "→ acción: restaura los ficheros de versión antes de continuar"
  exit 1
fi

# --- Extracción ---
VAMPUS_VERSION="$(sed -n 's/^current_version:[[:space:]]*//p' "$VAMPUS" | head -n 1)"
CARGO_VERSION="$(awk '
  /^\[package\][[:space:]]*$/ { inpkg = 1; next }
  /^\[/ { inpkg = 0 }
  inpkg && /^version[[:space:]]*=/ {
    line = $0
    sub(/^version[[:space:]]*=[[:space:]]*/, "", line)
    sub(/[[:space:]]+$/, "", line)
    print line
    exit
  }
' "$CARGO")"
CHANGELOG_VERSION="$(sed -n 's/^## \[\([0-9][0-9.]*\)\].*/\1/p' "$CHANGELOG" | head -n 1)"

CARGO_VERSION="${CARGO_VERSION//\"/}"
CARGO_VERSION="${CARGO_VERSION//\'/}"
VAMPUS_VERSION="${VAMPUS_VERSION//\"/}"
VAMPUS_VERSION="${VAMPUS_VERSION//\'/}"

[[ -n "$VAMPUS_VERSION" ]] || add_problem ".vampus.yml no declara current_version"
[[ -n "$CARGO_VERSION" ]] || add_problem "backend/Cargo.toml no declara version en [package]"
[[ -n "$CHANGELOG_VERSION" ]] || add_problem "CHANGELOG.md no tiene ninguna entrada ## [X.Y.Z]"

# --- Regla 1 y 2: las tres fuentes coinciden ---
if [[ -n "$VAMPUS_VERSION" && -n "$CARGO_VERSION" && "$VAMPUS_VERSION" != "$CARGO_VERSION" ]]; then
  add_problem "Rule 1: .vampus.yml ($VAMPUS_VERSION) y backend/Cargo.toml ($CARGO_VERSION) no coinciden"
fi
if [[ -n "$VAMPUS_VERSION" && -n "$CHANGELOG_VERSION" && "$VAMPUS_VERSION" != "$CHANGELOG_VERSION" ]]; then
  add_problem "Rule 2: .vampus.yml ($VAMPUS_VERSION) y CHANGELOG.md ($CHANGELOG_VERSION) no coinciden"
fi

# --- Regla 3: los patrones de replaces casan ---
cur_file=""
while IFS= read -r line; do
  if [[ "$line" =~ ^[[:space:]]*-[[:space:]]*file:[[:space:]]*(.+)$ ]]; then
    cur_file="${BASH_REMATCH[1]}"
    cur_file="${cur_file//\"/}"
    cur_file="${cur_file//\'/}"
  elif [[ "$line" =~ ^[[:space:]]*pattern:[[:space:]]*(.*)$ ]]; then
    pat="${BASH_REMATCH[1]}"
    pat="${pat//\{\{current_version\}\}/$VAMPUS_VERSION}"
    if [[ -z "$cur_file" ]]; then
      add_problem "Rule 3: patrón '$pat' sin file asociado en .vampus.yml"
    else
      target="$ROOT/$cur_file"
      if [[ ! -f "$target" ]]; then
        add_problem "Rule 3: el fichero $cur_file de replaces no existe"
      elif ! grep -qE -- "$pat" "$target"; then
        add_problem "Rule 3: el patrón '$pat' no casa ninguna línea de $cur_file"
      fi
    fi
    cur_file=""
  fi
done < "$VAMPUS"

# --- Regla 4: la versión no va por detrás del último tag ---
HIGHEST_TAG=""
if git -C "$ROOT" rev-parse --git-dir >/dev/null 2>&1; then
  HIGHEST_TAG="$(git -C "$ROOT" tag --merged HEAD 2>/dev/null \
    | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' \
    | sed 's/^v//' \
    | sort -V \
    | tail -n 1)"
fi

version_lt() {
  local IFS=.
  local -a a b
  read -ra a <<<"$1"
  read -ra b <<<"$2"
  local i ai bi
  for i in 0 1 2; do
    ai="${a[i]:-0}"
    bi="${b[i]:-0}"
    if (( ai < bi )); then return 0; fi
    if (( ai > bi )); then return 1; fi
  done
  return 1
}

if [[ -n "$HIGHEST_TAG" && -n "$VAMPUS_VERSION" ]] && version_lt "$VAMPUS_VERSION" "$HIGHEST_TAG"; then
  add_problem "Rule 4: current_version $VAMPUS_VERSION está por detrás del tag v$HIGHEST_TAG — sube la versión antes de mergear"
fi

# --- Salida ---
if (( ${#problems[@]} == 0 )); then
  if [[ -n "$HIGHEST_TAG" ]]; then
    echo "✔ versión sincronizada: $VAMPUS_VERSION (último tag v$HIGHEST_TAG)"
  else
    echo "✔ versión sincronizada: $VAMPUS_VERSION (sin tags)"
  fi
  exit 0
fi

printf '✖ %s\n' "${problems[@]}"
echo "→ acción: revisa .vampus.yml, backend/Cargo.toml y CHANGELOG.md; la versión debe ser la misma en los tres y no ir por detrás del último tag"
exit 1