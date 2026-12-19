#!/usr/bin/env bash
set -euo pipefail

FAST=false
RELEASE_PROOF=""
VERIFY_RELEASE_PROOF=""
REPO_ROOT_ARG=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --fast) FAST=true; shift ;;
    --release-proof)
      [[ $# -ge 2 ]] || { echo "Missing value for --release-proof" >&2; exit 1; }
      RELEASE_PROOF="$2"; shift 2 ;;
    --verify-release-proof)
      [[ $# -ge 2 ]] || { echo "Missing value for --verify-release-proof" >&2; exit 1; }
      VERIFY_RELEASE_PROOF="$2"; shift 2 ;;
    --repo-root)
      [[ $# -ge 2 ]] || { echo "Missing value for --repo-root" >&2; exit 1; }
      REPO_ROOT_ARG="$2"; shift 2 ;;
    *) echo "Unknown option: $1" >&2; exit 1 ;;
  esac
done

CALLER_CWD="$(pwd)"
resolve_caller_path() {
  local p="$1"
  if [[ "$p" == /* || "$p" =~ ^[A-Za-z]:[\\/] ]]; then
    printf '%s' "$p"
  else
    printf '%s/%s' "$CALLER_CWD" "$p"
  fi
}
if [[ -n "$RELEASE_PROOF" ]]; then
  RELEASE_PROOF="$(resolve_caller_path "$RELEASE_PROOF")"
fi
if [[ -n "$VERIFY_RELEASE_PROOF" ]]; then
  VERIFY_RELEASE_PROOF="$(resolve_caller_path "$VERIFY_RELEASE_PROOF")"
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ -n "$REPO_ROOT_ARG" ]]; then
  REPO_ROOT="$(cd "$REPO_ROOT_ARG" && pwd)"
else
  REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
fi
cd "$REPO_ROOT"

ISOLATED_WT=""
cleanup() {
  cd "$REPO_ROOT" >/dev/null 2>&1 || true
  if [[ -n "$ISOLATED_WT" && -d "$ISOLATED_WT" ]]; then
    git -C "$REPO_ROOT" worktree remove --force "$ISOLATED_WT" >/dev/null 2>&1 || rm -rf "$ISOLATED_WT" || true
  fi
}
trap cleanup EXIT

git_head_sha() {
  local dir="$1"
  local sha
  sha="$(git -C "$dir" rev-parse --verify HEAD)" || { echo "RELEASE_PROOF_GIT_FAIL: git rev-parse HEAD failed" >&2; exit 1; }
  sha="${sha%$'\r'}"
  if [[ ! "$sha" =~ ^[0-9a-f]{40}$ ]]; then
    echo "RELEASE_PROOF_GIT_FAIL: invalid HEAD SHA '${sha}'" >&2
    exit 1
  fi
  printf '%s' "$sha"
}

assert_git_clean() {
  local dir="$1"
  local ctx="$2"
  local st
  st="$(git -C "$dir" status --porcelain --untracked-files=all --ignore-submodules=none)" || { echo "RELEASE_PROOF_GIT_FAIL: git status failed during ${ctx}" >&2; exit 1; }
  if [[ -n "$st" ]]; then
    echo "RELEASE_PROOF_DIRTY: working tree must be clean (${ctx})" >&2
    exit 1
  fi
}

crate_version() {
  local dir="$1"
  local toml_ver lock_ver
  [[ -f "${dir}/Cargo.toml" && -f "${dir}/Cargo.lock" ]] || { echo "RELEASE_PROOF_VERSION_FAIL: missing Cargo.toml or Cargo.lock" >&2; exit 1; }
  toml_ver="$(awk '/^\[package\][[:space:]]*$/ { p=1; next } /^\[/ { p=0 } p && /^[[:space:]]*version[[:space:]]*=[[:space:]]*"/ { sub(/^[^"]*"/, ""); sub(/".*$/, ""); print; exit }' "${dir}/Cargo.toml" | tr -d '\r')"
  lock_ver="$(awk '/^\[\[package\]\][[:space:]]*$/ { b=0; next } /^[[:space:]]*name[[:space:]]*=[[:space:]]*"b3"[[:space:]]*$/ { b=1; next } b && /^[[:space:]]*version[[:space:]]*=[[:space:]]*"/ { sub(/^[^"]*"/, ""); sub(/".*$/, ""); print; exit }' "${dir}/Cargo.lock" | tr -d '\r')"
  if [[ -z "$toml_ver" || "$toml_ver" != "$lock_ver" ]]; then
    echo "RELEASE_PROOF_VERSION_MISMATCH: Cargo.toml='${toml_ver}' Cargo.lock='${lock_ver}'" >&2
    exit 1
  fi
  if [[ ! "$toml_ver" =~ ^[0-9]+\.[0-9]+\.[0-9]+([+-][0-9A-Za-z.-]+)?$ ]]; then
    echo "RELEASE_PROOF_VERSION_INVALID: '${toml_ver}'" >&2
    exit 1
  fi
  printf '%s' "$toml_ver"
}

if [[ -n "$VERIFY_RELEASE_PROOF" ]]; then
  if [[ ! -f "$VERIFY_RELEASE_PROOF" ]]; then
    echo "RELEASE_PROOF_MISSING: ${VERIFY_RELEASE_PROOF}" >&2
    exit 1
  fi
  if [[ "${BASH_VERSINFO[0]:-0}" -lt 4 ]]; then
    echo "RELEASE_PROOF_BASH_TOO_OLD: Bash 4+ required for --verify-release-proof (found ${BASH_VERSION:-unknown})" >&2
    exit 1
  fi
  declare -A kv=()
  line_no=0
  while IFS= read -r raw_line || [[ -n "$raw_line" ]]; do
    line_no=$((line_no + 1))
    t="${raw_line%$'\r'}"
    t="${t#"${t%%[![:space:]]*}"}"
    t="${t%"${t##*[![:space:]]}"}"
    [[ -z "$t" || "$t" == \#* ]] && continue
    if [[ "$t" != *=* ]]; then
      echo "RELEASE_PROOF_MALFORMED: line ${line_no} missing key=value" >&2
      exit 1
    fi
    k="${t%%=*}"
    v="${t#*=}"
    if [[ -z "$k" || -z "$v" ]]; then
      echo "RELEASE_PROOF_MALFORMED: line ${line_no} empty key or value" >&2
      exit 1
    fi
    case "$k" in
      schema|head_sha|version|dirty|fmt|clippy|context_strict|cargo_test) ;;
      *)
        echo "RELEASE_PROOF_MALFORMED: unexpected field '${k}' on line ${line_no}" >&2
        exit 1 ;;
    esac
    if [[ -n "${kv[$k]+x}" ]]; then
      echo "RELEASE_PROOF_DUPLICATE_KEY: duplicate field '${k}' on line ${line_no}" >&2
      exit 1
    fi
    kv["$k"]="$v"
  done < "$VERIFY_RELEASE_PROOF"

  for req in schema head_sha version dirty fmt clippy context_strict cargo_test; do
    if [[ -z "${kv[$req]+x}" ]]; then
      echo "RELEASE_PROOF_MISSING_FIELD: missing required field '${req}'" >&2
      exit 1
    fi
  done
  [[ "${kv[schema]}" == "b3-release-proof-v1" ]] || { echo "RELEASE_PROOF_INVALID: bad schema '${kv[schema]}'" >&2; exit 1; }
  [[ "${kv[head_sha]}" =~ ^[0-9a-f]{40}$ ]] || { echo "RELEASE_PROOF_MALFORMED: invalid head_sha '${kv[head_sha]}'" >&2; exit 1; }
  [[ "${kv[version]}" =~ ^[0-9]+\.[0-9]+\.[0-9]+([+-][0-9A-Za-z.-]+)?$ ]] || { echo "RELEASE_PROOF_MALFORMED: invalid version '${kv[version]}'" >&2; exit 1; }
  [[ "${kv[dirty]}" == "false" ]] || { echo "RELEASE_PROOF_DIRTY_FIELD: expected dirty=false, got '${kv[dirty]}'" >&2; exit 1; }
  for k in fmt clippy context_strict cargo_test; do
    [[ "${kv[$k]}" == "PASS" ]] || { echo "RELEASE_PROOF_INCOMPLETE: ${k}=${kv[$k]}" >&2; exit 1; }
  done

  assert_git_clean "$REPO_ROOT" "verify-release-proof"
  head_sha="$(git_head_sha "$REPO_ROOT")"
  ver="$(crate_version "$REPO_ROOT")"
  [[ "${kv[head_sha]}" == "$head_sha" ]] || { echo "RELEASE_PROOF_STALE: head_sha mismatch (${kv[head_sha]} != ${head_sha})" >&2; exit 1; }
  [[ "${kv[version]}" == "$ver" ]] || { echo "RELEASE_PROOF_MISMATCH: version mismatch (${kv[version]} != ${ver})" >&2; exit 1; }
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

PRE_HEAD=""
PRE_VER=""
WORK_DIR="$REPO_ROOT"
if [[ -n "$RELEASE_PROOF" ]]; then
  assert_git_clean "$REPO_ROOT" "pre-verify"
  PRE_HEAD="$(git_head_sha "$REPO_ROOT")"
  PRE_VER="$(crate_version "$REPO_ROOT")"
  ISOLATED_WT="$(mktemp -d "${TMPDIR:-/tmp}/b3-release-proof-wt-XXXXXX")"
  rm -rf "$ISOLATED_WT"
  git -C "$REPO_ROOT" worktree add --detach "$ISOLATED_WT" "$PRE_HEAD" >/dev/null
  WORK_DIR="$ISOLATED_WT"
  if [[ -z "${CARGO_TARGET_DIR:-}" ]]; then
    export CARGO_TARGET_DIR="${REPO_ROOT}/target"
  fi
  cd "$WORK_DIR"
fi

run_step "cargo fmt --all -- --check" cargo fmt --all -- --check
run_step "cargo clippy --all-targets -- -D warnings" cargo clippy --all-targets -- -D warnings

TARGET_ROOT="${CARGO_TARGET_DIR:-${WORK_DIR}/target}"
B3_BIN_NAME="b3"
if [[ -x "${TARGET_ROOT}/release/b3.exe" || -x "${TARGET_ROOT}/debug/b3.exe" || "${OS:-}" == "Windows_NT" ]]; then
  B3_BIN_NAME="b3.exe"
fi

if $FAST; then
  run_step "cargo build --bin b3" cargo build --bin b3
  run_step "b3 context measure --strict" "${TARGET_ROOT}/debug/${B3_BIN_NAME}" context measure --strict
  run_step "cargo test --lib --test eval_contracts" cargo test --lib --test eval_contracts
else
  run_step "cargo build --release" cargo build --release
  run_step "b3 context measure --strict" "${TARGET_ROOT}/release/${B3_BIN_NAME}" context measure --strict
  run_step "cargo test" cargo test
fi

if [[ -n "$RELEASE_PROOF" ]]; then
  assert_git_clean "$WORK_DIR" "post-verify-snapshot"
  snap_head="$(git_head_sha "$WORK_DIR")"
  if [[ "$snap_head" != "$PRE_HEAD" ]]; then
    echo "RELEASE_PROOF_DRIFT: snapshot HEAD changed (${PRE_HEAD} -> ${snap_head})" >&2
    exit 1
  fi
  assert_git_clean "$REPO_ROOT" "post-verify-repo"
  post_head="$(git_head_sha "$REPO_ROOT")"
  post_ver="$(crate_version "$REPO_ROOT")"
  if [[ "$post_head" != "$PRE_HEAD" ]]; then
    echo "RELEASE_PROOF_DRIFT: repo HEAD changed during verification (${PRE_HEAD} -> ${post_head})" >&2
    exit 1
  fi
  if [[ "$post_ver" != "$PRE_VER" ]]; then
    echo "RELEASE_PROOF_DRIFT: crate version changed during verification (${PRE_VER} -> ${post_ver})" >&2
    exit 1
  fi
  mkdir -p "$(dirname "$RELEASE_PROOF")"
  cat > "$RELEASE_PROOF" <<EOF
schema=b3-release-proof-v1
head_sha=${PRE_HEAD}
version=${PRE_VER}
dirty=false
fmt=PASS
clippy=PASS
context_strict=PASS
cargo_test=PASS
EOF
  echo "RELEASE_PROOF_WRITTEN: ${RELEASE_PROOF} (head_sha=${PRE_HEAD} version=${PRE_VER})"
fi
