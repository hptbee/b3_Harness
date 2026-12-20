#!/usr/bin/env bash
# Checksum-verified bootstrap & rollback helper for the native `b3` binary.
# Supports local offline release bundles (--release-dir) or GitHub Releases (--version).
# Usage:
#   ./scripts/bootstrap-b3.sh [--version latest|v0.2.0] [--release-dir DIR] [--install-dir DIR] [--repo OWNER/REPO] [--target TRIPLE] [--rollback] [--dry-run]
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

VERSION="latest"
RELEASE_DIR=""
RELEASE_DIR_SET=false
INSTALL_DIR="${REPO_ROOT}/target/release"
REPO="hptbee/b3_Harness"
TARGET=""
ROLLBACK=false
DRY_RUN=false

fail() {
  echo "$1" >&2
  exit 1
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version)
      [[ $# -ge 2 ]] || fail "BOOTSTRAP_FAIL: missing value for --version"
      VERSION="$2"; shift 2 ;;
    --release-dir)
      [[ $# -ge 2 ]] || fail "BOOTSTRAP_FAIL: missing value for --release-dir"
      RELEASE_DIR="$2"; RELEASE_DIR_SET=true; shift 2 ;;
    --install-dir)
      [[ $# -ge 2 ]] || fail "BOOTSTRAP_FAIL: missing value for --install-dir"
      INSTALL_DIR="$2"; shift 2 ;;
    --repo)
      [[ $# -ge 2 ]] || fail "BOOTSTRAP_FAIL: missing value for --repo"
      REPO="$2"; shift 2 ;;
    --target)
      [[ $# -ge 2 ]] || fail "BOOTSTRAP_FAIL: missing value for --target"
      TARGET="$2"; shift 2 ;;
    --rollback) ROLLBACK=true; shift ;;
    --dry-run) DRY_RUN=true; shift ;;
    -h|--help)
      echo "Usage: $0 [--version latest|TAG] [--release-dir DIR] [--install-dir DIR] [--repo OWNER/REPO] [--target TRIPLE] [--rollback] [--dry-run]"
      exit 0 ;;
    *) fail "BOOTSTRAP_FAIL: unknown argument '$1'" ;;
  esac
done

has_ctrl_or_newline() {
  local val="$1" stripped
  stripped="$(printf '%s' "$val" | LC_ALL=C tr -d '\000-\037\177')"
  [[ "$stripped" != "$val" ]]
}

validate_nonempty_no_ctrl() {
  local val="$1" label="$2"
  local trimmed
  trimmed="$(printf '%s' "$val" | tr -d ' \t\r\n')"
  [[ -n "$trimmed" ]] || fail "BOOTSTRAP_FAIL: invalid $label (empty)"
  if has_ctrl_or_newline "$val"; then
    fail "BOOTSTRAP_FAIL: invalid $label (control characters)"
  fi
}

has_dotdot_segment() {
  local norm="${1//\\//}"
  case "$norm" in
    ..|*/..|../*|*/../*) return 0 ;;
    *) return 1 ;;
  esac
}

# 1. Strict input validation before constructing paths/URLs
validate_nonempty_no_ctrl "$INSTALL_DIR" "install-dir"
has_dotdot_segment "$INSTALL_DIR" && fail "BOOTSTRAP_FAIL: invalid install-dir (path traversal '..' not allowed)"

if $RELEASE_DIR_SET; then
  validate_nonempty_no_ctrl "$RELEASE_DIR" "release-dir"
  has_dotdot_segment "$RELEASE_DIR" && fail "BOOTSTRAP_FAIL: invalid release-dir (path traversal '..' not allowed)"
fi

validate_nonempty_no_ctrl "$REPO" "repo"
if ! printf '%s\n' "$REPO" | grep -Eq '^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$'; then
  fail "BOOTSTRAP_FAIL: invalid repo '$REPO'"
fi
case "$REPO" in
  *..*) fail "BOOTSTRAP_FAIL: invalid repo '$REPO'" ;;
  ./*|*/.|.) fail "BOOTSTRAP_FAIL: invalid repo '$REPO'" ;;
esac

validate_nonempty_no_ctrl "$VERSION" "version"
if [[ "$VERSION" != "latest" ]]; then
  case "$VERSION" in
    *..*) fail "BOOTSTRAP_FAIL: invalid version '$VERSION'" ;;
  esac
  if ! printf '%s\n' "$VERSION" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+([+-][A-Za-z0-9.-]+)?$'; then
    fail "BOOTSTRAP_FAIL: invalid version '$VERSION'"
  fi
fi

if [[ -z "$TARGET" ]]; then
  os_name="$(uname -s)"
  arch_name="$(uname -m)"
  case "${os_name}:${arch_name}" in
    Linux:x86_64|Linux:amd64) TARGET="x86_64-unknown-linux-gnu" ;;
    Darwin:arm64|Darwin:aarch64) TARGET="aarch64-apple-darwin" ;;
    Darwin:x86_64) TARGET="x86_64-apple-darwin" ;;
    MINGW*:x86_64|MSYS*:x86_64|CYGWIN*:x86_64) TARGET="x86_64-pc-windows-msvc" ;;
    *) fail "BOOTSTRAP_FAIL: unsupported platform ${os_name}/${arch_name}; pass --target explicitly" ;;
  esac
