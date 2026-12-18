#!/usr/bin/env bash
set -euo pipefail

FAST=false
RELEASE_PROOF=""
VERIFY_RELEASE_PROOF=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --fast) FAST=true; shift ;;
    --release-proof) RELEASE_PROOF="${2:-}"; shift 2 ;;
    --verify-release-proof) VERIFY_RELEASE_PROOF="${2:-}"; shift 2 ;;
    *) echo "Unknown option: $1" >&2; exit 1 ;;
  esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
cd "$REPO_ROOT"

crate_version() {
  local toml_ver lock_ver
  toml_ver="$(awk '/^\[package\][[:space:]]*$/ { p=1; next } /^\[/ { p=0 } p && /^[[:space:]]*version[[:space:]]*=[[:space:]]*"/ { sub(/^[^"]*"/, ""); sub(/".*$/, ""); print; exit }' Cargo.toml | tr -d '\r')"
  lock_ver="$(awk '/^\[\[package\]\][[:space:]]*$/ { b=0; next } /^[[:space:]]*name[[:space:]]*=[[:space:]]*"b3"[[:space:]]*$/ { b=1; next } b && /^[[:space:]]*version[[:space:]]*=[[:space:]]*"/ { sub(/^[^"]*"/, ""); sub(/".*$/, ""); print; exit }' Cargo.lock | tr -d '\r')"
  if [[ -z "$toml_ver" || "$toml_ver" != "$lock_ver" ]]; then
    echo "Version mismatch: Cargo.toml='${toml_ver}' Cargo.lock='${lock_ver}'" >&2
    exit 1
  fi
  echo "$toml_ver"
}

if [[ -n "$VERIFY_RELEASE_PROOF" ]]; then
  if [[ ! -f "$VERIFY_RELEASE_PROOF" ]]; then
    echo "RELEASE_PROOF_MISSING: ${VERIFY_RELEASE_PROOF}" >&2
    exit 1
  fi
  if [[ -n "$(git status --porcelain)" ]]; then
    echo "RELEASE_PROOF_DIRTY: working tree must be clean" >&2
    exit 1
  fi
  head_sha="$(git rev-parse HEAD)"
  ver="$(crate_version)"
  get_kv() { awk -F= -v k="$1" '$1==k { sub(/^[^=]*=/, ""); print; exit }' "$VERIFY_RELEASE_PROOF" | tr -d '\r'; }
  [[ "$(get_kv schema)" == "b3-release-proof-v1" ]] || { echo "RELEASE_PROOF_INVALID: bad schema" >&2; exit 1; }
  [[ "$(get_kv head_sha)" == "$head_sha" ]] || { echo "RELEASE_PROOF_STALE: head_sha mismatch" >&2; exit 1; }
  [[ "$(get_kv version)" == "$ver" ]] || { echo "RELEASE_PROOF_MISMATCH: version mismatch" >&2; exit 1; }
  for k in fmt clippy context_strict cargo_test; do
    [[ "$(get_kv "$k")" == "PASS" ]] || { echo "RELEASE_PROOF_INCOMPLETE: ${k}" >&2; exit 1; }
  done
  echo "RELEASE_PROOF_OK: head_sha=${head_sha} version=${ver}"
  exit 0
fi

if $FAST && [[ -n "$RELEASE_PROOF" ]]; then
  echo "Cannot combine --fast with --release-proof; full verification is required." >&2
  exit 1
fi

run_step() {
  local name="$1"
  shift
  echo "=== ${name} ==="
  local t0 t1
  t0="$(date +%s)"
  "$@"
  t1="$(date +%s)"
  echo "--- ${name}: $((t1 - t0))s ---"
}

run_step "cargo fmt --all -- --check" cargo fmt --all -- --check
run_step "cargo clippy --all-targets -- -D warnings" cargo clippy --all-targets -- -D warnings

if $FAST; then
  run_step "cargo build --bin b3" cargo build --bin b3
  run_step "b3 context measure --strict" ./target/debug/b3 context measure --strict
  run_step "cargo test --lib --test eval_contracts" cargo test --lib --test eval_contracts
else
  run_step "cargo build --release" cargo build --release
  run_step "b3 context measure --strict" ./target/release/b3 context measure --strict
  run_step "cargo test" cargo test
fi

if [[ -n "$RELEASE_PROOF" ]]; then
  if [[ -n "$(git status --porcelain)" ]]; then
    echo "RELEASE_PROOF_DIRTY: commit or clean working tree before emitting release proof" >&2
    exit 1
  fi
  head_sha="$(git rev-parse HEAD)"
  ver="$(crate_version)"
  mkdir -p "$(dirname "$RELEASE_PROOF")"
  cat > "$RELEASE_PROOF" <<EOF
schema=b3-release-proof-v1
head_sha=${head_sha}
version=${ver}
dirty=false
fmt=PASS
clippy=PASS
context_strict=PASS
cargo_test=PASS
EOF
  echo "RELEASE_PROOF_WRITTEN: ${RELEASE_PROOF} (head_sha=${head_sha} version=${ver})"
fi
