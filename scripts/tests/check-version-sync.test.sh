#!/bin/bash
# scripts/tests/check-version-sync.test.sh — suite offline del guard de versión (issue #296)
set -uo pipefail

TESTS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$TESTS_DIR/../.." && pwd)"
GUARD="$REPO_ROOT/scripts/check-version-sync.sh"

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

passed=0
failed=0
total=9

if [[ ! -x "$GUARD" ]]; then
  for i in $(seq 1 "$total"); do
    echo "FAIL $i: guard no implementado (falta scripts/check-version-sync.sh)"
  done
  echo "0/$total passed."
  exit 1
fi

# make_fixture <n> <v_vampus> <v_cargo> <v_changelog> [tag]
make_fixture() {
  local n="$1"
  local v_vampus="$2"
  local v_cargo="$3"
  local v_changelog="$4"
  local tag="${5:-}"
  local dir="$TMP_DIR/case$n"

  mkdir -p "$dir/backend"

  cat > "$dir/.vampus.yml" <<'YAML'
current_version: __VV__
replaces:
  - file: backend/Cargo.toml
    pattern: ^version\s*=\s*"{{current_version}}"$
YAML
  sed -i "s/__VV__/$v_vampus/" "$dir/.vampus.yml"

  cat > "$dir/backend/Cargo.toml" <<'TOML'
[package]
name = "alloy"
version = "__VC__"
TOML
  sed -i "s/__VC__/$v_cargo/" "$dir/backend/Cargo.toml"

  cat > "$dir/CHANGELOG.md" <<'MD'
# Changelog
## [__VCH__] - 2026-12-06
MD
  sed -i "s/__VCH__/$v_changelog/" "$dir/CHANGELOG.md"

  (
    cd "$dir" || exit 1
    git init -q
    git -c user.email=t@t -c user.name=t add -A
    git -c user.email=t@t -c user.name=t commit -q -m init
    if [ -n "$tag" ]; then git tag "$tag"; fi
  )

  echo "$dir"
}

# run_case <n> <expected_rc> <dir> [needle...]
run_case() {
  local n="$1"
  local want="$2"
  local dir="$3"
  shift 3
  local out rc needle

  out="$("$GUARD" "$dir" 2>&1)"
  rc=$?

  if [ "$rc" -ne "$want" ]; then
    echo "FAIL $n: exit $rc, esperado $want. Salida: $out"
    failed=$((failed + 1))
    return
  fi

  for needle in "$@"; do
    if ! printf '%s' "$out" | grep -qiF -- "$needle"; then
      echo "FAIL $n: la salida no contiene '$needle'. Salida: $out"
      failed=$((failed + 1))
      return
    fi
  done

  echo "PASS $n"
  passed=$((passed + 1))
}

# Case 1: las tres fuentes coinciden, sin tags.
make_fixture 1 0.35.1 0.35.1 0.35.1 >/dev/null

# Case 2: versión igual al último tag.
make_fixture 2 0.35.1 0.35.1 0.35.1 v0.35.1 >/dev/null

# Case 3: versión por delante de todos los tags.
make_fixture 3 0.36.0 0.36.0 0.36.0 v0.35.1 >/dev/null

# Case 4: Cargo.toml por delante de .vampus.yml (el fallo de 0.34.8).
make_fixture 4 0.34.8 0.34.9 0.34.8 >/dev/null

# Case 5: CHANGELOG anuncia otra versión.
make_fixture 5 0.35.1 0.35.1 0.36.0 >/dev/null

# Case 6: pattern con comillas dobles pero Cargo.toml con comillas simples.
make_fixture 6 0.35.1 0.35.1 0.35.1 >/dev/null
sed -i 's/version = "0.35.1"/version = '"'"'0.35.1'"'"'/' "$TMP_DIR/case6/backend/Cargo.toml"
if ! grep -qF "version = '0.35.1'" "$TMP_DIR/case6/backend/Cargo.toml"; then
  echo "FAIL 6: fixture incorrecto, backend/Cargo.toml no contiene comillas simples"
  failed=$((failed + 1))
fi

# Case 7: replaces apunta a un fichero inexistente.
make_fixture 7 0.35.1 0.35.1 0.35.1 >/dev/null
cat > "$TMP_DIR/case7/.vampus.yml" <<'YAML'
current_version: 0.35.1
replaces:
  - file: backend/inexistente.toml
    pattern: ^version\s*=\s*"{{current_version}}"$
YAML

# Case 8: versión por detrás de un tag publicado.
make_fixture 8 0.34.8 0.34.8 0.34.8 v0.34.9 >/dev/null

# Case 9: sin .vampus.yml.
mkdir -p "$TMP_DIR/case9"
cat > "$TMP_DIR/case9/CHANGELOG.md" <<'MD'
# Changelog
## [0.35.1] - 2026-12-06
MD
mkdir -p "$TMP_DIR/case9/backend"
cat > "$TMP_DIR/case9/backend/Cargo.toml" <<'TOML'
[package]
name = "alloy"
version = "0.35.1"
TOML

echo "--- Running Tests ---"
run_case 1 0 "$TMP_DIR/case1"
run_case 2 0 "$TMP_DIR/case2"
run_case 3 0 "$TMP_DIR/case3"
run_case 4 1 "$TMP_DIR/case4" ".vampus.yml" "backend/Cargo.toml" "no coinciden"
run_case 5 1 "$TMP_DIR/case5" "CHANGELOG.md"
run_case 6 1 "$TMP_DIR/case6" "no casa"
run_case 7 1 "$TMP_DIR/case7" "backend/inexistente.toml"
run_case 8 1 "$TMP_DIR/case8" "0.34.8" "v0.34.9" "por detrás"
run_case 9 1 "$TMP_DIR/case9" "falta .vampus.yml"

echo "$passed/$total passed."
if [ "$failed" -eq 0 ] && [ "$passed" -eq "$total" ]; then
  exit 0
fi
exit 1