fi

case "$TARGET" in
  x86_64-pc-windows-msvc|x86_64-unknown-linux-gnu|aarch64-apple-darwin|x86_64-apple-darwin) ;;
  *) fail "BOOTSTRAP_FAIL: unsupported target '$TARGET'" ;;
esac

if [[ "$TARGET" == *windows* ]]; then
  DEST_NAME="b3.exe"
  ARTIFACT_NAME="b3-${TARGET}.exe"
else
  DEST_NAME="b3"
  ARTIFACT_NAME="b3-${TARGET}"
fi

# Lexical resolution against PWD without resolving symlinks
case "$INSTALL_DIR" in
  /*|[A-Za-z]:/*|[A-Za-z]:\\*) ;;
  *) INSTALL_DIR="${PWD%/}/${INSTALL_DIR}" ;;
esac
INSTALL_DIR="$(printf '%s' "$INSTALL_DIR" | awk '{ gsub(/\\/, "/"); gsub(/\/+/, "/"); while (gsub(/\/\.\//, "/")) {} sub(/\/\.$/, ""); if (length($0) > 1 && $0 !~ /^[A-Za-z]:\/$/) sub(/\/$/, ""); print }')"

DEST_PATH="${INSTALL_DIR}/${DEST_NAME}"
PREV_PATH="${DEST_PATH}.prev"
LOCK_DIR="${INSTALL_DIR}/.b3-bootstrap.lock"

assert_not_symlink() {
  local p="$1" label="$2"
  if [[ -L "$p" ]]; then
    fail "BOOTSTRAP_FAIL: refusing symlink $label at $p"
  fi
}

assert_ancestors_not_symlink() {
  local norm="$1"
  if [[ "$(uname -s)" == "Darwin" ]]; then
    case "$norm" in
      /tmp) norm="/private/tmp" ;;
      /tmp/*) norm="/private/tmp${norm#/tmp}" ;;
      /var) norm="/private/var" ;;
      /var/*) norm="/private/var${norm#/var}" ;;
      /etc) norm="/private/etc" ;;
      /etc/*) norm="/private/etc${norm#/etc}" ;;
    esac
  fi
  local cur=""
  local rem="${norm#/}"
  case "$norm" in
    [A-Za-z]:/*)
      cur="${norm%%:*}:"
      rem="${norm#*:}"
      rem="${rem#/}"
      ;;
  esac
  local old_ifs="$IFS"
  local seg
  IFS='/'
  for seg in $rem; do
    [[ -z "$seg" || "$seg" == "." ]] && continue
    cur="${cur}/${seg}"
    if [[ -L "$cur" ]]; then
      IFS="$old_ifs"
      fail "BOOTSTRAP_FAIL: refusing symlink ancestor/dir at $cur"
    fi
  done
  IFS="$old_ifs"
}

can_smoke_test_target() {
  local os_name arch_name
  os_name="$(uname -s)"
  arch_name="$(uname -m)"
  case "${os_name}:${arch_name}:${TARGET}" in
    Linux:x86_64:x86_64-unknown-linux-gnu|Linux:amd64:x86_64-unknown-linux-gnu) return 0 ;;
    Darwin:arm64:aarch64-apple-darwin|Darwin:aarch64:aarch64-apple-darwin) return 0 ;;
    Darwin:x86_64:x86_64-apple-darwin) return 0 ;;
    MINGW*:x86_64:x86_64-pc-windows-msvc|MSYS*:x86_64:x86_64-pc-windows-msvc|CYGWIN*:x86_64:x86_64-pc-windows-msvc) return 0 ;;
    *) return 1 ;;
  esac
}

smoke_check_bin() {
  local bin="$1"
  local expected_ver="${2:-}"
  if ! can_smoke_test_target; then
    if [[ "$DRY_RUN" == "true" ]]; then
      printf '%s' '(cross-target; smoke skipped)'
      return 0
    fi
    echo "cross-target smoke check is not permitted for live install/rollback ($TARGET)" >&2
    return 1
  fi
  local tmp_base="${TMPDIR:-/tmp}"
  if [[ -n "${STAGING:-}" && -d "${STAGING:-}" ]]; then
    tmp_base="$STAGING"
  fi
  local tmp_out tmp_err
  tmp_out="$(mktemp "${tmp_base}/b3-smoke-out-XXXXXX")"
  tmp_err="$(mktemp "${tmp_base}/b3-smoke-err-XXXXXX")"
  local pid ticks=0 timed_out=true
  if command -v setsid >/dev/null 2>&1; then
    setsid "$bin" --version >"$tmp_out" 2>"$tmp_err" &
  elif command -v perl >/dev/null 2>&1; then
    perl -MPOSIX -e 'POSIX::setsid(); exec @ARGV or exit 127' -- "$bin" --version >"$tmp_out" 2>"$tmp_err" &
  else
    "$bin" --version >"$tmp_out" 2>"$tmp_err" &
  fi
  pid=$!
  while [[ $ticks -lt 50 ]]; do
    if ! kill -0 "$pid" 2>/dev/null; then
      timed_out=false
      break
    fi
    sleep 0.1
    ticks=$((ticks + 1))
  done
  if $timed_out && kill -0 "$pid" 2>/dev/null; then
    local pgid child_pids cpid cppid
    pgid="$(ps -o pgid= -p "$pid" 2>/dev/null | tr -d '[:space:]' || true)"
    child_pids="$(ps -o pid= -o ppid= 2>/dev/null | awk -v p="$pid" '$2 == p { print $1 }' || true)"
    if [[ -n "$pgid" && "$pgid" == "$pid" ]]; then
      kill -TERM -- -"$pid" 2>/dev/null || true
      sleep 0.1
      kill -KILL -- -"$pid" 2>/dev/null || true
    else
      for cpid in $child_pids; do
        kill -TERM "$cpid" 2>/dev/null || true
      done
      kill -TERM "$pid" 2>/dev/null || true
      sleep 0.1
      for cpid in $child_pids; do
        cppid="$(ps -o ppid= -p "$cpid" 2>/dev/null | tr -d '[:space:]' || true)"
        if [[ "$cppid" == "$pid" || "$cppid" == "1" ]]; then
          kill -KILL "$cpid" 2>/dev/null || true
        fi
      done
      kill -KILL "$pid" 2>/dev/null || true
    fi
    wait "$pid" 2>/dev/null || true
    rm -f "$tmp_out" "$tmp_err"
    echo "smoke check timed out after 5s for $bin" >&2
    return 1
  fi
  local rc=0
  wait "$pid" || rc=$?
  local out err
  out="$(tr -d '\r' < "$tmp_out")"
  err="$(tr -d '\r' < "$tmp_err")"
  rm -f "$tmp_out" "$tmp_err"
  if [[ $rc -ne 0 ]]; then
    echo "smoke check exited $rc for $bin (stderr: $err)" >&2
    return 1
  fi
  if [[ -n "$expected_ver" ]]; then
    if [[ "$out" != "b3 ${expected_ver}" ]]; then
      echo "smoke check version mismatch: expected 'b3 ${expected_ver}', got '${out}'" >&2
      return 1
    fi
  else
    if [[ "$out" != b3\ * ]]; then
      echo "smoke check unexpected output: '${out}'" >&2
      return 1
    fi
  fi
  printf '%s\n' "$out" | awk 'NR==1{print; exit}'
}

STAGING=""
SAME_FS_STAGED=""
PREV_TMP=""
RB_TMP=""
LOCK_HELD=false

cleanup() {
  if [[ -n "${STAGING:-}" ]]; then rm -rf "$STAGING" 2>/dev/null || true; fi
  if [[ -n "${SAME_FS_STAGED:-}" ]]; then rm -f "$SAME_FS_STAGED" 2>/dev/null || true; fi
  if [[ -n "${PREV_TMP:-}" ]]; then rm -f "$PREV_TMP" 2>/dev/null || true; fi
  if [[ -n "${RB_TMP:-}" ]]; then rm -f "$RB_TMP" 2>/dev/null || true; fi
  if [[ "${LOCK_HELD:-false}" == "true" ]]; then rmdir "$LOCK_DIR" 2>/dev/null || true; fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

acquire_lock() {
  assert_not_symlink "$LOCK_DIR" ".b3-bootstrap.lock"
  local attempt=0
  while [[ $attempt -lt 10 ]]; do
    if mkdir "$LOCK_DIR" 2>/dev/null; then
      LOCK_HELD=true
      return 0
    fi
    attempt=$((attempt + 1))
    if [[ $attempt -lt 10 ]]; then
      sleep 0.1
    fi
  done
  fail "BOOTSTRAP_FAIL: concurrent bootstrap in progress (if no bootstrap is running, remove stale lock dir: $LOCK_DIR)"
}

# 2. Ancestor & destination symlink rejection
assert_ancestors_not_symlink "$INSTALL_DIR"
if [[ -e "$INSTALL_DIR" && ! -d "$INSTALL_DIR" ]]; then
  fail "BOOTSTRAP_FAIL: install-dir is not a directory: $INSTALL_DIR"
fi
assert_not_symlink "$DEST_PATH" "$DEST_NAME"
if [[ -e "$DEST_PATH" && ! -f "$DEST_PATH" ]]; then
  fail "BOOTSTRAP_FAIL: destination is not a regular file: $DEST_PATH"
fi
assert_not_symlink "$PREV_PATH" "${DEST_NAME}.prev"
if [[ -e "$PREV_PATH" && ! -f "$PREV_PATH" ]]; then
  fail "BOOTSTRAP_FAIL: backup path is not a regular file: $PREV_PATH"
fi
assert_not_symlink "$LOCK_DIR" ".b3-bootstrap.lock"

if $ROLLBACK; then
  if ! $DRY_RUN && ! can_smoke_test_target; then
    fail "ROLLBACK_FAIL: cross-target live rollback is not supported for '$TARGET' (host smoke check required; pass --dry-run to validate paths only)"
  fi
  if [[ ! -f "$PREV_PATH" || ! -s "$PREV_PATH" ]]; then
    fail "ROLLBACK_FAIL: missing or empty backup binary at $PREV_PATH"
  fi
  if ! smoke_check_bin "$PREV_PATH" >/dev/null; then
    fail "ROLLBACK_FAIL: backup binary failed smoke check at $PREV_PATH"
  fi
  if $DRY_RUN; then
    echo "DRY_RUN: would restore $PREV_PATH -> $DEST_PATH"
    exit 0
  fi

  acquire_lock
  assert_ancestors_not_symlink "$INSTALL_DIR"
  assert_not_symlink "$DEST_PATH" "$DEST_NAME"
  assert_not_symlink "$PREV_PATH" "${DEST_NAME}.prev"
  if [[ ! -f "$PREV_PATH" || ! -s "$PREV_PATH" ]]; then
    fail "ROLLBACK_FAIL: missing or empty backup binary at $PREV_PATH"
  fi
  if ! smoke_check_bin "$PREV_PATH" >/dev/null; then
    fail "ROLLBACK_FAIL: backup binary failed smoke check at $PREV_PATH"
  fi

  RB_TMP="${DEST_PATH}.rb.$$.${RANDOM}"
  cp -f "$PREV_PATH" "$RB_TMP"
  chmod 0755 "$RB_TMP"
  mv -f "$RB_TMP" "$DEST_PATH"
  RB_TMP=""
  echo "ROLLBACK_OK: restored=$DEST_PATH"
  exit 0
fi

if ! $DRY_RUN && ! can_smoke_test_target; then
  fail "BOOTSTRAP_FAIL: cross-target live install is not supported for '$TARGET' (host smoke check cannot execute on $(uname -s)/$(uname -m); pass --dry-run to verify checksums only)"
fi

EXPECTED_SMOKE_VER=""
if [[ "$VERSION" != "latest" ]]; then
  EXPECTED_SMOKE_VER="${VERSION#v}"
fi

sha256_file() {
  local f="$1"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$f" | awk '{print tolower($1)}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$f" | awk '{print tolower($1)}'
  else
    fail "BOOTSTRAP_FAIL: sha256sum or shasum is required"
  fi
}

gh_authenticated() {
  command -v gh >/dev/null 2>&1 || return 1
  if [[ -n "${GH_TOKEN:-}" || -n "${GITHUB_TOKEN:-}" ]]; then
    return 0
  fi
  gh auth status >/dev/null 2>&1
}

resolve_auth_token() {
  local tok="${GH_TOKEN:-${GITHUB_TOKEN:-}}"
  [[ -n "$tok" ]] || return 0
  if has_ctrl_or_newline "$tok"; then
    fail "BOOTSTRAP_FAIL: invalid GH_TOKEN/GITHUB_TOKEN (contains control characters)"
  fi
  printf '%s' "$tok" | sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//'
}

validate_github_api_url() {
  local url="$1" label="$2"
  if has_ctrl_or_newline "$url"; then
    fail "BOOTSTRAP_FAIL: refusing unsafe ${label} (control characters)"
  fi
  if ! printf '%s\n' "$url" | grep -Eq '^https://api\.github\.com/repos/[A-Za-z0-9._-]+/[A-Za-z0-9._-]+/releases/(latest|tags/v[0-9]+\.[0-9]+\.[0-9]+([+-][A-Za-z0-9.-]+)?|assets/[0-9]+)$'; then
    fail "BOOTSTRAP_FAIL: refusing unsafe/non-HTTPS ${label}"
  fi
}

curl_with_token() {
  local token="$1" accept_hdr="$2" url="$3" out_file="$4"
  validate_github_api_url "$url" "GitHub API URL"
  local safe_token
  safe_token="$(printf '%s' "$token" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g')"
  printf 'header = "Authorization: Bearer %s"\nheader = "Accept: %s"\nheader = "User-Agent: b3-bootstrap"\n' \
    "$safe_token" "$accept_hdr" | curl -fsSL --proto '=https' --proto-redir '=https' -K - "$url" -o "$out_file"
}

extract_release_asset_url() {
  local json_file="$1" target_asset="$2"
  awk -v target="$target_asset" '
    BEGIN {
      depth = 0; in_str = 0; esc = 0; str = "";
      expect_val = 0; in_assets = 0; assets_bracket = 0;
      asset_url = ""; asset_name = "";
    }
    {
      n = length($0)
      for (i = 1; i <= n; i++) {
        ch = substr($0, i, 1)
        if (in_str) {
          if (esc) {
            str = str ch
            esc = 0
          } else if (ch == "\\") {
            esc = 1
          } else if (ch == "\"") {
            in_str = 0
            if (expect_val) {
              if (in_assets && depth == 2) {
                if (last_key[2] == "url") asset_url = str
                else if (last_key[2] == "name") asset_name = str
              }
              expect_val = 0
            } else {
              last_key[depth] = str
            }
          } else {
            str = str ch
          }
          continue
        }
        if (ch == "\"") {
          in_str = 1
          str = ""
        } else if (ch == "{") {
          depth++
          if (in_assets && depth == 2) {
            asset_url = ""
            asset_name = ""
          }
          expect_val = 0
        } else if (ch == "}") {
          if (in_assets && depth == 2) {
            if (asset_name == target && asset_url != "") {
              print asset_url
              exit 0
            }
          }
          last_key[depth] = ""
          depth--
          expect_val = 0
        } else if (ch == "[") {
          if (depth == 1 && last_key[1] == "assets" && expect_val) {
            in_assets = 1
            assets_bracket = 1
          } else if (in_assets) {
            assets_bracket++
          }
          expect_val = 0
        } else if (ch == "]") {
          if (in_assets) {
            assets_bracket--
            if (assets_bracket <= 0) in_assets = 0
          }
          expect_val = 0
        } else if (ch == ":") {
          expect_val = 1
        } else if (ch == ",") {
          expect_val = 0
        }
      }
    }
  ' "$json_file"
}

download_release_asset() {
  local repo="$1" version="$2" base_url="$3" asset="$4" out_file="$5" use_gh="$6"
  if [[ "$use_gh" == "true" ]]; then
    local -a gh_args=(release download)
    if [[ "$version" != "latest" ]]; then
      gh_args+=("$version")
    fi
    gh_args+=(--repo "$repo" --pattern "$asset" --output "$out_file" --clobber)
    local gh_err=""
    if ! gh_err="$(gh "${gh_args[@]}" 2>&1)"; then
      fail "BOOTSTRAP_FAIL: failed to download ${asset} from ${repo} via gh (${gh_err})"
    fi
    assert_not_symlink "$out_file" "$asset"
    if [[ ! -f "$out_file" || ! -s "$out_file" ]]; then
      fail "BOOTSTRAP_FAIL: empty or invalid ${asset} downloaded via gh from ${repo}"
    fi
    return 0
  fi
  if ! command -v curl >/dev/null 2>&1; then
    fail "BOOTSTRAP_FAIL: curl is required for remote download (or install/authenticate gh, set GH_TOKEN/GITHUB_TOKEN, or pass --release-dir)"
  fi
  local token
  token="$(resolve_auth_token)"
  if [[ -n "$token" ]]; then
    local release_json="${STAGING}/release.json"
    if [[ ! -s "$release_json" ]]; then
      local api_url
      if [[ "$version" == "latest" ]]; then
        api_url="https://api.github.com/repos/${repo}/releases/latest"
      else
        api_url="https://api.github.com/repos/${repo}/releases/tags/${version}"
      fi
      if ! curl_with_token "$token" "application/vnd.github+json" "$api_url" "$release_json"; then
        rm -f "$release_json" 2>/dev/null || true
        fail "BOOTSTRAP_FAIL: failed to query GitHub Releases API for ${repo} (${version}); verify GH_TOKEN/GITHUB_TOKEN has repo read access, run 'gh auth login', or pass --release-dir"
      fi
    fi
    local asset_url
    asset_url="$(extract_release_asset_url "$release_json" "$asset")"
    if [[ -z "$asset_url" ]]; then
      fail "BOOTSTRAP_FAIL: release asset '${asset}' not found in ${repo} (${version}) via GitHub Releases API; check version/target or pass --release-dir"
    fi
    validate_github_api_url "$asset_url" "release asset URL"
    if ! curl_with_token "$token" "application/octet-stream" "$asset_url" "$out_file"; then
      fail "BOOTSTRAP_FAIL: failed to download ${asset} from ${repo} via GitHub Releases API; verify GH_TOKEN/GITHUB_TOKEN has repo read access, run 'gh auth login', or pass --release-dir"
    fi
    assert_not_symlink "$out_file" "$asset"
    if [[ ! -f "$out_file" || ! -s "$out_file" ]]; then
      fail "BOOTSTRAP_FAIL: empty or invalid ${asset} downloaded via GitHub Releases API from ${repo}"
    fi
    return 0
  fi
  if ! curl -fsSL --proto '=https' --proto-redir '=https' "${base_url}/${asset}" -o "$out_file"; then
    fail "BOOTSTRAP_FAIL: failed to download ${asset} from ${base_url}/${asset}; if '${repo}' is private, set GH_TOKEN/GITHUB_TOKEN, run 'gh auth login', or pass --release-dir"
  fi
}

STAGING="$(mktemp -d "${TMPDIR:-/tmp}/b3-bootstrap-XXXXXX")"
SUMS_FILE="${STAGING}/SHA256SUMS.txt"
STAGED_BIN="${STAGING}/${ARTIFACT_NAME}"
USE_GH_AUTH=false
BASE_URL=""

if [[ -n "$RELEASE_DIR" ]]; then
  [[ -d "$RELEASE_DIR" ]] || fail "BOOTSTRAP_FAIL: release-dir not found: $RELEASE_DIR"
  [[ -f "${RELEASE_DIR}/SHA256SUMS.txt" ]] || fail "BOOTSTRAP_FAIL: missing SHA256SUMS.txt in $RELEASE_DIR"
  cp -f "${RELEASE_DIR}/SHA256SUMS.txt" "$SUMS_FILE"
else
  if gh_authenticated; then
    USE_GH_AUTH=true
  fi
  if [[ "$VERSION" == "latest" ]]; then
    BASE_URL="https://github.com/${REPO}/releases/latest/download"
  else
    BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
  fi
  download_release_asset "$REPO" "$VERSION" "$BASE_URL" "SHA256SUMS.txt" "$SUMS_FILE" "$USE_GH_AUTH"
fi

# 3. Strict SHA256SUMS.txt parsing (Bash 3.2 / BSD awk safe) before fetching binary
if ! EXPECTED_SHA="$(awk -v art="$ARTIFACT_NAME" '
  {
    sub(/\r$/, "")
    if ($0 ~ /^[ \t]*$/) next
    nonblank++
    if (NF != 2 || length($1) != 64 || $1 !~ /^[0-9a-fA-F]+$/ || $0 !~ /^[0-9a-fA-F]+[ \t]+\*?(\.\/)?[A-Za-z0-9._-]+$/) {
      print "ERR:malformed"
      err = 1
      exit 2
    }
    h = tolower($1)
    f = $2
    sub(/^\*/, "", f)
    sub(/^\.\//, "", f)
    if (f == "." || f == ".." || index(f, "..") > 0) {
      print "ERR:invalid_name"
      err = 1
      exit 2
    }
    if (f in seen) {
      print "ERR:duplicate"
      err = 1
      exit 2
    }
    seen[f] = h
    if (f == art) {
      found = h
    }
  }
  END {
    if (err) exit 2
    if (nonblank == 0) { print "ERR:empty"; exit 2 }
    if (found == "") { print "ERR:missing"; exit 2 }
    print found
  }
' "$SUMS_FILE")"; then
  if [[ "$EXPECTED_SHA" == "ERR:missing" ]]; then
    fail "BOOTSTRAP_FAIL: no prebuilt release artifact '$ARTIFACT_NAME' in SHA256SUMS.txt for target '$TARGET' (build from source with 'cargo build --release')"
  fi
  fail "BOOTSTRAP_FAIL: invalid SHA256SUMS.txt for $ARTIFACT_NAME ($EXPECTED_SHA)"
fi
if ! printf '%s' "$EXPECTED_SHA" | grep -Eq '^[0-9a-f]{64}$'; then
  fail "BOOTSTRAP_FAIL: invalid SHA256SUMS.txt for $ARTIFACT_NAME ($EXPECTED_SHA)"
fi

if [[ -n "$RELEASE_DIR" ]]; then
  [[ -f "${RELEASE_DIR}/${ARTIFACT_NAME}" ]] || fail "BOOTSTRAP_FAIL: missing $ARTIFACT_NAME in $RELEASE_DIR"
  cp -f "${RELEASE_DIR}/${ARTIFACT_NAME}" "$STAGED_BIN"
else
  download_release_asset "$REPO" "$VERSION" "$BASE_URL" "$ARTIFACT_NAME" "$STAGED_BIN" "$USE_GH_AUTH"
fi

ACTUAL_SHA="$(sha256_file "$STAGED_BIN")"
if [[ "$ACTUAL_SHA" != "$EXPECTED_SHA" ]]; then
  fail "BOOTSTRAP_FAIL: sha256 mismatch for $ARTIFACT_NAME (expected=$EXPECTED_SHA actual=$ACTUAL_SHA)"
fi

chmod 0755 "$STAGED_BIN" || true

if $DRY_RUN; then
  if ! smoke_check_bin "$STAGED_BIN" "$EXPECTED_SMOKE_VER" >/dev/null; then
    fail "BOOTSTRAP_FAIL: dry-run smoke check failed for $STAGED_BIN"
  fi
  echo "DRY_RUN: verified sha256=$ACTUAL_SHA target=$TARGET dest=$DEST_PATH"
  exit 0
fi

# 4. Safe InstallDir creation, lock, same-FS staging, pre-activation smoke test, atomic replace
mkdir -p "$INSTALL_DIR"
assert_ancestors_not_symlink "$INSTALL_DIR"
assert_not_symlink "$DEST_PATH" "$DEST_NAME"
assert_not_symlink "$PREV_PATH" "${DEST_NAME}.prev"
acquire_lock
assert_ancestors_not_symlink "$INSTALL_DIR"
assert_not_symlink "$DEST_PATH" "$DEST_NAME"
assert_not_symlink "$PREV_PATH" "${DEST_NAME}.prev"

SAME_FS_STAGED="${DEST_PATH}.new.$$.${RANDOM}"
cp -f "$STAGED_BIN" "$SAME_FS_STAGED"
chmod 0755 "$SAME_FS_STAGED"
assert_not_symlink "$SAME_FS_STAGED" "staged-binary"

if ! ver_out="$(smoke_check_bin "$SAME_FS_STAGED" "$EXPECTED_SMOKE_VER")"; then
  fail "BOOTSTRAP_FAIL: pre-activation smoke check failed for $SAME_FS_STAGED"
fi

if [[ -f "$DEST_PATH" ]]; then
  PREV_TMP="${PREV_PATH}.tmp.$$.${RANDOM}"
  cp -f "$DEST_PATH" "$PREV_TMP"
  chmod 0755 "$PREV_TMP" || true
  if ! mv -f "$SAME_FS_STAGED" "$DEST_PATH"; then
    fail "BOOTSTRAP_FAIL: failed to activate staged binary at $DEST_PATH"
  fi
  SAME_FS_STAGED=""
  if ! mv -f "$PREV_TMP" "$PREV_PATH"; then
    if mv -f "$PREV_TMP" "$DEST_PATH"; then
      PREV_TMP=""
      fail "BOOTSTRAP_FAIL: failed to publish rollback backup at $PREV_PATH (restored active binary)"
    else
      SAVED_PREV="$PREV_TMP"
      PREV_TMP=""
      fail "BOOTSTRAP_FAIL: failed to publish rollback backup at $PREV_PATH and failed to restore $DEST_PATH; previous active binary preserved at $SAVED_PREV"
    fi
  fi
  PREV_TMP=""
else
  mv -f "$SAME_FS_STAGED" "$DEST_PATH"
  SAME_FS_STAGED=""
fi

echo "BOOTSTRAP_OK: target=$TARGET dest=$DEST_PATH sha256=$ACTUAL_SHA version=${ver_out}"
