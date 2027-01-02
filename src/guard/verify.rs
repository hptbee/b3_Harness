use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use crate::error::{fail, B3Error};
use crate::fs::{
    format_utc_iso8601_now, is_hex64_lower, is_reparse_or_symlink, is_reparse_or_symlink_meta,
    normalize_path_value, normalize_repo_root, path_matches_prefix, sha256_bytes_hex, sort_ordinal,
    split_canonical_path_csv, split_csv_list_as_paths, split_path_csv_checked,
    strip_unsafe_control_chars, test_checkpoint_path, test_path_match, valid_timestamp_utc,
    write_atomic_lf, write_atomic_streamed,
};
use crate::git::{
    git_err_detail, git_hash_text, is_hex40, merge_base_is_ancestor, run_git, run_git_paths_z,
    run_git_pathspecs, run_git_pathspecs_z, GitZMode,
};
use crate::guard::paths::{
    exact_worker_root_path, resolve_artifact_path, verify_run_lock_dir, ArtifactPurpose,
};
use crate::guard::test_proof::{
    encode_proven_cases_field, evaluate_required_cases, hash_proven_cases,
    parse_and_verify_proven_cases_field, parse_required_cases, parse_structured_results,
    receipt_proves_all_required_cases, RequiredCaseProofOutcome, RequiredTestCase,
    TestResultsFormat, MAX_TEST_RESULTS_BYTES,
};
use crate::process::run_command_streaming;
use crate::toml_lite::{format_toml_value, parse_toml_strict, TomlDocument, MAX_TOML_BYTES};

const ZERO_OID: &str = "0000000000000000000000000000000000000000";
/// Default timeout applied to `verify-run` when `--timeout-ms` is omitted (10 minutes).
pub const DEFAULT_VERIFY_TIMEOUT_MS: u64 = 600_000;
/// Maximum allowed explicit `--timeout-ms` value (24 hours).
pub const MAX_VERIFY_TIMEOUT_MS: u64 = 86_400_000;
/// Maximum excerpt lines emitted after the header line for non-PASS verification output.
const MAX_COMPACT_EXCERPT_LINES: usize = 35;
/// Maximum bytes per sanitized excerpt line before UTF-8 boundary truncation.
pub(crate) const MAX_EXCERPT_LINE_BYTES: usize = 512;
/// Maximum total joined bytes for a compact failure excerpt.
pub(crate) const MAX_COMPACT_EXCERPT_BYTES: usize = 8192;

/// Truncates `s` to at most `max_bytes` bytes on a valid UTF-8 character boundary.
pub(crate) fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

pub(crate) fn resolve_verify_timeout_ms(timeout_ms: Option<u64>) -> Result<Option<u64>, B3Error> {
    match timeout_ms {
        None => Ok(Some(DEFAULT_VERIFY_TIMEOUT_MS)),
        Some(0) => Ok(None),
        Some(ms) if ms <= MAX_VERIFY_TIMEOUT_MS => Ok(Some(ms)),
        Some(ms) => Err(fail(
            format!("VERIFY_RUN_FAIL: --timeout-ms {ms} exceeds max {MAX_VERIFY_TIMEOUT_MS}"),
            1,
        )),
    }
}

#[derive(Debug, Clone)]
pub struct TreeFingerprint {
    pub head_sha: String,
    pub tree_hash: String,
    pub paths_csv: String,
    pub unstaged_in_scope: Vec<String>,
    pub(crate) unstaged_manifests: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct PeekedReceiptBinding {
    pub(crate) attempt_seq: Option<u64>,
    pub(crate) is_reused_receipt: bool,
    pub(crate) reused_from_run_id: String,
    pub(crate) reused_from_receipt: String,
    pub(crate) reused_from_attempt_id: String,
    pub(crate) origin_run_id: String,
    pub(crate) origin_receipt: String,
    pub(crate) origin_attempt_id: String,
    pub(crate) reused_read_paths: Vec<String>,
    pub(crate) reused_base_sha: String,
    pub(crate) is_fresh_nonzero: bool,
    pub(crate) fresh_timestamp_utc: Option<String>,
}

/// Peeks minimal attempt/provenance binding fields from a passing, exit-0 verification receipt
/// owned by `expected_task_id` without trusting symlinks or malformed files.
pub(crate) fn peek_receipt_attempt_binding(
    receipt_path: &Path,
    expected_task_id: &str,
) -> Option<PeekedReceiptBinding> {
    let raw =
        super::paths::read_nonlink_file_checked(receipt_path, "verify_receipt", "VERIFY_CORRUPT")
            .ok()?;
    let kv = parse_receipt_kv(&raw).ok()?;
    if kv.get("schema").map(String::as_str) != Some("b3-verify-v1")
        || !kv
            .get("status")
            .and_then(|s| ReceiptStatus::parse(s))
            .is_some_and(ReceiptStatus::is_pass)
        || kv.get("exit_code").map(String::as_str) != Some("0")
        || kv.get("task_id").map(String::as_str) != Some(expected_task_id)
    {
        return None;
    }
    let attempt_seq = kv
        .get("attempt_seq")
        .and_then(|s| super::paths::parse_canonical_attempt_seq(s));
    let verifier_kind = kv.get("verifier_kind").cloned().unwrap_or_default();
    let reused_from_run_id = kv.get("reused_from_run_id").cloned().unwrap_or_default();
    let reused_from_receipt = kv.get("reused_from_receipt").cloned().unwrap_or_default();
    let reused_from_attempt_id = kv
        .get("reused_from_attempt_id")
        .cloned()
        .unwrap_or_default();
    let origin_run_id = kv.get("origin_run_id").cloned().unwrap_or_default();
    let origin_receipt = kv.get("origin_receipt").cloned().unwrap_or_default();
    let origin_attempt_id = kv.get("origin_attempt_id").cloned().unwrap_or_default();
    let reused_base_sha = kv.get("reused_base_sha").cloned().unwrap_or_default();
    let reused_read_paths = kv
        .get("reused_read_paths")
        .map(|csv| {
            csv.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let is_reused_receipt = verifier_kind == "reused_receipt"
        || !reused_from_receipt.is_empty()
        || !origin_receipt.is_empty()
        || !reused_read_paths.is_empty()
        || !reused_base_sha.is_empty();
    let dur_raw = kv.get("duration_ms").map(|s| s.trim()).unwrap_or("");
    let canonical_dur = !dur_raw.is_empty()
        && dur_raw.bytes().all(|b| b.is_ascii_digit())
        && !(dur_raw.len() > 1 && dur_raw.starts_with('0'))
        && dur_raw.parse::<u128>().is_ok();
    let nonzero_dur = canonical_dur && dur_raw.parse::<u128>().is_ok_and(|d| d > 0);
    let valid_ts = kv
        .get("timestamp_utc")
        .filter(|ts| valid_timestamp_utc(ts))
        .cloned();
    // P2 #7: Trust explicit `verifier_kind=fresh` even on sub-millisecond (`duration_ms=0`) runs,
    // while still rejecting non-canonical/missing/tampered duration_ms (`00`, empty, non-numeric)
    // and falling back to `duration_ms > 0` for legacy receipts lacking `verifier_kind`.
    let is_fresh_nonzero = valid_ts.is_some()
        && match verifier_kind.as_str() {
            "fresh" => canonical_dur,
            "reused_receipt" => false,
            _ => nonzero_dur,
        };
    let fresh_timestamp_utc = if is_fresh_nonzero { valid_ts } else { None };
    Some(PeekedReceiptBinding {
        attempt_seq,
        is_reused_receipt,
        reused_from_run_id,
        reused_from_receipt,
        reused_from_attempt_id,
        origin_run_id,
        origin_receipt,
        origin_attempt_id,
        reused_read_paths,
        reused_base_sha,
        is_fresh_nonzero,
        fresh_timestamp_utc,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiptStatus {
    Pass,
    Fail,
    Timeout,
    InputMutated,
    Unproven,
}

impl ReceiptStatus {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "PASS" => Some(Self::Pass),
            "FAIL" => Some(Self::Fail),
            "TIMEOUT" => Some(Self::Timeout),
            "INPUT_MUTATED" => Some(Self::InputMutated),
            "UNPROVEN" => Some(Self::Unproven),
            _ => None,
        }
    }

    pub fn is_pass(self) -> bool {
        matches!(self, Self::Pass)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    CommandFailed,
    ToolUnavailable,
    Timeout,
    InputMutated,
    CaseUnproven,
}

impl FailureKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "command_failed" => Some(Self::CommandFailed),
            "tool_unavailable" => Some(Self::ToolUnavailable),
            "timeout" => Some(Self::Timeout),
            "input_mutated" => Some(Self::InputMutated),
            "case_unproven" => Some(Self::CaseUnproven),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifierKind {
    Fresh,
    ReusedReceipt,
}

impl VerifierKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "fresh" => Some(Self::Fresh),
            "reused_receipt" => Some(Self::ReusedReceipt),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationState {
    Missing,
    FreshPass,
    ValidatedReuse,
    Unproven,
    Failed,
    Timeout,
    InputMutated,
    Stale,
    Corrupt,
}

impl VerificationState {
    pub fn is_valid(self) -> bool {
        matches!(self, Self::FreshPass | Self::ValidatedReuse)
    }

    pub fn from_valid_verifier_kind(kind_raw: Option<&str>) -> Self {
        match kind_raw.and_then(VerifierKind::parse) {
            Some(VerifierKind::ReusedReceipt) => Self::ValidatedReuse,
            _ => Self::FreshPass,
        }
    }

    pub fn from_check_failure(code: i32, msg: &str, receipt_status: Option<&str>) -> Self {
        if code == 2
            || msg.starts_with("VERIFY_STALE:")
            || msg.starts_with("VERIFY_CONTRACT_MISMATCH:")
        {
            return Self::Stale;
        }
        if msg.starts_with("VERIFY_MISSING:") {
            return Self::Missing;
        }
        if msg.starts_with("VERIFY_CORRUPT:") {
            return Self::Corrupt;
        }
        if msg.starts_with("VERIFY_FAILED") {
            return match receipt_status.and_then(ReceiptStatus::parse) {
                Some(ReceiptStatus::Timeout) => Self::Timeout,
                Some(ReceiptStatus::InputMutated) => Self::InputMutated,
                _ => Self::Failed,
            };
        }
        Self::Unproven
    }
}

#[derive(Debug, Clone)]
pub struct VerifyReceiptResult {
    pub code: i32,
    pub state: VerificationState,
    pub message: String,
    pub relevant_paths_csv: String,
    pub unstaged_in_scope: Vec<String>,
    pub(crate) unstaged_manifests: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ReceiptSummary {
    pub task_id: String,
    pub scope: String,
    pub status: String,
    pub exit_code: i32,
    pub log_path: String,
    pub failure_kind: String,
    pub head_sha: String,
    pub run_id: String,
    pub attempt_seq: Option<u64>,
    pub attempt_id: String,
    pub contract_fingerprint: String,
}

#[derive(Debug, Clone)]
struct RawDiffEntry {
    new_mode: String,
    new_oid: String,
}

fn git_entry_type(mode: &str) -> &'static str {
    match mode {
        "160000" => "commit",
        "000000" => "deleted",
        "040000" => "tree",
        _ => "blob",
    }
}

/// Supplementary protection matching well-known dependency, toolchain, lint,
/// ignore, workspace, formatter, and type-checker inputs across ecosystems.
/// This list is defense-in-depth only and NOT proof of full input closure:
/// callers with imported custom lint configs or custom scripts must pass them
/// via `--relevant-paths` or omit `--relevant-paths` (`ALL`).
const MANIFEST_EXACT_NAMES: &[&str] = &[
    "cargo.toml",
    "cargo.lock",
    "rust-toolchain.toml",
    "rust-toolchain",
    "clippy.toml",
    ".clippy.toml",
    "rustfmt.toml",
    ".rustfmt.toml",
    "package.json",
    "package-lock.json",
    "pnpm-lock.yaml",
    "pnpm-workspace.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    "packages.lock.json",
    "composer.lock",
    "flake.lock",
    ".npmrc",
    "makefile",
    "biome.json",
    "biome.jsonc",
    "knip.json",
    "knip.jsonc",
    "turbo.json",
    "nx.json",
    ".babelrc",
    ".swcrc",
    ".editorconfig",
    "jsconfig.json",
    "go.mod",
    "go.sum",
    ".golangci.yml",
    ".golangci.yaml",
    "pyproject.toml",
    "poetry.lock",
    "uv.lock",
    "requirements.txt",
    "pipfile.lock",
    "ruff.toml",
    ".ruff.toml",
    "pyrightconfig.json",
    "mypy.ini",
    ".flake8",
    "setup.cfg",
    "gemfile",
    "gemfile.lock",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
    "tsconfig.json",
    "directory.build.props",
    "directory.build.targets",
    "directory.packages.props",
    "global.json",
    ".shellcheckrc",
    ".yamllint",
    ".yamllint.yml",
    ".yamllint.yaml",
    ".markdownlint.json",
    ".markdownlint.yaml",
    ".markdownlint.yml",
    ".markdownlint-cli2.jsonc",
    ".markdownlint-cli2.yaml",
    ".pre-commit-config.yaml",
    ".eslintrc",
    ".eslintignore",
    ".stylelintrc",
    ".stylelintignore",
    ".prettierrc",
    ".prettierignore",
];

const MANIFEST_GLOB_PATTERNS: &[&str] = &[
    "eslint.config.*",
    ".eslintrc.*",
    "tsconfig.*.json",
    "knip.config.*",
    ".stylelintrc.*",
    "stylelint.config.*",
    "prettier.config.*",
    ".prettierrc.*",
    "vitest.config.*",
    "vitest.workspace.*",
    "vite.config.*",
    "jest.config.*",
    "jest.setup.*",
    "babel.config.*",
    ".babelrc.*",
    "playwright.config.*",
    "cypress.config.*",
];

const MANIFEST_EXTS: &[&str] = &["csproj", "sln"];

fn matches_manifest_glob_pattern(leaf: &str, pattern: &str) -> bool {
    if let Some((prefix, suffix)) = pattern.split_once('*') {
        leaf.len() >= prefix.len() + suffix.len()
            && leaf.starts_with(prefix)
            && leaf.ends_with(suffix)
    } else {
        leaf == pattern
    }
}

pub(crate) fn is_dependency_or_config_manifest(path: &str) -> bool {
    let norm = path.replace('\\', "/");
    let low = norm.trim_start_matches("./").to_ascii_lowercase();
    if low.is_empty() {
        return false;
    }
    let leaf = low.rsplit('/').next().unwrap_or("");
    if low == ".cargo/config.toml"
        || low.ends_with("/.cargo/config.toml")
        || low == ".cargo/config"
        || low.ends_with("/.cargo/config")
        || ((low.starts_with(".github/workflows/") || low.contains("/.github/workflows/"))
            && (low.ends_with(".yml") || low.ends_with(".yaml")))
        || ((low.starts_with(".b3/") || low.contains("/.b3/"))
            && (matches!(leaf, "config.toml" | "policy.toml" | "home")
                || low.starts_with(".b3/hooks/")
                || low.contains("/.b3/hooks/")))
    {
        return true;
    }
    if MANIFEST_EXACT_NAMES.contains(&leaf)
        || MANIFEST_GLOB_PATTERNS
            .iter()
            .any(|pat| matches_manifest_glob_pattern(leaf, pat))
    {
        return true;
    }
    matches!(
        Path::new(&low).extension().and_then(|e| e.to_str()),
        Some(ext) if MANIFEST_EXTS.contains(&ext)
    )
}

fn manifest_git_pathspecs() -> Vec<String> {
    let mut specs = Vec::with_capacity(
        MANIFEST_EXACT_NAMES.len() + MANIFEST_GLOB_PATTERNS.len() + MANIFEST_EXTS.len() + 8,
    );
    specs.push(":(icase,glob)**/.cargo/config.toml".to_string());
    specs.push(":(icase,glob)**/.cargo/config".to_string());
    specs.push(":(icase,glob)**/.github/workflows/**/*.yml".to_string());
    specs.push(":(icase,glob)**/.github/workflows/**/*.yaml".to_string());
    specs.push(":(icase,glob)**/.b3/config.toml".to_string());
    specs.push(":(icase,glob)**/.b3/policy.toml".to_string());
    specs.push(":(icase,glob)**/.b3/home".to_string());
    specs.push(":(icase,glob)**/.b3/hooks/**".to_string());
    for name in MANIFEST_EXACT_NAMES {
        specs.push(format!(":(icase,glob)**/{name}"));
    }
    for pat in MANIFEST_GLOB_PATTERNS {
        specs.push(format!(":(icase,glob)**/{pat}"));
    }
    for ext in MANIFEST_EXTS {
        specs.push(format!(":(icase,glob)**/*.{ext}"));
    }
    specs
}

const VERIFY_ENV_KEYS: &[&str] = &[
    "ASPNETCORE_ENVIRONMENT",
    "CARGO_BUILD_TARGET",
    "CARGO_FEATURES",
    "CARGO_PROFILE",
    "CARGO_TARGET_DIR",
    "CGO_ENABLED",
    "CI",
    "CONDA_PREFIX",
    "DOTNET_ENVIRONMENT",
    "DOTNET_ROOT",
    "GOARCH",
    "GOFLAGS",
    "GOOS",
    "JAVA_HOME",
    "NODE_ENV",
    "NODE_OPTIONS",
    "NPM_CONFIG_REGISTRY",
    "PATH",
    "PYTHONPATH",
    "RUSTFLAGS",
    "RUSTUP_TOOLCHAIN",
    "UV_PYTHON",
    "VIRTUAL_ENV",
];

const VERIFY_GATE_POLICY_R08: &str = "r08-v1";

fn command_sha256(cmd: &str) -> String {
    sha256_bytes_hex(cmd.as_bytes())
}

fn compute_verify_env_hash() -> String {
    let shell = if cfg!(windows) { "powershell" } else { "sh" };
    let mut buf = format!(
        "os={};arch={};shell={shell}\n",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    for key in VERIFY_ENV_KEYS {
        match std::env::var(key) {
            Ok(val) => buf.push_str(&format!("{key}=SET:{}:{val}\n", val.len())),
            Err(_) => buf.push_str(&format!("{key}=UNSET\n")),
        }
    }
    sha256_bytes_hex(buf.as_bytes())
}

pub(crate) fn scope_satisfies(receipt_scope: &str, expected_scope: &str) -> bool {
    let exp = expected_scope.trim();
    if exp.is_empty() {
        return true;
    }
    let rec = receipt_scope.trim();
    if rec.is_empty() {
        return false;
    }
    let exp_low = exp.to_ascii_lowercase();
    let rec_low = rec.to_ascii_lowercase();
    match exp_low.as_str() {
        "scoped" => matches!(rec_low.as_str(), "scoped" | "batch" | "full"),
        "batch" => matches!(rec_low.as_str(), "batch" | "full"),
        "full" => rec_low == "full",
        _ => rec == exp,
    }
}

pub(crate) fn validate_receipt_covers_paths(
    receipt_rel_csv: &str,
    required_paths: &[String],
) -> Option<Vec<String>> {
    let trimmed = receipt_rel_csv.trim();
    if trimmed == "ALL" {
        return None;
    }
    let rec_list = split_canonical_path_csv(trimmed);
    if rec_list.iter().any(|p| p == ".") {
        return None;
    }
    if required_paths.is_empty() {
        return Some(Vec::new());
    }
    let uncovered = sort_ordinal(
        required_paths
            .iter()
            .filter(|p| !test_path_match(p, &rec_list))
            .cloned(),
        false,
    );
    if uncovered.is_empty() {
        None
    } else {
        Some(uncovered)
    }
}

fn find_ignored_required_case_files(
    repo_root: &Path,
    case_files: &[String],
    ign_paths: &[String],
) -> Vec<String> {
    if case_files.is_empty() || ign_paths.is_empty() {
        return Vec::new();
    }
    let case_ins = cfg!(windows)
        || cfg!(target_os = "macos")
        || crate::git::test_repo_case_insensitive(repo_root);
    sort_ordinal(
        case_files
            .iter()
            .filter(|f| {
                ign_paths
                    .iter()
                    .any(|p| path_matches_prefix(f, p, case_ins))
            })
            .cloned(),
        false,
    )
}

fn parse_git_raw_diff_z_inner(
    raw_bytes: &[u8],
    ign_paths: &[String],
    clean_rel: &[String],
    include_manifests: bool,
    fail_prefix: &str,
    mut all_paths_out: Option<&mut Vec<String>>,
) -> Result<BTreeMap<String, RawDiffEntry>, B3Error> {
    let mut map: BTreeMap<String, RawDiffEntry> = BTreeMap::new();
    if raw_bytes.is_empty() {
        return Ok(map);
    }

    let mut toks: Vec<&[u8]> = raw_bytes.split(|&b| b == 0).collect();
    if matches!(toks.last(), Some(last) if last.is_empty()) {
        toks.pop();
    }

    let mut i = 0;
    while i < toks.len() {
        let meta_str = std::str::from_utf8(toks[i])
            .map_err(|_| fail(format!("{fail_prefix}: unsupported_literal_git_path"), 1))?;
        i += 1;
        if !meta_str.starts_with(':') || meta_str.starts_with("::") {
            continue;
        }
        if i >= toks.len() {
            return Err(fail(
                format!("{fail_prefix}: git_parser_failed(diff-raw-z)"),
                1,
            ));
        }
        let path_str = std::str::from_utf8(toks[i])
            .map_err(|_| fail(format!("{fail_prefix}: unsupported_literal_git_path"), 1))?;
        i += 1;

        let parts: Vec<&str> = meta_str[1..].split_whitespace().collect();
        if parts.len() < 5 {
            continue;
        }
        let new_mode = parts[1];
        let new_oid = parts[3];
        if new_mode.len() != 6
            || !new_mode.bytes().all(|b| b.is_ascii_digit())
            || !is_hex40(new_oid)
        {
            continue;
        }

        let p = normalize_path_value(path_str);
        if p.is_empty() {
            continue;
        }
        if let Some(out) = all_paths_out.as_deref_mut() {
            out.push(p.clone());
        }
        if test_checkpoint_path(&p) {
            continue;
        }
        if !ign_paths.is_empty() && test_path_match(&p, ign_paths) {
            continue;
        }
        if !clean_rel.is_empty() {
            let in_scope = test_path_match(&p, clean_rel)
                || (include_manifests && is_dependency_or_config_manifest(&p));
            if !in_scope {
                continue;
            }
        }
        if let Some(existing) = map.get(&p) {
            if new_mode == "000000" && existing.new_mode != "000000" {
                continue;
            }
        }
        map.insert(
            p,
            RawDiffEntry {
                new_mode: new_mode.to_string(),
                new_oid: new_oid.to_string(),
            },
        );
    }

    Ok(map)
}

pub(crate) fn git_hash_object_file(
    root: &Path,
    rel_path: &str,
    err_ctx: &str,
) -> Result<String, B3Error> {
    let no_env: [(&str, &str); 0] = [];
    let res = run_git(root, &["hash-object", "--", rel_path], &no_env, None)?;
    let sha = String::from_utf8_lossy(&res.stdout).trim().to_string();
    if res.exit_code != 0 || !is_hex40(&sha) {
        let detail = if sha.is_empty() {
            git_err_detail(&res)
        } else {
            sha
        };
        return Err(fail(format!("GIT_ERROR: {err_ctx}: {detail}"), 1));
    }
    Ok(sha)
}

fn is_stdin_paths_safe(p: &str) -> bool {
    !p.is_empty()
        && !p.contains('\n')
        && !p.contains('\r')
        && !p.contains('\0')
        && !p.starts_with('"')
}

pub(crate) fn git_hash_object_files_batch(
    root: &Path,
    rel_paths: &[String],
    err_prefix: &str,
) -> Result<HashMap<String, String>, B3Error> {
    let mut out = HashMap::new();
    if rel_paths.is_empty() {
        return Ok(out);
    }

    let mut seen = HashSet::with_capacity(rel_paths.len());
    let mut safe = Vec::new();
    let mut unsafe_paths = Vec::new();
    for p in rel_paths {
        if !seen.insert(p.clone()) {
            continue;
        }
        if is_stdin_paths_safe(p) {
            safe.push(p.clone());
        } else {
            unsafe_paths.push(p.clone());
        }
    }

    if safe.len() == 1 {
        let p = &safe[0];
        let sha = git_hash_object_file(root, p, &format!("{err_prefix} for {p}"))?;
        out.insert(p.clone(), sha);
    } else if safe.len() >= 2 {
        let no_env: [(&str, &str); 0] = [];
        let stdin_buf = safe.join("\n") + "\n";
        let res = run_git(
            root,
            &["hash-object", "--stdin-paths"],
            &no_env,
            Some(stdin_buf.as_bytes()),
        )?;
        let mut batch_ok = false;
        if res.exit_code == 0 {
            let stdout_str = String::from_utf8_lossy(&res.stdout);
            let oids: Vec<&str> = stdout_str
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            if oids.len() == safe.len() && oids.iter().all(|h| is_hex40(h)) {
                for (p, oid) in safe.iter().zip(oids) {
                    out.insert(p.clone(), oid.to_string());
                }
                batch_ok = true;
            }
        }
        if !batch_ok {
            for p in &safe {
                let sha = git_hash_object_file(root, p, &format!("{err_prefix} for {p}"))?;
                out.insert(p.clone(), sha);
            }
        }
    }

    for p in &unsafe_paths {
        let sha = git_hash_object_file(root, p, &format!("{err_prefix} for {p}"))?;
        out.insert(p.clone(), sha);
    }

    Ok(out)
}

pub(crate) fn get_symlink_blob_oid(root: &Path, rel_path: &str) -> Result<Option<String>, B3Error> {
    let full = root.join(rel_path.replace('/', std::path::MAIN_SEPARATOR_STR));
    if is_reparse_or_symlink(&full) {
        if let Ok(target) = std::fs::read_link(&full) {
            let tgt = target.to_string_lossy().replace('\\', "/");
            let sha = git_hash_text(&tgt)?;
            return Ok(Some(sha));
        }
    }
    if full.is_file() {
        let sha = git_hash_object_file(
            root,
            rel_path,
            &format!("git hash-object failed for {rel_path}"),
        )?;
        return Ok(Some(sha));
    }
    Ok(None)
}

pub(crate) fn get_submodule_entry_identity(
    root: &Path,
    rel_path: &str,
    fallback_oid: &str,
    depth: u8,
) -> Result<Option<String>, B3Error> {
    let sub_full = root.join(rel_path.replace('/', std::path::MAIN_SEPARATOR_STR));
    let has_fallback =
        !fallback_oid.is_empty() && fallback_oid != ZERO_OID && is_hex40(fallback_oid);
    let sub_git = sub_full.join(".git");
    if sub_full.is_dir() && sub_git.exists() {
        let no_env: [(&str, &str); 0] = [];
        let sh_res = run_git(&sub_full, &["rev-parse", "HEAD"], &no_env, None)?;
        let sh_trim = String::from_utf8_lossy(&sh_res.stdout).trim().to_string();
        let has_head = sh_res.exit_code == 0 && is_hex40(&sh_trim);
        let sub_head = if has_head {
            sh_trim
        } else if has_fallback {
            fallback_oid.to_string()
        } else {
            "UNBORN".to_string()
        };

        let st_res = run_git(
            &sub_full,
            &[
                "status",
                "--porcelain",
                "-uall",
                "--ignore-submodules=none",
                "-z",
            ],
            &no_env,
            None,
        )?;
        if st_res.exit_code != 0 {
            return Err(fail(
                format!(
                    "GIT_ERROR: submodule status failed for {rel_path}: {}",
                    git_err_detail(&st_res)
                ),
                1,
            ));
        }

        let mut st_list = Vec::new();
        for raw in st_res.stdout.split(|&b| b == 0) {
            if !raw.is_empty() {
                let s = String::from_utf8_lossy(raw).into_owned();
                st_list.push(s);
            }
        }
        if st_list.is_empty() {
            return Ok(Some(format!("160000 commit {sub_head}")));
        }

        let mut sb_dirty = String::new();
        for sl in sort_ordinal(st_list, false) {
            sb_dirty.push_str(&format!("S {sl}\n"));
        }

        let s_wt = if has_head {
            run_git_paths_z(
                &sub_full,
                &[
                    "diff",
                    "--no-ext-diff",
                    "--no-renames",
                    "--name-only",
                    "--ignore-submodules=none",
                    "-z",
                    "HEAD",
                    "--",
                ],
                GitZMode::Names,
                "GIT_ERROR",
                &no_env,
            )?
        } else {
            Vec::new()
        };
        let s_ca = run_git_paths_z(
            &sub_full,
            &[
                "diff",
                "--no-ext-diff",
                "--no-renames",
                "--cached",
                "--name-only",
                "-z",
                "--",
            ],
            GitZMode::Names,
            "GIT_ERROR",
            &no_env,
        )?;
        let s_un = run_git_paths_z(
            &sub_full,
            &["ls-files", "--others", "--exclude-standard", "-z"],
            GitZMode::Names,
            "GIT_ERROR",
            &no_env,
        )?;

        let cands = sort_ordinal(
            s_wt.into_iter()
                .chain(s_ca)
                .chain(s_un)
                .filter(|s| !s.is_empty()),
            false,
        );
        let mut reg_cands = Vec::new();
        for sp in &cands {
            let sp_full = sub_full.join(sp.replace('/', std::path::MAIN_SEPARATOR_STR));
            if !is_reparse_or_symlink(&sp_full) && sp_full.is_file() {
                reg_cands.push(sp.clone());
            }
        }
        let sub_hashes = git_hash_object_files_batch(
            &sub_full,
            &reg_cands,
            &format!("submodule hash-object failed for {rel_path}"),
        )?;

        for sp in cands {
            let sp_full = sub_full.join(sp.replace('/', std::path::MAIN_SEPARATOR_STR));
            if is_reparse_or_symlink(&sp_full) {
                if let Some(l_sha) = get_symlink_blob_oid(&sub_full, &sp)? {
                    sb_dirty.push_str(&format!("C {sp} 120000:{l_sha}\n"));
                } else {
                    sb_dirty.push_str(&format!("C {sp} DELETED\n"));
                }
            } else if sp_full.is_file() {
                let f_sha = match sub_hashes.get(&sp) {
                    Some(s) => s.clone(),
                    None => git_hash_object_file(
                        &sub_full,
                        &sp,
                        &format!("submodule hash-object failed for {rel_path}/{sp}"),
                    )?,
                };
                sb_dirty.push_str(&format!("C {sp} {f_sha}\n"));
            } else if sp_full.is_dir() {
                if sp_full.join(".git").exists() {
                    if depth >= 5 {
                        return Err(fail(
                            format!(
                                "GIT_ERROR: nested submodule depth exceeded for {rel_path}/{sp}"
                            ),
                            1,
                        ));
                    }
                    let nested_id = get_submodule_entry_identity(&sub_full, &sp, "", depth + 1)?;
                    let tag = nested_id.unwrap_or_else(|| "DIR".to_string());
                    sb_dirty.push_str(&format!("D {sp} {tag}\n"));
                } else {
                    sb_dirty.push_str(&format!("D {sp} DIR\n"));
                }
            } else {
                sb_dirty.push_str(&format!("C {sp} DELETED\n"));
            }
        }

        let d_sha = git_hash_text(&sb_dirty)?;
        return Ok(Some(format!("160000 commit {sub_head}+dirty:{d_sha}")));
    }

    if has_fallback {
        return Ok(Some(format!("160000 commit {fallback_oid}")));
    }
    Ok(None)
}

pub(crate) struct TreeFingerprintMaps {
    pub head_sha: String,
    pub effective: BTreeMap<String, String>,
    pub index_div: BTreeMap<String, String>,
    pub cached_all: BTreeMap<String, String>,
    pub unstaged_in_scope: Vec<String>,
    pub unstaged_manifests: Vec<String>,
    pub dirty_all: Vec<String>,
    pub untracked_all: Vec<String>,
    /// `None` = repo-wide scan; `Some(paths)` = maps were restricted to `paths` (+ manifests).
    pub indexed_scope: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IgnoredB3ConfigMode {
    /// Implicit manifest inclusion (`ALL`, `.`, or unrelated paths):
    /// strips comments, formatting, and orchestration-only sections
    /// (`models*`, `planning*`, `parallel*`, `context*`, `hooks*`).
    NonOrchestrationCanonical,
    /// Explicit `.b3/config.toml` (or `.b3`) inclusion in `relevant_paths`:
    /// binds to exact raw bytes while preserving bounds and symlink checks.
    ExactBytes,
}

fn relevant_paths_explicitly_include_b3_config(clean_rel: &[String]) -> bool {
    clean_rel
        .iter()
        .any(|p| p != "." && path_matches_prefix(".b3/config.toml", p, false))
}

fn ignored_b3_config_mode_for_rel_paths(clean_rel: &[String]) -> IgnoredB3ConfigMode {
    if relevant_paths_explicitly_include_b3_config(clean_rel) {
        IgnoredB3ConfigMode::ExactBytes
    } else {
        IgnoredB3ConfigMode::NonOrchestrationCanonical
    }
}

type IgnoredConfigReader<'a> = &'a mut dyn FnMut(
    &Path,
    &[String],
    IgnoredB3ConfigMode,
) -> Result<Option<(String, String)>, B3Error>;

struct PreVerifySnapshot {
    fp: TreeFingerprint,
    cached_all: BTreeMap<String, String>,
    is_clean: bool,
    cfg_tracked: bool,
    cfg_mode: IgnoredB3ConfigMode,
    ignored_cfg: Option<(String, String)>,
}

struct TreeFingerprintMapsSnapshot {
    maps: TreeFingerprintMaps,
    cfg_tracked: bool,
    ignored_cfg: Option<(String, String)>,
}

fn is_orchestration_only_b3_config_section(section: &str) -> bool {
    matches!(
        section,
        "models" | "planning" | "parallel" | "context" | "hooks"
    ) || section.starts_with("models.")
        || section.starts_with("planning.")
        || section.starts_with("parallel.")
        || section.starts_with("context.")
        || section.starts_with("hooks.")
}

fn canonical_non_orchestration_b3_config(doc: &TomlDocument) -> Option<String> {
    let mut kept = String::new();
    for (tbl_name, tbl) in &doc.tables {
        if is_orchestration_only_b3_config_section(tbl_name) {
            continue;
        }
        kept.push('[');
        kept.push_str(tbl_name);
        kept.push_str("]\n");
        for (k, v) in tbl {
            kept.push_str(k);
            kept.push('=');
            kept.push_str(&format_toml_value(v));
            kept.push('\n');
        }
    }
    if kept.is_empty() {
        None
    } else {
        Some(kept)
    }
}

fn format_b3_config_fingerprint_entry(bytes: &[u8], mode: IgnoredB3ConfigMode) -> Option<String> {
    match mode {
        IgnoredB3ConfigMode::ExactBytes => {
            Some(format!("100644 cfg-raw {}", sha256_bytes_hex(bytes)))
        }
        IgnoredB3ConfigMode::NonOrchestrationCanonical => match std::str::from_utf8(bytes)
            .ok()
            .and_then(|text| parse_toml_strict(text).ok())
        {
            Some(doc) => canonical_non_orchestration_b3_config(&doc)
                .map(|canon| format!("100644 cfg-v1 {}", sha256_bytes_hex(canon.as_bytes()))),
            None => Some(format!("100644 cfg-invalid {}", sha256_bytes_hex(bytes))),
        },
    }
}

#[cfg(test)]
fn read_ignored_b3_config_entry(
    root: &Path,
    ign_paths: &[String],
) -> Result<Option<(String, String)>, B3Error> {
    read_ignored_b3_config_entry_with_mode(
        root,
        ign_paths,
        IgnoredB3ConfigMode::NonOrchestrationCanonical,
    )
}

fn read_ignored_b3_config_entry_with_mode(
    root: &Path,
    ign_paths: &[String],
    mode: IgnoredB3ConfigMode,
) -> Result<Option<(String, String)>, B3Error> {
    let cfg_rel = ".b3/config.toml";
    if !ign_paths.is_empty() && test_path_match(cfg_rel, ign_paths) {
        return Ok(None);
    }
    let b3_dir = root.join(".b3");
    match std::fs::symlink_metadata(&b3_dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(fail(format!("VERIFY_FAIL: inspect .b3 failed: {e}"), 1)),
        Ok(m) if is_reparse_or_symlink_meta(&m) => {
            return Err(fail("VERIFY_FAIL: unsafe symlinked .b3 directory", 2));
        }
        Ok(m) if !m.is_dir() => return Ok(None),
        Ok(_) => {}
    }
    let cfg_full = b3_dir.join("config.toml");
    match std::fs::symlink_metadata(&cfg_full) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(fail(
            format!("VERIFY_FAIL: inspect .b3/config.toml failed: {e}"),
            1,
        )),
        Ok(cm) if is_reparse_or_symlink_meta(&cm) || !cm.is_file() => {
            Err(fail("VERIFY_FAIL: unsafe .b3/config.toml", 2))
        }
        Ok(cm) => {
            if cm.len() > MAX_TOML_BYTES as u64 {
                return Err(fail(
                    format!(
                        "VERIFY_FAIL: .b3/config.toml exceeds max size of {MAX_TOML_BYTES} bytes"
                    ),
                    2,
                ));
            }
            #[cfg(windows)]
            let file = {
                use std::os::windows::fs::OpenOptionsExt;
                const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
                std::fs::OpenOptions::new()
                    .read(true)
                    .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                    .open(&cfg_full)
                    .map_err(|e| {
                        fail(format!("VERIFY_FAIL: read .b3/config.toml failed: {e}"), 1)
                    })?
            };
            #[cfg(not(windows))]
            let file = std::fs::File::open(&cfg_full)
                .map_err(|e| fail(format!("VERIFY_FAIL: read .b3/config.toml failed: {e}"), 1))?;
            let fm = file.metadata().map_err(|e| {
                fail(
                    format!("VERIFY_FAIL: inspect .b3/config.toml failed: {e}"),
                    1,
                )
            })?;
            if is_reparse_or_symlink_meta(&fm) || !fm.is_file() {
                return Err(fail("VERIFY_FAIL: unsafe .b3/config.toml", 2));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if cm.dev() != fm.dev() || cm.ino() != fm.ino() {
                    return Err(fail("VERIFY_FAIL: unsafe .b3/config.toml", 2));
                }
            }
            let mut bytes =
                Vec::with_capacity(usize::try_from(fm.len()).unwrap_or(0).min(MAX_TOML_BYTES));
            file.take((MAX_TOML_BYTES + 1) as u64)
                .read_to_end(&mut bytes)
                .map_err(|e| fail(format!("VERIFY_FAIL: read .b3/config.toml failed: {e}"), 1))?;
            if bytes.len() > MAX_TOML_BYTES {
                return Err(fail(
                    format!(
                        "VERIFY_FAIL: .b3/config.toml exceeds max size of {MAX_TOML_BYTES} bytes"
                    ),
                    2,
                ));
            }
            Ok(format_b3_config_fingerprint_entry(&bytes, mode)
                .map(|entry| (cfg_rel.to_string(), entry)))
        }
    }
}

pub(crate) fn collect_tree_fingerprint_maps(
    root: &Path,
    clean_rel: &[String],
    ign_paths: &[String],
    target_commit_sha: &str,
) -> Result<TreeFingerprintMaps, B3Error> {
    collect_tree_fingerprint_maps_inner(root, clean_rel, ign_paths, target_commit_sha, false)
}

fn collect_tree_fingerprint_maps_inner(
    root: &Path,
    clean_rel: &[String],
    ign_paths: &[String],
    target_commit_sha: &str,
    include_manifests: bool,
) -> Result<TreeFingerprintMaps, B3Error> {
    let mut read_cfg = read_ignored_b3_config_entry_with_mode;
    collect_tree_fingerprint_maps_with_cfg_reader(
        root,
        clean_rel,
        ign_paths,
        target_commit_sha,
        include_manifests,
        None,
        &mut read_cfg,
    )
    .map(|s| s.maps)
}

fn collect_tree_fingerprint_maps_with_cfg_reader(
    root: &Path,
    clean_rel: &[String],
    ign_paths: &[String],
    target_commit_sha: &str,
    include_manifests: bool,
    cfg_mode: Option<IgnoredB3ConfigMode>,
    read_ign_cfg: IgnoredConfigReader<'_>,
) -> Result<TreeFingerprintMapsSnapshot, B3Error> {
    let no_env: [(&str, &str); 0] = [];
    let t_arg = target_commit_sha.trim();
    let has_target_commit = !t_arg.is_empty();

    let head_sha = if has_target_commit {
        if t_arg.starts_with('-') {
            return Err(fail(
                format!("GIT_ERROR: invalid target commit sha: {t_arg}"),
                1,
            ));
        }
        let spec = format!("{t_arg}^{{commit}}");
        let res = run_git(root, &["rev-parse", "--verify", &spec], &no_env, None)?;
        let sha = String::from_utf8_lossy(&res.stdout).trim().to_string();
        if res.exit_code != 0 || !is_hex40(&sha) {
            let detail = if sha.is_empty() {
                git_err_detail(&res)
            } else {
                sha
            };
            return Err(fail(
                format!("GIT_ERROR: git rev-parse {t_arg} failed: {detail}"),
                1,
            ));
        }
        sha
    } else {
        let res = run_git(root, &["rev-parse", "HEAD"], &no_env, None)?;
        let sha = String::from_utf8_lossy(&res.stdout).trim().to_string();
        if res.exit_code != 0 || !is_hex40(&sha) {
            let detail = if sha.is_empty() {
                git_err_detail(&res)
            } else {
                sha
            };
            return Err(fail(
                format!("GIT_ERROR: git rev-parse HEAD failed: {detail}"),
                1,
            ));
        }
        sha
    };

    let scope_all = clean_rel.is_empty() || clean_rel.iter().any(|p| p == ".");
    let mut effective: BTreeMap<String, String> = BTreeMap::new();
    let tree_ref = if has_target_commit {
        head_sha.as_str()
    } else {
        "HEAD"
    };
    // Note: `git ls-tree` rejects `:(glob)`/`:(icase)` magic and reads compressed `.git` tree objects only,
    // while working-tree `diff --raw` and `ls-files --others` use bounded `scope_pathspecs`.
    let mut ls_args: Vec<String> =
        vec!["ls-tree".into(), "-r".into(), "-z".into(), tree_ref.into()];
    if !scope_all && !include_manifests {
        ls_args.push("--".into());
        ls_args.extend(clean_rel.iter().cloned());
    }
    let ls_res = run_git(root, &ls_args, &no_env, None)?;
    if ls_res.exit_code != 0 {
        return Err(fail(
            format!("GIT_ERROR: git ls-tree failed: {}", git_err_detail(&ls_res)),
            1,
        ));
    }

    for rec in ls_res.stdout.split(|&b| b == 0) {
        if rec.is_empty() {
            continue;
        }
        let line = std::str::from_utf8(rec)
            .map_err(|_| fail("GIT_ERROR: unsupported_literal_git_path", 1))?;
        let Some(tab_idx) = line.find('\t') else {
            continue;
        };
        let meta: Vec<&str> = line[..tab_idx].split_whitespace().collect();
        if meta.len() < 3
            || meta[0].len() != 6
            || !meta[0].bytes().all(|b| b.is_ascii_digit())
            || (meta[1] != "blob" && meta[1] != "commit")
            || !is_hex40(meta[2])
        {
            continue;
        }
        let p = normalize_path_value(&line[tab_idx + 1..]);
        if p.is_empty() || test_checkpoint_path(&p) {
            continue;
        }
        if !ign_paths.is_empty() && test_path_match(&p, ign_paths) {
            continue;
        }
        if !scope_all {
            let in_scope = test_path_match(&p, clean_rel)
                || (include_manifests && is_dependency_or_config_manifest(&p));
            if !in_scope {
                continue;
            }
        }
        effective.insert(p, format!("{} {} {}", meta[0], meta[1], meta[2]));
    }

    let mut index_div: BTreeMap<String, String> = BTreeMap::new();
    let mut cached_all: BTreeMap<String, String> = BTreeMap::new();
    let mut unstaged_in_scope: Vec<String> = Vec::new();
    let mut unstaged_manifests: Vec<String> = Vec::new();
    let mut dirty_all: Vec<String> = Vec::new();
    let mut untracked_all: Vec<String> = Vec::new();
    if !has_target_commit {
        #[cfg(unix)]
        let core_filemode = {
            let fm_res = run_git(root, &["config", "--bool", "core.filemode"], &no_env, None)?;
            if fm_res.exit_code == 0 {
                String::from_utf8_lossy(&fm_res.stdout).trim() == "true"
            } else {
                true
            }
        };

        let use_manifest_pathspecs = !scope_all && include_manifests;
        let mut scope_pathspecs: Vec<String> = Vec::new();
        if use_manifest_pathspecs {
            scope_pathspecs.extend(clean_rel.iter().map(|p| format!(":(literal){p}")));
            scope_pathspecs.extend(manifest_git_pathspecs());
        } else if !scope_all {
            scope_pathspecs.extend(clean_rel.iter().cloned());
        }
        let mut scope_suffix: Vec<String> = vec!["--".into()];
        scope_suffix.extend(scope_pathspecs.iter().cloned());
        let run_scoped_git = |args: &[String]| {
            if use_manifest_pathspecs {
                run_git_pathspecs(root, args, &no_env, None)
            } else {
                run_git(root, args, &no_env, None)
            }
        };

        let mut hd_args: Vec<String> = vec![
            "diff".into(),
            "--no-ext-diff".into(),
            "--raw".into(),
            "-z".into(),
            "--no-renames".into(),
            "--no-abbrev".into(),
            "--ignore-submodules=none".into(),
            "HEAD".into(),
        ];
        hd_args.extend(scope_suffix.iter().cloned());
        let hd_res = run_scoped_git(&hd_args)?;
        if hd_res.exit_code != 0 {
            return Err(fail(
                format!(
                    "GIT_ERROR: git diff --raw HEAD failed: {}",
                    git_err_detail(&hd_res)
                ),
                1,
            ));
        }

        let mut ca_args: Vec<String> = vec![
            "diff".into(),
            "--no-ext-diff".into(),
            "--cached".into(),
            "--raw".into(),
            "-z".into(),
            "--no-renames".into(),
            "--no-abbrev".into(),
            "--ignore-submodules=none".into(),
        ];
        ca_args.extend(scope_suffix.iter().cloned());
        let ca_res = run_scoped_git(&ca_args)?;
        if ca_res.exit_code != 0 {
            return Err(fail(
                format!(
                    "GIT_ERROR: git diff --cached --raw failed: {}",
                    git_err_detail(&ca_res)
                ),
                1,
            ));
        }

        let mut iw_args: Vec<String> = vec![
            "diff".into(),
            "--no-ext-diff".into(),
            "--raw".into(),
            "-z".into(),
            "--no-renames".into(),
            "--no-abbrev".into(),
            "--ignore-submodules=none".into(),
        ];
        iw_args.extend(scope_suffix);
        let iw_res = run_scoped_git(&iw_args)?;
        if iw_res.exit_code != 0 {
            return Err(fail(
                format!(
                    "GIT_ERROR: git diff --raw index-wt failed: {}",
                    git_err_detail(&iw_res)
                ),
                1,
            ));
        }

        let mut un_args: Vec<String> = vec![
            "ls-files".into(),
            "--others".into(),
            "--exclude-standard".into(),
            "-z".into(),
        ];
        if !scope_pathspecs.is_empty() {
            un_args.push("--".into());
            un_args.extend(scope_pathspecs);
        }
        let untracked = if use_manifest_pathspecs {
            run_git_pathspecs_z(root, &un_args, GitZMode::Names, "GIT_ERROR", &no_env)?
        } else {
            run_git_paths_z(root, &un_args, GitZMode::Names, "GIT_ERROR", &no_env)?
        };

        let diff_rel: &[String] = if scope_all { &[] } else { clean_rel };
        let mut raw_dirty_paths = Vec::new();
        let head_diff = parse_git_raw_diff_z_inner(
            &hd_res.stdout,
            ign_paths,
            diff_rel,
            include_manifests,
            "GIT_ERROR",
            Some(&mut raw_dirty_paths),
        )?;
        let cached_diff = parse_git_raw_diff_z_inner(
            &ca_res.stdout,
            ign_paths,
            diff_rel,
            include_manifests,
            "GIT_ERROR",
            Some(&mut raw_dirty_paths),
        )?;
        let idx_wt_diff = parse_git_raw_diff_z_inner(
            &iw_res.stdout,
            ign_paths,
            diff_rel,
            include_manifests,
            "GIT_ERROR",
            Some(&mut raw_dirty_paths),
        )?;
        untracked_all = sort_ordinal(
            untracked
                .iter()
                .map(|u| normalize_path_value(u))
                .filter(|p| !p.is_empty()),
            false,
        );
        dirty_all = sort_ordinal(
            raw_dirty_paths
                .into_iter()
                .chain(untracked_all.iter().cloned()),
            false,
        );

        let mut unstaged_seen = HashSet::new();
        let mut unstaged_raw_vec = Vec::new();
        let mut unstaged_mf_seen = HashSet::new();
        let mut unstaged_mf_vec = Vec::new();
        for u in idx_wt_diff.keys().chain(untracked.iter()) {
            let norm_u = normalize_path_value(u);
            if norm_u.is_empty() || test_checkpoint_path(&norm_u) {
                continue;
            }
            if !ign_paths.is_empty() && test_path_match(&norm_u, ign_paths) {
                continue;
            }
            if !scope_all && !test_path_match(&norm_u, clean_rel) {
                if include_manifests
                    && is_dependency_or_config_manifest(&norm_u)
                    && unstaged_mf_seen.insert(norm_u.clone())
                {
                    unstaged_mf_vec.push(norm_u);
                }
                continue;
            }
            if unstaged_seen.insert(norm_u.clone()) {
                unstaged_raw_vec.push(norm_u);
            }
        }
        unstaged_in_scope = sort_ordinal(unstaged_raw_vec, false);
        unstaged_manifests = sort_ordinal(unstaged_mf_vec, false);

        let filtered_untracked: Vec<String> = sort_ordinal(untracked, false)
            .into_iter()
            .filter(|p| {
                if p.is_empty() || test_checkpoint_path(p) {
                    return false;
                }
                if !ign_paths.is_empty() && test_path_match(p, ign_paths) {
                    return false;
                }
                if !scope_all {
                    let in_scope = test_path_match(p, clean_rel)
                        || (include_manifests && is_dependency_or_config_manifest(p));
                    if !in_scope {
                        return false;
                    }
                }
                !head_diff.get(p).is_some_and(|he| he.new_mode != "000000")
            })
            .collect();

        let mut hash_cands = Vec::new();
        for (p, entry) in &head_diff {
            let m = entry.new_mode.as_str();
            let oid = entry.new_oid.as_str();
            if m == "000000" || m == "160000" || m == "120000" || oid != ZERO_OID {
                continue;
            }
            if cached_diff.get(p).is_some_and(|ce| {
                ce.new_mode == m && ce.new_oid != ZERO_OID && !idx_wt_diff.contains_key(p)
            }) {
                continue;
            }
            let full = root.join(p.replace('/', std::path::MAIN_SEPARATOR_STR));
            if full.is_file() {
                hash_cands.push(p.clone());
            }
        }
        for p in &filtered_untracked {
            let full = root.join(p.replace('/', std::path::MAIN_SEPARATOR_STR));
            if !is_reparse_or_symlink(&full) && full.is_file() {
                hash_cands.push(p.clone());
            }
        }
        let batch_hashes =
            git_hash_object_files_batch(root, &hash_cands, "git hash-object failed")?;

        for (p, entry) in &head_diff {
            let m = entry.new_mode.as_str();
            let oid = entry.new_oid.as_str();

            if m == "000000" {
                effective.remove(p);
                continue;
            }
            if m == "160000" {
                let fb_oid = if oid != ZERO_OID {
                    oid
                } else if let Some(ce) = cached_diff.get(p) {
                    if ce.new_mode == "160000" && ce.new_oid != ZERO_OID {
                        ce.new_oid.as_str()
                    } else {
                        ""
                    }
                } else {
                    ""
                };
                if let Some(sub_val) = get_submodule_entry_identity(root, p, fb_oid, 0)? {
                    effective.insert(p.clone(), sub_val);
                } else {
                    effective.remove(p);
                }
                continue;
            }
            if m == "120000" {
                if oid != ZERO_OID {
                    effective.insert(p.clone(), format!("120000 blob {oid}"));
                } else if cached_diff.get(p).is_some_and(|ce| {
                    ce.new_mode == "120000"
                        && ce.new_oid != ZERO_OID
                        && !idx_wt_diff.contains_key(p)
                }) {
                    let c_oid = &cached_diff[p].new_oid;
                    effective.insert(p.clone(), format!("120000 blob {c_oid}"));
                } else if let Some(l_sha) = get_symlink_blob_oid(root, p)? {
                    effective.insert(p.clone(), format!("120000 blob {l_sha}"));
                } else {
                    effective.remove(p);
                }
                continue;
            }
            if oid != ZERO_OID {
                effective.insert(p.clone(), format!("{m} blob {oid}"));
            } else if cached_diff.get(p).is_some_and(|ce| {
                ce.new_mode == m && ce.new_oid != ZERO_OID && !idx_wt_diff.contains_key(p)
            }) {
                let c_oid = &cached_diff[p].new_oid;
                effective.insert(p.clone(), format!("{m} blob {c_oid}"));
            } else {
                let full = root.join(p.replace('/', std::path::MAIN_SEPARATOR_STR));
                if full.is_file() {
                    let w_sha = match batch_hashes.get(p) {
                        Some(s) => s.clone(),
                        None => git_hash_object_file(
                            root,
                            p,
                            &format!("git hash-object failed for {p}"),
                        )?,
                    };
                    effective.insert(p.clone(), format!("{m} blob {w_sha}"));
                } else {
                    effective.remove(p);
                }
            }
        }

        for p in filtered_untracked {
            let full = root.join(p.replace('/', std::path::MAIN_SEPARATOR_STR));
            if is_reparse_or_symlink(&full) {
                if let Some(l_sha) = get_symlink_blob_oid(root, &p)? {
                    effective.insert(p, format!("120000 blob {l_sha}"));
                }
            } else if full.is_file() {
                let w_sha = match batch_hashes.get(&p) {
                    Some(s) => s.clone(),
                    None => {
                        git_hash_object_file(root, &p, &format!("git hash-object failed for {p}"))?
                    }
                };
                #[allow(unused_mut)]
                let mut u_mode = "100644";
                #[cfg(unix)]
                if core_filemode {
                    use std::os::unix::fs::PermissionsExt;
                    if let Ok(meta) = std::fs::metadata(&full) {
                        if meta.permissions().mode() & 0o111 != 0 {
                            u_mode = "100755";
                        }
                    }
                }
                effective.insert(p, format!("{u_mode} blob {w_sha}"));
            } else if full.is_dir() && full.join(".git").exists() {
                if let Some(sub_val) = get_submodule_entry_identity(root, &p, "", 0)? {
                    effective.insert(p, sub_val);
                }
            }
        }

        for (p, c) in &cached_diff {
            let c_type = git_entry_type(&c.new_mode);
            let c_entry = format!("{} {} {}", c.new_mode, c_type, c.new_oid);
            cached_all.insert(p.clone(), c_entry.clone());
            let differs = if c.new_mode == "000000" {
                effective.contains_key(p)
            } else {
                effective.get(p) != Some(&c_entry)
            };
            if differs {
                index_div.insert(p.clone(), c_entry);
            }
        }
    }

    let cfg_tracked = effective.contains_key(".b3/config.toml");
    let mut ignored_cfg: Option<(String, String)> = None;
    if let Some(mode) = cfg_mode {
        if !cfg_tracked {
            if let Some((cfg_rel, cfg_entry)) = read_ign_cfg(root, ign_paths, mode)? {
                ignored_cfg = Some((cfg_rel.clone(), cfg_entry.clone()));
                effective.insert(cfg_rel, cfg_entry);
            }
        }
    }

    let indexed_scope = if scope_all {
        None
    } else {
        Some(clean_rel.to_vec())
    };
    Ok(TreeFingerprintMapsSnapshot {
        maps: TreeFingerprintMaps {
            head_sha,
            effective,
            index_div,
            cached_all,
            unstaged_in_scope,
            unstaged_manifests,
            dirty_all,
            untracked_all,
            indexed_scope,
        },
        cfg_tracked,
        ignored_cfg,
    })
}

pub(crate) fn hash_tree_fingerprint_maps(
    _root: &Path,
    paths_csv: &str,
    maps: &TreeFingerprintMaps,
    filter_paths: Option<&[String]>,
) -> Result<String, B3Error> {
    hash_tree_fingerprint_maps_with_ignore(_root, paths_csv, maps, filter_paths, &[], None)
}

fn hash_tree_fingerprint_maps_with_ignore(
    _root: &Path,
    paths_csv: &str,
    maps: &TreeFingerprintMaps,
    filter_paths: Option<&[String]>,
    ign_paths: &[String],
    extra_effective: Option<(&str, &str)>,
) -> Result<String, B3Error> {
    let mut manifest = String::new();
    manifest.push_str(&format!("PATHS={paths_csv}\n"));
    let mut pending_extra = extra_effective.filter(|(ek, _)| {
        !maps.effective.contains_key(*ek)
            && !((!ign_paths.is_empty() && test_path_match(ek, ign_paths))
                || test_checkpoint_path(ek))
            && match filter_paths {
                None => true,
                Some(fp) => test_path_match(ek, fp),
            }
    });
    for (ep, ev) in &maps.effective {
        if let Some((ek, ev_extra)) = pending_extra {
            if ep.as_str() > ek {
                manifest.push_str(&format!("E {ev_extra} {ek}\n"));
                pending_extra = None;
            }
        }
        if (!ign_paths.is_empty() && test_path_match(ep, ign_paths)) || test_checkpoint_path(ep) {
            continue;
        }
        if match filter_paths {
            None => true,
            Some(fp) => test_path_match(ep, fp),
        } {
            manifest.push_str(&format!("E {ev} {ep}\n"));
        }
    }
    if let Some((ek, ev_extra)) = pending_extra {
        manifest.push_str(&format!("E {ev_extra} {ek}\n"));
    }
    for (ip, iv) in &maps.index_div {
        if (!ign_paths.is_empty() && test_path_match(ip, ign_paths)) || test_checkpoint_path(ip) {
            continue;
        }
        if match filter_paths {
            None => true,
            Some(fp) => test_path_match(ip, fp),
        } {
            manifest.push_str(&format!("I {iv} {ip}\n"));
        }
    }
    git_hash_text(&manifest)
}

fn normalize_tree_fp_rel_paths(
    rel_paths: &[String],
    ign_paths: &[String],
) -> Result<(Vec<String>, String), B3Error> {
    let clean_rel = if !rel_paths.is_empty() {
        let filtered: Vec<String> = rel_paths
            .iter()
            .filter_map(|rp| {
                let np = normalize_path_value(rp);
                if np.is_empty()
                    || test_checkpoint_path(&np)
                    || (!ign_paths.is_empty() && test_path_match(&np, ign_paths))
                {
                    None
                } else {
                    Some(np)
                }
            })
            .collect();
        let sorted = sort_ordinal(filtered, false);
        if sorted.is_empty() {
            return Err(fail(
                "TREE_FP_FAIL: relevant paths resolved to empty after exclusions",
                1,
            ));
        }
        sorted
    } else {
        Vec::new()
    };

    let paths_csv = if clean_rel.is_empty() {
        "ALL".to_string()
    } else {
        clean_rel.join(",")
    };
    Ok((clean_rel, paths_csv))
}

fn get_tree_fingerprint_from_maps(
    root: &Path,
    rel_paths: &[String],
    ign_paths: &[String],
    maps: &TreeFingerprintMaps,
    include_manifests: bool,
    live_head_sha: Option<&str>,
) -> Result<(TreeFingerprint, bool), B3Error> {
    let (clean_rel, paths_csv) = normalize_tree_fp_rel_paths(rel_paths, ign_paths)?;
    let scope_all = clean_rel.is_empty() || clean_rel.iter().any(|p| p == ".");
    // SEC-07: Fail closed if a cached scope-restricted map does not cover the requested paths
    // (e.g. concurrent receipt swap to an unindexed scope between prefilter and verification).
    if let Some(ref idx_scope) = maps.indexed_scope {
        let covered = !scope_all && clean_rel.iter().all(|p| test_path_match(p, idx_scope));
        if !covered {
            return Err(fail(
                "VERIFY_FAIL: cached tree fingerprint maps do not cover requested scope",
                2,
            ));
        }
    }
    let cfg_tracked = maps.effective.contains_key(".b3/config.toml");
    let cfg_mode = ignored_b3_config_mode_for_rel_paths(&clean_rel);
    let extra_cfg = if include_manifests && !cfg_tracked {
        read_ignored_b3_config_entry_with_mode(root, ign_paths, cfg_mode)?
    } else {
        None
    };
    let filter_paths = if scope_all {
        None
    } else if include_manifests {
        let mut eff = clean_rel.clone();
        if let Some((ref cfg_rel, _)) = extra_cfg {
            eff.push(cfg_rel.clone());
        }
        for p in maps.effective.keys().chain(maps.index_div.keys()) {
            if is_dependency_or_config_manifest(p)
                && !test_checkpoint_path(p)
                && (ign_paths.is_empty() || !test_path_match(p, ign_paths))
            {
                eff.push(p.clone());
            }
        }
        Some(sort_ordinal(eff, false))
    } else {
        Some(clean_rel.clone())
    };

    let tree_hash = hash_tree_fingerprint_maps_with_ignore(
        root,
        &paths_csv,
        maps,
        filter_paths.as_deref(),
        ign_paths,
        extra_cfg.as_ref().map(|(k, v)| (k.as_str(), v.as_str())),
    )?;

    let unstaged_in_scope = sort_ordinal(
        maps.unstaged_in_scope
            .iter()
            .filter(|u| {
                !u.is_empty()
                    && !test_checkpoint_path(u)
                    && (ign_paths.is_empty() || !test_path_match(u, ign_paths))
                    && (scope_all || test_path_match(u, &clean_rel))
            })
            .cloned(),
        false,
    );
    let unstaged_manifests = if scope_all || !include_manifests {
        Vec::new()
    } else {
        sort_ordinal(
            maps.unstaged_in_scope
                .iter()
                .chain(maps.unstaged_manifests.iter())
                .filter(|u| {
                    !u.is_empty()
                        && !test_checkpoint_path(u)
                        && (ign_paths.is_empty() || !test_path_match(u, ign_paths))
                        && !test_path_match(u, &clean_rel)
                        && is_dependency_or_config_manifest(u)
                })
                .cloned(),
            false,
        )
    };
    let head_sha = live_head_sha
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&maps.head_sha)
        .to_string();
    Ok((
        TreeFingerprint {
            head_sha,
            tree_hash,
            paths_csv,
            unstaged_in_scope,
            unstaged_manifests,
        },
        cfg_tracked,
    ))
}

/// Computes the canonical tree fingerprint for `rel_paths` under `root`.
pub fn get_tree_fingerprint(
    root: &Path,
    rel_paths: &[String],
    ign_paths: &[String],
    target_commit_sha: &str,
) -> Result<TreeFingerprint, B3Error> {
    get_tree_fingerprint_inner(root, rel_paths, ign_paths, target_commit_sha, false)
}

fn fast_clean_tree_unchanged(root: &Path, expected_head: &str, ign_paths: &[String]) -> bool {
    let no_env: [(&str, &str); 0] = [];
    let Ok(res) = run_git(
        root,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=none",
        ],
        &no_env,
        None,
    ) else {
        return false;
    };
    if res.exit_code != 0 {
        return false;
    }

    let mut head_ok = false;
    let mut recs = res.stdout.split(|&b| b == 0);
    while let Some(raw) = recs.next() {
        if raw.is_empty() {
            continue;
        }
        let Ok(s) = std::str::from_utf8(raw) else {
            return false;
        };
        if let Some(oid) = s.strip_prefix("# branch.oid ") {
            head_ok = oid.trim() == expected_head;
            continue;
        }
        if s.starts_with('#') {
            continue;
        }
        let check_path = |raw_p: &str| -> bool {
            let np = normalize_path_value(raw_p);
            np.is_empty()
                || test_checkpoint_path(&np)
                || (!ign_paths.is_empty() && test_path_match(&np, ign_paths))
        };
        if let Some(path) = s.strip_prefix("? ") {
            if !check_path(path) {
                return false;
            }
        } else if s.starts_with("1 ") {
            let Some(path) = s.splitn(9, ' ').nth(8) else {
                return false;
            };
            if !check_path(path) {
                return false;
            }
        } else if s.starts_with("2 ") {
            let Some(path) = s.splitn(10, ' ').nth(9) else {
                return false;
            };
            let orig = recs.next().and_then(|b| std::str::from_utf8(b).ok());
            if !check_path(path) || orig.is_none() || orig.is_some_and(|o| !check_path(o)) {
                return false;
            }
        } else if s.starts_with("u ") {
            let Some(path) = s.splitn(11, ' ').nth(10) else {
                return false;
            };
            if !check_path(path) {
                return false;
            }
        } else {
            return false;
        }
    }
    head_ok
}

fn get_tree_fingerprint_snapshot(
    root: &Path,
    rel_paths: &[String],
    ign_paths: &[String],
    target_commit_sha: &str,
    include_manifests: bool,
    read_ign_cfg: IgnoredConfigReader<'_>,
) -> Result<PreVerifySnapshot, B3Error> {
    let (clean_rel, paths_csv) = normalize_tree_fp_rel_paths(rel_paths, ign_paths)?;
    let cfg_mode = ignored_b3_config_mode_for_rel_paths(&clean_rel);

    let TreeFingerprintMapsSnapshot {
        maps,
        cfg_tracked,
        ignored_cfg,
    } = collect_tree_fingerprint_maps_with_cfg_reader(
        root,
        &clean_rel,
        ign_paths,
        target_commit_sha,
        include_manifests,
        include_manifests.then_some(cfg_mode),
        read_ign_cfg,
    )?;
    let is_clean = maps.dirty_all.is_empty();
    let tree_hash = hash_tree_fingerprint_maps(root, &paths_csv, &maps, None)?;
    Ok(PreVerifySnapshot {
        fp: TreeFingerprint {
            head_sha: maps.head_sha,
            tree_hash,
            paths_csv,
            unstaged_in_scope: maps.unstaged_in_scope,
            unstaged_manifests: maps.unstaged_manifests,
        },
        cached_all: maps.cached_all,
        is_clean,
        cfg_tracked,
        cfg_mode,
        ignored_cfg,
    })
}

fn get_tree_fingerprint_with_cfg_tracked(
    root: &Path,
    rel_paths: &[String],
    ign_paths: &[String],
    target_commit_sha: &str,
    include_manifests: bool,
) -> Result<(TreeFingerprint, bool), B3Error> {
    let mut read_cfg = read_ignored_b3_config_entry_with_mode;
    let snap = get_tree_fingerprint_snapshot(
        root,
        rel_paths,
        ign_paths,
        target_commit_sha,
        include_manifests,
        &mut read_cfg,
    )?;
    Ok((snap.fp, snap.cfg_tracked))
}

fn get_tree_fingerprint_inner(
    root: &Path,
    rel_paths: &[String],
    ign_paths: &[String],
    target_commit_sha: &str,
    include_manifests: bool,
) -> Result<TreeFingerprint, B3Error> {
    Ok(get_tree_fingerprint_with_cfg_tracked(
        root,
        rel_paths,
        ign_paths,
        target_commit_sha,
        include_manifests,
    )?
    .0)
}

fn valid_exit_code_str(s: &str) -> bool {
    let digits = s.strip_prefix('-').unwrap_or(s);
    !digits.is_empty() && digits.len() <= 9 && digits.bytes().all(|b| b.is_ascii_digit())
}

fn validate_receipt_rel_spec(raw_csv: &str, spec: Vec<String>) -> Option<Vec<String>> {
    if raw_csv.contains('*') || raw_csv.contains('?') || spec.is_empty() {
        return None;
    }
    for p in &spec {
        if p.is_empty()
            || test_checkpoint_path(p)
            || p.contains(':')
            || p.starts_with('/')
            || p.split('/').any(|seg| seg == "..")
        {
            return None;
        }
    }
    Some(spec)
}

/// Validates a canonical persisted or pre-normalized CSV path list (no outer `[...]` list
/// stripping) so standalone root dynamic-route directories (`[id]`, `[...slug]`, `[[...slug]]`)
/// round-trip losslessly between receipt write (`normalize_tree_fp_rel_paths`) and read.
pub(crate) fn valid_receipt_rel_list(raw_csv: &str) -> Option<Vec<String>> {
    validate_receipt_rel_spec(raw_csv, split_canonical_path_csv(raw_csv))
}

/// Validates a CLI `--relevant-paths` CSV argument using the same optional outer `[...]` list
/// grammar as `verify-run` (`split_path_csv_checked`), where `./[id]` names the literal directory.
fn valid_cli_receipt_rel_list(raw_csv: &str) -> Option<Vec<String>> {
    validate_receipt_rel_spec(raw_csv, split_csv_list_as_paths(raw_csv))
}

/// Validates a `b3-verify-v1` receipt against working tree or `target_commit_sha`.
pub fn test_verify_receipt(
    root: &Path,
    receipt_arg: &str,
    ign_paths: &[String],
    expected_cmd_arg: &str,
    req_rel_paths_arg: &str,
    target_commit_sha: &str,
) -> VerifyReceiptResult {
    test_verify_receipt_checked(
        root,
        receipt_arg,
        ign_paths,
        expected_cmd_arg,
        req_rel_paths_arg,
        target_commit_sha,
        "",
    )
}

/// Borrowed snapshot of run-scoped metadata already loaded under `RunEvaluator`'s
/// `stamp_before == stamp_after` stability window, avoiding repeated per-task disk reads and
/// plan/fingerprint recomputations inside `validate_v2_receipt_attempt_and_provenance`.
pub(crate) struct RunVerifyPreload<'a> {
    pub run_dir: &'a Path,
    pub schema_mode: super::paths::RunSchemaMode,
    pub known_ids: Option<&'a [String]>,
    pub dispatches: &'a [super::paths::DispatchRecord],
    pub task_fps: Option<&'a BTreeMap<String, String>>,
    pub case_insensitive: bool,
}

/// Validates a `b3-verify-v1` receipt with optional `--expected-scope` tier compatibility.
pub(crate) fn test_verify_receipt_checked(
    root: &Path,
    receipt_arg: &str,
    ign_paths: &[String],
    expected_cmd_arg: &str,
    req_rel_paths_arg: &str,
    target_commit_sha: &str,
    expected_scope_arg: &str,
) -> VerifyReceiptResult {
    test_verify_receipt_inner(
        root,
        receipt_arg,
        ign_paths,
        expected_cmd_arg,
        req_rel_paths_arg,
        target_commit_sha,
        expected_scope_arg,
        false,
        false,
        None,
        None,
        &[],
        "",
        None,
        None,
    )
    .0
}

/// Validates a `b3-verify-v1` receipt with optional `--expected-scope` and explicit required test cases.
#[allow(clippy::too_many_arguments)]
pub(crate) fn test_verify_receipt_checked_with_cases(
    root: &Path,
    receipt_arg: &str,
    ign_paths: &[String],
    expected_cmd_arg: &str,
    req_rel_paths_arg: &str,
    target_commit_sha: &str,
    expected_scope_arg: &str,
    required_cases: &[RequiredTestCase],
) -> VerifyReceiptResult {
    test_verify_receipt_inner(
        root,
        receipt_arg,
        ign_paths,
        expected_cmd_arg,
        req_rel_paths_arg,
        target_commit_sha,
        expected_scope_arg,
        false,
        false,
        None,
        None,
        required_cases,
        "",
        None,
        None,
    )
    .0
}

/// Validates a `b3-verify-v1` receipt with optional `--expected-scope`, required cases, and expected attempt ID.
#[allow(clippy::too_many_arguments)]
pub(crate) fn test_verify_receipt_checked_with_cases_and_attempt(
    root: &Path,
    receipt_arg: &str,
    ign_paths: &[String],
    expected_cmd_arg: &str,
    req_rel_paths_arg: &str,
    target_commit_sha: &str,
    expected_scope_arg: &str,
    required_cases: &[RequiredTestCase],
    expected_attempt_id: &str,
) -> VerifyReceiptResult {
    test_verify_receipt_inner(
        root,
        receipt_arg,
        ign_paths,
        expected_cmd_arg,
        req_rel_paths_arg,
        target_commit_sha,
        expected_scope_arg,
        false,
        false,
        None,
        None,
        required_cases,
        expected_attempt_id,
        None,
        None,
    )
    .0
}

/// Validates a `b3-verify-v1` receipt against working-tree `wt_maps` (when `target_commit_sha`
/// is empty and `wt_maps` is `Some`) or against `target_commit_sha` / working tree, returning
/// both the validation result and the parsed `ReceiptSummary` when the receipt is non-corrupt.
#[allow(clippy::too_many_arguments)]
pub(crate) fn test_verify_receipt_with_maps(
    root: &Path,
    receipt_arg: &str,
    ign_paths: &[String],
    expected_cmd_arg: &str,
    req_rel_paths_arg: &str,
    target_commit_sha: &str,
    expected_scope_arg: &str,
    allow_ancestor_head: bool,
    wt_maps: Option<&TreeFingerprintMaps>,
    live_head_sha: Option<&str>,
) -> (VerifyReceiptResult, Option<ReceiptSummary>) {
    test_verify_receipt_with_maps_and_cases(
        root,
        receipt_arg,
        ign_paths,
        expected_cmd_arg,
        req_rel_paths_arg,
        target_commit_sha,
        expected_scope_arg,
        allow_ancestor_head,
        wt_maps,
        live_head_sha,
        &[],
        None,
    )
}

/// Validates a `b3-verify-v1` receipt against working-tree `wt_maps` or `target_commit_sha`,
/// also verifying optional required test case proofs when `required_cases` is non-empty and
/// reusing optional preloaded run metadata when provided.
#[allow(clippy::too_many_arguments)]
pub(crate) fn test_verify_receipt_with_maps_and_cases(
    root: &Path,
    receipt_arg: &str,
    ign_paths: &[String],
    expected_cmd_arg: &str,
    req_rel_paths_arg: &str,
    target_commit_sha: &str,
    expected_scope_arg: &str,
    allow_ancestor_head: bool,
    wt_maps: Option<&TreeFingerprintMaps>,
    live_head_sha: Option<&str>,
    required_cases: &[RequiredTestCase],
    preload: Option<&RunVerifyPreload<'_>>,
) -> (VerifyReceiptResult, Option<ReceiptSummary>) {
    let (res, _, summary) = test_verify_receipt_inner(
        root,
        receipt_arg,
        ign_paths,
        expected_cmd_arg,
        req_rel_paths_arg,
        target_commit_sha,
        expected_scope_arg,
        false,
        allow_ancestor_head,
        wt_maps,
        live_head_sha,
        required_cases,
        "",
        None,
        preload,
    );
    (res, summary)
}

/// Validates a `b3-verify-v1` receipt against `target_commit_sha` allowing an ancestor
/// `head_sha` when the scoped tree at `target_commit_sha` still matches the receipt.
/// Returns `(result, exact_head_match)`.
pub(crate) fn test_verify_receipt_for_commit_or_ancestor(
    root: &Path,
    receipt_arg: &str,
    ign_paths: &[String],
    target_commit_sha: &str,
) -> (VerifyReceiptResult, bool) {
    let (res, parsed, _) = test_verify_receipt_inner(
        root,
        receipt_arg,
        ign_paths,
        "",
        "",
        target_commit_sha,
        "",
        false,
        true,
        None,
        None,
        &[],
        "",
        None,
        None,
    );
    let exact = res.code == 0 && parsed.is_some_and(|p| p.exact_head_match);
    (res, exact)
}

struct ParsedVerifyReceipt {
    full_path: std::path::PathBuf,
    disp_path: String,
    kv: HashMap<String, String>,
    exact_head_match: bool,
    cur_head_sha: String,
}

#[allow(clippy::too_many_arguments)]
fn check_reused_read_paths_freshness(
    root: &Path,
    head_sha: &str,
    reused_base_sha: &str,
    reused_reads: &[String],
    owned_scope: &[String],
    ign_paths: &[String],
    target_trim: &str,
    wt_maps: Option<&TreeFingerprintMaps>,
    case_ins: bool,
) -> Result<(), B3Error> {
    if reused_reads.is_empty() || reused_base_sha.is_empty() {
        return Ok(());
    }
    let owned_dirty;
    let dirty_slice: &[String] = if !target_trim.is_empty() {
        &[]
    } else if let Some(maps) = wt_maps.filter(|m| m.indexed_scope.is_none()) {
        &maps.dirty_all
    } else {
        owned_dirty = crate::git::collect_dirty_paths_z(
            root,
            "HEAD",
            reused_reads,
            true,
            "VERIFY_CHECK_FAIL",
        )?;
        &owned_dirty
    };
    let mut rev_cache = HashMap::new();
    let mut anc_cache = HashMap::new();
    let mut diff_cache = HashMap::new();
    crate::guard::freshness::check_freshness_with_snapshot(
        root,
        head_sha,
        reused_base_sha,
        reused_base_sha,
        reused_reads,
        owned_scope,
        ign_paths,
        dirty_slice,
        case_ins,
        &mut rev_cache,
        &mut anc_cache,
        &mut diff_cache,
    )
}

/// Canonical key=value parser for `b3-verify-v1` receipts.
/// Trims keys and values, skips blank lines, and rejects malformed lines or duplicate fields.
fn parse_receipt_kv(raw_text: &str) -> Result<HashMap<String, String>, String> {
    let mut kv: HashMap<String, String> = HashMap::new();
    for raw_line in raw_text.lines() {
        let ln = raw_line.trim();
        if ln.is_empty() {
            continue;
        }
        let Some(eq_idx) = ln.find('=') else {
            return Err("malformed line in receipt".to_string());
        };
        if eq_idx < 1 {
            return Err("malformed line in receipt".to_string());
        }
        let k = ln[..eq_idx].trim().to_string();
        let v = ln[eq_idx + 1..].trim().to_string();
        // SEC-01: Reject bare `\r` or any control character inside receipt keys/values so
        // `write_atomic_lf` during `--reuse-from` can never split injected `key=value` lines.
        if crate::fs::has_control_chars(&k) || crate::fs::has_control_chars(&v) {
            return Err(format!("control characters in field '{k}'"));
        }
        if kv.contains_key(&k) {
            return Err(format!("duplicate field '{k}'"));
        }
        kv.insert(k, v);
    }
    Ok(kv)
}

#[derive(Clone, Copy)]
struct ReuseDestCtx<'a> {
    dest_run_dir: Option<&'a Path>,
    dest_task_id: &'a str,
    dest_attempt_seq: Option<u64>,
    dest_contract_fp: &'a str,
}

fn is_same_run_dir(a: &Path, b: &Path) -> bool {
    crate::fs::paths_equal_fs(
        &super::paths::exact_worker_root_path(&a.to_string_lossy()),
        &super::paths::exact_worker_root_path(&b.to_string_lossy()),
        cfg!(any(windows, target_os = "macos")),
    )
}

fn run_dir_is_research(run_dir: &Path) -> bool {
    super::paths::run_dir_is_research_namespace(run_dir)
}

fn append_v2_receipt_identity_fields(
    fields: &mut Vec<String>,
    run_id: &str,
    bound_dispatch: Option<&super::paths::BoundDispatchRecord>,
    plan_fp: &str,
    contract_fp: &str,
    verifier_kind: &str,
) {
    if !run_id.is_empty() {
        fields.push(format!("run_id={run_id}"));
    }
    if let Some(brec) = bound_dispatch {
        if let Some(seq) = brec.attempt_seq {
            fields.push(format!("attempt_seq={seq}"));
            fields.push(format!("attempt_id={}", brec.attempt_id));
        }
    }
    fields.push(format!(
        "fp_version={}",
        super::fingerprint::CANONICAL_FINGERPRINT_VERSION
    ));
    if !plan_fp.is_empty() {
        fields.push(format!("plan_fingerprint={plan_fp}"));
    }
    if !contract_fp.is_empty() {
        fields.push(format!("contract_fingerprint={contract_fp}"));
    }
    fields.push(format!("verifier_kind={verifier_kind}"));
}

fn is_canonical_reused_read_path(p: &str) -> bool {
    super::paths::is_safe_dispatch_csv_path(p) && !p.ends_with('/')
}

fn validate_bound_dispatch_live_fps(
    live_fps: Option<&HashMap<String, String>>,
    brec: &super::paths::BoundDispatchRecord,
) -> Result<(), B3Error> {
    let Some(fps) = live_fps else {
        return Ok(());
    };
    if fps.get(&brec.task_id).map(String::as_str) != Some(brec.dispatch_fingerprint.as_str()) {
        return Err(fail(
            format!(
                "VERIFY_CONTRACT_MISMATCH: bound dispatch '{}' contract invalidated by live plan",
                brec.attempt_id
            ),
            1,
        ));
    }
    Ok(())
}

/// Resolves `(base_sha, read_paths)` to embed on a `reused_receipt` so source pruning cannot
/// lose read dependencies. Returns `None` to decline reuse when freshness cannot be encoded
/// safely (unreadable live dispatch, invalid base SHA, comma/control chars, or conflicting bases).
fn resolve_reuse_read_provenance(
    repo_root: &Path,
    cand_full: &Path,
    kv: &HashMap<String, String>,
) -> Option<(String, Vec<String>)> {
    let has_reused_base = kv.get("reused_base_sha").is_some_and(|s| !s.is_empty());
    let has_reused_reads = kv.get("reused_read_paths").is_some_and(|s| !s.is_empty());
    if has_reused_base != has_reused_reads {
        return None;
    }
    let mut base_out = String::new();
    let mut reads_out: Vec<String> = Vec::new();
    let mut merge = |base: &str, raw_reads: &[String]| -> bool {
        if raw_reads.is_empty() {
            return true;
        }
        if !is_hex40(base) {
            return false;
        }
        let mut clean = Vec::with_capacity(raw_reads.len());
        for p in raw_reads {
            if p.contains(',') || crate::fs::has_control_chars(p) {
                return false;
            }
            let norm = p.trim().replace('\\', "/");
            if !norm.is_empty() {
                clean.push(norm);
            }
        }
        let safe = super::paths::filter_safe_rel_paths(&clean);
        if safe.is_empty()
            || safe.len() != clean.len()
            || !safe.iter().all(|p| is_canonical_reused_read_path(p))
        {
            return false;
        }
        if !base_out.is_empty() && base_out != base {
            return false;
        }
        base_out = base.to_string();
        for p in safe {
            if !reads_out.iter().any(|e| e == &p) {
                reads_out.push(p);
            }
        }
        true
    };
    if let Some(csv) = kv.get("reused_read_paths").filter(|s| !s.is_empty()) {
        let base = kv
            .get("reused_base_sha")
            .map(String::as_str)
            .unwrap_or_default();
        let parts: Vec<String> = csv.split(',').map(|s| s.trim().to_string()).collect();
        if parts.is_empty()
            || !parts.iter().all(|p| is_canonical_reused_read_path(p))
            || !merge(base, &parts)
        {
            return None;
        }
    }
    let cand_rdir = super::paths::run_dir_for_artifact(repo_root, cand_full);
    let mut loaded_src_disps: Option<Vec<super::paths::DispatchRecord>> = None;
    if let (Some(src_rdir), Some(aid)) = (
        cand_rdir.as_deref(),
        kv.get("attempt_id").filter(|s| !s.is_empty()),
    ) {
        let sm = super::paths::read_run_schema_mode(src_rdir).ok()?;
        if sm == super::paths::RunSchemaMode::AttemptAwareV2 {
            let disps = super::paths::load_dispatch_records_with_schema(src_rdir, sm).ok()?;
            let src_rec = disps.iter().find(|d| d.attempt_id == *aid)?;
            let src_reads = src_rec
                .read_snapshot
                .as_deref()
                .unwrap_or(&src_rec.read_paths);
            if !merge(&src_rec.base_sha, src_reads) {
                return None;
            }
            loaded_src_disps = Some(disps);
        }
    }
    if let (Some(src_rdir), Some(orig_rid), Some(orig_aid)) = (
        cand_rdir.as_deref(),
        kv.get("origin_run_id").filter(|s| !s.is_empty()),
        kv.get("origin_attempt_id").filter(|s| !s.is_empty()),
    ) {
        let same_as_src = kv
            .get("run_id")
            .is_some_and(|r| super::paths::run_id_eq(r, orig_rid))
            && kv.get("attempt_id").map(String::as_str) == Some(orig_aid.as_str());
        if !same_as_src {
            let orig_hint = kv
                .get("origin_receipt")
                .map(String::as_str)
                .unwrap_or_default();
            let hrdir =
                super::paths::resolve_sibling_run_dir(src_rdir, orig_rid, orig_hint).ok()?;
            if let Some(hr) = hrdir {
                let owned_hdisps;
                let hdisps_opt: Option<&[super::paths::DispatchRecord]> =
                    if is_same_run_dir(&hr, src_rdir) {
                        if let Some(ref disps) = loaded_src_disps {
                            Some(disps.as_slice())
                        } else {
                            let sm = super::paths::read_run_schema_mode(&hr).ok()?;
                            if sm == super::paths::RunSchemaMode::AttemptAwareV2 {
                                owned_hdisps =
                                    super::paths::load_dispatch_records_with_schema(&hr, sm)
                                        .ok()?;
                                Some(owned_hdisps.as_slice())
                            } else {
                                None
                            }
                        }
                    } else {
                        let sm = super::paths::read_run_schema_mode(&hr).ok()?;
                        if sm == super::paths::RunSchemaMode::AttemptAwareV2 {
                            owned_hdisps =
                                super::paths::load_dispatch_records_with_schema(&hr, sm).ok()?;
                            Some(owned_hdisps.as_slice())
                        } else {
                            None
                        }
                    };
                if let Some(hdisps) = hdisps_opt {
                    if let Some(orig_rec) = hdisps.iter().find(|d| d.attempt_id == *orig_aid) {
                        let orig_reads = orig_rec
                            .read_snapshot
                            .as_deref()
                            .unwrap_or(&orig_rec.read_paths);
                        if !merge(&orig_rec.base_sha, orig_reads) {
                            return None;
                        }
                    }
                }
            }
        }
    }
    reads_out.sort();
    Some((base_out, reads_out))
}

#[allow(clippy::too_many_arguments)]
fn validate_v2_receipt_attempt_and_provenance(
    root: &Path,
    rdir: &Path,
    receipt_leaf: &str,
    task_id: &str,
    scope: &str,
    rec_attempt_seq: Option<u64>,
    rec_attempt_id: &str,
    rec_contract_fp: &str,
    rec_verifier_kind: &str,
    rec_reused_from_receipt: &str,
    rec_reused_from_run_id: &str,
    rec_reused_from_task_id: &str,
    rec_reused_from_attempt_id: &str,
    rec_origin_receipt: &str,
    rec_origin_run_id: &str,
    rec_origin_attempt_id: &str,
    expected_attempt_arg: &str,
    reuse_dest: Option<ReuseDestCtx<'_>>,
    preload: Option<&RunVerifyPreload<'_>>,
) -> Result<(), String> {
    let preload_hit = preload.filter(|p| is_same_run_dir(rdir, p.run_dir));
    let is_aggregate = (matches!(task_id, "FULL" | "full") && scope_satisfies(scope, "full"))
        || (matches!(task_id, "BATCH" | "batch") && scope_satisfies(scope, "batch"));
    let case_ins = match preload_hit {
        Some(p) => cfg!(any(windows, target_os = "macos")) || p.case_insensitive,
        None => {
            cfg!(any(windows, target_os = "macos")) || crate::git::test_repo_case_insensitive(root)
        }
    };
    let mut loaded_dispatches_for_hops: Option<Vec<super::paths::DispatchRecord>> = None;
    let mut loaded_live_fps_for_hops: Option<Option<HashMap<String, String>>> = None;
    if !is_aggregate {
        let owned_dispatches;
        let dispatches: &[super::paths::DispatchRecord] = match preload_hit {
            Some(p) => p.dispatches,
            None => {
                owned_dispatches = super::paths::load_dispatch_records_with_schema(
                    rdir,
                    super::paths::RunSchemaMode::AttemptAwareV2,
                )
                .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?;
                &owned_dispatches
            }
        };
        let owned_live_plan = match preload_hit.and_then(|p| p.task_fps) {
            Some(_) => None,
            None => {
                super::paths::load_live_plan_task_fps_with_plan(rdir, run_dir_is_research(rdir))
                    .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?
            }
        };
        let owned_known_ids;
        let known_ids: &[String] = match preload_hit.and_then(|p| p.known_ids) {
            Some(ids) => ids,
            None => {
                owned_known_ids = super::paths::read_run_task_ids_with_preloaded(
                    rdir,
                    Some(dispatches),
                    None,
                    owned_live_plan.as_ref().map(|(p, name, _)| (*name, p)),
                    Some(super::paths::RunSchemaMode::AttemptAwareV2),
                )
                .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?;
                &owned_known_ids
            }
        };
        if !receipt_leaf.is_empty()
            && !known_ids.is_empty()
            && known_ids.iter().any(|kid| {
                super::paths::artifact_leaf_matches_task_id_mode(receipt_leaf, kid, case_ins)
            })
            && !super::paths::artifact_leaf_owner_match(receipt_leaf, task_id, known_ids, case_ins)
        {
            return Err(format!("VERIFY_TASK_MISMATCH(got={task_id})"));
        }
        let task_disps: Vec<&super::paths::DispatchRecord> = dispatches
            .iter()
            .filter(|d| d.task_id.eq_ignore_ascii_case(task_id))
            .collect();
        if task_disps.iter().any(|d| d.task_id != task_id) {
            return Err(format!("VERIFY_TASK_MISMATCH(got={task_id})"));
        }
        let has_usable = task_disps
            .iter()
            .any(|d| super::paths::is_usable_dispatch(d));
        if preload_hit.is_none() {
            loaded_dispatches_for_hops = Some(dispatches.to_vec());
        }
        if preload_hit.and_then(|p| p.task_fps).is_none() {
            loaded_live_fps_for_hops = Some(owned_live_plan.map(|(_, _, fps)| fps));
        }
        let preloaded_fps_opt = preload_hit.and_then(|p| p.task_fps);
        let live_fp = match preloaded_fps_opt {
            Some(map) => map.get(task_id).map(String::as_str),
            None => loaded_live_fps_for_hops
                .as_ref()
                .and_then(|opt| opt.as_ref())
                .and_then(|m| m.get(task_id))
                .map(String::as_str),
        };
        let has_live_plan = preloaded_fps_opt.is_some()
            || loaded_live_fps_for_hops
                .as_ref()
                .is_some_and(Option::is_some);
        if has_live_plan
            && live_fp.is_none()
            && (!task_disps.is_empty() || !rec_contract_fp.is_empty())
        {
            return Err(format!(
                "VERIFY_CONTRACT_MISMATCH: source task '{task_id}' absent from live plan"
            ));
        }

        if task_disps.is_empty() {
            if rec_attempt_seq.is_some() || !rec_attempt_id.is_empty() {
                return Err(format!(
                    "VERIFY_ATTEMPT_MISMATCH: receipt carries attempt_id={rec_attempt_id} for undispatched task '{task_id}'"
                ));
            }
            if let Some(lfp) = live_fp {
                if (reuse_dest.is_some() && rec_contract_fp.is_empty())
                    || (!rec_contract_fp.is_empty() && rec_contract_fp != lfp)
                {
                    return Err(format!(
                        "VERIFY_CONTRACT_MISMATCH: source receipt contract_fingerprint missing or invalidated for '{task_id}'"
                    ));
                }
            }
            if let Some(dest) = reuse_dest {
                if dest
                    .dest_run_dir
                    .is_some_and(|dd| is_same_run_dir(dd, rdir))
                    && dest.dest_task_id == task_id
                    && !dest.dest_contract_fp.is_empty()
                    && (rec_contract_fp.is_empty() || rec_contract_fp != dest.dest_contract_fp)
                {
                    return Err(format!(
                        "VERIFY_CONTRACT_MISMATCH: source receipt contract_fingerprint does not match destination for '{task_id}'"
                    ));
                }
            }
        } else if has_usable {
            let Some(seq) = rec_attempt_seq else {
                return Err(format!(
                    "VERIFY_ATTEMPT_MISSING: AttemptAwareV2 receipt for dispatched task '{task_id}' missing attempt_seq/attempt_id"
                ));
            };
            let Some(&d) = task_disps.iter().find(|d| d.attempt_seq == Some(seq)) else {
                return Err(format!(
                    "VERIFY_ATTEMPT_MISMATCH: attempt '{rec_attempt_id}' does not exist in run"
                ));
            };
            if !super::paths::is_usable_dispatch(d) {
                return Err(format!(
                    "VERIFY_ATTEMPT_MISMATCH: attempt '{rec_attempt_id}' exited with non-completed outcome '{}'",
                    d.state.wire_exit_outcome()
                ));
            }
            if rec_contract_fp.is_empty() || rec_contract_fp != d.dispatch_fingerprint {
                return Err(format!(
                    "VERIFY_CONTRACT_MISMATCH: receipt contract_fingerprint missing or mismatched for attempt '{rec_attempt_id}'"
                ));
            }
            if let Some(lfp) = live_fp {
                if d.dispatch_fingerprint != lfp || rec_contract_fp != lfp {
                    return Err(format!(
                        "VERIFY_CONTRACT_MISMATCH: source attempt '{rec_attempt_id}' contract invalidated"
                    ));
                }
            }
            if let Some(dest) = reuse_dest {
                if d.state.is_active() {
                    let same_active_self = dest
                        .dest_run_dir
                        .is_some_and(|dd| is_same_run_dir(dd, rdir))
                        && dest.dest_task_id == task_id
                        && dest.dest_attempt_seq == Some(seq);
                    if !same_active_self {
                        return Err(format!(
                            "VERIFY_ATTEMPT_MISMATCH: cannot reuse receipt from still-active attempt '{rec_attempt_id}'"
                        ));
                    }
                }
                if dest
                    .dest_run_dir
                    .is_some_and(|dd| is_same_run_dir(dd, rdir))
                    && dest.dest_task_id == task_id
                    && !dest.dest_contract_fp.is_empty()
                    && rec_contract_fp != dest.dest_contract_fp
                {
                    return Err(format!(
                        "VERIFY_CONTRACT_MISMATCH: source attempt '{rec_attempt_id}' contract does not match destination"
                    ));
                }
            } else if expected_attempt_arg.trim().is_empty() {
                let latest_usable_seq = task_disps
                    .iter()
                    .filter(|x| super::paths::is_usable_dispatch(x))
                    .filter_map(|x| x.attempt_seq)
                    .max();
                if matches!(
                    d.state.with_superseded(d.attempt_seq, latest_usable_seq),
                    super::paths::DispatchState::Superseded
                ) {
                    let max_s = latest_usable_seq.unwrap();
                    return Err(format!(
                        "VERIFY_ATTEMPT_MISMATCH: attempt '{rec_attempt_id}' was superseded by newer attempt '{task_id}#{max_s}'"
                    ));
                }
            }
        } else {
            if rec_attempt_seq.is_some() || !rec_attempt_id.is_empty() {
                return Err(format!(
                    "VERIFY_ATTEMPT_MISMATCH: attempt '{rec_attempt_id}' exited with non-completed outcome"
                ));
            }
            if let Some(lfp) = live_fp {
                if (reuse_dest.is_some() && rec_contract_fp.is_empty())
                    || (!rec_contract_fp.is_empty() && rec_contract_fp != lfp)
                {
                    return Err(format!(
                        "VERIFY_CONTRACT_MISMATCH: source receipt contract_fingerprint missing or invalidated for '{task_id}'"
                    ));
                }
            }
            if let Some(dest) = reuse_dest {
                if dest
                    .dest_run_dir
                    .is_some_and(|dd| is_same_run_dir(dd, rdir))
                    && dest.dest_task_id == task_id
                    && !dest.dest_contract_fp.is_empty()
                    && (rec_contract_fp.is_empty() || rec_contract_fp != dest.dest_contract_fp)
                {
                    return Err(format!(
                        "VERIFY_CONTRACT_MISMATCH: source receipt contract_fingerprint does not match destination for '{task_id}'"
                    ));
                }
            }
        }
    }

    if rec_verifier_kind == "reused_receipt" {
        if rec_reused_from_receipt.is_empty() || rec_origin_receipt.is_empty() {
            return Err(
                "VERIFY_CORRUPT: reused_receipt missing reused_from_receipt or origin_receipt"
                    .to_string(),
            );
        }
        let hops: Vec<(&str, &str, &str, &str)> = if rec_origin_run_id == rec_reused_from_run_id
            && rec_origin_attempt_id == rec_reused_from_attempt_id
            && rec_origin_receipt == rec_reused_from_receipt
        {
            vec![(
                rec_reused_from_run_id,
                rec_reused_from_attempt_id,
                rec_reused_from_receipt,
                "reused_from",
            )]
        } else {
            vec![
                (
                    rec_reused_from_run_id,
                    rec_reused_from_attempt_id,
                    rec_reused_from_receipt,
                    "reused_from",
                ),
                (
                    rec_origin_run_id,
                    rec_origin_attempt_id,
                    rec_origin_receipt,
                    "origin",
                ),
            ]
        };
        let self_run_id = rdir.file_name().and_then(|n| n.to_str()).unwrap_or("");
        for (hop_run_id, hop_attempt_id, hop_receipt, label) in hops {
            if !rec_attempt_id.is_empty()
                && !hop_attempt_id.is_empty()
                && hop_attempt_id == rec_attempt_id
                && (hop_run_id.is_empty() || hop_run_id == self_run_id)
            {
                return Err(format!(
                    "VERIFY_CORRUPT: self-referential provenance {label}_attempt_id '{hop_attempt_id}'"
                ));
            }
            if hop_attempt_id.is_empty() {
                if hop_run_id.is_empty() {
                    if let Some(inferred_rid) =
                        super::paths::infer_run_id_from_receipt_hint(hop_receipt)
                    {
                        let hop_rdir =
                            super::paths::resolve_sibling_run_dir(rdir, &inferred_rid, hop_receipt)
                                .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?;
                        if let Some(hrdir) = hop_rdir {
                            if super::paths::read_run_schema_mode(&hrdir)
                                .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?
                                == super::paths::RunSchemaMode::AttemptAwareV2
                            {
                                return Err(format!(
                                    "VERIFY_CORRUPT: provenance {label}_run_id missing for AttemptAwareV2 source '{inferred_rid}'"
                                ));
                            }
                        }
                    }
                    if let Some((hp, hdisp)) =
                        resolve_artifact_path(root, hop_receipt, ArtifactPurpose::VerifyReceipt)
                    {
                        if let Some(hrdir) = super::paths::run_dir_for_artifact(root, &hp) {
                            if super::paths::read_run_schema_mode(&hrdir)
                                .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?
                                == super::paths::RunSchemaMode::AttemptAwareV2
                            {
                                return Err(format!(
                                    "VERIFY_CORRUPT: provenance {label}_run_id missing for AttemptAwareV2 source receipt"
                                ));
                            }
                        }
                        match std::fs::symlink_metadata(&hp) {
                            Ok(_) => {
                                let hraw = super::paths::read_nonlink_file_checked(
                                    &hp,
                                    &hdisp,
                                    "VERIFY_CORRUPT",
                                )
                                .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?;
                                if let Ok(hkv) = parse_receipt_kv(&hraw) {
                                    if hkv.get("run_id").is_some_and(|s| !s.is_empty())
                                        || hkv.get("attempt_id").is_some_and(|s| !s.is_empty())
                                        || hkv.get("attempt_seq").is_some_and(|s| !s.is_empty())
                                    {
                                        return Err(format!(
                                            "VERIFY_CORRUPT: provenance {label}_run_id/{label}_attempt_id missing for source receipt"
                                        ));
                                    }
                                }
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                            Err(e) => {
                                return Err(format!(
                                    "VERIFY_CORRUPT: cannot inspect provenance {label}_receipt: {e}"
                                ));
                            }
                        }
                    }
                    continue;
                }
                let hop_rdir = super::paths::resolve_sibling_run_dir(rdir, hop_run_id, hop_receipt)
                    .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?;
                let Some(hrdir) = hop_rdir else {
                    continue;
                };
                let hop_schema = super::paths::read_run_schema_mode(&hrdir)
                    .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?;
                if hop_schema != super::paths::RunSchemaMode::AttemptAwareV2 {
                    continue;
                }
                let mut hkv_opt = None;
                if let Some((hp, hdisp)) =
                    resolve_artifact_path(root, hop_receipt, ArtifactPurpose::VerifyReceipt)
                {
                    if let Ok(hraw) =
                        super::paths::read_nonlink_file_checked(&hp, &hdisp, "VERIFY_CORRUPT")
                    {
                        if let Ok(hkv) = parse_receipt_kv(&hraw) {
                            if hkv.get("attempt_id").is_some_and(|s| !s.is_empty())
                                || hkv.get("attempt_seq").is_some_and(|s| !s.is_empty())
                            {
                                return Err(format!(
                                    "VERIFY_ATTEMPT_MISMATCH: provenance {label}_attempt_id missing for dispatched source receipt"
                                ));
                            }
                            hkv_opt = Some(hkv);
                        }
                    }
                }
                let hop_task = hkv_opt
                    .as_ref()
                    .and_then(|m| m.get("task_id"))
                    .filter(|s| !s.is_empty())
                    .map(String::as_str)
                    .or_else(|| {
                        ((label == "reused_from" || hop_receipt == rec_reused_from_receipt)
                            && !rec_reused_from_task_id.is_empty())
                        .then_some(rec_reused_from_task_id)
                    })
                    .unwrap_or(task_id);
                if matches!(hop_task, "FULL" | "full" | "BATCH" | "batch") {
                    continue;
                }
                let hdisps = super::paths::load_dispatch_records(&hrdir)
                    .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?;
                if hdisps.iter().any(|d| {
                    d.task_id.eq_ignore_ascii_case(hop_task) && super::paths::is_usable_dispatch(d)
                }) {
                    return Err(format!(
                        "VERIFY_ATTEMPT_MISMATCH: provenance {label}_attempt_id required for dispatched task '{hop_task}'"
                    ));
                }
                if reuse_dest.is_some() {
                    let hop_fps =
                        super::paths::load_live_plan_task_fps(&hrdir, run_dir_is_research(&hrdir))
                            .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?;
                    if let Some(ref map) = hop_fps {
                        let Some(lfp) = map.get(hop_task).map(String::as_str) else {
                            return Err(format!(
                                "VERIFY_CONTRACT_MISMATCH: provenance {label} task '{hop_task}' absent from live plan"
                            ));
                        };
                        if let Some(ref hkv) = hkv_opt {
                            if hkv.get("contract_fingerprint").map(String::as_str) != Some(lfp) {
                                return Err(format!(
                                    "VERIFY_CONTRACT_MISMATCH: provenance {label} task '{hop_task}' contract invalidated"
                                ));
                            }
                        }
                    }
                }
                continue;
            }
            if hop_run_id.is_empty() {
                return Err(format!(
                    "VERIFY_CORRUPT: provenance {label}_attempt_id '{hop_attempt_id}' requires {label}_run_id"
                ));
            }
            let parsed_hop =
                super::paths::DispatchAttemptId::parse(hop_attempt_id).map_err(|_| {
                    format!("VERIFY_CORRUPT: invalid {label}_attempt_id '{hop_attempt_id}'")
                })?;
            let hop_rdir = super::paths::resolve_sibling_run_dir(rdir, hop_run_id, hop_receipt)
                .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?;
            let Some(hrdir) = hop_rdir else {
                continue;
            };
            let same_as_cur = is_same_run_dir(&hrdir, rdir);
            let owned_hdisps;
            let hdisps: &[super::paths::DispatchRecord] = if same_as_cur {
                if let Some(p) = preload_hit {
                    p.dispatches
                } else if let Some(ref d) = loaded_dispatches_for_hops {
                    d.as_slice()
                } else {
                    owned_hdisps = super::paths::load_dispatch_records_with_schema(
                        &hrdir,
                        super::paths::RunSchemaMode::AttemptAwareV2,
                    )
                    .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?;
                    &owned_hdisps
                }
            } else {
                let hop_schema = super::paths::read_run_schema_mode(&hrdir)
                    .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?;
                if hop_schema != super::paths::RunSchemaMode::AttemptAwareV2 {
                    continue;
                }
                owned_hdisps = super::paths::load_dispatch_records_with_schema(&hrdir, hop_schema)
                    .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?;
                &owned_hdisps
            };
            let Some(hrec) = hdisps
                .iter()
                .find(|d| d.task_id == parsed_hop.task_id && d.attempt_seq == Some(parsed_hop.seq))
            else {
                return Err(format!(
                    "VERIFY_ATTEMPT_MISMATCH: provenance {label} attempt '{hop_attempt_id}' not found"
                ));
            };
            if !hrec.state.is_usable_for_reuse_source() {
                return Err(format!(
                    "VERIFY_ATTEMPT_MISMATCH: provenance {label} attempt '{hop_attempt_id}' is not completed (state={}, outcome={})",
                    hrec.state.wire_state(),
                    hrec.state.wire_exit_outcome()
                ));
            }
            if reuse_dest.is_some() {
                let hop_live_fp_check = |has_plan: bool,
                                         fp_opt: Option<&str>|
                 -> Result<(), String> {
                    if !has_plan {
                        return Ok(());
                    }
                    let Some(lfp) = fp_opt else {
                        return Err(format!(
                            "VERIFY_CONTRACT_MISMATCH: provenance {label} task '{}' absent from live plan",
                            parsed_hop.task_id
                        ));
                    };
                    if hrec.dispatch_fingerprint != lfp {
                        return Err(format!(
                            "VERIFY_CONTRACT_MISMATCH: provenance {label} attempt '{hop_attempt_id}' contract invalidated"
                        ));
                    }
                    Ok(())
                };
                if same_as_cur {
                    if let Some(map) = preload_hit.and_then(|p| p.task_fps) {
                        hop_live_fp_check(true, map.get(&parsed_hop.task_id).map(String::as_str))?;
                    } else if let Some(ref map_opt) = loaded_live_fps_for_hops {
                        hop_live_fp_check(
                            map_opt.is_some(),
                            map_opt
                                .as_ref()
                                .and_then(|m| m.get(&parsed_hop.task_id))
                                .map(String::as_str),
                        )?;
                    } else {
                        let hop_fps = super::paths::load_live_plan_task_fps(
                            &hrdir,
                            run_dir_is_research(&hrdir),
                        )
                        .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?;
                        hop_live_fp_check(
                            hop_fps.is_some(),
                            hop_fps
                                .as_ref()
                                .and_then(|m| m.get(&parsed_hop.task_id))
                                .map(String::as_str),
                        )?;
                    }
                } else {
                    let hop_fps =
                        super::paths::load_live_plan_task_fps(&hrdir, run_dir_is_research(&hrdir))
                            .map_err(|e| format!("VERIFY_CORRUPT: {}", e.message))?;
                    hop_live_fp_check(
                        hop_fps.is_some(),
                        hop_fps
                            .as_ref()
                            .and_then(|m| m.get(&parsed_hop.task_id))
                            .map(String::as_str),
                    )?;
                }
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn test_verify_receipt_inner(
    root: &Path,
    receipt_arg: &str,
    ign_paths: &[String],
    expected_cmd_arg: &str,
    req_rel_paths_arg: &str,
    target_commit_sha: &str,
    expected_scope_arg: &str,
    require_reuse_compat: bool,
    allow_ancestor_head: bool,
    wt_maps: Option<&TreeFingerprintMaps>,
    live_head_sha: Option<&str>,
    required_cases: &[RequiredTestCase],
    expected_attempt_arg: &str,
    reuse_dest: Option<ReuseDestCtx<'_>>,
    preload: Option<&RunVerifyPreload<'_>>,
) -> (
    VerifyReceiptResult,
    Option<ParsedVerifyReceipt>,
    Option<ReceiptSummary>,
) {
    let fail_res_with_summary = |code: i32, msg: String, summary: Option<ReceiptSummary>| {
        let state = VerificationState::from_check_failure(
            code,
            &msg,
            summary.as_ref().map(|s| s.status.as_str()),
        );
        (
            VerifyReceiptResult {
                code,
                state,
                message: msg,
                relevant_paths_csv: String::new(),
                unstaged_in_scope: Vec::new(),
                unstaged_manifests: Vec::new(),
            },
            None,
            summary,
        )
    };
    let fail_res = |code: i32, msg: String| fail_res_with_summary(code, msg, None);

    let trim_arg = receipt_arg.trim();
    if trim_arg.is_empty() {
        return fail_res(1, "VERIFY_MISSING: empty receipt path".to_string());
    }
    let Some((full_receipt, disp_path)) =
        resolve_artifact_path(root, trim_arg, ArtifactPurpose::VerifyReceipt)
    else {
        return fail_res(1, "VERIFY_CORRUPT: invalid receipt_path".to_string());
    };
    match std::fs::symlink_metadata(&full_receipt) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return fail_res(1, format!("VERIFY_MISSING: {disp_path}"));
        }
        Err(e) => {
            return fail_res(
                1,
                format!("VERIFY_CORRUPT: cannot inspect {disp_path}: {e}"),
            );
        }
        Ok(_) => {}
    }

    let raw_text = match super::paths::read_nonlink_file_checked(
        &full_receipt,
        &disp_path,
        "VERIFY_CORRUPT",
    ) {
        Ok(s) => s,
        Err(e) => return fail_res(1, e.message),
    };

    let kv = match parse_receipt_kv(&raw_text) {
        Ok(m) => m,
        Err(msg) => return fail_res(1, format!("VERIFY_CORRUPT: {msg}")),
    };

    for req_key in [
        "schema",
        "task_id",
        "scope",
        "head_sha",
        "tree_hash",
        "relevant_paths",
        "exit_code",
        "status",
        "command",
        "log_path",
        "timestamp_utc",
    ] {
        if !kv.get(req_key).is_some_and(|v| !v.is_empty()) {
            return fail_res(1, format!("VERIFY_CORRUPT: missing field '{req_key}'"));
        }
    }

    if kv["schema"] != "b3-verify-v1" {
        return fail_res(
            1,
            format!("VERIFY_CORRUPT: unsupported schema '{}'", kv["schema"]),
        );
    }
    if !is_hex40(&kv["head_sha"]) {
        return fail_res(1, "VERIFY_CORRUPT: invalid head_sha".to_string());
    }
    if !is_hex40(&kv["tree_hash"]) {
        return fail_res(1, "VERIFY_CORRUPT: invalid tree_hash".to_string());
    }
    if !valid_exit_code_str(&kv["exit_code"]) {
        return fail_res(1, "VERIFY_CORRUPT: invalid exit_code".to_string());
    }
    let Some(parsed_status) = ReceiptStatus::parse(&kv["status"]) else {
        return fail_res(
            1,
            format!("VERIFY_CORRUPT: invalid status '{}'", kv["status"]),
        );
    };
    if let Some(fk) = kv.get("failure_kind") {
        if FailureKind::parse(fk).is_none() {
            return fail_res(1, format!("VERIFY_CORRUPT: invalid failure_kind '{fk}'"));
        }
        if parsed_status.is_pass() {
            return fail_res(
                1,
                "VERIFY_CORRUPT: PASS receipt cannot set failure_kind".to_string(),
            );
        }
    }
    if let Some(ur) = kv.get("unproven_reason") {
        if crate::fs::has_control_chars(ur) {
            return fail_res(
                1,
                "VERIFY_CORRUPT: unproven_reason contains control characters".to_string(),
            );
        }
        if kv["status"] == "PASS" {
            return fail_res(
                1,
                "VERIFY_CORRUPT: PASS receipt cannot set unproven_reason".to_string(),
            );
        }
    }
    if let Some(fmt) = kv.get("proven_cases_format") {
        if fmt.trim().is_empty() || crate::fs::has_control_chars(fmt) {
            return fail_res(1, "VERIFY_CORRUPT: invalid proven_cases_format".to_string());
        }
    }
    let parsed_proven_cases: Option<Vec<RequiredTestCase>> =
        match (kv.get("proven_cases"), kv.get("proven_cases_sha256")) {
            (None, None) => {
                if kv.contains_key("proven_cases_format") {
                    return fail_res(
                        1,
                        "VERIFY_CORRUPT: proven_cases_format requires proven_cases".to_string(),
                    );
                }
                None
            }
            (Some(raw_cases), Some(raw_sha)) => {
                if !kv
                    .get("proven_cases_format")
                    .is_some_and(|f| !f.trim().is_empty() && !crate::fs::has_control_chars(f))
                {
                    return fail_res(
                        1,
                        "VERIFY_CORRUPT: proven_cases requires valid proven_cases_format"
                            .to_string(),
                    );
                }
                match parse_and_verify_proven_cases_field(raw_cases, raw_sha) {
                    Ok(v) => Some(v),
                    Err(msg) => return fail_res(1, format!("VERIFY_CORRUPT: {msg}")),
                }
            }
            _ => {
                return fail_res(
                    1,
                    "VERIFY_CORRUPT: proven_cases and proven_cases_sha256 must appear together"
                        .to_string(),
                );
            }
        };
    // Native parser provenance is optional for historical receipts, but if
    // present it must be canonical, attached to actual PASS case proof, and
    // consistent with the fixed Node runner label. Neutral reports choose
    // their own runner label; that label alone is not parser provenance.
    if let Some(raw) = kv.get("proven_cases_parser") {
        let valid = TestResultsFormat::parse(raw).is_some_and(|parser| {
            parser.as_str() == raw
                && parsed_status.is_pass()
                && parsed_proven_cases
                    .as_ref()
                    .is_some_and(|cases| !cases.is_empty())
                && (parser != TestResultsFormat::NodeTestEvents
                    || kv.get("proven_cases_format").map(String::as_str)
                        == Some(TestResultsFormat::NodeTestEvents.as_str()))
        });
        if !valid {
            return fail_res(1, "VERIFY_CORRUPT: invalid proven_cases_parser".to_string());
        }
    }
    if !valid_timestamp_utc(&kv["timestamp_utc"]) {
        return fail_res(1, "VERIFY_CORRUPT: invalid timestamp_utc".to_string());
    }
    if let Some(dur) = kv.get("duration_ms") {
        if dur.is_empty() || !dur.bytes().all(|b| b.is_ascii_digit()) {
            return fail_res(1, "VERIFY_CORRUPT: invalid duration_ms".to_string());
        }
    }
    if let Some(tms) = kv.get("timeout_ms") {
        if tms.is_empty()
            || !tms.bytes().all(|b| b.is_ascii_digit())
            || tms
                .parse::<u64>()
                .map_or(true, |v| v > MAX_VERIFY_TIMEOUT_MS)
        {
            return fail_res(1, "VERIFY_CORRUPT: invalid timeout_ms".to_string());
        }
    }
    if let Some(cmd_sha) = kv.get("command_sha256") {
        if !is_hex64_lower(cmd_sha) {
            return fail_res(1, "VERIFY_CORRUPT: invalid command_sha256".to_string());
        }
    }
    if let Some(env_h) = kv.get("env_hash") {
        if !is_hex64_lower(env_h) {
            return fail_res(1, "VERIFY_CORRUPT: invalid env_hash".to_string());
        }
    }
    if let Some(lsha) = kv.get("log_sha256") {
        if !is_hex64_lower(lsha) {
            return fail_res(1, "VERIFY_CORRUPT: invalid log_sha256".to_string());
        }
        if kv["log_path"] == "none" {
            return fail_res(
                1,
                "VERIFY_CORRUPT: log_path=none cannot set log_sha256".to_string(),
            );
        }
    }

    let mut verified_log_full = None;
    if kv["log_path"] != "none" {
        let lp_slash = kv["log_path"].trim().replace('\\', "/");
        if lp_slash.is_empty()
            || lp_slash == "."
            || lp_slash.starts_with('~')
            || lp_slash.split('/').any(|seg| seg == "..")
        {
            return fail_res(1, "VERIFY_CORRUPT: invalid log_path".to_string());
        }
        let Some((log_full, _)) =
            resolve_artifact_path(root, &lp_slash, ArtifactPurpose::VerifyLog)
        else {
            return fail_res(1, "VERIFY_CORRUPT: invalid log_path".to_string());
        };
        match std::fs::symlink_metadata(&log_full) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return fail_res(1, "VERIFY_CORRUPT: missing log_path".to_string());
            }
            Err(e) => {
                return fail_res(1, format!("VERIFY_CORRUPT: cannot inspect log_path: {e}"));
            }
            Ok(meta) if is_reparse_or_symlink_meta(&meta) || !meta.is_file() => {
                return fail_res(1, "VERIFY_CORRUPT: unsafe log_path".to_string());
            }
            Ok(_) => {}
        }
        verified_log_full = Some((log_full, lp_slash));
    }

    let exit_int = kv["exit_code"].parse::<i32>().unwrap_or(-1);
    let rec_run_id = kv.get("run_id").cloned().unwrap_or_default();
    if !rec_run_id.is_empty() && !super::paths::valid_run_id(&rec_run_id) {
        return fail_res(1, "VERIFY_CORRUPT: invalid run_id".to_string());
    }
    let (rec_attempt_seq, rec_attempt_id) = match (kv.get("attempt_seq"), kv.get("attempt_id")) {
        (None, None) => (None, String::new()),
        (Some(seq_s), Some(aid_s)) => {
            let Some(seq) = super::paths::parse_canonical_attempt_seq(seq_s) else {
                return fail_res(1, "VERIFY_CORRUPT: invalid attempt_seq".to_string());
            };
            let Ok(parsed_aid) = super::paths::DispatchAttemptId::parse(aid_s) else {
                return fail_res(1, "VERIFY_CORRUPT: invalid attempt_id".to_string());
            };
            if parsed_aid.task_id != kv["task_id"] || parsed_aid.seq != seq {
                return fail_res(
                    1,
                    "VERIFY_CORRUPT: conflicting task_id/attempt_seq/attempt_id".to_string(),
                );
            }
            (Some(seq), parsed_aid.as_string())
        }
        _ => {
            return fail_res(
                1,
                "VERIFY_CORRUPT: attempt_seq and attempt_id must appear together".to_string(),
            );
        }
    };
    let rec_fp_version = kv.get("fp_version").cloned().unwrap_or_default();
    if !rec_fp_version.is_empty()
        && rec_fp_version != super::fingerprint::CANONICAL_FINGERPRINT_VERSION
    {
        return fail_res(
            1,
            format!("VERIFY_CORRUPT: unsupported fp_version '{rec_fp_version}'"),
        );
    }
    let rec_plan_fp = kv.get("plan_fingerprint").cloned().unwrap_or_default();
    if !rec_plan_fp.is_empty()
        && !(is_hex64_lower(&rec_plan_fp)
            || (rec_plan_fp.len() == 16
                && rec_plan_fp
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))))
    {
        return fail_res(1, "VERIFY_CORRUPT: invalid plan_fingerprint".to_string());
    }
    let rec_contract_fp = kv.get("contract_fingerprint").cloned().unwrap_or_default();
    if !rec_contract_fp.is_empty() && !is_hex64_lower(&rec_contract_fp) {
        return fail_res(
            1,
            "VERIFY_CORRUPT: invalid contract_fingerprint".to_string(),
        );
    }
    let rec_verifier_kind = kv.get("verifier_kind").cloned().unwrap_or_default();
    if !rec_verifier_kind.is_empty()
        && !matches!(rec_verifier_kind.as_str(), "fresh" | "reused_receipt")
    {
        return fail_res(
            1,
            format!("VERIFY_CORRUPT: invalid verifier_kind '{rec_verifier_kind}'"),
        );
    }
    let rec_reused_from_receipt = kv.get("reused_from_receipt").cloned().unwrap_or_default();
    let rec_reused_from_run_id = kv.get("reused_from_run_id").cloned().unwrap_or_default();
    let rec_reused_from_task_id = kv.get("reused_from_task_id").cloned().unwrap_or_default();
    let rec_reused_from_attempt_id = kv
        .get("reused_from_attempt_id")
        .cloned()
        .unwrap_or_default();
    let rec_origin_receipt = kv.get("origin_receipt").cloned().unwrap_or_default();
    let rec_origin_run_id = kv.get("origin_run_id").cloned().unwrap_or_default();
    let rec_origin_attempt_id = kv.get("origin_attempt_id").cloned().unwrap_or_default();
    let rec_reused_read_paths = kv.get("reused_read_paths").cloned().unwrap_or_default();
    let rec_reused_base_sha = kv.get("reused_base_sha").cloned().unwrap_or_default();
    let has_reuse_meta = !rec_reused_from_receipt.is_empty()
        || !rec_reused_from_run_id.is_empty()
        || !rec_reused_from_task_id.is_empty()
        || !rec_reused_from_attempt_id.is_empty()
        || !rec_origin_receipt.is_empty()
        || !rec_origin_run_id.is_empty()
        || !rec_origin_attempt_id.is_empty()
        || !rec_reused_read_paths.is_empty()
        || !rec_reused_base_sha.is_empty()
        || kv.contains_key("reused_at_utc");
    if rec_verifier_kind == "fresh" && has_reuse_meta {
        return fail_res(
            1,
            "VERIFY_CORRUPT: fresh receipt cannot carry reuse provenance fields".to_string(),
        );
    }
    if rec_reused_base_sha.is_empty() != rec_reused_read_paths.is_empty() {
        return fail_res(
            1,
            "VERIFY_CORRUPT: reused_base_sha and reused_read_paths must appear together"
                .to_string(),
        );
    }
    if !rec_reused_base_sha.is_empty() && !is_hex40(&rec_reused_base_sha) {
        return fail_res(1, "VERIFY_CORRUPT: invalid reused_base_sha".to_string());
    }
    if !rec_reused_read_paths.is_empty() {
        let raw_entries: Vec<&str> = rec_reused_read_paths.split(',').map(str::trim).collect();
        if raw_entries.is_empty() || !raw_entries.iter().all(|p| is_canonical_reused_read_path(p)) {
            return fail_res(1, "VERIFY_CORRUPT: invalid reused_read_paths".to_string());
        }
    }
    for (k, v) in [
        ("reused_from_receipt", &rec_reused_from_receipt),
        ("reused_from_task_id", &rec_reused_from_task_id),
        ("origin_receipt", &rec_origin_receipt),
    ] {
        if crate::fs::has_control_chars(v) {
            return fail_res(1, format!("VERIFY_CORRUPT: invalid {k}"));
        }
    }
    for (k, v) in [
        ("reused_from_run_id", &rec_reused_from_run_id),
        ("origin_run_id", &rec_origin_run_id),
    ] {
        if !v.is_empty() && !super::paths::valid_run_id(v) {
            return fail_res(1, format!("VERIFY_CORRUPT: invalid {k}"));
        }
    }
    for (k, v) in [
        ("reused_from_attempt_id", &rec_reused_from_attempt_id),
        ("origin_attempt_id", &rec_origin_attempt_id),
    ] {
        if !v.is_empty() && super::paths::DispatchAttemptId::parse(v).is_err() {
            return fail_res(1, format!("VERIFY_CORRUPT: invalid {k}"));
        }
    }
    if let Some(reused_at) = kv.get("reused_at_utc") {
        if !valid_timestamp_utc(reused_at) {
            return fail_res(1, "VERIFY_CORRUPT: invalid reused_at_utc".to_string());
        }
    }

    let summary = ReceiptSummary {
        task_id: kv["task_id"].clone(),
        scope: kv["scope"].clone(),
        status: kv["status"].clone(),
        exit_code: exit_int,
        log_path: kv["log_path"].clone(),
        failure_kind: kv.get("failure_kind").cloned().unwrap_or_default(),
        head_sha: kv["head_sha"].clone(),
        run_id: rec_run_id.clone(),
        attempt_seq: rec_attempt_seq,
        attempt_id: rec_attempt_id.clone(),
        contract_fingerprint: rec_contract_fp,
    };
    let fail_sum = |code: i32, msg: String| fail_res_with_summary(code, msg, Some(summary.clone()));

    // F04: Trusted run-level schema check prevents silent legacy downgrade on AttemptAwareV2 runs.
    let receipt_run_schema = match super::paths::run_dir_for_artifact(root, &full_receipt) {
        Some(rdir) => {
            if let Some(p) = preload.filter(|p| is_same_run_dir(&rdir, p.run_dir)) {
                Some((rdir, p.schema_mode))
            } else {
                match super::paths::read_run_schema_mode(&rdir) {
                    Ok(mode) => Some((rdir, mode)),
                    Err(e) => return fail_sum(1, e.message),
                }
            }
        }
        None => None,
    };
    if kv["status"] == "UNPROVEN" {
        let reason = kv
            .get("unproven_reason")
            .map(String::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("required_case_unproven");
        return fail_sum(
            1,
            format!(
                "VERIFY_CASE_UNPROVEN: exit={} status=UNPROVEN reason={reason}",
                kv["exit_code"]
            ),
        );
    }
    if exit_int != 0 || kv["status"] != "PASS" {
        return fail_sum(
            1,
            format!(
                "VERIFY_FAILED_RECEIPT: exit={} status={}",
                kv["exit_code"], kv["status"]
            ),
        );
    }
    if let Some((ref rdir, super::paths::RunSchemaMode::AttemptAwareV2)) = receipt_run_schema {
        if rec_run_id.is_empty() || rec_fp_version.is_empty() || rec_verifier_kind.is_empty() {
            return fail_sum(
                1,
                "VERIFY_ATTEMPT_MISSING: AttemptAwareV2 receipt missing mandatory identity fields (run_id/fp_version/verifier_kind)".to_string(),
            );
        }
        if let Some(expected_rid) = rdir.file_name().and_then(|n| n.to_str()) {
            if !super::paths::run_id_eq(&rec_run_id, expected_rid) {
                return fail_sum(
                    1,
                    format!(
                        "VERIFY_RUN_MISMATCH: receipt run_id={rec_run_id} expected={expected_rid}"
                    ),
                );
            }
        }
    }
    if !expected_attempt_arg.trim().is_empty() {
        let exp = match super::paths::DispatchAttemptId::parse(expected_attempt_arg) {
            Ok(v) => v,
            Err(_) => {
                return fail_sum(
                    1,
                    format!(
                        "VERIFY_CHECK_FAIL: invalid --attempt-id '{}'",
                        expected_attempt_arg.trim()
                    ),
                );
            }
        };
        if rec_attempt_id.is_empty() {
            return fail_sum(
                1,
                format!(
                    "VERIFY_ATTEMPT_MISSING: receipt missing attempt_id (expected={})",
                    exp.as_string()
                ),
            );
        }
        if rec_attempt_id != exp.as_string() {
            return fail_sum(
                1,
                format!(
                    "VERIFY_ATTEMPT_MISMATCH: expected={} got={rec_attempt_id}",
                    exp.as_string()
                ),
            );
        }
    }
    if let Some((ref rdir, super::paths::RunSchemaMode::AttemptAwareV2)) = receipt_run_schema {
        let receipt_leaf = full_receipt
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if let Err(msg) = validate_v2_receipt_attempt_and_provenance(
            root,
            rdir,
            receipt_leaf,
            &kv["task_id"],
            &kv["scope"],
            rec_attempt_seq,
            &rec_attempt_id,
            &summary.contract_fingerprint,
            &rec_verifier_kind,
            &rec_reused_from_receipt,
            &rec_reused_from_run_id,
            &rec_reused_from_task_id,
            &rec_reused_from_attempt_id,
            &rec_origin_receipt,
            &rec_origin_run_id,
            &rec_origin_attempt_id,
            expected_attempt_arg,
            reuse_dest,
            preload,
        ) {
            return fail_sum(1, msg);
        }
    }
    if !required_cases.is_empty() {
        let Some(ref proven) = parsed_proven_cases else {
            let missing: Vec<String> = required_cases
                .iter()
                .map(RequiredTestCase::display_compact)
                .collect();
            return fail_sum(
                1,
                format!(
                    "VERIFY_CASE_UNPROVEN: missing required case proof ({})",
                    missing.join("; ")
                ),
            );
        };
        if let Err(missing) = receipt_proves_all_required_cases(proven, required_cases) {
            return fail_sum(
                1,
                format!(
                    "VERIFY_CASE_UNPROVEN: missing required case proof ({})",
                    missing.join("; ")
                ),
            );
        }
    }

    if let Some((log_full, lp_slash)) = verified_log_full {
        let mut log_file =
            match super::paths::open_nonlink_file_unbounded(&log_full, &lp_slash, "VERIFY_CORRUPT")
            {
                Ok(f) => f,
                Err(e) => return fail_sum(1, e.message),
            };
        if let Some(exp_lsha) = kv.get("log_sha256") {
            let actual_lsha = match crate::fs::sha256_reader_hex(&mut log_file) {
                Ok(h) => h,
                Err(e) => return fail_sum(1, format!("VERIFY_CORRUPT: failed hashing log: {e}")),
            };
            if actual_lsha != *exp_lsha {
                return fail_sum(1, "VERIFY_CORRUPT: log_sha256 mismatch".to_string());
            }
        } else if require_reuse_compat {
            return fail_sum(
                1,
                "VERIFY_MISMATCH: missing log_sha256 for reuse".to_string(),
            );
        }
    }

    let rel_spec = if kv["relevant_paths"] == "ALL" {
        Vec::new()
    } else {
        match valid_receipt_rel_list(&kv["relevant_paths"]) {
            Some(v) => v,
            None => return fail_sum(1, "VERIFY_CORRUPT: invalid relevant_paths".to_string()),
        }
    };

    if !expected_cmd_arg.is_empty() && !expected_cmd_arg.trim().is_empty() {
        if let Some(rec_cmd_sha) = kv.get("command_sha256") {
            if rec_cmd_sha != &command_sha256(expected_cmd_arg) {
                return fail_sum(1, "VERIFY_MISMATCH: command mismatch".to_string());
            }
        } else if require_reuse_compat {
            return fail_sum(
                1,
                "VERIFY_MISMATCH: missing command_sha256 for reuse".to_string(),
            );
        } else if expected_cmd_arg.contains('\n')
            || expected_cmd_arg.contains('\r')
            || kv["command"] != expected_cmd_arg.trim()
        {
            return fail_sum(1, "VERIFY_MISMATCH: command mismatch".to_string());
        }
    }

    let target_trim = target_commit_sha.trim();
    if require_reuse_compat || target_trim.is_empty() {
        let cur_env_hash = compute_verify_env_hash();
        if kv.get("env_hash").map(String::as_str) != Some(cur_env_hash.as_str()) {
            return fail_sum(
                1,
                "VERIFY_MISMATCH: execution environment mismatch".to_string(),
            );
        }
    }

    // R08: Reject stale pre-R08 PASS receipts for multi-command / Jest / discovery / mixed-runner /
    // multiline test commands that lack `verify_gate_policy=r08-v1` (unless structured required-case
    // proof already governs the receipt). Single-command non-Jest receipts remain 100% compatible.
    if parsed_status.is_pass()
        && parsed_proven_cases.is_none()
        && required_cases.is_empty()
        && receipt_command_requires_r08_policy(
            &kv["command"],
            kv.get("command_sha256").map(String::as_str),
            expected_cmd_arg,
        )
        && kv.get("verify_gate_policy").map(String::as_str) != Some(VERIFY_GATE_POLICY_R08)
    {
        return fail_sum(
            1,
            "VERIFY_MISMATCH: pre-R08 receipt lacks multi-command/jest zero-test verification policy; re-run verification".to_string(),
        );
    }

    let rec_is_all = kv["relevant_paths"].trim() == "ALL" || rel_spec.iter().any(|p| p == ".");

    // R2-1: Never allow ignore_dirty_paths to exclude required or proven test case files from
    // tree fingerprinting under either ALL or scoped receipts across verify-check, --reuse-from,
    // precommit, and run-check.
    let mut req_case_files: Vec<String> = Vec::new();
    for c in required_cases {
        if !req_case_files.iter().any(|p| p == &c.file) {
            req_case_files.push(c.file.clone());
        }
    }
    if let Some(ref proven) = parsed_proven_cases {
        for c in proven {
            if !req_case_files.iter().any(|p| p == &c.file) {
                req_case_files.push(c.file.clone());
            }
        }
    }
    if !req_case_files.is_empty() && !ign_paths.is_empty() {
        let excluded = find_ignored_required_case_files(root, &req_case_files, ign_paths);
        if !excluded.is_empty() {
            return fail_sum(
                1,
                format!(
                    "VERIFY_SCOPE_MISMATCH: ignore_dirty_paths excludes required_case file ({})",
                    excluded.join(",")
                ),
            );
        }
    }

    // R1-1: Every required or proven test case file must be covered by the receipt's
    // relevant_paths scope (or ALL) so modifying/skipping/deleting the test file invalidates
    // freshness across verify-check, --reuse-from, precommit, and run-check.
    if !rec_is_all && !req_case_files.is_empty() {
        if let Some(uncovered) =
            validate_receipt_covers_paths(&kv["relevant_paths"], &req_case_files)
        {
            return fail_sum(
                1,
                format!(
                    "VERIFY_SCOPE_MISMATCH: uncovered required_case path ({})",
                    uncovered.join(",")
                ),
            );
        }
    }

    if kv["scope"].trim().eq_ignore_ascii_case("full") && !rec_is_all {
        return fail_sum(
            1,
            "VERIFY_SCOPE_MISMATCH: full scope requires ALL relevant_paths".to_string(),
        );
    }

    if !expected_scope_arg.trim().is_empty() && !scope_satisfies(&kv["scope"], expected_scope_arg) {
        return fail_sum(
            1,
            format!(
                "VERIFY_MISMATCH: scope mismatch (receipt={}, expected={})",
                kv["scope"],
                expected_scope_arg.trim()
            ),
        );
    }

    if expected_scope_arg.trim().eq_ignore_ascii_case("full") && !rec_is_all {
        return fail_sum(1, "VERIFY_SCOPE_MISMATCH: uncovered path (ALL)".to_string());
    }

    let mut req_explicit_cfg = false;
    if !req_rel_paths_arg.trim().is_empty() {
        let req_trim = req_rel_paths_arg.trim();
        if req_trim.eq_ignore_ascii_case("ALL") {
            if !rec_is_all {
                return fail_sum(1, "VERIFY_SCOPE_MISMATCH: uncovered path (ALL)".to_string());
            }
        } else {
            let Some(valid_req) = valid_receipt_rel_list(req_rel_paths_arg) else {
                return fail_sum(1, "VERIFY_CHECK_FAIL: invalid relevant_paths".to_string());
            };
            req_explicit_cfg = relevant_paths_explicitly_include_b3_config(&valid_req);
            if let Some(uncovered) =
                validate_receipt_covers_paths(&kv["relevant_paths"], &valid_req)
            {
                return fail_sum(
                    1,
                    format!(
                        "VERIFY_SCOPE_MISMATCH: uncovered path ({})",
                        uncovered.join(",")
                    ),
                );
            }
        }
    }

    let cur_res = if target_trim.is_empty() {
        if let Some(maps) = wt_maps {
            get_tree_fingerprint_from_maps(root, &rel_spec, ign_paths, maps, true, live_head_sha)
        } else {
            get_tree_fingerprint_with_cfg_tracked(root, &rel_spec, ign_paths, target_trim, true)
        }
    } else {
        get_tree_fingerprint_with_cfg_tracked(root, &rel_spec, ign_paths, target_trim, true)
    };
    let (cur, cfg_tracked) = match cur_res {
        Ok(res) => res,
        Err(e) => return fail_sum(1, e.message),
    };
    let rec_explicit_cfg = relevant_paths_explicitly_include_b3_config(&rel_spec);
    let cfg_ignored_by_opt = !ign_paths.is_empty() && test_path_match(".b3/config.toml", ign_paths);
    if req_explicit_cfg && !rec_explicit_cfg && !cfg_tracked && !cfg_ignored_by_opt {
        return fail_sum(
            1,
            "VERIFY_SCOPE_MISMATCH: uncovered path (.b3/config.toml)".to_string(),
        );
    }

    if cur.head_sha != kv["head_sha"] {
        if !target_trim.is_empty() && !allow_ancestor_head {
            return fail_sum(
                2,
                format!(
                    "VERIFY_STALE: head_sha={} target={}",
                    &kv["head_sha"][..12],
                    &cur.head_sha[..12]
                ),
            );
        }
        match merge_base_is_ancestor(root, &kv["head_sha"], &cur.head_sha, "GIT_ERROR") {
            Ok(true) => {}
            Ok(false) => {
                let msg = if !target_trim.is_empty() {
                    format!(
                        "VERIFY_STALE: head_sha={} target={}",
                        &kv["head_sha"][..12],
                        &cur.head_sha[..12]
                    )
                } else {
                    format!(
                        "VERIFY_STALE: receipt={} current={}",
                        &kv["tree_hash"][..12],
                        &cur.tree_hash[..12]
                    )
                };
                return fail_sum(2, msg);
            }
            Err(e) => return fail_sum(1, e.message),
        }
        // A10a: When HEAD advanced (`kv["head_sha"] -> cur.head_sha`) on the live worktree and
        // any unstaged in-scope path was modified across `kv["head_sha"]..cur.head_sha`, the index
        // and working tree disagree across the new commit (e.g. a committed change dirtily reverted
        // in WT), so the receipt is stale even if WT bytes match the older tree_hash.
        if target_trim.is_empty()
            && (!cur.unstaged_in_scope.is_empty() || !cur.unstaged_manifests.is_empty())
        {
            let no_env: [(&str, &str); 0] = [];
            let mut diff_args: Vec<String> = vec![
                "diff".into(),
                "--no-ext-diff".into(),
                "--no-renames".into(),
                "--ignore-submodules=none".into(),
                "--name-only".into(),
                "-z".into(),
                kv["head_sha"].clone(),
                cur.head_sha.clone(),
                "--".into(),
            ];
            diff_args.extend(cur.unstaged_in_scope.iter().cloned());
            diff_args.extend(cur.unstaged_manifests.iter().cloned());
            match run_git_paths_z(root, &diff_args, GitZMode::Names, "GIT_ERROR", &no_env) {
                Ok(changed) => {
                    if changed.iter().any(|p| !p.is_empty()) {
                        return fail_sum(
                            2,
                            format!(
                                "VERIFY_STALE: index_wt_diverged head_sha={} current={}",
                                &kv["head_sha"][..12],
                                &cur.head_sha[..12]
                            ),
                        );
                    }
                }
                Err(e) => return fail_sum(1, e.message),
            }
        }
    }

    if cur.tree_hash != kv["tree_hash"] {
        return fail_sum(
            2,
            format!(
                "VERIFY_STALE: receipt={} current={}",
                &kv["tree_hash"][..12],
                &cur.tree_hash[..12]
            ),
        );
    }

    // IA-11: Enforce reused read-dependency freshness across standalone verify-check,
    // transitive verify-run --reuse-from, review-ledger, and merge-policy consumers.
    if !rec_reused_read_paths.is_empty() && !rec_reused_base_sha.is_empty() {
        let reused_reads: Vec<String> = rec_reused_read_paths
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        if !reused_reads.is_empty() {
            let case_ins = preload.map(|p| p.case_insensitive).unwrap_or_else(|| {
                cfg!(any(windows, target_os = "macos"))
                    || crate::git::test_repo_case_insensitive(root)
            });
            let owned_scope: &[String] = if rec_is_all { &[] } else { &rel_spec };
            if let Err(e) = check_reused_read_paths_freshness(
                root,
                &cur.head_sha,
                &rec_reused_base_sha,
                &reused_reads,
                owned_scope,
                ign_paths,
                target_trim,
                wt_maps,
                case_ins,
            ) {
                let code = if e.code == 2 { 2 } else { 1 };
                let msg = if code == 2 {
                    format!("VERIFY_STALE: reused_read_paths_changed({})", e.message)
                } else {
                    e.message
                };
                return fail_sum(code, msg);
            }
        }
    }

    let exact_head_match = cur.head_sha == kv["head_sha"];
    let rel_csv = kv["relevant_paths"].clone();
    let msg = format!(
        "VERIFY_VALID: task={} scope={} tree={}",
        kv["task_id"],
        kv["scope"],
        &kv["tree_hash"][..12]
    );
    let state =
        VerificationState::from_valid_verifier_kind(kv.get("verifier_kind").map(String::as_str));
    (
        VerifyReceiptResult {
            code: 0,
            state,
            message: msg,
            relevant_paths_csv: rel_csv,
            unstaged_in_scope: cur.unstaged_in_scope,
            unstaged_manifests: cur.unstaged_manifests,
        },
        Some(ParsedVerifyReceipt {
            full_path: full_receipt,
            disp_path,
            kv,
            exact_head_match,
            cur_head_sha: cur.head_sha,
        }),
        Some(summary),
    )
}

fn normalize_single_line_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_nl = false;
    for ch in s.chars() {
        if ch == '\r' || ch == '\n' {
            if !in_nl {
                out.push(' ');
                in_nl = true;
            }
        } else {
            in_nl = false;
            out.push(ch);
        }
    }
    out.trim().to_string()
}

#[cfg(windows)]
fn base64_encode(bytes: &[u8]) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = if chunk.len() > 1 {
            chunk[1] as usize
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            chunk[2] as usize
        } else {
            0
        };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[(n >> 18) & 0x3F] as char);
        out.push(TBL[(n >> 12) & 0x3F] as char);
        out.push(if chunk.len() > 1 {
            TBL[(n >> 6) & 0x3F] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TBL[n & 0x3F] as char
        } else {
            '='
        });
    }
    out
}

/// Executes `verify_cmd` inside `repo_root` and writes a `b3-verify-v1` receipt.
fn redact_token_prefix(line: &str, prefix: &str, min_tail_len: usize, allow_dot: bool) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(pos) = rest.find(prefix) {
        let before_ok = pos == 0
            || !rest[..pos]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        let after_start = pos + prefix.len();
        let tail_bytes = rest[after_start..]
            .bytes()
            .take_while(|b| {
                b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-' || (allow_dot && *b == b'.')
            })
            .count();
        let jwt_ok = !allow_dot || rest[after_start..after_start + tail_bytes].contains('.');
        if before_ok && tail_bytes >= min_tail_len && jwt_ok {
            out.push_str(&rest[..pos]);
            out.push_str("[REDACTED]");
            rest = &rest[after_start + tail_bytes..];
        } else {
            out.push_str(&rest[..after_start]);
            rest = &rest[after_start..];
        }
    }
    out.push_str(rest);
    out
}

fn redact_auth_scheme(line: &str, scheme_with_space: &str) -> String {
    let lower = line.to_ascii_lowercase();
    let mut out = String::with_capacity(line.len());
    let mut idx = 0;
    while let Some(rel) = lower[idx..].find(scheme_with_space) {
        let pos = idx + rel;
        let tok_start = pos + scheme_with_space.len();
        let mut tok_end = tok_start;
        while tok_end < line.len() {
            let b = line.as_bytes()[tok_end];
            if b.is_ascii_whitespace() || matches!(b, b'"' | b'\'' | b',' | b';' | b')' | b'>') {
                break;
            }
            tok_end += 1;
        }
        if tok_end > tok_start + 5 {
            out.push_str(&line[idx..tok_start]);
            out.push_str("[REDACTED]");
            idx = tok_end;
        } else {
            out.push_str(&line[idx..tok_start]);
            idx = tok_start;
        }
    }
    out.push_str(&line[idx..]);
    out
}

fn redact_url_userinfo(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(scheme_pos) = rest.find("://") {
        let auth_start = scheme_pos + 3;
        let authority_end = rest[auth_start..]
            .find(['/', ' ', '\t', '"', '\'', '>', '<', ')'])
            .map(|i| auth_start + i)
            .unwrap_or(rest.len());
        let authority = &rest[auth_start..authority_end];
        if let Some(at_rel) = authority.rfind('@') {
            if authority[..at_rel].contains(':') {
                out.push_str(&rest[..auth_start]);
                out.push_str("[REDACTED]@");
                out.push_str(&authority[at_rel + 1..]);
                rest = &rest[authority_end..];
                continue;
            }
        }
        out.push_str(&rest[..auth_start]);
        rest = &rest[auth_start..];
    }
    out.push_str(rest);
    out
}

fn redact_secret_kv(line: &str) -> String {
    const KEYS: &[&str] = &[
        "PRIVATE_KEY",
        "CLIENT_SECRET",
        "REFRESH_TOKEN",
        "ACCESS_TOKEN",
        "AUTH_TOKEN",
        "API_KEY",
        "APIKEY",
        "PASSWORD",
        "PASSWD",
        "SECRET",
        "TOKEN",
    ];
    let upper = line.to_ascii_uppercase();
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut cursor = 0;

    while cursor < line.len() {
        let next = KEYS
            .iter()
            .filter_map(|key| upper[cursor..].find(key).map(|rel| (cursor + rel, *key)))
            .min_by_key(|&(pos, key)| (pos, std::cmp::Reverse(key.len())));
        let Some((pos, key)) = next else {
            break;
        };
        let after_key = pos + key.len();
        let mut scan = after_key;
        if scan < bytes.len() && matches!(bytes[scan], b'"' | b'\'') {
            scan += 1;
        }
        while scan < bytes.len() && matches!(bytes[scan], b' ' | b'\t') {
            scan += 1;
        }
        if scan >= bytes.len() || !matches!(bytes[scan], b'=' | b':') {
            out.push_str(&line[cursor..after_key]);
            cursor = after_key;
            continue;
        }
        scan += 1;
        while scan < bytes.len() && matches!(bytes[scan], b' ' | b'\t') {
            scan += 1;
        }
        if scan >= bytes.len() {
            out.push_str(&line[cursor..after_key]);
            cursor = after_key;
            continue;
        }

        if matches!(bytes[scan], b'"' | b'\'') {
            let quote = bytes[scan];
            let val_start = scan + 1;
            let mut val_end = val_start;
            let mut escaped = false;
            let mut found_close = false;
            while val_end < bytes.len() {
                let b = bytes[val_end];
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == quote {
                    found_close = true;
                    break;
                }
                val_end += 1;
            }
            if val_end > val_start {
                out.push_str(&line[cursor..val_start]);
                out.push_str("[REDACTED]");
                let after_val = if found_close { val_end + 1 } else { val_end };
                if found_close {
                    out.push(quote as char);
                }
                cursor = after_val;
            } else {
                let after_val = if found_close { val_end + 1 } else { val_end };
                out.push_str(&line[cursor..after_val]);
                cursor = after_val;
            }
        } else {
            let mut val_end = scan;
            while val_end < bytes.len() {
                let b = bytes[val_end];
                if b.is_ascii_whitespace()
                    || matches!(b, b',' | b';' | b'}' | b']' | b')' | b'&' | b'"' | b'\'')
                {
                    break;
                }
                val_end += 1;
            }
            if val_end > scan {
                out.push_str(&line[cursor..scan]);
                out.push_str("[REDACTED]");
                cursor = val_end;
            } else {
                out.push_str(&line[cursor..scan]);
                cursor = scan;
            }
        }
    }
    out.push_str(&line[cursor..]);
    out
}

fn is_pem_boundary(line: &str, marker: &str) -> bool {
    line.contains(marker) && line.contains("PRIVATE KEY")
}

const REDACT_TOKEN_SPECS: &[(&str, usize, bool)] = &[
    ("github_pat_", 12, false),
    ("ghp_", 12, false),
    ("gho_", 12, false),
    ("ghu_", 12, false),
    ("ghs_", 12, false),
    ("ghr_", 12, false),
    ("sk_live_", 12, false),
    ("sk_test_", 12, false),
    ("rk_live_", 12, false),
    ("sk-", 16, false),
    ("AKIA", 16, false),
    ("ASIA", 16, false),
    ("AIza", 20, false),
    ("xoxb-", 10, false),
    ("xoxp-", 10, false),
    ("xoxa-", 10, false),
    ("xoxr-", 10, false),
    ("eyJ", 20, true),
];

fn redact_sensitive_text(raw: &str) -> String {
    if is_pem_boundary(raw, "-----BEGIN ") {
        return "[REDACTED:PRIVATE_KEY]".to_string();
    }
    let mut s = redact_url_userinfo(raw);
    for &(prefix, min_len, allow_dot) in REDACT_TOKEN_SPECS {
        s = redact_token_prefix(&s, prefix, min_len, allow_dot);
    }
    s = redact_auth_scheme(&s, "bearer ");
    s = redact_auth_scheme(&s, "basic ");
    redact_secret_kv(&s)
}

fn redact_truncated_tail(line: &mut String) {
    let mut start = line.len().saturating_sub(128);
    while start < line.len() && !line.is_char_boundary(start) {
        start += 1;
    }
    let tail = &line[start..];

    let mut cut_at: Option<(usize, &'static str)> = None;
    let mut update_cut = |pos: usize, repl: &'static str| {
        if !cut_at.is_some_and(|(best, _)| pos >= best) {
            cut_at = Some((pos, repl));
        }
    };

    if let Some(rel) = tail.rfind("-----BEGIN") {
        let abs = start + rel;
        if !line[abs..].contains("-----END") {
            update_cut(abs, "[REDACTED:PRIVATE_KEY]");
        }
    }

    for &(prefix, _, allow_dot) in REDACT_TOKEN_SPECS {
        if let Some(rel) = tail.rfind(prefix) {
            let abs = start + rel;
            let before_ok = abs == 0
                || !line[..abs]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            let after_start = abs + prefix.len();
            if before_ok
                && line[after_start..].bytes().all(|b| {
                    b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || (allow_dot && b == b'.')
                })
            {
                update_cut(abs, "[REDACTED]");
            }
        }
    }

    let tail_lower = tail.to_ascii_lowercase();
    for scheme in ["bearer ", "basic "] {
        if let Some(rel) = tail_lower.rfind(scheme) {
            let abs_val = start + rel + scheme.len();
            if abs_val < line.len()
                && !line[abs_val..].bytes().any(|b| {
                    b.is_ascii_whitespace() || matches!(b, b'"' | b'\'' | b',' | b';' | b')' | b'>')
                })
            {
                update_cut(abs_val, "[REDACTED]");
            }
        }
    }

    if let Some(rel) = line.rfind("://") {
        let auth_start = rel + 3;
        let auth = &line[auth_start..];
        if auth.contains(':')
            && !auth
                .chars()
                .any(|c| matches!(c, '@' | '/' | ' ' | '\t' | '"' | '\'' | '>' | '<' | ')'))
        {
            update_cut(auth_start, "[REDACTED]");
        }
    }

    if let Some((pos, repl)) = cut_at {
        line.truncate(pos);
        line.push_str(repl);
    }
}

fn sanitize_and_redact_unbounded(line: &str) -> String {
    let cleaned = strip_unsafe_control_chars(line.trim_end_matches('\r'));
    let mut single = String::with_capacity(cleaned.len());
    for ch in cleaned.chars() {
        if matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
            single.push(' ');
        } else {
            single.push(ch);
        }
    }
    redact_sensitive_text(&single)
}

fn bound_excerpt_line(line: &str, max_bytes: usize) -> (String, usize) {
    if line.len() <= max_bytes {
        return (line.to_string(), 0);
    }
    let max_suffix_len = format!("...[truncated {}B]", line.len()).len();
    if max_bytes <= max_suffix_len {
        let cut = truncate_utf8_bytes(line, max_bytes);
        let omitted = line.len() - cut.len();
        return (cut.to_string(), omitted);
    }
    let avail = max_bytes - max_suffix_len;
    let prefix = truncate_utf8_bytes(line, avail);
    let omitted = line.len() - prefix.len();
    let suffix = format!("...[truncated {omitted}B]");
    (format!("{prefix}{suffix}"), omitted)
}

#[cfg(test)]
fn sanitize_and_redact_line(line: &str) -> String {
    let redacted = sanitize_and_redact_unbounded(line);
    bound_excerpt_line(&redacted, MAX_EXCERPT_LINE_BYTES).0
}

fn compute_pem_line_mask(out_lines: &[String]) -> Vec<bool> {
    let mut mask = vec![false; out_lines.len()];
    let mut in_pem = false;
    for (idx, line) in out_lines.iter().enumerate() {
        if is_pem_boundary(line, "-----BEGIN ") {
            mask[idx] = true;
            if !is_pem_boundary(line, "-----END ") {
                in_pem = true;
            }
        } else if in_pem {
            mask[idx] = true;
            if is_pem_boundary(line, "-----END ") {
                in_pem = false;
            }
        }
    }
    mask
}

fn is_diagnostic_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains("error:")
        || lower.contains("error[")
        || lower.contains("panicked at")
        || lower.contains("assertion")
        || lower.contains("failed")
        || lower.contains("fatal:")
        || lower.contains("exception")
        || lower.contains("traceback")
        || lower.contains("--- fail:")
        || lower.contains("test result: failed")
        || lower.contains("timed out")
        || lower.contains("command not found")
        || lower.contains("is not recognized")
        || lower.contains("commandnotfoundexception")
}

#[cfg(test)]
fn has_tool_unavailable_marker(combined: &str, exit_code: i32) -> bool {
    if exit_code == 0 {
        return false;
    }
    if exit_code == 127 {
        return true;
    }
    line_has_tool_unavailable(&combined.to_ascii_lowercase())
}

fn render_bounded_line(out_lines: &[String], pem_mask: &[bool], idx: usize) -> (String, usize) {
    if pem_mask[idx] {
        ("[REDACTED:PRIVATE_KEY]".to_string(), 0)
    } else {
        let redacted = sanitize_and_redact_unbounded(&out_lines[idx]);
        bound_excerpt_line(&redacted, MAX_EXCERPT_LINE_BYTES)
    }
}

fn format_truncation_marker(
    shown: usize,
    total: usize,
    omitted_bytes: usize,
    log_disp: &str,
) -> String {
    let marker = format!(
        "... [truncated: showing {shown} of {total} lines, {omitted_bytes} B omitted; full log: {log_disp}]"
    );
    if marker.len() <= MAX_EXCERPT_LINE_BYTES {
        marker
    } else {
        bound_excerpt_line(&marker, MAX_EXCERPT_LINE_BYTES).0
    }
}

fn format_compact_failure_excerpt(
    out_lines: &[String],
    max_lines: usize,
    log_disp: &str,
) -> Vec<String> {
    if out_lines.is_empty() || max_lines == 0 {
        return Vec::new();
    }
    let total = out_lines.len();
    let pem_mask = compute_pem_line_mask(out_lines);

    if total <= max_lines {
        let mut rendered = Vec::with_capacity(total);
        let mut total_line_omitted = 0usize;
        let mut joined_bytes = 0usize;
        for idx in 0..total {
            let (line, omitted) = render_bounded_line(out_lines, &pem_mask, idx);
            if idx > 0 {
                joined_bytes += 1;
            }
            joined_bytes += line.len();
            total_line_omitted += omitted;
            rendered.push(line);
        }
        if total_line_omitted == 0 && joined_bytes <= MAX_COMPACT_EXCERPT_BYTES {
            return rendered;
        }
        if total_line_omitted > 0 && joined_bytes <= MAX_COMPACT_EXCERPT_BYTES {
            if rendered.len() < max_lines {
                let marker = format_truncation_marker(total, total, total_line_omitted, log_disp);
                if joined_bytes + 1 + marker.len() <= MAX_COMPACT_EXCERPT_BYTES {
                    rendered.push(marker);
                    return rendered;
                }
            } else if max_lines == 1 {
                return rendered;
            }
        }
    }

    if max_lines == 1 {
        let raw_total: usize =
            out_lines.iter().map(|l| l.len()).sum::<usize>() + total.saturating_sub(1);
        return vec![format_truncation_marker(0, total, raw_total, log_disp)];
    }

    let line_budget = max_lines - 1;
    let raw_marker_max = format!(
        "... [truncated: showing {total} of {total} lines, {} B omitted; full log: {log_disp}]",
        usize::MAX
    )
    .len();
    let marker_reserve = raw_marker_max.min(MAX_EXCERPT_LINE_BYTES);
    let byte_budget = MAX_COMPACT_EXCERPT_BYTES.saturating_sub(marker_reserve);

    let tail_reserve_lines = line_budget.min(10);
    let tail_start = total.saturating_sub(tail_reserve_lines);
    let diag_line_cap = line_budget.saturating_sub(tail_reserve_lines);

    let mut rendered_cache: HashMap<usize, (String, usize)> = HashMap::new();
    let mut tail_indices: Vec<usize> = Vec::new();
    let mut tail_bytes = 0usize;
    let tail_byte_cap = byte_budget / 2;

    for idx in (tail_start..total).rev() {
        if tail_indices.len() >= tail_reserve_lines {
            break;
        }
        let (line, omitted) = render_bounded_line(out_lines, &pem_mask, idx);
        let cost = line.len() + 1;
        if !tail_indices.is_empty() && tail_bytes + cost > tail_byte_cap {
            break;
        }
        if tail_bytes + cost > byte_budget {
            break;
        }
        tail_bytes += cost;
        rendered_cache.insert(idx, (line, omitted));
        tail_indices.push(idx);
    }
    tail_indices.reverse();
    let earliest_tail = tail_indices.first().copied().unwrap_or(tail_start);

    let mut early_set: BTreeSet<usize> = BTreeSet::new();
    let mut early_bytes = 0usize;
    let early_byte_cap = byte_budget.saturating_sub(tail_bytes);

    let try_add_early = |idx: usize,
                         early_set: &mut BTreeSet<usize>,
                         early_bytes: &mut usize,
                         rendered_cache: &mut HashMap<usize, (String, usize)>|
     -> bool {
        if idx >= earliest_tail || early_set.contains(&idx) {
            return true;
        }
        if early_set.len() >= diag_line_cap {
            return false;
        }
        let (line, omitted) = render_bounded_line(out_lines, &pem_mask, idx);
        let cost = line.len() + 1;
        if *early_bytes + cost > early_byte_cap {
            return false;
        }
        *early_bytes += cost;
        rendered_cache.insert(idx, (line, omitted));
        early_set.insert(idx);
        true
    };

    for i in 0..earliest_tail.min(5) {
        if !try_add_early(i, &mut early_set, &mut early_bytes, &mut rendered_cache) {
            break;
        }
    }
    for idx in 0..earliest_tail {
        if early_set.len() >= diag_line_cap {
            break;
        }
        if !pem_mask[idx] && is_diagnostic_line(&out_lines[idx]) {
            let start = idx.saturating_sub(1);
            let end = (idx + 1).min(earliest_tail - 1);
            for j in start..=end {
                let _ = try_add_early(j, &mut early_set, &mut early_bytes, &mut rendered_cache);
            }
        }
    }

    let early_max_plus_one = early_set.iter().next_back().map(|&i| i + 1).unwrap_or(0);
    let min_extra_tail = tail_start.max(early_max_plus_one);
    if earliest_tail > min_extra_tail {
        let mut extra_tail = Vec::new();
        for idx in (min_extra_tail..earliest_tail).rev() {
            if early_set.len() + tail_indices.len() + extra_tail.len() >= line_budget {
                break;
            }
            let (line, omitted) = render_bounded_line(out_lines, &pem_mask, idx);
            let cost = line.len() + 1;
            if early_bytes + tail_bytes + cost > byte_budget {
                break;
            }
            tail_bytes += cost;
            rendered_cache.insert(idx, (line, omitted));
            extra_tail.push(idx);
        }
        if !extra_tail.is_empty() {
            extra_tail.reverse();
            extra_tail.extend(tail_indices);
            tail_indices = extra_tail;
        }
    }

    let early: Vec<usize> = early_set.into_iter().collect();
    let shown = early.len() + tail_indices.len();
    let mut selected_all: HashSet<usize> = HashSet::with_capacity(shown);
    selected_all.extend(early.iter().copied());
    selected_all.extend(tail_indices.iter().copied());

    let mut omitted_bytes = 0usize;
    for (idx, raw_line) in out_lines.iter().enumerate() {
        if selected_all.contains(&idx) {
            if let Some((_, line_omitted)) = rendered_cache.get(&idx) {
                omitted_bytes += *line_omitted;
            }
        } else {
            omitted_bytes += raw_line.len() + usize::from(idx + 1 < total);
        }
    }

    let mut result = Vec::with_capacity(shown + 1);
    for idx in early {
        result.push(rendered_cache.remove(&idx).expect("cached early line").0);
    }
    result.push(format_truncation_marker(
        shown,
        total,
        omitted_bytes,
        log_disp,
    ));
    for idx in tail_indices {
        result.push(rendered_cache.remove(&idx).expect("cached tail line").0);
    }
    result
}

/// Safely reads a compact redacted excerpt of `log_path` via `ArtifactPurpose::VerifyLog`
/// (regular non-symlink file only), bounded to `max_lines`. Oversized logs (> 2 MiB)
/// stream a bounded head+tail sample so actionable excerpts and raw log refs are preserved.
fn redact_oversized_single_line_tail(
    tail_body: &str,
    slice_len: usize,
    seek_mid_file: bool,
) -> String {
    if is_pem_boundary(tail_body, "-----BEGIN ") || is_pem_boundary(tail_body, "-----END ") {
        return "[REDACTED:PRIVATE_KEY]".to_string();
    }
    // Redact a wider trailing window (4 KiB) BEFORE slicing to `slice_len` so any secret
    // prefix/key (Bearer, ghp_, sk_live_, password=, URL userinfo) just before the cut is
    // already replaced with `[REDACTED]`.
    const PRE_REDACT_WINDOW: usize = 4096;
    let mut pre_start = tail_body.len().saturating_sub(PRE_REDACT_WINDOW);
    while pre_start < tail_body.len() && !tail_body.is_char_boundary(pre_start) {
        pre_start += 1;
    }
    let redacted_window = redact_sensitive_text(&tail_body[pre_start..]);
    let mut start = redacted_window.len().saturating_sub(slice_len);
    while start < redacted_window.len() && !redacted_window.is_char_boundary(start) {
        start += 1;
    }
    let mut slice = &redacted_window[start..];
    // If we sliced mid-line (mid-file seek, 4 KiB window, or 480 B slice), advance past
    // the leading partial token so a chopped secret suffix cannot leak.
    if seek_mid_file || pre_start > 0 || start > 0 {
        if let Some(ws) = slice.find(char::is_whitespace) {
            slice = slice[ws..].trim_start();
            if slice.is_empty() {
                return "[REDACTED_TRUNCATED_TOKEN]".to_string();
            }
        } else {
            // Solid unbroken token/blob longer than `slice_len` with no whitespace boundary.
            return "[REDACTED_TRUNCATED_TOKEN]".to_string();
        }
    }
    let mut out = slice.to_string();
    redact_truncated_tail(&mut out);
    out
}

/// Streams `[0 .. end_offset]` in a fixed 64 KiB buffer (constant memory) and returns whether
/// a PEM private-key block is currently open at `end_offset`. Handles arbitrary line lengths
/// via a bounded 256 B rolling window so boundary detection never depends on tail suffixes.
fn scan_pem_state_until(f: &mut std::fs::File, end_offset: u64) -> Option<bool> {
    const CHUNK: usize = 64 * 1024;
    const LINE_CAP: usize = 256;
    const OVERLAP: usize = 128;
    let update_state = |buf: &[u8], in_pem: &mut bool| {
        if buf.is_empty() {
            return;
        }
        let line = String::from_utf8_lossy(buf);
        let begin_pos = line
            .rfind("-----BEGIN ")
            .filter(|&i| line[i..].contains("PRIVATE KEY"));
        let end_pos = line
            .rfind("-----END ")
            .filter(|&i| line[i..].contains("PRIVATE KEY"));
        match (begin_pos, end_pos) {
            (Some(b), Some(e)) => *in_pem = b > e,
            (Some(_), None) => *in_pem = true,
            (None, Some(_)) => *in_pem = false,
            (None, None) => {}
        }
    };
    f.seek(SeekFrom::Start(0)).ok()?;
    let mut in_pem = false;
    let mut remaining = end_offset;
    let mut chunk = vec![0u8; CHUNK];
    let mut line_buf: Vec<u8> = Vec::with_capacity(LINE_CAP);
    while remaining > 0 {
        let to_read = (remaining as usize).min(CHUNK);
        let n = f.read(&mut chunk[..to_read]).ok()?;
        if n == 0 {
            break;
        }
        remaining -= n as u64;
        for &b in &chunk[..n] {
            if b == b'\n' {
                update_state(&line_buf, &mut in_pem);
                line_buf.clear();
            } else {
                line_buf.push(b);
                if line_buf.len() >= LINE_CAP {
                    update_state(&line_buf, &mut in_pem);
                    let keep_from = line_buf.len().saturating_sub(OVERLAP);
                    line_buf.drain(..keep_from);
                }
            }
        }
    }
    update_state(&line_buf, &mut in_pem);
    Some(in_pem)
}

pub(crate) fn read_compact_log_excerpt(
    root: &Path,
    log_path: &str,
    max_lines: usize,
) -> Option<String> {
    let trimmed = log_path.trim();
    if trimmed.is_empty() || trimmed == "none" || max_lines == 0 {
        return None;
    }
    let (log_full, log_disp) = resolve_artifact_path(root, trimmed, ArtifactPurpose::VerifyLog)?;
    let meta = std::fs::symlink_metadata(&log_full).ok()?;
    if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
        return None;
    }
    const MAX_FULL_READ: u64 = 2 * 1024 * 1024;
    const SAMPLE_WINDOW: u64 = 64 * 1024;
    const SINGLE_LINE_SLICE: usize = 480;
    let mut f = std::fs::File::open(&log_full).ok()?;
    let file_len = f.metadata().ok()?.len();
    let out_lines: Vec<String> = if file_len <= MAX_FULL_READ {
        let mut raw_bytes = Vec::with_capacity(file_len as usize);
        (&mut f)
            .take(MAX_FULL_READ)
            .read_to_end(&mut raw_bytes)
            .ok()?;
        let text = String::from_utf8_lossy(&raw_bytes);
        text.lines().map(|l| l.to_string()).collect()
    } else {
        let mut head_buf = Vec::with_capacity(SAMPLE_WINDOW as usize);
        (&mut f)
            .take(SAMPLE_WINDOW)
            .read_to_end(&mut head_buf)
            .ok()?;
        let n_head = head_buf.len();

        let tail_start = file_len.saturating_sub(SAMPLE_WINDOW);
        f.seek(SeekFrom::Start(tail_start)).ok()?;
        let mut tail_buf = Vec::with_capacity(SAMPLE_WINDOW as usize);
        (&mut f)
            .take(SAMPLE_WINDOW)
            .read_to_end(&mut tail_buf)
            .ok()?;

        // Drop incomplete final line in head_buf (cut mid-line at SAMPLE_WINDOW) so truncated
        // secret fragments cannot leak; if head_buf is a single giant line, keep a bounded redacted slice.
        let head_text = String::from_utf8_lossy(&head_buf);
        let mut lines: Vec<String> = if let Some(last_nl) = head_text.rfind('\n') {
            head_text[..last_nl].lines().map(str::to_string).collect()
        } else {
            // F05: Redact a wider leading window (4 KiB) BEFORE truncating to 480 B so URL
            // userinfo credentials and tokens spanning across the 480 B cut are redacted first.
            const PRE_REDACT_WINDOW: usize = 4096;
            let mut pre_end = head_text.len().min(PRE_REDACT_WINDOW);
            while pre_end > 0 && !head_text.is_char_boundary(pre_end) {
                pre_end -= 1;
            }
            let redacted_head = redact_sensitive_text(&head_text[..pre_end]);
            let mut end = redacted_head.len().min(SINGLE_LINE_SLICE);
            while end > 0 && !redacted_head.is_char_boundary(end) {
                end -= 1;
            }
            let mut single = redacted_head[..end].to_string();
            if pre_end < head_text.len() || end < redacted_head.len() {
                redact_truncated_tail(&mut single);
            }
            vec![single]
        };

        // If head_buf ended inside an unclosed PEM block, close it before the middle-omission
        // marker so `format_compact_failure_excerpt`'s `in_pem` state cannot swallow unrelated tail lines.
        let last_head_begin = lines
            .iter()
            .rposition(|l| is_pem_boundary(l, "-----BEGIN "));
        let last_head_end = lines.iter().rposition(|l| is_pem_boundary(l, "-----END "));
        if let Some(b_idx) = last_head_begin {
            if last_head_end.map_or(true, |e_idx| e_idx < b_idx) {
                lines.truncate(b_idx);
                lines.push("[REDACTED_PEM_BLOCK]".to_string());
            }
        }

        let omitted_bytes = tail_start.saturating_sub(n_head as u64);
        lines.push(format!(
            "... [oversized log ({} B): omitted {} middle bytes; full log: {}]",
            file_len, omitted_bytes, log_disp
        ));

        let tail_text = String::from_utf8_lossy(&tail_buf);
        // F04: Strip trailing LF/CRLF before checking for internal newlines so oversized
        // single-line logs ending in LF, CRLF, or no newline all take the single-line tail path.
        let tail_body = tail_text.trim_end_matches(['\r', '\n']);
        let tail_bytes_trimmed = {
            let mut end = tail_buf.len();
            while end > 0 && matches!(tail_buf[end - 1], b'\r' | b'\n') {
                end -= 1;
            }
            &tail_buf[..end]
        };
        let mut tail_lines: Vec<String> = if tail_start > 0 {
            if let Some(first_nl_byte) = tail_bytes_trimmed.iter().position(|&b| b == b'\n') {
                let first_nl = tail_body.find('\n').unwrap_or(0);
                let mut rest: Vec<String> = tail_body[first_nl + 1..]
                    .lines()
                    .map(str::to_string)
                    .collect();
                // F01: Stream-scan PEM state from byte 0 through the end of the skipped partial
                // first line (`tail_start + first_nl_byte + 1`) so redaction is exact regardless
                // of where the 64 KiB tail window lands inside a PEM header or body.
                let in_pem_after_first =
                    scan_pem_state_until(&mut f, tail_start + first_nl_byte as u64 + 1)
                        .unwrap_or(true);
                if in_pem_after_first {
                    if let Some(end_idx) = rest.iter().position(|l| is_pem_boundary(l, "-----END "))
                    {
                        rest.splice(0..=end_idx, ["[REDACTED_PEM_BLOCK]".to_string()]);
                    } else if !rest.is_empty() {
                        rest = vec!["[REDACTED_PEM_BLOCK]".to_string()];
                    }
                }
                rest
            } else if !tail_body.is_empty() {
                if scan_pem_state_until(&mut f, tail_start.saturating_add(128).min(file_len))
                    .unwrap_or(true)
                {
                    vec!["[REDACTED_PEM_BLOCK]".to_string()]
                } else {
                    vec![redact_oversized_single_line_tail(
                        tail_body,
                        SINGLE_LINE_SLICE,
                        true,
                    )]
                }
            } else {
                Vec::new()
            }
        } else {
            tail_body.lines().map(str::to_string).collect()
        };

        // F01/SEC-01: If a PEM private key began in the omitted middle and ends in tail_lines,
        // redact everything from the start of tail_lines through that END marker.
        let first_begin = tail_lines
            .iter()
            .position(|l| is_pem_boundary(l, "-----BEGIN "));
        let first_end = tail_lines
            .iter()
            .position(|l| is_pem_boundary(l, "-----END "));
        if let Some(end_idx) = first_end {
            if first_begin.map_or(true, |b| end_idx < b) {
                tail_lines.splice(0..=end_idx, ["[REDACTED_PEM_BLOCK]".to_string()]);
            }
        }

        lines.extend(tail_lines);
        lines
    };
    if out_lines.is_empty() {
        return Some(String::new());
    }
    let excerpt = format_compact_failure_excerpt(&out_lines, max_lines, &log_disp);
    Some(excerpt.join("\n"))
}

const VERIFY_STREAM_SPILL_BYTES: usize = 16 * 1024;
const VERIFY_EXCERPT_FAST_BYTES: usize = 256 * 1024;
const VERIFY_EXCERPT_FAST_LINES: usize = 2000;
static NEXT_SPOOL_SEQ: AtomicUsize = AtomicUsize::new(1);

fn canonicalize_for_containment(path: &Path) -> String {
    if path.as_os_str().is_empty() {
        return String::new();
    }
    if let Ok(c) = std::fs::canonicalize(path) {
        return exact_worker_root_path(&c.to_string_lossy());
    }
    let mut missing: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = path;
    while !cur.as_os_str().is_empty() {
        if let Ok(base) = std::fs::canonicalize(cur) {
            let mut full = base;
            for part in missing.iter().rev() {
                full.push(part);
            }
            return exact_worker_root_path(&full.to_string_lossy());
        }
        if let Some(name) = cur.file_name() {
            missing.push(name.to_os_string());
        }
        match cur.parent() {
            Some(p) if p != cur => cur = p,
            _ => break,
        }
    }
    exact_worker_root_path(&path.to_string_lossy())
}

fn path_is_same_or_descendant(candidate: &Path, ancestor: &Path, case_ins: bool) -> bool {
    let cand = canonicalize_for_containment(candidate);
    let anc = canonicalize_for_containment(ancestor);
    if cand.is_empty() || anc.is_empty() {
        return false;
    }
    if crate::fs::paths_equal_fs(&cand, &anc, case_ins) {
        return true;
    }
    let (cand_cmp, anc_cmp) = if case_ins {
        (cand.to_ascii_lowercase(), anc.to_ascii_lowercase())
    } else {
        (cand, anc)
    };
    if anc_cmp.ends_with('/') {
        cand_cmp.starts_with(&anc_cmp)
    } else {
        cand_cmp
            .strip_prefix(&anc_cmp)
            .is_some_and(|rest| rest.starts_with('/'))
    }
}

fn is_safe_existing_nonlink_dir(dir: &Path) -> bool {
    matches!(
        std::fs::symlink_metadata(dir),
        Ok(meta) if meta.is_dir() && !is_reparse_or_symlink_meta(&meta)
    )
}

fn create_private_spool_dir(dir: &Path) -> bool {
    if is_reparse_or_symlink(dir) {
        return false;
    }
    if dir.exists() {
        return is_safe_existing_nonlink_dir(dir);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        if std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .is_err()
        {
            return false;
        }
    }
    #[cfg(not(unix))]
    {
        if std::fs::create_dir_all(dir).is_err() {
            return false;
        }
    }
    is_safe_existing_nonlink_dir(dir)
}

fn collect_same_repo_checkout_roots(repo_root: &Path) -> (Option<PathBuf>, Vec<PathBuf>) {
    let top = crate::git::find_git_top_level_pure_fs(repo_root)
        .unwrap_or_else(|| repo_root.to_path_buf());
    let mut roots = vec![repo_root.to_path_buf()];
    if top != repo_root {
        roots.push(top.clone());
    }
    let common_dir = crate::git::resolve_verified_git_common_dir_pure_fs(&top);
    if let Some(ref cd) = common_dir {
        if cd
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(".git"))
        {
            if let Some(primary) = cd.parent().filter(|p| !p.as_os_str().is_empty()) {
                roots.push(primary.to_path_buf());
            }
        }
        let wt_meta_dir = cd.join("worktrees");
        if is_safe_existing_nonlink_dir(&wt_meta_dir) {
            if let Ok(entries) = std::fs::read_dir(&wt_meta_dir) {
                for entry in entries.flatten() {
                    let entry_path = entry.path();
                    if !is_safe_existing_nonlink_dir(&entry_path) {
                        continue;
                    }
                    let gitdir_file = entry_path.join("gitdir");
                    let Ok(meta) = std::fs::symlink_metadata(&gitdir_file) else {
                        continue;
                    };
                    if !meta.is_file() || is_reparse_or_symlink_meta(&meta) || meta.len() > 8192 {
                        continue;
                    }
                    let Ok(raw) = std::fs::read_to_string(&gitdir_file) else {
                        continue;
                    };
                    let trimmed = raw.trim_end_matches(['\r', '\n']);
                    if trimmed.is_empty() {
                        continue;
                    }
                    let gitfile = {
                        let p = PathBuf::from(trimmed);
                        if p.is_absolute() {
                            p
                        } else {
                            entry_path.join(p)
                        }
                    };
                    if gitfile
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case(".git"))
                    {
                        if let Some(wt_root) =
                            gitfile.parent().filter(|p| !p.as_os_str().is_empty())
                        {
                            roots.push(wt_root.to_path_buf());
                        }
                    }
                }
            }
        }
    }
    (common_dir, roots)
}

fn is_inside_same_repo_checkout(
    dir: &Path,
    roots: &[PathBuf],
    common_dir: Option<&Path>,
    case_ins: bool,
) -> bool {
    if roots
        .iter()
        .any(|root| path_is_same_or_descendant(dir, root, case_ins))
    {
        return true;
    }
    if let Some(cd) = common_dir {
        let cand_canon = canonicalize_for_containment(dir);
        let cd_canon = canonicalize_for_containment(cd);
        if !cand_canon.is_empty() && !cd_canon.is_empty() {
            if let Some(cand_top) = crate::git::find_git_top_level_pure_fs(Path::new(&cand_canon)) {
                if let Some(cand_cd) =
                    crate::git::resolve_verified_git_common_dir_pure_fs(&cand_top)
                {
                    let cand_cd_canon = canonicalize_for_containment(&cand_cd);
                    if !cand_cd_canon.is_empty()
                        && crate::fs::paths_equal_fs(&cand_cd_canon, &cd_canon, case_ins)
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn resolve_verify_spool_dir(repo_root: &Path, full_log: &Path) -> Option<PathBuf> {
    let case_ins = cfg!(windows)
        || cfg!(target_os = "macos")
        || crate::git::test_repo_case_insensitive(repo_root);
    let log_parent = full_log.parent().filter(|p| !p.as_os_str().is_empty());
    let (common_dir, checkout_roots) = collect_same_repo_checkout_roots(repo_root);
    let outside_checkouts_and_log = |dir: &Path| {
        !is_inside_same_repo_checkout(dir, &checkout_roots, common_dir.as_deref(), case_ins)
            && !log_parent.is_some_and(|lp| path_is_same_or_descendant(dir, lp, case_ins))
    };

    // 1. OS temp dir (only if safely outside every checkout of this repo and log_parent).
    let env_tmp = std::env::temp_dir();
    if is_safe_existing_nonlink_dir(&env_tmp) && outside_checkouts_and_log(&env_tmp) {
        return Some(env_tmp);
    }

    // 2. Repository state root `.spool` directory.
    if let Ok(state_root) = super::paths::resolve_repo_state_root(repo_root) {
        if !is_reparse_or_symlink(&state_root) {
            let spool = state_root.join(".spool");
            if outside_checkouts_and_log(&spool)
                && create_private_spool_dir(&spool)
                && outside_checkouts_and_log(&spool)
            {
                return Some(spool);
            }
        }
    }

    // 3. OS non-env temp fallbacks.
    #[cfg(target_os = "macos")]
    let os_fallbacks: Vec<PathBuf> = vec![PathBuf::from("/private/tmp"), PathBuf::from("/tmp")];
    #[cfg(all(unix, not(target_os = "macos")))]
    let os_fallbacks: Vec<PathBuf> = vec![PathBuf::from("/tmp")];
    #[cfg(windows)]
    let os_fallbacks: Vec<PathBuf> = {
        let mut v = Vec::new();
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            v.push(PathBuf::from(local).join("Temp"));
        }
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            v.push(
                PathBuf::from(profile)
                    .join("AppData")
                    .join("Local")
                    .join("Temp"),
            );
        }
        if let Some(sysroot) = std::env::var_os("SystemRoot") {
            v.push(PathBuf::from(sysroot).join("Temp"));
        }
        v
    };
    for cand in os_fallbacks {
        if is_safe_existing_nonlink_dir(&cand) && outside_checkouts_and_log(&cand) {
            return Some(cand);
        }
    }

    // 4. Verified `<git-common-dir>/b3/spool` (always ignored by git status/ls-files).
    if let Some(common_dir) = common_dir {
        let b3_dir = common_dir.join("b3");
        let spool = b3_dir.join("spool");
        if !is_reparse_or_symlink(&common_dir)
            && !is_reparse_or_symlink(&b3_dir)
            && !log_parent.is_some_and(|lp| path_is_same_or_descendant(&spool, lp, case_ins))
            && create_private_spool_dir(&spool)
            && path_is_same_or_descendant(&spool, &common_dir, case_ins)
            && !log_parent.is_some_and(|lp| path_is_same_or_descendant(&spool, lp, case_ins))
        {
            return Some(spool);
        }
    }

    None
}

#[cfg_attr(not(windows), allow(dead_code))]
fn resolve_temp_candidate_path(repo_root: &Path, raw: &std::ffi::OsStr) -> PathBuf {
    if let Some(s) = raw.to_str() {
        let bytes = s.as_bytes();
        let is_drive_relative = bytes.len() >= 2
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && !matches!(bytes.get(2), Some(b'\\' | b'/'));
        if is_drive_relative {
            let cand_drive = bytes[0];
            let rest = &s[2..];
            let root_drive = repo_root.to_str().and_then(|rs| {
                let rs = rs.strip_prefix(r"\\?\").unwrap_or(rs);
                let rb = rs.as_bytes();
                if rb.len() >= 2 && rb[0].is_ascii_alphabetic() && rb[1] == b':' {
                    Some(rb[0])
                } else {
                    None
                }
            });
            let same_or_no_drive =
                root_drive.map_or(true, |rd| rd.eq_ignore_ascii_case(&cand_drive));
            if same_or_no_drive {
                return if rest.is_empty() {
                    repo_root.to_path_buf()
                } else {
                    repo_root.join(rest)
                };
            }
            return PathBuf::from(raw);
        }
    }
    let p = Path::new(raw);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        repo_root.join(p)
    }
}

/// Redirects Windows PowerShell `TMP`/`TEMP` away from any checkout of the current repository
/// so transient policy-probe files (e.g. `__PSScriptPolicyTest_*.ps1`) cannot race with
/// `git ls-files` / `git hash-object` snapshots during concurrent verification.
#[cfg_attr(not(windows), allow(dead_code))]
fn resolve_powershell_temp_overrides(
    repo_root: &Path,
    spool_source: &SpillDirSource,
    inherited_tmp: Option<&std::ffi::OsStr>,
    inherited_temp: Option<&std::ffi::OsStr>,
    inherited_userprofile: Option<&std::ffi::OsStr>,
) -> Vec<(&'static str, String)> {
    let mut raw_candidates: Vec<&std::ffi::OsStr> = [inherited_tmp, inherited_temp]
        .into_iter()
        .flatten()
        .filter(|v| !v.is_empty())
        .collect();
    if raw_candidates.is_empty() {
        if let Some(profile) = inherited_userprofile.filter(|v| !v.is_empty()) {
            raw_candidates.push(profile);
        }
    }
    let candidates: Vec<PathBuf> = raw_candidates
        .into_iter()
        .map(|v| resolve_temp_candidate_path(repo_root, v))
        .collect();
    if candidates.is_empty() {
        return Vec::new();
    }
    let case_ins = cfg!(windows)
        || cfg!(target_os = "macos")
        || crate::git::test_repo_case_insensitive(repo_root);
    let (common_dir, checkout_roots) = collect_same_repo_checkout_roots(repo_root);
    let inside_checkout = candidates.iter().any(|dir| {
        is_inside_same_repo_checkout(
            dir.as_path(),
            &checkout_roots,
            common_dir.as_deref(),
            case_ins,
        )
    });
    if !inside_checkout {
        return Vec::new();
    }
    let Some(safe_dir) = spool_source.resolve() else {
        return Vec::new();
    };
    let Some(safe_str) = safe_dir.to_str() else {
        return Vec::new();
    };
    vec![
        ("TMP", safe_str.to_string()),
        ("TEMP", safe_str.to_string()),
    ]
}

#[derive(Clone)]
enum SpillDirSource {
    #[cfg(test)]
    Fixed(Option<PathBuf>),
    Lazy {
        repo_root: PathBuf,
        full_log: PathBuf,
        resolved: Arc<OnceLock<Option<PathBuf>>>,
    },
}

impl SpillDirSource {
    fn resolve(&self) -> Option<&Path> {
        match self {
            #[cfg(test)]
            Self::Fixed(p) => p.as_deref(),
            Self::Lazy {
                repo_root,
                full_log,
                resolved,
            } => resolved
                .get_or_init(|| resolve_verify_spool_dir(repo_root, full_log))
                .as_deref(),
        }
    }
}

struct SpillStream {
    spill_dir: SpillDirSource,
    spill_anchor: PathBuf,
    tag: &'static str,
    ram: Vec<u8>,
    file: Option<BufWriter<std::fs::File>>,
    temp_path: Option<PathBuf>,
}

impl SpillStream {
    #[cfg(test)]
    fn new(spill_anchor: PathBuf, tag: &'static str) -> Self {
        Self::new_in_dir(Some(std::env::temp_dir()), spill_anchor, tag)
    }

    #[cfg(test)]
    fn new_in_dir(spill_dir: Option<PathBuf>, spill_anchor: PathBuf, tag: &'static str) -> Self {
        Self::new_with_source(SpillDirSource::Fixed(spill_dir), spill_anchor, tag)
    }

    fn new_with_source(
        spill_dir: SpillDirSource,
        spill_anchor: PathBuf,
        tag: &'static str,
    ) -> Self {
        Self {
            spill_dir,
            spill_anchor,
            tag,
            ram: Vec::new(),
            file: None,
            temp_path: None,
        }
    }

    fn write_chunk(&mut self, chunk: &[u8]) -> std::io::Result<()> {
        if chunk.is_empty() {
            return Ok(());
        }
        if let Some(writer) = &mut self.file {
            return writer.write_all(chunk);
        }
        if self.ram.len() + chunk.len() <= VERIFY_STREAM_SPILL_BYTES {
            self.ram.extend_from_slice(chunk);
            return Ok(());
        }
        let Some(spill_dir) = self.spill_dir.resolve() else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "no safe spool directory available outside repo checkouts and log directory",
            ));
        };
        if is_reparse_or_symlink(spill_dir) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "spill directory is a symlink or reparse point",
            ));
        }
        let seq = NEXT_SPOOL_SEQ.fetch_add(1, Ordering::Relaxed);
        let name_seed = self
            .spill_anchor
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("verify.log");
        let now_nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let name_hash = &crate::fs::sha256_bytes_hex(
            format!(
                "{name_seed}\0{}\0{}\0{seq}\0{now_nanos}\0{}",
                self.tag,
                std::process::id(),
                crate::fs::next_tmp_suffix()
            )
            .as_bytes(),
        )[..24];
        let tmp_name = format!("b3-spool-{name_hash}.tmp");
        let tmp_path = spill_dir.join(tmp_name);
        let mut opts = std::fs::OpenOptions::new();
        opts.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let f = opts.open(&tmp_path)?;
        // Register temp_path immediately after open so Drop cleans it up even if write_all fails.
        self.temp_path = Some(tmp_path);
        let mut writer = BufWriter::with_capacity(64 * 1024, f);
        if !self.ram.is_empty() {
            writer.write_all(&self.ram)?;
            self.ram.clear();
            self.ram.shrink_to_fit();
        }
        writer.write_all(chunk)?;
        self.file = Some(writer);
        Ok(())
    }

    fn finish_and_into_source(&mut self) -> Result<(Vec<u8>, Option<std::fs::File>), B3Error> {
        if let Some(writer) = self.file.take() {
            let mut f = writer.into_inner().map_err(|e| {
                fail(
                    format!("VERIFY_INFRA_FAIL: flush stream log: {}", e.error()),
                    1,
                )
            })?;
            f.seek(SeekFrom::Start(0))
                .map_err(|e| fail(format!("VERIFY_INFRA_FAIL: rewind stream log: {e}"), 1))?;
            Ok((Vec::new(), Some(f)))
        } else {
            Ok((std::mem::take(&mut self.ram), None))
        }
    }
}

impl Drop for SpillStream {
    fn drop(&mut self) {
        let _ = self.file.take();
        if let Some(p) = self.temp_path.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

fn line_has_tool_unavailable(line_lower: &str) -> bool {
    line_lower.contains(": command not found")
        || line_lower.contains("command not found")
        || line_lower.contains("is not recognized as the name of a cmdlet")
        || line_lower.contains("is not recognized as an internal or external command")
        || line_lower.contains("commandnotfoundexception")
}

const MAX_CAPTURED_LINE_BYTES: usize = 4096;

const MAX_CARGO_RESULT_RECORDS: usize = 4096;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct TestExecutionSummary {
    cargo_summary_lines: u64,
    cargo_passed: u64,
    cargo_failed: u64,
    cargo_ignored: u64,
    cargo_measured: u64,
    cargo_filtered_out: u64,
    cargo_zero_summary_lines: u64,
    cargo_all_ignored_summary_lines: u64,
    cargo_results: Vec<(u64, u64)>,
    cargo_results_overflow: bool,
    cargo_in_finished_group: bool,
    cargo_cur_group_binaries: usize,
    cargo_finished_groups: Vec<usize>,
    node_block_open: bool,
    node_cur_passed: u64,
    node_cur_skipped_or_todo: u64,
    node_passing_blocks: usize,
    node_zero_blocks: usize,
    node_all_ignored_blocks: usize,
    vitest_passing_summaries: usize,
    vitest_zero_summaries: usize,
    vitest_all_ignored_summaries: usize,
    vitest_no_tests_found: bool,
    vitest_explicit_zero_exit: bool,
    jest_passing_summaries: usize,
    jest_zero_summaries: usize,
    jest_all_ignored_summaries: usize,
    jest_no_tests_found: bool,
    jest_explicit_zero_exit: bool,
    js_json_passing_summaries: usize,
    js_json_zero_summaries: usize,
    js_json_all_ignored_summaries: usize,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct DetectedTestRunners {
    cargo_test_invocations: usize,
    node_test_invocations: usize,
    vitest_invocations: usize,
    vitest_json_invocations: usize,
    jest_invocations: usize,
    jest_json_invocations: usize,
    non_exec_test_invocations: usize,
    nested_shell_overflow: bool,
}

impl DetectedTestRunners {
    fn distinct_runner_count(&self) -> usize {
        usize::from(self.cargo_test_invocations > 0)
            + usize::from(self.node_test_invocations > 0)
            + usize::from(self.vitest_invocations > 0)
            + usize::from(self.jest_invocations > 0)
    }

    fn requires_r08_gate_policy(&self) -> bool {
        self.cargo_test_invocations > 1
            || self.node_test_invocations > 1
            || self.vitest_invocations > 1
            || self.jest_invocations > 0
            || self.non_exec_test_invocations > 0
            || self.nested_shell_overflow
            || self.distinct_runner_count() > 1
    }

    fn merge_from(&mut self, other: Self) {
        self.cargo_test_invocations = self
            .cargo_test_invocations
            .saturating_add(other.cargo_test_invocations);
        self.node_test_invocations = self
            .node_test_invocations
            .saturating_add(other.node_test_invocations);
        self.vitest_invocations = self
            .vitest_invocations
            .saturating_add(other.vitest_invocations);
        self.vitest_json_invocations = self
            .vitest_json_invocations
            .saturating_add(other.vitest_json_invocations);
        self.jest_invocations = self.jest_invocations.saturating_add(other.jest_invocations);
        self.jest_json_invocations = self
            .jest_json_invocations
            .saturating_add(other.jest_json_invocations);
        self.non_exec_test_invocations = self
            .non_exec_test_invocations
            .saturating_add(other.non_exec_test_invocations);
        self.nested_shell_overflow |= other.nested_shell_overflow;
    }
}

fn strip_pkg_version_suffix(raw: &str) -> String {
    let leaf = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(raw);
    let base = match leaf.find('@') {
        Some(pos) if pos > 0 => &leaf[..pos],
        _ => leaf,
    };
    base.to_ascii_lowercase()
}

fn command_mentions_test_runner_token(cmd: &str) -> bool {
    cmd.split(|c: char| {
        c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | ')' | '{' | '}' | '"' | '\'')
    })
    .filter(|s| !s.is_empty())
    .any(|tok| {
        let base = strip_pkg_version_suffix(tok);
        matches!(
            base.as_str(),
            "cargo"
                | "cargo.exe"
                | "node"
                | "node.exe"
                | "vitest"
                | "vitest.cmd"
                | "vitest.exe"
                | "jest"
                | "jest.cmd"
                | "jest.exe"
                | "npx"
                | "npx.cmd"
                | "pnpm"
                | "pnpm.cmd"
                | "yarn"
                | "yarn.cmd"
                | "bunx"
                | "bunx.cmd"
                | "bunx.exe"
                | "npm"
                | "npm.cmd"
                | "sh"
                | "bash"
                | "zsh"
                | "dash"
                | "ash"
                | "cmd"
                | "cmd.exe"
                | "pwsh"
                | "pwsh.exe"
                | "powershell"
                | "powershell.exe"
        )
    })
}

fn receipt_command_requires_r08_policy(
    kv_cmd: &str,
    kv_cmd_sha: Option<&str>,
    expected_cmd: &str,
) -> bool {
    if detect_test_runners(kv_cmd).requires_r08_gate_policy() {
        return true;
    }
    if !expected_cmd.is_empty()
        && (detect_test_runners(expected_cmd).requires_r08_gate_policy()
            || ((expected_cmd.contains('\n') || expected_cmd.contains('\r'))
                && command_mentions_test_runner_token(expected_cmd)))
    {
        return true;
    }
    // SEC-R08-1: When `verify_cmd` was multiline (`\n`/`\r`), `kv["command"]` was flattened by
    // `normalize_single_line_ws` so `command_sha256(kv_cmd) != kv["command_sha256"]`. Fail closed
    // whenever a flattened receipt command mentions any test runner / shell wrapper token.
    kv_cmd_sha.is_some_and(|sha| !sha.is_empty() && sha != command_sha256(kv_cmd))
        && command_mentions_test_runner_token(kv_cmd)
}

fn strip_ansi_sgr(raw: &str) -> String {
    if !raw.as_bytes().contains(&0x1b) {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'[' {
            i += 2;
            while i < bytes.len() && !(bytes[i] >= 0x40 && bytes[i] <= 0x7e) {
                i += 1;
            }
            if i < bytes.len() {
                i += 1;
            }
            continue;
        }
        if let Some(ch) = raw[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Strictly parses a standard Rust `libtest` summary line:
/// `test result: ok. P passed; F failed; I ignored; M measured; K filtered out; ...`
fn parse_cargo_test_result_line(line: &str) -> Option<(u64, u64, u64, u64, u64)> {
    let clean = strip_ansi_sgr(line);
    let trimmed = clean.trim();
    let rest = trimmed.strip_prefix("test result: ")?;
    let body = rest
        .strip_prefix("ok.")
        .or_else(|| rest.strip_prefix("FAILED."))?
        .trim();
    let mut passed = None;
    let mut failed = None;
    let mut ignored = None;
    let mut measured = None;
    let mut filtered = None;
    for seg in body.split(';') {
        let s = seg.trim();
        if let Some(n) = s
            .strip_suffix(" passed")
            .and_then(|v| v.trim().parse().ok())
        {
            passed = Some(n);
        } else if let Some(n) = s
            .strip_suffix(" failed")
            .and_then(|v| v.trim().parse().ok())
        {
            failed = Some(n);
        } else if let Some(n) = s
            .strip_suffix(" ignored")
            .and_then(|v| v.trim().parse().ok())
        {
            ignored = Some(n);
        } else if let Some(n) = s
            .strip_suffix(" measured")
            .and_then(|v| v.trim().parse().ok())
        {
            measured = Some(n);
        } else if let Some(n) = s
            .strip_suffix(" filtered out")
            .and_then(|v| v.trim().parse().ok())
        {
            filtered = Some(n);
        }
    }
    Some((passed?, failed?, ignored?, measured?, filtered?))
}

fn extract_json_u64(line: &str, key: &str) -> Option<u64> {
    let pos = line.find(key)?;
    let num_part = line[pos + key.len()..].trim_start();
    let digits: String = num_part
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u64>().ok()
}

fn observe_test_execution_line(summary: &mut TestExecutionSummary, line: &str) {
    if let Some((p, f, ig, m, flt)) = parse_cargo_test_result_line(line) {
        summary.cargo_summary_lines = summary.cargo_summary_lines.saturating_add(1);
        summary.cargo_passed = summary.cargo_passed.saturating_add(p);
        summary.cargo_failed = summary.cargo_failed.saturating_add(f);
        summary.cargo_ignored = summary.cargo_ignored.saturating_add(ig);
        summary.cargo_measured = summary.cargo_measured.saturating_add(m);
        summary.cargo_filtered_out = summary.cargo_filtered_out.saturating_add(flt);
        let active = p.saturating_add(m);
        if active == 0 {
            if ig > 0 {
                summary.cargo_all_ignored_summary_lines =
                    summary.cargo_all_ignored_summary_lines.saturating_add(1);
            } else {
                summary.cargo_zero_summary_lines =
                    summary.cargo_zero_summary_lines.saturating_add(1);
            }
        }
        if summary.cargo_results.len() < MAX_CARGO_RESULT_RECORDS {
            summary.cargo_results.push((active, ig));
        } else {
            summary.cargo_results_overflow = true;
        }
        return;
    }
    let clean = strip_ansi_sgr(line);
    let trimmed = clean.trim();
    // Cargo stderr invocation boundaries: `Finished ... target(s) in ...` followed by
    // `Running ...` / `Doc-tests ...` lines (excluding ``Running ` `` from `cargo run`).
    if trimmed.starts_with("Finished ") && trimmed.contains(" target(s) in ") {
        if summary.cargo_in_finished_group && summary.cargo_cur_group_binaries > 0 {
            if summary.cargo_finished_groups.len() < MAX_CARGO_RESULT_RECORDS {
                summary
                    .cargo_finished_groups
                    .push(summary.cargo_cur_group_binaries);
            } else {
                summary.cargo_results_overflow = true;
            }
        }
        summary.cargo_in_finished_group = true;
        summary.cargo_cur_group_binaries = 0;
        return;
    }
    if (trimmed.starts_with("Running ") && !trimmed.starts_with("Running `"))
        || trimmed.starts_with("Doc-tests ")
    {
        if summary.cargo_in_finished_group {
            summary.cargo_cur_group_binaries = summary.cargo_cur_group_binaries.saturating_add(1);
        }
        return;
    }
    // Node `node --test` TAP (`# ...`) and Node 20+ spec (`ℹ ...`) per-invocation summary blocks.
    if let Some(rest) = trimmed
        .strip_prefix("# ")
        .or_else(|| trimmed.strip_prefix("ℹ "))
    {
        let mut it = rest.split_whitespace();
        if let (Some(label), Some(num_str), None) = (it.next(), it.next(), it.next()) {
            if let Ok(n) = num_str.parse::<u64>() {
                match label {
                    "tests" => {
                        if summary.node_block_open {
                            if summary.node_cur_passed > 0 {
                                summary.node_passing_blocks =
                                    summary.node_passing_blocks.saturating_add(1);
                            } else if summary.node_cur_skipped_or_todo > 0 {
                                summary.node_all_ignored_blocks =
                                    summary.node_all_ignored_blocks.saturating_add(1);
                            } else {
                                summary.node_zero_blocks =
                                    summary.node_zero_blocks.saturating_add(1);
                            }
                        }
                        summary.node_block_open = true;
                        summary.node_cur_passed = 0;
                        summary.node_cur_skipped_or_todo = 0;
                    }
                    "pass" => {
                        summary.node_block_open = true;
                        summary.node_cur_passed = summary.node_cur_passed.saturating_add(n);
                    }
                    "skipped" | "todo" => {
                        summary.node_block_open = true;
                        summary.node_cur_skipped_or_todo =
                            summary.node_cur_skipped_or_todo.saturating_add(n);
                    }
                    _ => {}
                }
            }
        }
        return;
    }
    // Vitest & Jest explicit zero-test banners.
    if trimmed.contains("No test files found") {
        summary.vitest_no_tests_found = true;
        if trimmed.contains("No test files found, exiting with code 0")
            || trimmed == "No test files found"
        {
            summary.vitest_explicit_zero_exit = true;
        }
        return;
    }
    if trimmed.contains("No tests found") {
        summary.jest_no_tests_found = true;
        if trimmed.contains("No tests found, exiting with code 0")
            || trimmed.contains("No tests found related to")
            || trimmed == "No tests found"
        {
            summary.jest_explicit_zero_exit = true;
        }
        return;
    }
    // Jest `--json` and Vitest `--reporter=json` per-invocation summary line.
    if let Some(passed) = extract_json_u64(trimmed, "\"numPassedTests\":") {
        let pending = extract_json_u64(trimmed, "\"numPendingTests\":").unwrap_or(0);
        let todo = extract_json_u64(trimmed, "\"numTodoTests\":").unwrap_or(0);
        if passed > 0 {
            summary.js_json_passing_summaries = summary.js_json_passing_summaries.saturating_add(1);
        } else if pending.saturating_add(todo) > 0 {
            summary.js_json_all_ignored_summaries =
                summary.js_json_all_ignored_summaries.saturating_add(1);
        } else {
            summary.js_json_zero_summaries = summary.js_json_zero_summaries.saturating_add(1);
        }
        return;
    }
    // Jest CLI summary line (`Tests:       2 passed, 2 total` / `Tests:       2 skipped, 2 total` / `Tests:       0 total`).
    if let Some(rest) = trimmed.strip_prefix("Tests:") {
        let mut saw_metric = false;
        let mut line_passed = 0u64;
        let mut line_skipped = 0u64;
        for seg in rest.split(',') {
            let tokens: Vec<&str> = seg.split_whitespace().collect();
            for w in tokens.windows(2) {
                if let Ok(n) = w[0].parse::<u64>() {
                    let lbl = w[1].trim_end_matches([',', ';', '.']);
                    match lbl {
                        "passed" => {
                            saw_metric = true;
                            line_passed = line_passed.saturating_add(n);
                        }
                        "skipped" | "pending" | "todo" => {
                            saw_metric = true;
                            line_skipped = line_skipped.saturating_add(n);
                        }
                        "failed" | "total" => {
                            saw_metric = true;
                        }
                        _ => {}
                    }
                }
            }
        }
        if saw_metric {
            if line_passed > 0 {
                summary.jest_passing_summaries = summary.jest_passing_summaries.saturating_add(1);
            } else if line_skipped > 0 {
                summary.jest_all_ignored_summaries =
                    summary.jest_all_ignored_summaries.saturating_add(1);
            } else {
                summary.jest_zero_summaries = summary.jest_zero_summaries.saturating_add(1);
            }
        }
        return;
    }
    // Vitest CLI summary line (`Tests  2 passed (2)` / `Tests  2 skipped (2)`).
    if let Some(rest) = trimmed.strip_prefix("Tests ") {
        if rest.contains("passed") || rest.contains("skipped") || rest.contains("todo") {
            let mut saw_metric = false;
            let mut line_passed = 0u64;
            let mut line_skipped = 0u64;
            let tokens: Vec<&str> = rest.split_whitespace().collect();
            for w in tokens.windows(2) {
                if let Ok(n) = w[0].parse::<u64>() {
                    if w[1].starts_with("passed") {
                        saw_metric = true;
                        line_passed = line_passed.saturating_add(n);
                    } else if w[1].starts_with("skipped") || w[1].starts_with("todo") {
                        saw_metric = true;
                        line_skipped = line_skipped.saturating_add(n);
                    }
                }
            }
            if saw_metric {
                if line_passed > 0 {
                    summary.vitest_passing_summaries =
                        summary.vitest_passing_summaries.saturating_add(1);
                } else if line_skipped > 0 {
                    summary.vitest_all_ignored_summaries =
                        summary.vitest_all_ignored_summaries.saturating_add(1);
                } else {
                    summary.vitest_zero_summaries = summary.vitest_zero_summaries.saturating_add(1);
                }
            }
        }
    }
}

/// Conservatively classifies which known test runners a verification command invokes across ALL
/// command segments (R03, fixing compound-command masking and wrapper/flag/shell-c bypasses).
fn detect_test_runners(verify_cmd: &str) -> DetectedTestRunners {
    detect_test_runners_depth(verify_cmd, 0)
}

fn detect_test_runners_depth(verify_cmd: &str, depth: u8) -> DetectedTestRunners {
    let mut found = DetectedTestRunners::default();
    if depth > 2 {
        // SEC-R08-2: Fail closed on deeply nested shell wrappers instead of silently ignoring.
        found.nested_shell_overflow = true;
        return found;
    }
    // Split on shell command separators outside quotes.
    let mut segments: Vec<Vec<String>> = Vec::new();
    let mut cur_seg: Vec<String> = Vec::new();
    let mut cur_tok = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let chars: Vec<char> = verify_cmd.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if in_single {
            if ch == '\'' {
                in_single = false;
            } else {
                cur_tok.push(ch);
            }
            i += 1;
            continue;
        }
        if in_double {
            if ch == '"' {
                in_double = false;
            } else if ch == '\\' && i + 1 < chars.len() {
                i += 1;
                cur_tok.push(chars[i]);
            } else {
                cur_tok.push(ch);
            }
            i += 1;
            continue;
        }
        match ch {
            '\'' => {
                in_single = true;
                i += 1;
            }
            '"' => {
                in_double = true;
                i += 1;
            }
            ';' | '\n' | '\r' | '(' | ')' | '{' | '}' => {
                if !cur_tok.is_empty() {
                    cur_seg.push(std::mem::take(&mut cur_tok));
                }
                if !cur_seg.is_empty() {
                    segments.push(std::mem::take(&mut cur_seg));
                }
                i += 1;
            }
            '&' | '|' => {
                if !cur_tok.is_empty() {
                    cur_seg.push(std::mem::take(&mut cur_tok));
                }
                if !cur_seg.is_empty() {
                    segments.push(std::mem::take(&mut cur_seg));
                }
                if i + 1 < chars.len() && chars[i + 1] == ch {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            c if c.is_whitespace() => {
                if !cur_tok.is_empty() {
                    cur_seg.push(std::mem::take(&mut cur_tok));
                }
                i += 1;
            }
            _ => {
                cur_tok.push(ch);
                i += 1;
            }
        }
    }
    if !cur_tok.is_empty() {
        cur_seg.push(cur_tok);
    }
    if !cur_seg.is_empty() {
        segments.push(cur_seg);
    }

    for seg in segments {
        let mut idx = 0;
        while idx < seg.len() {
            let t = &seg[idx];
            if t == "env" {
                idx += 1;
                while idx < seg.len() {
                    let f = seg[idx].as_str();
                    if f == "--" {
                        idx += 1;
                        break;
                    } else if matches!(f, "-i" | "-0" | "--ignore-environment")
                        || (f.starts_with("-u") && f.len() > 2)
                        || (f.starts_with("-C") && f.len() > 2)
                        || f.starts_with("--unset=")
                        || f.starts_with("--chdir=")
                    {
                        idx += 1;
                    } else if matches!(f, "-u" | "--unset" | "-C" | "--chdir") {
                        idx += 2;
                    } else if f.contains('=') && !f.starts_with('-') {
                        idx += 1;
                    } else {
                        break;
                    }
                }
            } else if matches!(
                t.as_str(),
                "exec" | "command" | "if" | "then" | "elif" | "else" | "do" | "!"
            ) {
                idx += 1;
            } else if t == "time" {
                idx += 1;
                if idx < seg.len() && seg[idx] == "-p" {
                    idx += 1;
                }
            } else if t == "timeout" {
                idx += 1;
                while idx < seg.len() && seg[idx].starts_with('-') {
                    if matches!(seg[idx].as_str(), "-k" | "-s" | "--signal" | "--kill-after") {
                        idx += 2;
                    } else {
                        idx += 1;
                    }
                }
                if idx < seg.len() {
                    idx += 1; // skip duration token
                }
            } else if t.contains('=') && !t.starts_with('-') {
                idx += 1;
            } else {
                break;
            }
        }
        if idx >= seg.len() {
            continue;
        }
        let exe_leaf = Path::new(&seg[idx])
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&seg[idx])
            .to_ascii_lowercase();
        let rest = &seg[idx + 1..];
        // R03-2 & SEC-R08-2: unwrap shell command-string wrappers (`sh -c`, `bash -lc`, `bash -ec`,
        // `sh -xc`, `bash -elc`, `cmd /c`, `pwsh -c`, `powershell -Command`).
        if matches!(
            exe_leaf.as_str(),
            "sh" | "bash"
                | "zsh"
                | "dash"
                | "ash"
                | "cmd"
                | "cmd.exe"
                | "pwsh"
                | "pwsh.exe"
                | "powershell"
                | "powershell.exe"
        ) {
            let is_unix_sh = matches!(exe_leaf.as_str(), "sh" | "bash" | "zsh" | "dash" | "ash");
            let is_cmd_exe = matches!(exe_leaf.as_str(), "cmd" | "cmd.exe");
            let mut k = 0;
            while k < rest.len() {
                let fl = rest[k].to_ascii_lowercase();
                let is_cmd_flag = if is_unix_sh {
                    fl == "-c"
                        || (fl.starts_with('-')
                            && !fl.starts_with("--")
                            && fl.len() > 1
                            && fl[1..].bytes().all(|b| b.is_ascii_alphabetic())
                            && fl[1..].contains('c'))
                } else if is_cmd_exe {
                    fl == "/c"
                } else {
                    matches!(fl.as_str(), "-c" | "-command")
                };
                if is_cmd_flag && k + 1 < rest.len() {
                    let inner = rest[k + 1..].join(" ");
                    let sub = detect_test_runners_depth(&inner, depth + 1);
                    found.merge_from(sub);
                    break;
                }
                k += 1;
            }
            continue;
        }
        if exe_leaf == "cargo" || exe_leaf == "cargo.exe" {
            let mut j = 0;
            if j < rest.len() && rest[j].starts_with('+') {
                j += 1;
            }
            while j < rest.len() {
                let flag = rest[j].as_str();
                if matches!(
                    flag,
                    "--offline" | "--locked" | "--frozen" | "--quiet" | "--verbose"
                ) || (flag.starts_with('-')
                    && !flag.starts_with("--")
                    && flag.len() > 1
                    && flag[1..].bytes().all(|b| b == b'q' || b == b'v'))
                {
                    j += 1;
                } else if matches!(
                    flag,
                    "--color" | "--manifest-path" | "--target-dir" | "--config" | "-Z" | "-C"
                ) {
                    j += 2;
                } else if flag.starts_with("--color=")
                    || flag.starts_with("--manifest-path=")
                    || flag.starts_with("--target-dir=")
                    || flag.starts_with("--config=")
                {
                    j += 1;
                } else {
                    break;
                }
            }
            if j < rest.len() && matches!(rest[j].as_str(), "test" | "t") {
                found.cargo_test_invocations = found.cargo_test_invocations.saturating_add(1);
                let sub_args = &rest[j + 1..];
                let (cargo_args, libtest_args) = match sub_args.iter().position(|a| a == "--") {
                    Some(pos) => (&sub_args[..pos], &sub_args[pos + 1..]),
                    None => (sub_args, &[][..]),
                };
                if cargo_args.iter().any(|a| a == "--no-run")
                    || libtest_args.iter().any(|a| a == "--list")
                {
                    found.non_exec_test_invocations =
                        found.non_exec_test_invocations.saturating_add(1);
                }
            }
        } else if exe_leaf == "node" || exe_leaf == "node.exe" {
            let before_dd = match rest.iter().position(|a| a == "--") {
                Some(pos) => &rest[..pos],
                None => rest,
            };
            if before_dd.iter().any(|a| a == "--test")
                && !before_dd
                    .iter()
                    .any(|a| a == "--help" || a == "-h" || a == "--version" || a == "-v")
            {
                found.node_test_invocations = found.node_test_invocations.saturating_add(1);
            }
        } else if matches!(
            exe_leaf.as_str(),
            "vitest"
                | "vitest.cmd"
                | "vitest.exe"
                | "jest"
                | "jest.cmd"
                | "jest.exe"
                | "npx"
                | "npx.cmd"
                | "pnpm"
                | "pnpm.cmd"
                | "yarn"
                | "yarn.cmd"
                | "bunx"
                | "bunx.cmd"
                | "bunx.exe"
                | "npm"
                | "npm.cmd"
        ) {
            let (runner_leaf, runner_args): (String, &[String]) = if matches!(
                exe_leaf.as_str(),
                "vitest" | "vitest.cmd" | "vitest.exe" | "jest" | "jest.cmd" | "jest.exe"
            ) {
                (exe_leaf.clone(), rest)
            } else {
                // Package-runner invocation: skip known wrapper flags, recurse on `npx`/`npm exec`
                // `-c`/`--call`, strip `@version` suffixes, and inspect ONLY the first command token.
                let mut p = 0usize;
                if exe_leaf == "npm" || exe_leaf == "npm.cmd" {
                    // SEC-R08-3: skip leading npm flags (`-s`, `--prefix <dir>`, `--workspace <ws>`)
                    // before matching `exec` / `x`.
                    while p < rest.len() {
                        let f = rest[p].as_str();
                        if matches!(f, "--prefix" | "--workspace" | "-w" | "-C" | "--userconfig") {
                            p += 2;
                        } else if f.starts_with('-') {
                            p += 1;
                        } else {
                            break;
                        }
                    }
                    if p < rest.len() && matches!(rest[p].as_str(), "exec" | "x") {
                        p += 1;
                    } else {
                        continue;
                    }
                }
                let mut call_cmd: Option<String> = None;
                while p < rest.len() {
                    let f = rest[p].as_str();
                    if f == "--" {
                        p += 1;
                        break;
                    } else if matches!(f, "-c" | "--call") && p + 1 < rest.len() {
                        call_cmd = Some(rest[p + 1].clone());
                        p += 2;
                        break;
                    } else if let Some(val) = f.strip_prefix("--call=") {
                        call_cmd = Some(val.to_string());
                        p += 1;
                        break;
                    } else if matches!(
                        f,
                        "-y" | "--yes"
                            | "--no-install"
                            | "--no"
                            | "-q"
                            | "--quiet"
                            | "-s"
                            | "--silent"
                            | "exec"
                            | "dlx"
                    ) || f.starts_with("--filter=")
                        || f.starts_with("--dir=")
                        || f.starts_with("--cwd=")
                        || f.starts_with("--package=")
                        || f.starts_with("--prefix=")
                        || f.starts_with("--workspace=")
                    {
                        p += 1;
                    } else if matches!(
                        f,
                        "--filter"
                            | "-C"
                            | "--dir"
                            | "--cwd"
                            | "-p"
                            | "--package"
                            | "--prefix"
                            | "--workspace"
                            | "-w"
                    ) {
                        p += 2;
                    } else if f.starts_with('-') {
                        p += 1;
                    } else {
                        break;
                    }
                }
                if let Some(inner) = call_cmd {
                    let sub = detect_test_runners_depth(&inner, depth + 1);
                    found.merge_from(sub);
                    continue;
                }
                if p >= rest.len() {
                    continue;
                }
                (strip_pkg_version_suffix(&rest[p]), &rest[p + 1..])
            };

            let before_dd = match runner_args.iter().position(|a| a == "--") {
                Some(pos) => &runner_args[..pos],
                None => runner_args,
            };
            let is_help_or_ver = before_dd
                .iter()
                .any(|a| a == "--help" || a == "-h" || a == "--version" || a == "-v");
            if is_help_or_ver {
                continue;
            }
            if matches!(runner_leaf.as_str(), "vitest" | "vitest.cmd" | "vitest.exe") {
                found.vitest_invocations = found.vitest_invocations.saturating_add(1);
                let mut has_json_rep = false;
                let mut has_text_rep = false;
                let mut r_idx = 0usize;
                while r_idx < before_dd.len() {
                    let a = before_dd[r_idx].as_str();
                    if let Some(val) = a.strip_prefix("--reporter=") {
                        if val.eq_ignore_ascii_case("json") {
                            has_json_rep = true;
                        } else {
                            has_text_rep = true;
                        }
                    } else if a == "--reporter" && r_idx + 1 < before_dd.len() {
                        if before_dd[r_idx + 1].eq_ignore_ascii_case("json") {
                            has_json_rep = true;
                        } else {
                            has_text_rep = true;
                        }
                        r_idx += 1;
                    }
                    r_idx += 1;
                }
                if has_json_rep && !has_text_rep {
                    found.vitest_json_invocations = found.vitest_json_invocations.saturating_add(1);
                }
                if before_dd
                    .iter()
                    .find(|a| !a.starts_with('-'))
                    .is_some_and(|a| a == "list")
                {
                    found.non_exec_test_invocations =
                        found.non_exec_test_invocations.saturating_add(1);
                }
            } else if matches!(runner_leaf.as_str(), "jest" | "jest.cmd" | "jest.exe") {
                found.jest_invocations = found.jest_invocations.saturating_add(1);
                if before_dd.iter().any(|a| a == "--json") {
                    found.jest_json_invocations = found.jest_json_invocations.saturating_add(1);
                }
                if before_dd
                    .iter()
                    .any(|a| matches!(a.as_str(), "--listTests" | "--list-tests" | "--showConfig"))
                {
                    found.non_exec_test_invocations =
                        found.non_exec_test_invocations.saturating_add(1);
                }
            }
        }
    }
    found
}

/// Fail-closed check rejecting zero-executed / all-ignored / multi-command-masked test-runner
/// passes (R03 + R08). Preserves single-invocation multi-binary Cargo runs and non-test commands.
fn check_zero_test_execution(
    verify_cmd: &str,
    exec: &TestExecutionSummary,
) -> Option<&'static str> {
    let runners = detect_test_runners(verify_cmd);
    if runners.non_exec_test_invocations > 0 || runners.nested_shell_overflow {
        return Some("no_test_results_observed");
    }

    // 1. Cargo (single invocation preserves multi-binary aggregate; multi-invocation enforces
    //    per-invocation proof via Finished/Running groups with fail-closed fallback).
    if runners.cargo_test_invocations <= 1 {
        if exec.cargo_summary_lines > 0 {
            if exec.cargo_passed == 0 && exec.cargo_measured == 0 {
                return Some(if exec.cargo_ignored > 0 {
                    "all_tests_ignored"
                } else {
                    "zero_tests_executed"
                });
            }
        } else if runners.cargo_test_invocations == 1 {
            return Some("no_test_results_observed");
        }
    } else {
        if exec.cargo_summary_lines < runners.cargo_test_invocations as u64 {
            return Some("no_test_results_observed");
        }
        let mut groups = exec.cargo_finished_groups.clone();
        if exec.cargo_in_finished_group && exec.cargo_cur_group_binaries > 0 {
            groups.push(exec.cargo_cur_group_binaries);
        }
        let exact_bijection = !exec.cargo_results_overflow
            && groups.len() == runners.cargo_test_invocations
            && groups.iter().sum::<usize>() == exec.cargo_results.len();
        if exact_bijection {
            let mut offset = 0usize;
            for count in groups {
                let slice = &exec.cargo_results[offset..offset + count];
                offset += count;
                let grp_active: u64 = slice.iter().map(|(a, _)| *a).sum();
                let grp_ignored: u64 = slice.iter().map(|(_, ig)| *ig).sum();
                if grp_active == 0 {
                    return Some(if grp_ignored > 0 {
                        "all_tests_ignored"
                    } else {
                        "zero_tests_executed"
                    });
                }
            }
        } else {
            // Fail-closed when stderr invocation boundaries are unavailable (e.g. `-q`):
            // every observed `test result:` line must execute >0 tests.
            if exec.cargo_zero_summary_lines > 0 {
                return Some("zero_tests_executed");
            }
            if exec.cargo_all_ignored_summary_lines > 0 {
                return Some("all_tests_ignored");
            }
        }
    }

    // 2. Node `--test` (per-invocation summary block accounting).
    let (node_passing, node_zero, node_all_ignored) = {
        let mut p = exec.node_passing_blocks;
        let mut z = exec.node_zero_blocks;
        let mut ig = exec.node_all_ignored_blocks;
        if exec.node_block_open {
            if exec.node_cur_passed > 0 {
                p = p.saturating_add(1);
            } else if exec.node_cur_skipped_or_todo > 0 {
                ig = ig.saturating_add(1);
            } else {
                z = z.saturating_add(1);
            }
        }
        (p, z, ig)
    };
    let node_total_blocks = node_passing + node_zero + node_all_ignored;
    if node_zero > 0 {
        return Some("zero_tests_executed");
    }
    if node_all_ignored > 0 {
        return Some("all_tests_ignored");
    }
    if node_passing < runners.node_test_invocations {
        return Some("no_test_results_observed");
    }

    // 3. Vitest & Jest (per-invocation CLI + JSON summary + explicit zero-exit accounting).
    if runners.vitest_invocations > 0 && exec.vitest_explicit_zero_exit {
        return Some("zero_tests_executed");
    }
    if runners.jest_invocations > 0 && exec.jest_explicit_zero_exit {
        return Some("zero_tests_executed");
    }
    if exec.vitest_zero_summaries > 0 || exec.jest_zero_summaries > 0 {
        return Some("zero_tests_executed");
    }
    if exec.vitest_all_ignored_summaries > 0 || exec.jest_all_ignored_summaries > 0 {
        return Some("all_tests_ignored");
    }
    if runners.vitest_invocations > 0
        || runners.jest_invocations > 0
        || (exec.cargo_summary_lines == 0 && node_total_blocks == 0)
    {
        if exec.js_json_zero_summaries > 0 {
            return Some("zero_tests_executed");
        }
        if exec.js_json_all_ignored_summaries > 0 {
            return Some("all_tests_ignored");
        }
    }
    // SEC-R08-4 & F-R08-2: Attribute JSON vs CLI summaries strictly per runner invocation mode so
    // a single `--json` run emitting both CLI + JSON cannot double-count or cover another runner.
    let vitest_cli_needed = runners
        .vitest_invocations
        .saturating_sub(runners.vitest_json_invocations);
    let jest_cli_needed = runners
        .jest_invocations
        .saturating_sub(runners.jest_json_invocations);
    let total_json_needed = runners
        .vitest_json_invocations
        .saturating_add(runners.jest_json_invocations);
    if exec.js_json_passing_summaries < total_json_needed {
        if (runners.vitest_json_invocations > 0 && exec.vitest_no_tests_found)
            || (runners.jest_json_invocations > 0 && exec.jest_no_tests_found)
        {
            return Some("zero_tests_executed");
        }
        return Some("no_test_results_observed");
    }
    if exec.vitest_passing_summaries < vitest_cli_needed {
        return Some(if exec.vitest_no_tests_found {
            "zero_tests_executed"
        } else {
            "no_test_results_observed"
        });
    }
    if jest_cli_needed > 0 {
        // Real `jest --json` emits both a CLI stderr summary and a JSON stdout summary, so when
        // mixing `--json` and non-JSON Jest invocations, require CLI summaries for every Jest
        // invocation rather than letting `--json`'s stderr line cover the non-JSON invocation.
        let required_jest_cli = if runners.jest_json_invocations > 0 {
            runners.jest_invocations
        } else {
            jest_cli_needed
        };
        if exec.jest_passing_summaries < required_jest_cli {
            return Some(if exec.jest_no_tests_found {
                "zero_tests_executed"
            } else {
                "no_test_results_observed"
            });
        }
    }
    // Undetected wrapper fallback (e.g. `npm test` or simulated output with no detected runner).
    if runners.vitest_invocations == 0
        && runners.jest_invocations == 0
        && (exec.vitest_no_tests_found || exec.jest_no_tests_found)
        && exec.cargo_passed == 0
        && exec.cargo_measured == 0
        && node_passing == 0
        && exec.vitest_passing_summaries == 0
        && exec.jest_passing_summaries == 0
        && exec.js_json_passing_summaries == 0
    {
        return Some("zero_tests_executed");
    }
    None
}

struct CapturedStreamSummary {
    raw_bytes: usize,
    total_lines: usize,
    tool_unavailable: bool,
    test_exec: TestExecutionSummary,
    small_lines: Option<Vec<String>>,
    large_head: Vec<(bool, bool, String)>,
    large_diags: Vec<(usize, bool, String)>,
    large_tail: VecDeque<(usize, bool, bool, String)>,
}

fn stream_normalized_crlf_to_lf<W: Write>(
    out_buf: &[u8],
    out_file: &mut Option<std::fs::File>,
    err_buf: &[u8],
    err_file: &mut Option<std::fs::File>,
    writer: &mut W,
) -> std::io::Result<()> {
    fn copy_normalized<R: Read, W: Write>(
        reader: R,
        writer: &mut W,
        pending_cr: &mut bool,
        any_written: &mut bool,
        last_was_nl: &mut bool,
    ) -> std::io::Result<bool> {
        let mut br = BufReader::with_capacity(64 * 1024, reader);
        let mut saw_any = false;
        loop {
            let avail = br.fill_buf()?;
            if avail.is_empty() {
                break;
            }
            saw_any = true;
            let len = avail.len();
            let mut seg_start = 0usize;
            for (idx, &b) in avail.iter().enumerate() {
                if *pending_cr {
                    *pending_cr = false;
                    if b == b'\n' {
                        *any_written = true;
                        *last_was_nl = true;
                        continue;
                    }
                    writer.write_all(b"\r")?;
                    *any_written = true;
                    *last_was_nl = false;
                }
                if b == b'\r' {
                    if idx > seg_start {
                        writer.write_all(&avail[seg_start..idx])?;
                        *any_written = true;
                        *last_was_nl = avail[idx - 1] == b'\n';
                    }
                    *pending_cr = true;
                    seg_start = idx + 1;
                } else {
                    *last_was_nl = b == b'\n';
                }
            }
            if seg_start < len {
                writer.write_all(&avail[seg_start..])?;
                *any_written = true;
            }
            br.consume(len);
        }
        Ok(saw_any)
    }

    let mut pending_cr = false;
    let mut any_written = false;
    let mut last_was_nl = true;
    let out_nonempty = match out_file {
        Some(f) => {
            f.seek(SeekFrom::Start(0))?;
            copy_normalized(
                f,
                writer,
                &mut pending_cr,
                &mut any_written,
                &mut last_was_nl,
            )?
        }
        None => copy_normalized(
            std::io::Cursor::new(out_buf),
            writer,
            &mut pending_cr,
            &mut any_written,
            &mut last_was_nl,
        )?,
    };
    let err_nonempty = !err_buf.is_empty()
        || err_file
            .as_ref()
            .and_then(|f| f.metadata().ok())
            .is_some_and(|m| m.len() > 0);
    if out_nonempty && err_nonempty {
        pending_cr = false;
        if !last_was_nl {
            writer.write_all(b"\n")?;
            last_was_nl = true;
        }
    }
    match err_file {
        Some(f) => {
            f.seek(SeekFrom::Start(0))?;
            copy_normalized(
                f,
                writer,
                &mut pending_cr,
                &mut any_written,
                &mut last_was_nl,
            )?;
        }
        None => {
            copy_normalized(
                std::io::Cursor::new(err_buf),
                writer,
                &mut pending_cr,
                &mut any_written,
                &mut last_was_nl,
            )?;
        }
    }
    if any_written && !last_was_nl {
        writer.write_all(b"\n")?;
    }
    Ok(())
}

struct BoundedLineFlags {
    raw_len: usize,
    truncated: bool,
    excess_tool_unavail: bool,
    excess_diag: bool,
    excess_pem_begin: bool,
    excess_pem_state: Option<bool>,
}

fn scan_bounded_stream_lines<F>(
    out_buf: &[u8],
    out_file: &mut Option<std::fs::File>,
    err_buf: &[u8],
    err_file: &mut Option<std::fs::File>,
    mut on_line: F,
) -> std::io::Result<()>
where
    F: FnMut(&str, BoundedLineFlags) -> std::io::Result<()>,
{
    struct LineAcc {
        prefix: Vec<u8>,
        raw_len: usize,
        excess_win: String,
        excess_lower: String,
        excess_seeded: bool,
        excess_tool_unavail: bool,
        excess_diag: bool,
        excess_pem_begin: bool,
        excess_pem_state: Option<bool>,
    }

    impl LineAcc {
        fn new() -> Self {
            Self {
                prefix: Vec::with_capacity(256),
                raw_len: 0,
                excess_win: String::new(),
                excess_lower: String::new(),
                excess_seeded: false,
                excess_tool_unavail: false,
                excess_diag: false,
                excess_pem_begin: false,
                excess_pem_state: None,
            }
        }

        fn push_slice(&mut self, slice: &[u8]) {
            if slice.is_empty() {
                return;
            }
            self.raw_len = self.raw_len.saturating_add(slice.len());
            if self.prefix.len() < MAX_CAPTURED_LINE_BYTES {
                let take = (MAX_CAPTURED_LINE_BYTES - self.prefix.len()).min(slice.len());
                self.prefix.extend_from_slice(&slice[..take]);
                if take < slice.len() {
                    self.scan_excess(&slice[take..]);
                }
            } else {
                self.scan_excess(slice);
            }
        }

        fn scan_excess(&mut self, slice: &[u8]) {
            const OVERLAP: usize = 64;
            if !self.excess_seeded {
                self.excess_seeded = true;
                let prefix_txt = String::from_utf8_lossy(&self.prefix);
                let mut tail_start = prefix_txt.len().saturating_sub(OVERLAP);
                while tail_start < prefix_txt.len() && !prefix_txt.is_char_boundary(tail_start) {
                    tail_start += 1;
                }
                self.excess_win.push_str(&prefix_txt[tail_start..]);
            }
            for chunk in slice.chunks(4096) {
                if self.excess_win.len() > OVERLAP {
                    let mut start = self.excess_win.len() - OVERLAP;
                    while start < self.excess_win.len() && !self.excess_win.is_char_boundary(start)
                    {
                        start += 1;
                    }
                    self.excess_win.drain(..start);
                }
                self.excess_win.push_str(&String::from_utf8_lossy(chunk));
                let win_begin = is_pem_boundary(&self.excess_win, "-----BEGIN ");
                let win_end = is_pem_boundary(&self.excess_win, "-----END ");
                if win_begin {
                    self.excess_pem_begin = true;
                }
                if win_begin || win_end {
                    self.excess_pem_state = Some(
                        match (
                            win_begin
                                .then(|| self.excess_win.rfind("-----BEGIN "))
                                .flatten(),
                            win_end
                                .then(|| self.excess_win.rfind("-----END "))
                                .flatten(),
                        ) {
                            (Some(b), Some(e)) => b > e,
                            (Some(_), None) => true,
                            (None, Some(_)) => false,
                            (None, None) => unreachable!(),
                        },
                    );
                }
                if !self.excess_diag && is_diagnostic_line(&self.excess_win) {
                    self.excess_diag = true;
                }
                if !self.excess_tool_unavail {
                    self.excess_lower.clear();
                    self.excess_lower
                        .extend(self.excess_win.chars().map(|c| c.to_ascii_lowercase()));
                    if line_has_tool_unavailable(&self.excess_lower) {
                        self.excess_tool_unavail = true;
                    }
                }
            }
        }

        fn flush<G: FnMut(&str, BoundedLineFlags) -> std::io::Result<()>>(
            &mut self,
            on_line: &mut G,
        ) -> std::io::Result<()> {
            let mut trimmed_raw_len = self.raw_len;
            if self.raw_len <= self.prefix.len() && self.prefix.ends_with(b"\r") {
                self.prefix.pop();
                trimmed_raw_len = trimmed_raw_len.saturating_sub(1);
            }
            let txt = String::from_utf8_lossy(&self.prefix);
            let flags = BoundedLineFlags {
                raw_len: trimmed_raw_len,
                truncated: trimmed_raw_len > self.prefix.len(),
                excess_tool_unavail: self.excess_tool_unavail,
                excess_diag: self.excess_diag,
                excess_pem_begin: self.excess_pem_begin,
                excess_pem_state: self.excess_pem_state,
            };
            let res = on_line(txt.as_ref(), flags);
            self.prefix.clear();
            self.raw_len = 0;
            self.excess_win.clear();
            self.excess_lower.clear();
            self.excess_seeded = false;
            self.excess_tool_unavail = false;
            self.excess_diag = false;
            self.excess_pem_begin = false;
            self.excess_pem_state = None;
            res
        }
    }

    fn feed_reader<R: Read, G: FnMut(&str, BoundedLineFlags) -> std::io::Result<()>>(
        r: R,
        acc: &mut LineAcc,
        on_line: &mut G,
    ) -> std::io::Result<()> {
        let mut br = BufReader::with_capacity(64 * 1024, r);
        loop {
            let avail = br.fill_buf()?;
            if avail.is_empty() {
                break;
            }
            let len = avail.len();
            let mut start = 0usize;
            for (idx, &b) in avail.iter().enumerate() {
                if b == b'\n' {
                    acc.push_slice(&avail[start..idx]);
                    acc.flush(on_line)?;
                    start = idx + 1;
                }
            }
            if start < len {
                acc.push_slice(&avail[start..]);
            }
            br.consume(len);
        }
        Ok(())
    }

    let mut acc = LineAcc::new();
    match out_file {
        Some(f) => {
            f.seek(SeekFrom::Start(0))?;
            feed_reader(f, &mut acc, &mut on_line)?;
        }
        None => {
            feed_reader(std::io::Cursor::new(out_buf), &mut acc, &mut on_line)?;
        }
    }
    let err_nonempty = !err_buf.is_empty()
        || err_file
            .as_ref()
            .and_then(|f| f.metadata().ok())
            .is_some_and(|m| m.len() > 0);
    if acc.raw_len > 0 && err_nonempty {
        acc.flush(&mut on_line)?;
    }
    match err_file {
        Some(f) => {
            f.seek(SeekFrom::Start(0))?;
            feed_reader(f, &mut acc, &mut on_line)?;
        }
        None => {
            feed_reader(std::io::Cursor::new(err_buf), &mut acc, &mut on_line)?;
        }
    }
    if acc.raw_len > 0 {
        acc.flush(&mut on_line)?;
    }
    Ok(())
}

fn summarize_captured_streams(
    out_buf: &[u8],
    out_file: &mut Option<std::fs::File>,
    err_buf: &[u8],
    err_file: &mut Option<std::fs::File>,
    cmd_exit: i32,
    timed_out: bool,
) -> Result<CapturedStreamSummary, B3Error> {
    let mut small: Option<Vec<String>> = Some(Vec::new());
    let mut head: Vec<(bool, bool, String)> = Vec::with_capacity(5);
    let mut diags: Vec<(usize, bool, String)> = Vec::new();
    let mut tail: VecDeque<(usize, bool, bool, String)> = VecDeque::with_capacity(11);
    let mut diag_bytes = 0usize;
    let mut raw_bytes = 0usize;
    let mut total_lines = 0usize;
    let mut in_pem = false;
    let mut tool_unavailable = !timed_out && cmd_exit == 127;
    let mut test_exec = TestExecutionSummary::default();
    let collect_test_exec = !timed_out && cmd_exit == 0;

    let check_marker = !timed_out && cmd_exit != 0 && cmd_exit != 127;
    scan_bounded_stream_lines(out_buf, out_file, err_buf, err_file, |line, flags| {
        if total_lines > 0 {
            raw_bytes += 1;
        }
        raw_bytes += flags.raw_len;

        let prefix_begin = is_pem_boundary(line, "-----BEGIN ");
        let prefix_end = is_pem_boundary(line, "-----END ");
        let pem_redacted = in_pem || prefix_begin || flags.excess_pem_begin;
        in_pem = if let Some(end_state) = flags.excess_pem_state {
            end_state
        } else if prefix_begin || prefix_end {
            match (
                prefix_begin.then(|| line.rfind("-----BEGIN ")).flatten(),
                prefix_end.then(|| line.rfind("-----END ")).flatten(),
            ) {
                (Some(b), Some(e)) => b > e,
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => unreachable!(),
            }
        } else {
            in_pem
        };

        if !pem_redacted && collect_test_exec {
            observe_test_execution_line(&mut test_exec, line);
        }
        if !pem_redacted
            && check_marker
            && !tool_unavailable
            && (flags.excess_tool_unavail || line_has_tool_unavailable(&line.to_ascii_lowercase()))
        {
            tool_unavailable = true;
        }
        if head.len() < 5 {
            head.push((
                pem_redacted,
                flags.truncated,
                if pem_redacted {
                    String::new()
                } else {
                    line.to_string()
                },
            ));
        }
        if !pem_redacted
            && diags.len() < MAX_COMPACT_EXCERPT_LINES
            && diag_bytes < MAX_COMPACT_EXCERPT_BYTES
            && (flags.excess_diag || is_diagnostic_line(line))
        {
            diag_bytes += line.len() + 1;
            diags.push((total_lines, flags.truncated, line.to_string()));
        }
        if tail.len() >= 10 {
            tail.pop_front();
        }
        tail.push_back((
            total_lines,
            pem_redacted,
            flags.truncated,
            if pem_redacted {
                String::new()
            } else {
                line.to_string()
            },
        ));

        if let Some(lines) = &mut small {
            if !flags.truncated
                && total_lines < VERIFY_EXCERPT_FAST_LINES
                && raw_bytes <= VERIFY_EXCERPT_FAST_BYTES
            {
                lines.push(line.to_string());
            } else {
                small = None;
            }
        }
        total_lines += 1;
        Ok(())
    })
    .map_err(|e| {
        fail(
            format!("VERIFY_INFRA_FAIL: failed scanning stream log: {e}"),
            1,
        )
    })?;

    Ok(CapturedStreamSummary {
        raw_bytes,
        total_lines,
        tool_unavailable,
        test_exec,
        small_lines: small,
        large_head: head,
        large_diags: diags,
        large_tail: tail,
    })
}

fn format_large_stream_excerpt(summary: &CapturedStreamSummary, log_disp: &str) -> Vec<String> {
    let total = summary.total_lines;
    if total == 0 {
        return Vec::new();
    }
    let render_line = |pem_redacted: bool, truncated: bool, raw: &str| -> String {
        if pem_redacted {
            "[REDACTED:PRIVATE_KEY]".to_string()
        } else {
            let mut redacted = sanitize_and_redact_unbounded(raw);
            if truncated {
                redact_truncated_tail(&mut redacted);
            }
            bound_excerpt_line(&redacted, MAX_EXCERPT_LINE_BYTES).0
        }
    };

    let line_budget = MAX_COMPACT_EXCERPT_LINES - 1;
    let tail_cap = line_budget.min(10);
    let mut rendered_tail = Vec::new();
    let mut tail_bytes = 0usize;
    let raw_marker_max = format!(
        "... [truncated: showing {total} of {total} lines, {} B omitted; full log: {log_disp}]",
        usize::MAX
    )
    .len();
    let marker_reserve = raw_marker_max.min(MAX_EXCERPT_LINE_BYTES);
    let byte_budget = MAX_COMPACT_EXCERPT_BYTES.saturating_sub(marker_reserve);
    let tail_byte_cap = byte_budget / 2;
    let mut first_tail_idx = total;

    for (idx, pem_redacted, truncated, raw) in summary.large_tail.iter().rev() {
        if rendered_tail.len() >= tail_cap {
            break;
        }
        let line = render_line(*pem_redacted, *truncated, raw);
        let cost = line.len() + 1;
        if !rendered_tail.is_empty() && tail_bytes + cost > tail_byte_cap {
            break;
        }
        tail_bytes += cost;
        first_tail_idx = *idx;
        rendered_tail.push(line);
    }
    rendered_tail.reverse();

    let mut early_out = Vec::new();
    let mut early_bytes = 0usize;
    let mut seen_idx = HashSet::new();
    let early_cap = line_budget.saturating_sub(rendered_tail.len());
    let early_byte_cap = byte_budget.saturating_sub(tail_bytes);

    let head_iter = summary
        .large_head
        .iter()
        .enumerate()
        .map(|(i, (pem, trunc, s))| (i, *pem, *trunc, s.as_str()));
    let diag_iter = summary
        .large_diags
        .iter()
        .map(|(i, trunc, s)| (*i, false, *trunc, s.as_str()));

    for (idx, pem_redacted, truncated, raw) in head_iter.chain(diag_iter) {
        if idx >= first_tail_idx || !seen_idx.insert(idx) || early_out.len() >= early_cap {
            continue;
        }
        let line = render_line(pem_redacted, truncated, raw);
        let cost = line.len() + 1;
        if early_bytes + cost > early_byte_cap {
            break;
        }
        early_bytes += cost;
        early_out.push((idx, line));
    }
    early_out.sort_by_key(|(idx, _)| *idx);
    let shown = early_out.len() + rendered_tail.len();
    let shown_bytes: usize = early_out.iter().map(|(_, l)| l.len() + 1).sum::<usize>() + tail_bytes;
    let omitted_bytes = summary.raw_bytes.saturating_sub(shown_bytes);

    let mut result = Vec::with_capacity(shown + 1);
    for (_, l) in early_out {
        result.push(l);
    }
    result.push(format_truncation_marker(
        shown,
        total,
        omitted_bytes,
        log_disp,
    ));
    result.extend(rendered_tail);
    result
}

/// Executes `verify_cmd` and writes a `b3-verify-v1` receipt using the default timeout.
#[allow(clippy::too_many_arguments)]
pub fn verify_run(
    repo_root_raw: &str,
    verify_cmd: &str,
    receipt_path: &str,
    task_id: &str,
    scope: &str,
    relevant_paths: &str,
    ignore_dirty_paths: &str,
    log_path: &str,
) -> Result<(String, i32), B3Error> {
    verify_run_with_options(
        repo_root_raw,
        verify_cmd,
        receipt_path,
        task_id,
        scope,
        relevant_paths,
        ignore_dirty_paths,
        log_path,
        "",
        None,
    )
}

/// Cheap pure-FS metadata prefilter for `--reuse-from` candidates (`0` Git calls).
/// Returns `Some(rel_spec)` (empty = `ALL`) only when the candidate receipt passes schema,
/// PASS/exit=0, `command_sha256`, `env_hash`, scope, path-coverage, and required-case checks.
fn prefilter_reuse_candidate(
    root: &Path,
    cand_arg: &str,
    expected_cmd_sha: &str,
    cur_env_hash: &str,
    req_rel_paths_arg: &str,
    expected_scope: &str,
    required_cases: &[RequiredTestCase],
) -> Option<Vec<String>> {
    let trim_arg = cand_arg.trim();
    if trim_arg.is_empty() {
        return None;
    }
    let (full_receipt, disp_path) =
        resolve_artifact_path(root, trim_arg, ArtifactPurpose::VerifyReceipt)?;
    let raw_text =
        super::paths::read_nonlink_file_checked(&full_receipt, &disp_path, "VERIFY_CORRUPT")
            .ok()?;

    let kv = parse_receipt_kv(&raw_text).ok()?;
    let get = |k: &str| kv.get(k).map(String::as_str).unwrap_or("");
    let schema = get("schema");
    let status = get("status");
    let exit_code = get("exit_code");
    let cmd_sha = get("command_sha256");
    let env_hash = get("env_hash");
    let scope = get("scope");
    let rel_paths = get("relevant_paths");
    if schema != "b3-verify-v1"
        || !ReceiptStatus::parse(status).is_some_and(ReceiptStatus::is_pass)
        || exit_code != "0"
        || cmd_sha != expected_cmd_sha
        || env_hash != cur_env_hash
        || !scope_satisfies(scope, expected_scope)
        || (!get("log_path").eq_ignore_ascii_case("none") && !is_hex64_lower(get("log_sha256")))
    {
        return None;
    }
    if !required_cases.is_empty() {
        let proven =
            parse_and_verify_proven_cases_field(get("proven_cases"), get("proven_cases_sha256"))
                .ok()?;
        receipt_proves_all_required_cases(&proven, required_cases).ok()?;
    } else if get("proven_cases").is_empty()
        && receipt_command_requires_r08_policy(get("command"), Some(cmd_sha), "")
        && get("verify_gate_policy") != VERIFY_GATE_POLICY_R08
    {
        return None;
    }
    let rec_is_all =
        rel_paths == "ALL" || split_canonical_path_csv(rel_paths).iter().any(|p| p == ".");
    if (scope.eq_ignore_ascii_case("full") || expected_scope.eq_ignore_ascii_case("full"))
        && !rec_is_all
    {
        return None;
    }
    let req_trim = req_rel_paths_arg.trim();
    if !req_trim.is_empty() {
        if req_trim.eq_ignore_ascii_case("ALL") {
            if !rec_is_all {
                return None;
            }
        } else {
            let valid_req = valid_receipt_rel_list(req_trim)?;
            if validate_receipt_covers_paths(rel_paths, &valid_req).is_some() {
                return None;
            }
        }
    }
    if rec_is_all {
        Some(Vec::new())
    } else {
        valid_receipt_rel_list(rel_paths)
    }
}

#[cfg_attr(windows, allow(dead_code))]
fn resolve_unix_pipefail_shell<F>(candidates: &[PathBuf], mut probe: F) -> Result<PathBuf, B3Error>
where
    F: FnMut(&Path) -> bool,
{
    for candidate in candidates {
        if probe(candidate) {
            return Ok(candidate.clone());
        }
    }
    Err(fail(
        "no POSIX shell supporting '-e -o pipefail' found; refusing to run pipeline checks without pipefail",
        1,
    ))
}

#[cfg(not(windows))]
fn collect_unix_pipefail_shell_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|val| {
            std::env::split_paths(&val)
                .filter(|dir| dir.is_absolute())
                .collect()
        })
        .unwrap_or_default();

    let known_bins: &[(&str, &[&str])] = &[
        (
            "bash",
            &[
                "/bin/bash",
                "/usr/bin/bash",
                "/usr/local/bin/bash",
                "/opt/homebrew/bin/bash",
            ],
        ),
        ("zsh", &["/bin/zsh", "/usr/bin/zsh", "/usr/local/bin/zsh"]),
        ("ksh", &["/bin/ksh", "/usr/bin/ksh"]),
        ("mksh", &["/bin/mksh", "/usr/bin/mksh"]),
        ("ash", &["/bin/ash", "/usr/bin/ash"]),
        ("sh", &["/bin/sh", "/usr/bin/sh"]),
    ];

    for (name, fixed) in known_bins {
        for raw in *fixed {
            let p = PathBuf::from(raw);
            if p.is_file() && seen.insert(p.clone()) {
                out.push(p);
            }
        }
        for dir in &path_dirs {
            let p = dir.join(name);
            if p.is_file() && seen.insert(p.clone()) {
                out.push(p);
            }
        }
    }
    out
}

#[cfg(not(windows))]
fn probe_shell_supports_pipefail(shell: &Path) -> bool {
    let no_env: [(&str, &str); 0] = [];
    matches!(
        crate::process::run_command_timeout(
            shell.as_os_str(),
            &["-e", "-o", "pipefail", "-c", "true | true && ! (false | true)"],
            None,
            &no_env,
            &[],
            None,
            Some(2_000),
        ),
        Ok(out) if !out.timed_out && out.exit_code == 0
    )
}

/// Optional required-case proof and attempt identity settings for `verify-run`.
#[derive(Debug, Clone, Default)]
pub struct VerifyCaseOptions<'a> {
    pub required_cases: &'a [String],
    pub test_results_format: &'a str,
    pub test_results_file: &'a str,
    pub attempt_id: &'a str,
    pub recoverable_prelaunch: bool,
}

/// Executes `verify_cmd` with optional receipt reuse, explicit timeout, and required-case proof.
#[allow(clippy::too_many_arguments)]
pub fn verify_run_with_case_options(
    repo_root_raw: &str,
    verify_cmd: &str,
    receipt_path: &str,
    task_id: &str,
    scope: &str,
    relevant_paths: &str,
    ignore_dirty_paths: &str,
    log_path: &str,
    reuse_from: &str,
    timeout_ms: Option<u64>,
    case_opts: VerifyCaseOptions<'_>,
) -> Result<(String, i32), B3Error> {
    let mut read_cfg = read_ignored_b3_config_entry_with_mode;
    verify_run_with_options_with_cfg_reader_and_cases(
        repo_root_raw,
        verify_cmd,
        receipt_path,
        task_id,
        scope,
        relevant_paths,
        ignore_dirty_paths,
        log_path,
        reuse_from,
        timeout_ms,
        case_opts,
        &mut read_cfg,
    )
}

/// Executes `verify_cmd` with optional receipt reuse and explicit timeout override (`Some(0)` = unbounded).
#[allow(clippy::too_many_arguments)]
pub fn verify_run_with_options(
    repo_root_raw: &str,
    verify_cmd: &str,
    receipt_path: &str,
    task_id: &str,
    scope: &str,
    relevant_paths: &str,
    ignore_dirty_paths: &str,
    log_path: &str,
    reuse_from: &str,
    timeout_ms: Option<u64>,
) -> Result<(String, i32), B3Error> {
    verify_run_with_case_options(
        repo_root_raw,
        verify_cmd,
        receipt_path,
        task_id,
        scope,
        relevant_paths,
        ignore_dirty_paths,
        log_path,
        reuse_from,
        timeout_ms,
        VerifyCaseOptions::default(),
    )
}

/// Returns true when `existing` and `target` refer to the same on-disk filesystem entry
/// (used to distinguish case-insensitive filesystems from case-sensitive ones).
/// Returns `Ok(false)` on `NotFound` and fails closed on any other metadata error.
fn same_on_disk_entry(existing: &Path, target: &Path, kind: &str) -> Result<bool, B3Error> {
    let m1 = match std::fs::symlink_metadata(existing) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => {
            return Err(fail(
                format!("VERIFY_RUN_FAIL: failed to inspect existing {kind} entry: {e}"),
                1,
            ));
        }
    };
    let m2 = match std::fs::symlink_metadata(target) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => {
            return Err(fail(
                format!("VERIFY_RUN_FAIL: failed to inspect target {kind} entry: {e}"),
                1,
            ));
        }
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(m1.dev() == m2.dev() && m1.ino() == m2.ino())
    }
    #[cfg(not(unix))]
    {
        let _ = (m1, m2);
        match (
            std::fs::canonicalize(existing),
            std::fs::canonicalize(target),
        ) {
            (Ok(c1), Ok(c2)) => Ok(c1 == c2),
            // Fail closed on Windows if canonicalization fails unexpectedly.
            _ => Ok(cfg!(windows)),
        }
    }
}

/// Returns true when `full_receipt` lives under a run directory (`<ns>/runs/<run_id>/...`,
/// including run-root and nested `evidence/` directories) that has registered tasks
/// Resolves the single provable owner of `full_log` across every non-symlink directory under
/// `<run_dir>` (including top-level and nested `review-loop/` and `dispatches/`).
///
/// - When explicit `log_owner` claims exist, they must agree and cannot conflict with any
///   non-zero-duration legacy producer; legacy `duration_ms=0` reuse copies do not block the
///   explicit owner across repeated fresh retries with changed timestamps (R5-02).
/// - When only legacy receipts (without `log_owner`) exist with multiple `task_id`s, a unique
///   non-zero-duration original producer must match every `duration_ms=0` copy's provenance tuple
///   `(head_sha, tree_hash, command_sha256, env_hash, timestamp_utc)`.
/// - Fails closed on incomplete scans, exceeded traversal budget, unreadable directories,
///   ambiguous/conflicting ownership, or unreadable/relevant malformed receipts.
/// - `strict_malformed` is captured once before execution so an unrelated malformed receipt cannot
///   cause partial publication solely because `full_log` changed from absent to present (R5-03).
fn resolve_dest_log_owner(
    repo_root: &Path,
    full_log: &Path,
    full_receipt: &Path,
    log_rel: &str,
    pre_existing_own_receipt: Option<&HashMap<String, String>>,
    strict_malformed: bool,
) -> Result<Option<String>, B3Error> {
    const MAX_LOG_OWNER_SCAN_DIRS: usize = 4096;
    let Some(run_dir) = super::paths::run_dir_for_artifact(repo_root, full_log) else {
        return Ok(None);
    };
    // State-dir log/receipt ownership comparisons must follow OS/state-dir case sensitivity,
    // never repository `core.ignorecase` (SEC-4).
    let case_ins = cfg!(any(windows, target_os = "macos"));
    let norm_target_log = {
        let s = normalize_path_value(log_rel);
        if case_ins {
            s.to_ascii_lowercase()
        } else {
            s
        }
    };
    let log_leaf_low = full_log
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let receipt_claims_target_log = |kv: &HashMap<String, String>| -> bool {
        let Some(rcpt_log) = kv
            .get("log_path")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
        else {
            return false;
        };
        let norm_rcpt_log = {
            let s = normalize_path_value(rcpt_log);
            if case_ins {
                s.to_ascii_lowercase()
            } else {
                s
            }
        };
        let abs_match = if let Some((resolved_rcpt_log, _)) =
            resolve_artifact_path(repo_root, rcpt_log, ArtifactPurpose::VerifyLog)
        {
            if case_ins {
                resolved_rcpt_log
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&full_log.to_string_lossy())
            } else {
                resolved_rcpt_log == full_log
            }
        } else {
            false
        };
        norm_rcpt_log == norm_target_log || abs_match
    };

    let mut claimants: Vec<(PathBuf, HashMap<String, String>)> = Vec::new();
    let mut stack = vec![run_dir];
    let mut visited_dirs = 0usize;
    while let Some(dir) = stack.pop() {
        visited_dirs += 1;
        if visited_dirs > MAX_LOG_OWNER_SCAN_DIRS {
            return Err(fail(
                format!(
                    "VERIFY_RUN_FAIL: incomplete log ownership scan for {log_rel} (exceeded {MAX_LOG_OWNER_SCAN_DIRS} directories)"
                ),
                1,
            ));
        }
        let rd = std::fs::read_dir(&dir).map_err(|e| {
            fail(
                format!(
                    "VERIFY_RUN_FAIL: incomplete log ownership scan reading {}: {e}",
                    dir.display()
                ),
                1,
            )
        })?;
        for ent_res in rd {
            let ent = ent_res.map_err(|e| {
                fail(
                    format!(
                        "VERIFY_RUN_FAIL: incomplete log ownership scan enumerating {}: {e}",
                        dir.display()
                    ),
                    1,
                )
            })?;
            let p = ent.path();
            let meta = std::fs::symlink_metadata(&p).map_err(|e| {
                fail(
                    format!(
                        "VERIFY_RUN_FAIL: incomplete log ownership scan inspecting {}: {e}",
                        p.display()
                    ),
                    1,
                )
            })?;
            if is_reparse_or_symlink_meta(&meta) {
                return Err(fail(
                    format!(
                        "VERIFY_RUN_FAIL: incomplete log ownership scan; unsafe symlink/reparse entry {}",
                        p.display()
                    ),
                    1,
                ));
            }
            if meta.is_dir() {
                stack.push(p);
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let low = name.to_ascii_lowercase();
            if !(low.ends_with(".verify") || low.ends_with(".receipt")) {
                continue;
            }
            let same_receipt = if case_ins {
                p.to_string_lossy()
                    .eq_ignore_ascii_case(&full_receipt.to_string_lossy())
            } else {
                p == full_receipt
            };
            let raw_text = super::paths::read_nonlink_file_checked(&p, name, "VERIFY_RUN_FAIL")?;
            let kv = match parse_receipt_kv(&raw_text) {
                Ok(kv) => kv,
                Err(msg) => {
                    if same_receipt {
                        continue;
                    }
                    let mentions_log = !log_leaf_low.is_empty()
                        && raw_text.to_ascii_lowercase().contains(&log_leaf_low);
                    if strict_malformed || mentions_log {
                        return Err(fail(
                            format!(
                                "VERIFY_RUN_FAIL: incomplete log ownership scan; receipt {} is unreadable/ambiguous ({msg})",
                                p.display()
                            ),
                            1,
                        ));
                    }
                    continue;
                }
            };
            if !receipt_claims_target_log(&kv) {
                continue;
            }
            claimants.push((p, kv));
        }
    }

    if let Some(own_kv) = pre_existing_own_receipt {
        if receipt_claims_target_log(own_kv) {
            let already_present = claimants.iter().any(|(p, _)| {
                if case_ins {
                    p.to_string_lossy()
                        .eq_ignore_ascii_case(&full_receipt.to_string_lossy())
                } else {
                    p == full_receipt
                }
            });
            if !already_present {
                claimants.push((full_receipt.to_path_buf(), own_kv.clone()));
            }
        }
    }

    if claimants.is_empty() {
        return Ok(None);
    }

    let mut explicit_owners: Vec<&str> = Vec::new();
    let mut legacy_claimants: Vec<(&PathBuf, &HashMap<String, String>)> = Vec::new();
    for (p, kv) in &claimants {
        if let Some(explicit_owner) = kv
            .get("log_owner")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            if !explicit_owners.contains(&explicit_owner) {
                explicit_owners.push(explicit_owner);
            }
        } else {
            legacy_claimants.push((p, kv));
        }
    }

    if explicit_owners.len() > 1 {
        return Err(fail(
            format!(
                "VERIFY_RUN_FAIL: ambiguous log ownership for {log_rel} across conflicting log_owner claims ({}); refusing to overwrite",
                explicit_owners.join(", ")
            ),
            1,
        ));
    }

    // Helper for `legacy_claimants` (receipts lacking explicit `log_owner`):
    // new-format fresh receipts with logs always emit `log_owner` and enter `explicit_owners`
    // above, while `verifier_kind=reused_receipt` explicitly identifies reused copies even if
    // `log_owner` is absent; legacy copies without `log_owner` fall back to `duration_ms == 0`.
    let is_reused_copy = |kv: &HashMap<String, String>| -> bool {
        kv.get("verifier_kind").map(|s| s.trim()) == Some("reused_receipt")
            || kv
                .get("duration_ms")
                .map(|s| s.trim())
                .and_then(|s| s.parse::<u128>().ok())
                == Some(0)
    };
    let is_original_producer = |kv: &HashMap<String, String>| -> bool {
        kv.get("verifier_kind").map(|s| s.trim()) != Some("reused_receipt")
            && kv
                .get("duration_ms")
                .map(|s| s.trim())
                .and_then(|s| s.parse::<u128>().ok())
                .is_some_and(|d| d > 0)
    };

    if let Some(&explicit_owner) = explicit_owners.first() {
        // Any original producer with a different task_id conflicts with explicit_owner.
        for (p, kv) in &legacy_claimants {
            let tid = kv
                .get("task_id")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or("unknown");
            if !is_reused_copy(kv) && tid != explicit_owner {
                return Err(fail(
                    format!(
                        "VERIFY_RUN_FAIL: ambiguous log ownership for {log_rel}; explicit log_owner {explicit_owner} conflicts with legacy producer {tid} via receipt {}",
                        p.display()
                    ),
                    1,
                ));
            }
        }
        return Ok(Some(explicit_owner.to_string()));
    }

    // Pure legacy receipts without `log_owner`.
    let mut distinct_tasks: Vec<&str> = Vec::new();
    for (_, kv) in &legacy_claimants {
        let tid = kv
            .get("task_id")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("unknown");
        if !distinct_tasks.contains(&tid) {
            distinct_tasks.push(tid);
        }
    }
    if distinct_tasks.len() == 1 {
        let owner = distinct_tasks[0];
        let has_nonzero_producer = legacy_claimants
            .iter()
            .any(|(_, kv)| is_original_producer(kv));
        if !has_nonzero_producer {
            return Err(fail(
                format!(
                    "VERIFY_RUN_FAIL: ambiguous log ownership for {log_rel}; sole legacy receipt(s) for {owner} lack explicit log_owner and non-zero duration"
                ),
                1,
            ));
        }
        return Ok(Some(owner.to_string()));
    }

    // Multiple distinct legacy task_ids without `log_owner`: prove a unique original producer
    // whose provenance tuple matches every reuse copy.
    type ProvTuple<'a> = (&'a str, &'a str, &'a str, &'a str, &'a str);
    fn prov_tuple(kv: &HashMap<String, String>) -> Option<ProvTuple<'_>> {
        let get = |k: &str| kv.get(k).map(|s| s.trim()).filter(|s| !s.is_empty());
        Some((
            get("head_sha")?,
            get("tree_hash")?,
            get("command_sha256")?,
            get("env_hash")?,
            get("timestamp_utc")?,
        ))
    }
    let mut orig_producers: Vec<(&str, ProvTuple<'_>, &PathBuf)> = Vec::new();
    let mut zero_copies: Vec<(&PathBuf, &HashMap<String, String>)> = Vec::new();
    for (p, kv) in &legacy_claimants {
        let tid = kv
            .get("task_id")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("unknown");
        if is_original_producer(kv) {
            if let Some(pt) = prov_tuple(kv) {
                orig_producers.push((tid, pt, p));
            } else {
                return Err(fail(
                    format!(
                        "VERIFY_RUN_FAIL: ambiguous log ownership for {log_rel}; receipt {} lacks provenance metadata",
                        p.display()
                    ),
                    1,
                ));
            }
        } else {
            zero_copies.push((p, kv));
        }
    }

    let mut orig_task_ids: Vec<&str> = Vec::new();
    for (tid, _, _) in &orig_producers {
        if !orig_task_ids.contains(tid) {
            orig_task_ids.push(tid);
        }
    }
    if orig_task_ids.len() != 1 || orig_producers.len() != 1 {
        return Err(fail(
            format!(
                "VERIFY_RUN_FAIL: ambiguous log ownership for {log_rel} across legacy receipts ({}); refusing to overwrite",
                distinct_tasks.join(", ")
            ),
            1,
        ));
    }
    let (orig_owner, orig_pt, orig_path) = orig_producers[0];
    for (zp, zkv) in &zero_copies {
        if !is_reused_copy(zkv) || prov_tuple(zkv) != Some(orig_pt) {
            return Err(fail(
                format!(
                    "VERIFY_RUN_FAIL: ambiguous log ownership for {log_rel}; receipt {} does not match original producer {} provenance",
                    zp.display(),
                    orig_path.display()
                ),
                1,
            ));
        }
    }
    Ok(Some(orig_owner.to_string()))
}

#[allow(clippy::too_many_arguments)]
fn check_dest_log_ownership(
    repo_root: &Path,
    full_log: &Path,
    full_receipt: &Path,
    eff_task_id: &str,
    log_rel: &str,
    pre_existing_own_receipt: Option<&HashMap<String, String>>,
    strict_malformed: bool,
) -> Result<Option<String>, B3Error> {
    let owner_opt = resolve_dest_log_owner(
        repo_root,
        full_log,
        full_receipt,
        log_rel,
        pre_existing_own_receipt,
        strict_malformed,
    )?;
    if let Some(ref owner) = owner_opt {
        if owner != eff_task_id {
            return Err(fail(
                format!(
                    "VERIFY_RUN_FAIL: destination log {log_rel} is owned by task {owner} (requested {eff_task_id}); refusing to overwrite existing evidence"
                ),
                1,
            ));
        }
    }
    Ok(owner_opt)
}

/// Rejects overwriting or deleting an existing destination receipt whose canonical task identity
/// is unreadable, oversized, symlinked, malformed, duplicate, missing, empty, or belongs to a
/// different task.
fn check_dest_receipt_task_id(
    full_receipt: &Path,
    eff_task_id: &str,
    receipt_rel: &str,
) -> Result<Option<HashMap<String, String>>, B3Error> {
    let meta = match std::fs::symlink_metadata(full_receipt) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(fail(
                format!("VERIFY_RUN_FAIL: failed to inspect destination receipt: {e}"),
                1,
            ));
        }
    };
    if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
        return Err(fail("VERIFY_RUN_FAIL: invalid receipt_path", 1));
    }
    let raw_text =
        super::paths::read_nonlink_file_checked(full_receipt, receipt_rel, "VERIFY_RUN_FAIL")?;
    let kv = parse_receipt_kv(&raw_text).map_err(|msg| {
        fail(
            format!("VERIFY_RUN_FAIL: destination receipt {receipt_rel} is unreadable/ambiguous ({msg}); refusing to overwrite existing evidence"),
            1,
        )
    })?;
    let Some(existing_task) = kv.get("task_id").filter(|v| !v.is_empty()) else {
        return Err(fail(
            format!(
                "VERIFY_RUN_FAIL: destination receipt {receipt_rel} has missing task_id; refusing to overwrite existing evidence"
            ),
            1,
        ));
    };
    if existing_task != eff_task_id {
        return Err(fail(
            format!(
                "VERIFY_RUN_FAIL: destination receipt {receipt_rel} belongs to task {existing_task} (requested {eff_task_id}); refusing to overwrite existing evidence"
            ),
            1,
        ));
    }
    Ok(Some(kv))
}

/// Rejects writing `full_path` when its parent directory already holds an entry whose name
/// differs only in case on a case-insensitive filesystem (e.g. `t1.verify` vs `T1.verify`),
/// while allowing genuinely distinct case-variant files on case-sensitive filesystems.
/// Fails closed on directory open, entry enumeration, or metadata inspection errors other than `NotFound`.
fn check_case_collision_with_mode(
    full_path: &Path,
    kind: &str,
    force_case_insensitive: Option<bool>,
) -> Result<(), B3Error> {
    let (Some(parent), Some(target_name)) = (
        full_path.parent(),
        full_path.file_name().and_then(|n| n.to_str()),
    ) else {
        return Ok(());
    };
    let target_lower = target_name.to_lowercase();
    let rd = match std::fs::read_dir(parent) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(fail(
                format!("VERIFY_RUN_FAIL: failed to inspect {kind} directory: {e}"),
                1,
            ));
        }
    };
    for ent in rd {
        let ent = ent.map_err(|e| {
            fail(
                format!("VERIFY_RUN_FAIL: failed to read {kind} directory entry: {e}"),
                1,
            )
        })?;
        if let Some(existing) = ent.file_name().to_str() {
            if existing != target_name && existing.to_lowercase() == target_lower {
                let ci = match force_case_insensitive {
                    Some(v) => v,
                    None => same_on_disk_entry(&parent.join(existing), full_path, kind)?,
                };
                if ci {
                    return Err(fail(
                        format!(
                            "VERIFY_RUN_FAIL: case-insensitive {kind} filename collision (existing={existing}, target={target_name})"
                        ),
                        1,
                    ));
                }
            }
        }
    }
    Ok(())
}

struct HashingWriter<'a, W> {
    inner: &'a mut W,
    hasher: crate::fs::Sha256Hasher,
}

impl<W: std::io::Write> std::io::Write for HashingWriter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

fn check_case_collision(full_path: &Path, kind: &str) -> Result<(), B3Error> {
    check_case_collision_with_mode(full_path, kind, None)
}

fn rollback_created_log_if_safe(full_log: &Path, full_receipt: &Path, written_sha: &str) {
    if written_sha.is_empty() {
        return;
    }
    if !matches!(
        std::fs::symlink_metadata(full_receipt),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound
    ) {
        return;
    }
    let Ok(m) = std::fs::symlink_metadata(full_log) else {
        return;
    };
    if !m.is_file() || is_reparse_or_symlink_meta(&m) {
        return;
    }
    let log_disp = super::paths::display_clean(full_log);
    let Ok(mut f) =
        super::paths::open_nonlink_file_unbounded(full_log, &log_disp, "VERIFY_RUN_FAIL")
    else {
        return;
    };
    if let Ok(actual_sha) = crate::fs::sha256_reader_hex(&mut f) {
        drop(f);
        if actual_sha == written_sha {
            let _ = std::fs::remove_file(full_log);
        }
    }
}

struct TempResultsFileGuard {
    path: PathBuf,
}

impl TempResultsFileGuard {
    fn new_in_spool(repo_root: &Path, full_log: &Path) -> Result<Self, B3Error> {
        let Some(spool_dir) = resolve_verify_spool_dir(repo_root, full_log) else {
            return Err(fail(
                "VERIFY_RUN_FAIL: unable to resolve isolated spool dir for B3_VERIFY_RESULTS_PATH",
                1,
            ));
        };
        for _ in 0..32 {
            let path = spool_dir.join(format!(
                "b3-test-results-{}-{}.jsonl",
                std::process::id(),
                crate::fs::next_tmp_suffix()
            ));
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            match opts.open(&path) {
                Ok(_f) => return Ok(Self { path }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    return Err(fail(
                        format!("VERIFY_RUN_FAIL: failed to create temp results file: {e}"),
                        1,
                    ));
                }
            }
        }
        Err(fail(
            "VERIFY_RUN_FAIL: exhausted temp results filename attempts",
            1,
        ))
    }
}

impl Drop for TempResultsFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Exclusive per-run lock file for an explicit `--test-results-file` path so concurrent
/// verification jobs cannot delete, overwrite, or read each other's results file (R1-4).
struct ExplicitResultsFileLock {
    lock_path: PathBuf,
    token: String,
}

impl ExplicitResultsFileLock {
    fn acquire(target: &Path) -> Result<Self, B3Error> {
        let lock_path = PathBuf::from(format!("{}.b3-lock", target.to_string_lossy()));
        let token = format!(
            "pid={};nonce={}\n",
            std::process::id(),
            crate::fs::next_tmp_suffix()
        );
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        match opts.open(&lock_path) {
            Ok(mut f) => {
                let _ = f.write_all(token.as_bytes());
                Ok(Self { lock_path, token })
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(fail(
                "VERIFY_RUN_FAIL: --test-results-file is exclusively locked by another active verification run",
                1,
            )),
            Err(e) => Err(fail(
                format!("VERIFY_RUN_FAIL: failed to acquire --test-results-file lock: {e}"),
                1,
            )),
        }
    }
}

impl Drop for ExplicitResultsFileLock {
    fn drop(&mut self) {
        if let Ok(meta) = std::fs::symlink_metadata(&self.lock_path) {
            if meta.is_file()
                && !is_reparse_or_symlink_meta(&meta)
                && std::fs::read_to_string(&self.lock_path).ok().as_deref()
                    == Some(self.token.as_str())
            {
                let _ = std::fs::remove_file(&self.lock_path);
            }
        }
    }
}

/// Identity of an opt-in coordinated execution, not a receipt fingerprint. No
/// raw command, environment value, or path is persisted in the claim.
#[allow(clippy::too_many_arguments)]
fn verify_execution_claim_key(
    repo_root: &Path,
    snapshot: &PreVerifySnapshot,
    verify_cmd: &str,
    scope: &str,
    ignored: &[String],
    timeout_ms: Option<u64>,
    required: &[RequiredTestCase],
    case_opts: &VerifyCaseOptions<'_>,
) -> Result<String, B3Error> {
    let mut hasher = crate::fs::Sha256Hasher::new();
    let mut part = |bytes: &[u8]| {
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    };
    // Length-framed ordered fields avoid separator ambiguities, including
    // non-Unicode environment values. The key is only comparable on this host.
    part(b"b3-verify-active-v1");
    let root = std::fs::canonicalize(repo_root).map_err(|e| {
        fail(
            format!("VERIFY_RUN_FAIL: cannot identify execution worktree: {e}"),
            1,
        )
    })?;
    part(root.as_os_str().as_encoded_bytes());
    part(snapshot.fp.head_sha.as_bytes());
    part(snapshot.fp.tree_hash.as_bytes());
    part(snapshot.fp.paths_csv.as_bytes());
    part(&[u8::from(snapshot.is_clean), u8::from(snapshot.cfg_tracked)]);
    part(&[match snapshot.cfg_mode {
        IgnoredB3ConfigMode::NonOrchestrationCanonical => 0,
        IgnoredB3ConfigMode::ExactBytes => 1,
    }]);
    if let Some((path, entry)) = &snapshot.ignored_cfg {
        part(&[1]);
        part(path.as_bytes());
        part(entry.as_bytes());
    } else {
        part(&[0]);
    }
    part(&(snapshot.cached_all.len() as u64).to_le_bytes());
    for (path, entry) in &snapshot.cached_all {
        part(path.as_bytes());
        part(entry.as_bytes());
    }
    for paths in [
        &snapshot.fp.unstaged_in_scope,
        &snapshot.fp.unstaged_manifests,
    ] {
        part(&(paths.len() as u64).to_le_bytes());
        for path in paths {
            part(path.as_bytes());
        }
    }
    part(verify_cmd.as_bytes());
    part(scope.as_bytes());
    part(&(ignored.len() as u64).to_le_bytes());
    for path in ignored {
        part(path.as_bytes());
    }
    part(&[u8::from(timeout_ms.is_some())]);
    part(&timeout_ms.unwrap_or_default().to_le_bytes());
    part(&(required.len() as u64).to_le_bytes());
    for case in required {
        part(case.canonical_id().as_bytes());
    }
    part(case_opts.test_results_format.trim().as_bytes());
    part(case_opts.test_results_file.trim().as_bytes());
    part(compute_verify_env_hash().as_bytes());
    // The receipt's selected environment keys remain unchanged. Active
    // coordination is narrower: distinguish every inherited environment value,
    // not just the keys which native receipt freshness understands.
    let mut env: Vec<_> = std::env::vars_os().collect();
    env.sort();
    part(&(env.len() as u64).to_le_bytes());
    for (key, value) in env {
        part(key.as_os_str().as_encoded_bytes());
        part(value.as_os_str().as_encoded_bytes());
    }
    // Identify the actual native runner location/build metadata. This is not
    // authentication of arbitrary subprocesses or external mutable inputs.
    let exe = std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .map_err(|e| {
            fail(
                format!("VERIFY_RUN_FAIL: cannot identify execution runner: {e}"),
                1,
            )
        })?;
    let meta = std::fs::metadata(&exe).map_err(|e| {
        fail(
            format!("VERIFY_RUN_FAIL: cannot inspect execution runner: {e}"),
            1,
        )
    })?;
    let modified = meta.modified().map_err(|e| {
        fail(
            format!("VERIFY_RUN_FAIL: cannot inspect execution runner time: {e}"),
            1,
        )
    })?;
    part(exe.as_os_str().as_encoded_bytes());
    part(env!("CARGO_PKG_VERSION").as_bytes());
    part(&meta.len().to_le_bytes());
    part(format!("{modified:?}").as_bytes());
    Ok(hasher.finalize_hex())
}

mod recovery;

const ACTIVE_CLAIM_PREFIX: &str = ".verify-active-";
const DESTINATION_CLAIM_PREFIX: &str = ".verify-dest-";

pub(crate) fn is_verification_claim_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with(ACTIVE_CLAIM_PREFIX) || lower.starts_with(DESTINATION_CLAIM_PREFIX)
}

/// Parse the same exact lowercase claim names used by native admission.
fn verification_claim_filename_parts(name: &str) -> Option<(&'static str, &str, Option<&str>)> {
    let (kind, key) = if let Some(s) = name.strip_prefix(ACTIVE_CLAIM_PREFIX) {
        ("execution", s)
    } else {
        ("destination", name.strip_prefix(DESTINATION_CLAIM_PREFIX)?)
    };
    let key = key.strip_suffix(".lock")?;
    if is_hex64_lower(key) {
        return Some((kind, key, None));
    }
    if kind == "destination" {
        let (path, attempt) = key.split_once('-')?;
        if is_hex64_lower(path) && is_hex64_lower(attempt) {
            return Some((kind, path, Some(attempt)));
        }
    }
    None
}

fn verification_claim_owner(s: &str) -> Option<Option<&str>> {
    if let Some(c) = recovery::Cohort::parse(s) {
        return Some(Some(c.root));
    }
    let (token, owner) = if let Some((token, owner)) = s.split_once("\nroot=") {
        if !super::paths::is_safe_abs_worker_root(owner) {
            return None;
        }
        (token, Some(owner))
    } else {
        (s, None)
    };
    let prefix = if owner.is_some() {
        "b3-verify-active-v2:"
    } else {
        "b3-verify-active-v1:"
    };
    let (nanos, suffix) = token.strip_prefix(prefix)?.split_once(':')?;
    (nanos.parse::<u128>().is_ok()
        && suffix
            .split_once('.')
            .is_some_and(|(pid, seq)| pid.parse::<u32>().is_ok() && seq.parse::<u64>().is_ok()))
    .then_some(owner)
}

fn valid_active_claim_token(s: &str) -> bool {
    verification_claim_owner(s).is_some()
}

/// Read-only run-local observations, not evidence of PID liveness or task
/// completion. The token digest participates in snapshot consistency only.
pub(crate) fn active_verification_claims(run_dir: &Path) -> Result<Vec<(String, String)>, B3Error> {
    Ok(read_verification_claims(run_dir)?
        .into_iter()
        .map(|(name, digest, _, _)| (name, digest))
        .collect())
}

pub(crate) fn active_verification_roots(run_dir: &Path) -> Result<Vec<Option<String>>, B3Error> {
    Ok(read_verification_claims(run_dir)?
        .into_iter()
        .map(|(_, _, root, _)| root)
        .collect())
}

type VerificationClaim = (String, String, Option<String>, Option<(String, String)>);

fn read_verification_claims(run_dir: &Path) -> Result<Vec<VerificationClaim>, B3Error> {
    const MAX_CLAIMS: usize = 4096;
    if !is_safe_existing_nonlink_dir(run_dir) {
        return Err(fail(
            "RUN_CHECK_FAIL: unsafe active verification claim directory",
            2,
        ));
    }
    let invalid = || {
        fail(
            "RUN_CHECK_FAIL: unsafe or malformed active verification claim",
            2,
        )
    };
    let entries = std::fs::read_dir(run_dir).map_err(|_| {
        fail(
            "RUN_CHECK_FAIL: cannot inspect active verification claims",
            2,
        )
    })?;
    let mut claims = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|_| invalid())?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !is_verification_claim_filename(&name) {
            continue;
        }
        verification_claim_filename_parts(&name).ok_or_else(invalid)?;
        if claims.len() >= MAX_CLAIMS {
            return Err(fail(
                "RUN_CHECK_FAIL: active verification claim limit exceeded",
                2,
            ));
        }
        let path = entry.path();
        if crate::fs::has_reparse_in_path_steps(run_dir, &path) {
            return Err(invalid());
        }
        let token = crate::fs::read_small_nonlink_file(&path)
            .filter(|s| valid_active_claim_token(s))
            .ok_or_else(invalid)?;
        let logical_keys = if let Some(cohort) = recovery::Cohort::parse(&token) {
            if !cohort.valid_name(&name) {
                return Err(invalid());
            }
            Some(cohort.logical_keys(run_dir).ok_or_else(invalid)?)
        } else {
            None
        };
        claims.push((
            name.to_string(),
            crate::fs::sha256_bytes_hex(token.as_bytes()),
            verification_claim_owner(&token)
                .ok_or_else(invalid)?
                .map(str::to_owned),
            logical_keys,
        ));
    }
    claims.sort_unstable();
    Ok(claims)
}

/// A read-only diagnostic. An intact token proves reservation bytes, not
/// process identity, liveness, termination, or authority to reclaim it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VerificationClaimObservation {
    pub(crate) kind: &'static str,
    pub(crate) identity: String,
    pub(crate) key: Option<String>,
    pub(crate) attempt_key: Option<String>,
    pub(crate) digest: Option<String>,
    pub(crate) root: Option<String>,
    pub(crate) reason: &'static str,
    pub(crate) recorded_destinations: Option<(String, String)>,
}

pub(crate) fn observe_verification_claims(
    run_dir: &Path,
) -> Result<Vec<VerificationClaimObservation>, B3Error> {
    const MAX_CLAIMS: usize = 4096;
    if !is_safe_existing_nonlink_dir(run_dir) {
        return Err(fail("VERIFY_RECOVERY_FAIL: unsafe claim directory", 2));
    }
    let entries = std::fs::read_dir(run_dir)
        .map_err(|_| fail("VERIFY_RECOVERY_FAIL: cannot inspect claim directory", 2))?;
    let mut observations = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|_| fail("VERIFY_RECOVERY_FAIL: unreadable claim directory entry", 2))?;
        let raw_name = entry.file_name();
        let name = raw_name.to_string_lossy();
        if !is_verification_claim_filename(&name) {
            continue;
        }
        if observations.len() >= MAX_CLAIMS {
            return Err(fail(
                "VERIFY_RECOVERY_FAIL: claim observation limit exceeded",
                2,
            ));
        }
        let kind = if name.to_ascii_lowercase().starts_with(ACTIVE_CLAIM_PREFIX) {
            "execution"
        } else {
            "destination"
        };
        let mut row = VerificationClaimObservation {
            kind,
            identity: format!(
                "INVALID_NAME_SHA256:{}",
                sha256_bytes_hex(raw_name.as_encoded_bytes())
            ),
            key: None,
            attempt_key: None,
            digest: None,
            root: None,
            reason: "MALFORMED_FILENAME",
            recorded_destinations: None,
        };
        if let Some((_, key, attempt_key)) = verification_claim_filename_parts(&name) {
            row.identity = name.to_string();
            row.key = Some(key.to_owned());
            row.attempt_key = attempt_key.map(str::to_owned);
            row.reason = "UNSAFE_OR_MALFORMED_TOKEN";
            let path = entry.path();
            if !crate::fs::has_reparse_in_path_steps(run_dir, &path) {
                if let Some(token) = crate::fs::read_small_nonlink_file(&path) {
                    if let Some(owner) = verification_claim_owner(&token).filter(|_| {
                        recovery::Cohort::parse(&token).map_or(true, |c| c.valid_name(&name))
                    }) {
                        row.digest = Some(sha256_bytes_hex(token.as_bytes()));
                        row.root = owner.map(str::to_owned);
                        row.reason = "QUIESCENCE_UNPROVEN";
                        if let Some(c) = recovery::Cohort::parse(&token) {
                            if row.kind == "execution" && c.logical_keys(run_dir).is_some() {
                                row.recorded_destinations =
                                    Some((c.receipt_path.to_owned(), c.log_path.to_owned()));
                            }
                        }
                    }
                }
            }
        }
        observations.push(row);
    }
    observations.sort_unstable_by(|a, b| a.identity.cmp(&b.identity));
    Ok(observations)
}

/// Match only explicit contained receipt/log destinations, using the exact
/// native reservation identity. No artifact is opened or created.
pub(crate) fn observation_destination_key(
    repo_root: &Path,
    run_dir: &Path,
    path: &str,
    purpose: ArtifactPurpose,
) -> Result<Option<(String, String)>, B3Error> {
    if path.is_empty() {
        return Ok(None);
    }
    let invalid = || {
        fail(
            "VERIFY_RECOVERY_FAIL: invalid destination for selected run",
            1,
        )
    };
    let (full, _) = resolve_artifact_path(repo_root, path, purpose).ok_or_else(invalid)?;
    let case_ins = cfg!(any(windows, target_os = "macos"))
        || crate::git::test_repo_case_insensitive(repo_root);
    if !is_strict_descendant(&full, run_dir, case_ins) {
        return Err(invalid());
    }
    let display = super::paths::canonical_display_path(&full).replace('\\', "/");
    Ok(Some((
        sha256_bytes_hex(display.to_lowercase().as_bytes()),
        display,
    )))
}

/// A fail-closed, per-run execution claim, held through terminal receipt
/// publication. Short lifecycle mutation locks are held only for acquisition;
/// unrelated verification identities may execute without serializing the run.
struct VerifyExecutionClaim {
    path: PathBuf,
    token: String,
}

impl VerifyExecutionClaim {
    fn is_current(&self) -> bool {
        !crate::fs::has_reparse_in_path_steps(&self.path, &self.path)
            && crate::fs::read_small_nonlink_file(&self.path).as_deref() == Some(&self.token)
    }

    fn acquire(run_dir: &Path, key: &str, root: &Path) -> Result<Self, B3Error> {
        Self::acquire_with_prefix(run_dir, ACTIVE_CLAIM_PREFIX, key, Some(root))
    }

    #[cfg(test)]
    fn acquire_destination(
        run_dir: &Path,
        destination: &Path,
        bound_attempt: Option<&super::paths::BoundDispatchRecord>,
        lease_case_ins: bool,
    ) -> Result<Self, B3Error> {
        Self::acquire_destination_for_root(
            run_dir,
            destination,
            bound_attempt,
            lease_case_ins,
            None,
        )
    }

    fn acquire_destination_for_root(
        run_dir: &Path,
        destination: &Path,
        bound_attempt: Option<&super::paths::BoundDispatchRecord>,
        lease_case_ins: bool,
        root: Option<&Path>,
    ) -> Result<Self, B3Error> {
        // The artifact resolver already validates containment and links. Use
        // the canonical existing prefix and conservative case folding so a
        // case-only variant cannot acquire a separate publication reservation.
        let identity = super::paths::canonical_display_path(destination)
            .replace('\\', "/")
            .to_lowercase();
        let destination_key = crate::fs::sha256_bytes_hex(identity.as_bytes());
        let mut key = destination_key.clone();
        let mut superseded_keys = std::collections::HashSet::new();
        // The caller holds the repo and namespace locks and has rechecked
        // its exact write lease. A native successor can use a distinct
        // reservation only when the preceding same-task attempt is recorded
        // terminal; the existing terminal write-lease recheck then refuses
        // the old writer. Never delete or replace its token (its own Drop
        // may still be running), and never infer revocation from PID/time.
        if let Some(current) = bound_attempt.filter(|r| r.attempt_seq.is_some()) {
            if super::paths::read_run_schema_mode(run_dir)?
                == super::paths::RunSchemaMode::AttemptAwareV2
            {
                let records = super::paths::load_dispatch_records(run_dir)?;
                // Parent's native lease may remain valid across its worker's
                // Active→Completed transition. The locked write-lease check
                // has already applied the actual caller's stricter policy.
                let live = records
                    .iter()
                    .map(super::paths::BoundDispatchRecord::from_record)
                    .find(|r| r.same_record_for_parent_lease(current, lease_case_ins))
                    .ok_or_else(|| {
                        fail(
                            "STATE_OWNERSHIP: verification destination attempt changed",
                            1,
                        )
                    })?;
                key.push('-');
                key.push_str(&crate::fs::sha256_bytes_hex(current.attempt_id.as_bytes()));
                if live.state.is_active() {
                    for older in records.iter().filter(|r| {
                        r.task_id == current.task_id
                            && r.attempt_seq < current.attempt_seq
                            && !r.state.is_active()
                    }) {
                        superseded_keys.insert(format!(
                            "{DESTINATION_CLAIM_PREFIX}{destination_key}-{}.lock",
                            crate::fs::sha256_bytes_hex(older.attempt_id.as_bytes())
                        ));
                    }
                }
            }
        }
        let base_name = format!("{DESTINATION_CLAIM_PREFIX}{destination_key}");
        let bare_name = format!("{base_name}.lock");
        let attempt_prefix = format!("{base_name}-");
        for (name, _, _, logical) in read_verification_claims(run_dir)? {
            if logical
                .as_ref()
                .is_some_and(|(r, l)| r == &destination_key || l == &destination_key)
            {
                return Err(fail(
                    "VERIFY_RUNNING: artifact destination reserved by recoverable cohort",
                    2,
                ));
            }
            if (name == bare_name || name.starts_with(&attempt_prefix))
                && !superseded_keys.contains(&name)
            {
                return Err(fail(
                    "VERIFY_RUNNING: artifact destination is reserved (active or abandoned); no receipt accepted; retry after the owner exits or explicit recovery",
                    2,
                ));
            }
        }
        Self::acquire_with_prefix(run_dir, DESTINATION_CLAIM_PREFIX, &key, root)
    }

    fn acquire_with_prefix(
        run_dir: &Path,
        prefix: &str,
        key: &str,
        root: Option<&Path>,
    ) -> Result<Self, B3Error> {
        let path = run_dir.join(format!("{prefix}{key}.lock"));
        if !is_safe_existing_nonlink_dir(run_dir)
            || crate::fs::has_reparse_in_path_steps(run_dir, &path)
        {
            return Err(fail(
                "VERIFY_RUN_FAIL: unsafe active verification claim path",
                1,
            ));
        }
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let token = format!(
            "b3-verify-active-v1:{nanos}:{}",
            crate::fs::next_tmp_suffix()
        );
        let token = if let Some(root) = root {
            let root = root
                .to_str()
                .ok_or_else(|| fail("VERIFY_RUN_FAIL: non-UTF-8 verification worktree", 1))?;
            let root = super::paths::exact_worker_root_path(root);
            if !super::paths::is_safe_abs_worker_root(&root) {
                return Err(fail("VERIFY_RUN_FAIL: unsafe verification worktree", 1));
            }
            let token = format!(
                "{}\nroot={root}",
                token.replacen("b3-verify-active-v1:", "b3-verify-active-v2:", 1)
            );
            if token.len() > 4096 {
                return Err(fail(
                    "VERIFY_RUN_FAIL: oversized verification worktree claim",
                    1,
                ));
            }
            token
        } else {
            token
        };
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(mut f) => {
                // On interrupted/failed publication, a partial claim remains
                // fail-closed. Never delete a claim we cannot authenticate.
                f.write_all(token.as_bytes()).map_err(|e| {
                    fail(
                        format!("VERIFY_RUN_FAIL: cannot write active verification claim: {e}"),
                        1,
                    )
                })?;
                Ok(Self { path, token })
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if crate::fs::read_small_nonlink_file(&path)
                    .is_some_and(|s| valid_active_claim_token(&s))
                {
                    Err(fail(
                        if prefix == DESTINATION_CLAIM_PREFIX {
                            "VERIFY_RUNNING: artifact destination is reserved (active or abandoned); no receipt accepted; retry after the owner exits or explicit recovery"
                        } else {
                            "VERIFY_RUNNING: equivalent execution is reserved (active or abandoned); no receipt accepted; retry after the owner exits or explicit recovery"
                        },
                        2,
                    ))
                } else {
                    Err(fail(
                        "VERIFY_RUN_FAIL: unsafe or malformed active verification claim",
                        1,
                    ))
                }
            }
            Err(e) => Err(fail(
                format!("VERIFY_RUN_FAIL: cannot acquire active verification claim: {e}"),
                1,
            )),
        }
    }
}

impl Drop for VerifyExecutionClaim {
    fn drop(&mut self) {
        if self.is_current() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Native narrowly bounded recovery of a V3 interrupted verification before
/// any writer was admitted. Preview and mutation share the same validation.
pub fn recover_verification_prelaunch(
    repo_root: &str,
    namespace: &str,
    run_id: &str,
    receipt: &str,
    log: &str,
    generation: &str,
    preview: bool,
) -> Result<(String, i32), B3Error> {
    recovery::recover(
        &normalize_repo_root(repo_root)?,
        namespace,
        run_id,
        receipt,
        log,
        generation,
        preview,
    )
}

#[cfg(all(test, windows))]
fn recovery_test_prelaunch_barrier() {
    // Only the dedicated subprocess fixture sets this thread-local hook.
    RECOVERY_TEST_BARRIER.with(|hook| {
        if let Some(f) = hook.borrow_mut().take() {
            f();
        }
    });
}
#[cfg(all(test, windows))]
std::thread_local! {
    static RECOVERY_TEST_BARRIER: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = std::cell::RefCell::new(None);
    static RECOVERY_TEST_RELEASE_BARRIER: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = std::cell::RefCell::new(None);
}

#[cfg(all(test, windows))]
fn recovery_test_release_barrier() {
    RECOVERY_TEST_RELEASE_BARRIER.with(|hook| {
        if let Some(f) = hook.borrow_mut().take() {
            f();
        }
    });
}

/// Recheck the exact reservation cohort acquired at admission, not merely the
/// current run or attempt identity. Call under the namespace mutation lock
/// before managed artifact mutation; no claim replacement or recovery occurs.
fn validate_verify_reservations(
    managed: bool,
    coordinated: bool,
    destinations: Option<&(VerifyExecutionClaim, VerifyExecutionClaim)>,
    execution: Option<&VerifyExecutionClaim>,
) -> Result<(), B3Error> {
    let valid = match (managed, destinations) {
        (false, None) => !coordinated && execution.is_none(),
        (true, Some((receipt, log))) => {
            coordinated == execution.is_some()
                && receipt.is_current()
                && log.is_current()
                && execution.map_or(true, VerifyExecutionClaim::is_current)
        }
        _ => false,
    };
    if !valid {
        return Err(fail(
            "VERIFY_RUN_FAIL: exact verification reservation set changed or is unavailable",
            1,
        ));
    }
    Ok(())
}

fn is_strict_descendant(cand: &Path, base: &Path, case_ins: bool) -> bool {
    path_is_same_or_descendant(cand, base, case_ins)
        && !path_is_same_or_descendant(base, cand, case_ins)
}

fn is_windows_drive_relative_str(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && !matches!(b.get(2), Some(b'/' | b'\\'))
}

fn sanitize_receipt_single_line(raw: &str) -> String {
    let clean = strip_unsafe_control_chars(raw).replace('\t', " ");
    normalize_single_line_ws(&clean)
}

/// Validates `--test-results-file`: rejects control chars, UNC/network paths, drive-relative paths,
/// `..`, ancestor symlinks/reparse points, reserved B3 extensions, any path inside a repo checkout,
/// and any B3 state path outside `<state_root>/.spool`; requires the file to be a strict descendant
/// of the verified spool directory or `<state_root>/.spool`.
fn resolve_safe_test_results_file(
    repo_root: &Path,
    full_receipt: &Path,
    full_log: &Path,
    raw: &str,
) -> Result<PathBuf, B3Error> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.ends_with('/')
        || trimmed.ends_with('\\')
        || crate::fs::has_control_chars(trimmed)
        || crate::fs::is_unc_or_network_path(trimmed, Path::new(trimmed))
        || is_windows_drive_relative_str(trimmed)
    {
        return Err(fail(
            "VERIFY_RUN_FAIL: invalid --test-results-file (control char, UNC, trailing separator, or drive-relative path)",
            1,
        ));
    }
    let raw_path = Path::new(trimmed);
    for comp in raw_path.components() {
        match comp {
            std::path::Component::ParentDir => {
                return Err(fail(
                    "VERIFY_RUN_FAIL: --test-results-file must not contain '..' segments",
                    1,
                ));
            }
            std::path::Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.ends_with('.') || s.ends_with(' ') || s.contains(':') {
                    return Err(fail(
                        "VERIFY_RUN_FAIL: --test-results-file contains unsafe segment (trailing dot/space or ':')",
                        1,
                    ));
                }
            }
            _ => {}
        }
    }
    let joined = if raw_path.is_absolute() {
        raw_path.to_path_buf()
    } else {
        repo_root.join(raw_path)
    };
    // Expand Windows 8.3 short paths so short/long aliases share the exact same lock path.
    let full = crate::fs::expand_windows_long_existing_prefix(&joined);
    if crate::fs::has_reparse_in_path_steps(repo_root, &full) {
        return Err(fail(
            "VERIFY_RUN_FAIL: --test-results-file traverses symlink or reparse point",
            1,
        ));
    }
    // Reject existing symlinks or non-files (e.g. directories) BEFORE acquiring lock or deleting receipts.
    match std::fs::symlink_metadata(&full) {
        Ok(meta) if is_reparse_or_symlink_meta(&meta) || !meta.is_file() => {
            return Err(fail(
                "VERIFY_RUN_FAIL: --test-results-file must not target an existing symlink or non-file",
                1,
            ));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(fail(
                format!("VERIFY_RUN_FAIL: cannot inspect --test-results-file: {e}"),
                1,
            ));
        }
    }
    let case_ins = cfg!(windows)
        || cfg!(target_os = "macos")
        || crate::git::test_repo_case_insensitive(repo_root);
    let (common_dir, checkout_roots) = collect_same_repo_checkout_roots(repo_root);
    if is_inside_same_repo_checkout(&full, &checkout_roots, common_dir.as_deref(), case_ins) {
        return Err(fail(
            "VERIFY_RUN_FAIL: --test-results-file must reside outside repo checkouts (use temp/spool dir)",
            1,
        ));
    }
    if path_is_same_or_descendant(&full, full_receipt, case_ins)
        || path_is_same_or_descendant(&full, full_log, case_ins)
    {
        return Err(fail(
            "VERIFY_RUN_FAIL: --test-results-file must not collide with receipt or log path",
            1,
        ));
    }
    if let Some(ext) = full.extension().and_then(|e| e.to_str()) {
        if matches!(
            ext.to_ascii_lowercase().as_str(),
            "verify" | "receipt" | "dispatch" | "manifest" | "md" | "log" | "b3-lock"
        ) {
            return Err(fail(
                "VERIFY_RUN_FAIL: --test-results-file uses reserved B3 artifact extension",
                1,
            ));
        }
    }
    if let Some(fname) = full.file_name().and_then(|n| n.to_str()) {
        let low = fname.to_ascii_lowercase();
        if low.starts_with("b3-spool-") || low.starts_with("b3-test-results-") {
            return Err(fail(
                "VERIFY_RUN_FAIL: --test-results-file must not target internal b3 spool files",
                1,
            ));
        }
    }
    let state_root = super::paths::resolve_repo_state_root(repo_root).map_err(|e| {
        fail(
            format!(
                "VERIFY_RUN_FAIL: cannot resolve repo state root for --test-results-file: {}",
                e.message
            ),
            1,
        )
    })?;
    let state_results_spool = state_root.join(".spool").join("results");
    let in_state_results_spool = is_strict_descendant(&full, &state_results_spool, case_ins);
    if path_is_same_or_descendant(&full, &state_root, case_ins) && !in_state_results_spool {
        return Err(fail(
            "VERIFY_RUN_FAIL: --test-results-file must not target B3 state files outside .spool/results",
            1,
        ));
    }
    if let Some(state_base) = state_root.parent() {
        if path_is_same_or_descendant(&full, state_base, case_ins) && !in_state_results_spool {
            return Err(fail(
                "VERIFY_RUN_FAIL: --test-results-file must not target B3 state directory outside repo .spool/results",
                1,
            ));
        }
    }
    let in_spool_subdir = resolve_verify_spool_dir(repo_root, full_log).is_some_and(|sd| {
        is_strict_descendant(&full, &sd, case_ins)
            && full
                .parent()
                .is_some_and(|p| is_strict_descendant(p, &sd, case_ins))
    });
    if !in_spool_subdir && !in_state_results_spool {
        return Err(fail(
            "VERIFY_RUN_FAIL: --test-results-file must reside inside a dedicated subdir of verified temp/spool or repo .spool/results",
            1,
        ));
    }
    Ok(full)
}

fn read_bounded_utf8_file(path: &Path, max_bytes: usize) -> Result<String, String> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err("missing_results_file".to_string());
        }
        Err(_) => return Err("unsafe_results_file".to_string()),
        Ok(_) => {}
    }
    let disp = super::paths::display_clean(path);
    let mut file = super::paths::open_nonlink_file_unbounded(path, &disp, "VERIFY_RUN_FAIL")
        .map_err(|_| {
            if std::fs::symlink_metadata(path)
                .err()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                "missing_results_file".to_string()
            } else {
                "unsafe_results_file".to_string()
            }
        })?;
    let mut buf = Vec::new();
    let mut limited = (&mut file).take((max_bytes + 1) as u64);
    limited
        .read_to_end(&mut buf)
        .map_err(|_| "unreadable_results_file".to_string())?;
    if buf.len() > max_bytes {
        return Err("results_stream_too_large".to_string());
    }
    String::from_utf8(buf).map_err(|_| "non_utf8_results_stream".to_string())
}

fn read_captured_stdout_bounded(
    out_buf: &[u8],
    out_file: &mut Option<std::fs::File>,
    max_bytes: usize,
) -> Result<String, String> {
    if let Some(f) = out_file.as_mut() {
        f.seek(SeekFrom::Start(0))
            .map_err(|_| "unreadable_stdout_spool".to_string())?;
        let mut buf = Vec::new();
        let mut limited = f.take((max_bytes + 1) as u64);
        limited
            .read_to_end(&mut buf)
            .map_err(|_| "unreadable_stdout_spool".to_string())?;
        let _ = f.seek(SeekFrom::Start(0));
        if buf.len() > max_bytes {
            return Err("results_stream_too_large".to_string());
        }
        String::from_utf8(buf).map_err(|_| "non_utf8_results_stream".to_string())
    } else {
        if out_buf.len() > max_bytes {
            return Err("results_stream_too_large".to_string());
        }
        String::from_utf8(out_buf.to_vec()).map_err(|_| "non_utf8_results_stream".to_string())
    }
}

#[allow(clippy::too_many_arguments, dead_code)]
fn verify_run_with_options_with_cfg_reader(
    repo_root_raw: &str,
    verify_cmd: &str,
    receipt_path: &str,
    task_id: &str,
    scope: &str,
    relevant_paths: &str,
    ignore_dirty_paths: &str,
    log_path: &str,
    reuse_from: &str,
    timeout_ms: Option<u64>,
    read_ign_cfg: IgnoredConfigReader<'_>,
) -> Result<(String, i32), B3Error> {
    verify_run_with_options_with_cfg_reader_and_cases(
        repo_root_raw,
        verify_cmd,
        receipt_path,
        task_id,
        scope,
        relevant_paths,
        ignore_dirty_paths,
        log_path,
        reuse_from,
        timeout_ms,
        VerifyCaseOptions::default(),
        read_ign_cfg,
    )
}

#[allow(clippy::too_many_arguments)]
fn verify_run_with_options_with_cfg_reader_and_cases(
    repo_root_raw: &str,
    verify_cmd: &str,
    receipt_path: &str,
    task_id: &str,
    scope: &str,
    relevant_paths: &str,
    ignore_dirty_paths: &str,
    log_path: &str,
    reuse_from: &str,
    timeout_ms: Option<u64>,
    case_opts: VerifyCaseOptions<'_>,
    read_ign_cfg: IgnoredConfigReader<'_>,
) -> Result<(String, i32), B3Error> {
    if verify_cmd.trim().is_empty() {
        return Err(fail("VERIFY_RUN_FAIL: missing --verify-cmd", 1));
    }
    if receipt_path.trim().is_empty() {
        return Err(fail("VERIFY_RUN_FAIL: missing --receipt-path", 1));
    }
    let parsed_required_cases = parse_required_cases(case_opts.required_cases)
        .map_err(|e| fail(format!("VERIFY_RUN_FAIL: invalid --required-case: {e}"), 1))?;
    if parsed_required_cases.is_empty()
        && (!case_opts.test_results_format.trim().is_empty()
            || !case_opts.test_results_file.trim().is_empty())
    {
        return Err(fail(
            "VERIFY_RUN_FAIL: --test-results-format and --test-results-file require --required-case",
            1,
        ));
    }
    // R1-4: Validate --test-results-format before resolving, locking, or clearing --test-results-file
    // so an unusable format never mutates or deletes an existing file.
    if !case_opts.test_results_file.trim().is_empty()
        && TestResultsFormat::parse(case_opts.test_results_format.trim()).is_none()
    {
        return Err(fail(
            "VERIFY_RUN_FAIL: --test-results-file requires a supported --test-results-format (node-test-events|b3-test-results-v1)",
            1,
        ));
    }

    let repo_root = normalize_repo_root(repo_root_raw)?;
    let Some((full_receipt, receipt_rel)) =
        resolve_artifact_path(&repo_root, receipt_path, ArtifactPurpose::VerifyReceipt)
    else {
        return Err(fail("VERIFY_RUN_FAIL: invalid receipt_path", 1));
    };
    if full_receipt.is_dir() {
        return Err(fail("VERIFY_RUN_FAIL: invalid receipt_path", 1));
    }

    let eff_log_arg = if log_path.trim().is_empty() {
        format!("{receipt_rel}.log")
    } else {
        log_path.to_string()
    };
    let Some((full_log, log_rel)) =
        resolve_artifact_path(&repo_root, &eff_log_arg, ArtifactPurpose::VerifyLog)
    else {
        return Err(fail("VERIFY_RUN_FAIL: invalid log_path", 1));
    };
    if full_log.is_dir() {
        return Err(fail("VERIFY_RUN_FAIL: invalid log_path", 1));
    }
    let eff_task_id = {
        let s = normalize_single_line_ws(task_id);
        if s.is_empty() {
            "unknown".to_string()
        } else {
            s
        }
    };
    let repo_case_ins = crate::git::test_repo_case_insensitive(&repo_root);
    let scoped_task = (!task_id.trim().is_empty()).then_some(eff_task_id.as_str());
    if scoped_task.is_none() {
        // B3: Refuse omitted --task-id when targeting a task-owned receipt/log inside a registered
        // run so an assigned worker never publishes `task_id=unknown` and locks itself out on retry.
        if let Some(run_dir) = super::paths::run_dir_for_artifact(&repo_root, &full_receipt)
            .or_else(|| super::paths::run_dir_for_artifact(&repo_root, &full_log))
        {
            let known_ids = super::paths::read_run_task_ids(&run_dir).unwrap_or_default();
            if !known_ids.is_empty() {
                let ci = cfg!(any(windows, target_os = "macos")) || repo_case_ins;
                let leaf_matches = |p: &Path| {
                    p.file_name().and_then(|n| n.to_str()).is_some_and(|leaf| {
                        known_ids.iter().any(|tid| {
                            super::paths::artifact_leaf_owner_match(leaf, tid, &known_ids, ci)
                        })
                    })
                };
                if leaf_matches(&full_receipt) || leaf_matches(&full_log) {
                    return Err(fail(
                        "VERIFY_RUN_FAIL: --task-id is required for task-owned verify artifacts",
                        1,
                    ));
                }
            }
        }
    }
    // SEC-02 / P2 #5 / P3 #12: Validate B3_DISPATCH_ATTEMPT_ID strictly (fail closed on
    // non-UTF-8 or conflict with --attempt-id, and require --task-id whenever attempt_id is set).
    let env_attempt_opt = match std::env::var("B3_DISPATCH_ATTEMPT_ID") {
        Ok(v) if !v.trim().is_empty() => Some(v.trim().to_string()),
        Ok(_) | Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => {
            return Err(fail(
                "VERIFY_RUN_FAIL: B3_DISPATCH_ATTEMPT_ID contains non-UTF-8 data",
                1,
            ));
        }
    };
    let cli_attempt_opt =
        (!case_opts.attempt_id.trim().is_empty()).then(|| case_opts.attempt_id.trim().to_string());
    let explicit_attempt = match (cli_attempt_opt, env_attempt_opt) {
        (Some(cli_raw), Some(env_raw)) => {
            let cli_p = super::paths::DispatchAttemptId::parse(&cli_raw).map_err(|_| {
                fail(
                    format!("VERIFY_RUN_FAIL: invalid --attempt-id '{cli_raw}'"),
                    1,
                )
            })?;
            let env_p = super::paths::DispatchAttemptId::parse(&env_raw).map_err(|_| {
                fail(
                    format!("VERIFY_RUN_FAIL: invalid B3_DISPATCH_ATTEMPT_ID '{env_raw}'"),
                    1,
                )
            })?;
            if cli_p != env_p {
                return Err(fail(
                    format!(
                        "STATE_OWNERSHIP: --attempt-id '{}' conflicts with B3_DISPATCH_ATTEMPT_ID '{}'",
                        cli_p.as_string(),
                        env_p.as_string()
                    ),
                    1,
                ));
            }
            Some(cli_p)
        }
        (Some(raw), None) => Some(
            super::paths::DispatchAttemptId::parse(&raw)
                .map_err(|_| fail(format!("VERIFY_RUN_FAIL: invalid --attempt-id '{raw}'"), 1))?,
        ),
        (None, Some(raw)) => Some(super::paths::DispatchAttemptId::parse(&raw).map_err(|_| {
            fail(
                format!("VERIFY_RUN_FAIL: invalid B3_DISPATCH_ATTEMPT_ID '{raw}'"),
                1,
            )
        })?),
        (None, None) => None,
    };
    if let Some(ref parsed) = explicit_attempt {
        match scoped_task {
            Some(tid) if parsed.task_id == tid => {}
            Some(tid) => {
                return Err(fail(
                    format!(
                        "VERIFY_RUN_FAIL: --attempt-id '{}' does not match --task-id '{tid}'",
                        parsed.as_string()
                    ),
                    1,
                ));
            }
            None => {
                return Err(fail(
                    "VERIFY_RUN_FAIL: --attempt-id / B3_DISPATCH_ATTEMPT_ID requires --task-id",
                    1,
                ));
            }
        }
    }
    let init_auth = super::paths::authorize_verify_write_targets_with_attempt(
        &repo_root,
        &full_receipt,
        &full_log,
        scoped_task,
        explicit_attempt.as_ref(),
        None,
        repo_case_ins,
    )?;
    // Receipt and log destinations must always belong to the same canonical run (both for fresh
    // execution and cross-run `--reuse-from`, which materializes destination-run logs).
    if !init_auth.same_canonical_run {
        return Err(fail(
            format!(
                "VERIFY_RUN_FAIL: fresh receipt ({receipt_rel}) and log ({log_rel}) must belong to the same canonical run"
            ),
            1,
        ));
    }
    let write_lease = init_auth.lease;
    let receipt_run = init_auth.run_dir;
    let dest_schema_mode = init_auth.schema_mode;
    let init_live_plan = init_auth.live_plan;
    let dest_run_id = receipt_run
        .as_deref()
        .and_then(|rr| rr.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string();
    match std::env::var("B3_RUN_ID") {
        Ok(v) if !v.trim().is_empty() => {
            let env_rid = v.trim();
            if !super::paths::valid_run_id(env_rid) {
                return Err(fail(
                    format!("STATE_OWNERSHIP: invalid B3_RUN_ID '{env_rid}'"),
                    1,
                ));
            }
            if dest_run_id.is_empty() || !super::paths::run_id_eq(env_rid, &dest_run_id) {
                return Err(fail(
                    format!(
                        "STATE_OWNERSHIP: B3_RUN_ID '{env_rid}' does not match destination run '{}'",
                        if dest_run_id.is_empty() {
                            "none"
                        } else {
                            dest_run_id.as_str()
                        }
                    ),
                    1,
                ));
            }
        }
        Ok(_) | Err(std::env::VarError::NotPresent) => {}
        Err(std::env::VarError::NotUnicode(_)) => {
            return Err(fail(
                "STATE_OWNERSHIP: B3_RUN_ID contains non-UTF-8 data",
                1,
            ));
        }
    }
    let emit_v2_identity =
        receipt_run.is_none() || dest_schema_mode == super::paths::RunSchemaMode::AttemptAwareV2;
    let bound_dispatch_rec = write_lease.bound_dispatch_record().cloned();
    let mut loaded_plan_for_comma: Option<super::plan::CanonicalPlan> = None;
    let mut approach_validated = false;
    let (dest_plan_fp, dest_contract_fp) = if emit_v2_identity {
        let mut plan_fp = String::new();
        let mut contract_fp = bound_dispatch_rec
            .as_ref()
            .map(|b| b.dispatch_fingerprint.clone())
            .unwrap_or_default();
        if let Some(rr) = receipt_run.as_deref() {
            let is_rs = run_dir_is_research(rr);
            let live_plan_tuple = match init_live_plan {
                Some(t) => Some(t),
                None => super::paths::load_live_plan_task_fps_with_plan(rr, is_rs)?,
            };
            let live_fps_ref = live_plan_tuple.as_ref().map(|(_, _, fps)| fps);
            if let Some(ref brec) = bound_dispatch_rec {
                validate_bound_dispatch_live_fps(live_fps_ref, brec)?;
            }
            super::paths::validate_run_approach_artifacts(rr, is_rs, "DISPATCH_FAIL")?;
            approach_validated = true;
            if let Some((plan, _, fps)) = live_plan_tuple {
                plan_fp = plan.whole_plan_fingerprint.clone();
                if contract_fp.is_empty() {
                    if let Some(tid) = scoped_task {
                        if let Some(tfp) = fps.get(tid) {
                            contract_fp = tfp.clone();
                        }
                    }
                }
                if relevant_paths.contains(',') {
                    loaded_plan_for_comma = Some(plan);
                }
            }
        }
        (plan_fp, contract_fp)
    } else {
        (String::new(), String::new())
    };
    let recheck_write_targets = || -> Result<bool, B3Error> {
        let auth = super::paths::authorize_verify_write_targets_with_attempt(
            &repo_root,
            &full_receipt,
            &full_log,
            scoped_task,
            explicit_attempt.as_ref(),
            Some(&write_lease),
            repo_case_ins,
        )?;
        if emit_v2_identity {
            if let (Some(rr), Some(brec)) = (receipt_run.as_deref(), bound_dispatch_rec.as_ref()) {
                // Worker authorization already validated live plan FPs against the bound dispatch.
                if auth.live_plan.is_none() {
                    let live_fps =
                        super::paths::load_live_plan_task_fps(rr, run_dir_is_research(rr))?;
                    validate_bound_dispatch_live_fps(live_fps.as_ref(), brec)?;
                }
            }
        }
        Ok(auth.has_registered_tasks)
    };
    let acquire_verify_mutation_lock =
        || -> Result<Option<super::runs::StateLockGuard>, B3Error> {
            match verify_run_lock_dir(&repo_root, &full_receipt)? {
                Some(ns_dir) => Ok(Some(super::runs::StateLockGuard::acquire(
                    &ns_dir,
                    "VERIFY_RUN_FAIL",
                )?)),
                None => Ok(None),
            }
        };
    let eff_scope = {
        let s = normalize_single_line_ws(scope);
        if s.is_empty() {
            "scoped".to_string()
        } else {
            s
        }
    };

    let known_comma_paths = if relevant_paths.contains(',') {
        if !approach_validated {
            if let Some(rr) = receipt_run.as_deref() {
                super::paths::validate_run_approach_artifacts(
                    rr,
                    run_dir_is_research(rr),
                    "DISPATCH_FAIL",
                )?;
            }
        }
        if let Some(ref plan) = loaded_plan_for_comma {
            super::runs::collect_plan_comma_paths(Some(plan))
        } else {
            match receipt_run.as_deref() {
                Some(rr) => {
                    let plan_opt = super::paths::load_validated_run_plan(
                        rr,
                        run_dir_is_research(rr),
                        "DISPATCH_FAIL",
                        None,
                    )?
                    .map(|(p, _)| p);
                    super::runs::collect_plan_comma_paths(plan_opt.as_ref())
                }
                None => Vec::new(),
            }
        }
    } else {
        Vec::new()
    };
    crate::fs::reject_literal_comma_csv(
        relevant_paths,
        &[repo_root.as_path()],
        &known_comma_paths,
        "VERIFY_RUN_FAIL",
    )?;
    let ignored = split_path_csv_checked(ignore_dirty_paths, "VERIFY_RUN_FAIL", true, None)?;
    if !parsed_required_cases.is_empty() && !ignored.is_empty() {
        let req_files: Vec<String> = parsed_required_cases
            .iter()
            .map(|c| c.file.clone())
            .collect();
        let excluded = find_ignored_required_case_files(&repo_root, &req_files, &ignored);
        if !excluded.is_empty() {
            return Err(fail(
                format!(
                    "VERIFY_RUN_FAIL: --ignore-dirty-paths cannot exclude required_case file ({})",
                    excluded.join(",")
                ),
                1,
            ));
        }
    }
    let mut rel_arr = split_path_csv_checked(relevant_paths, "VERIFY_RUN_FAIL", false, None)?;

    // R1-1: Auto-include required-case test files in the read/fingerprint scope of scoped runs
    // (never expanding write ownership) so editing/skipping/deleting a required test invalidates
    // the receipt. If a required-case filename contains a literal comma (incompatible with CSV
    // relevant_paths), fall back safely to ALL scope.
    if !parsed_required_cases.is_empty() && !rel_arr.is_empty() && !rel_arr.iter().any(|p| p == ".")
    {
        if parsed_required_cases.iter().any(|c| c.file.contains(',')) {
            rel_arr.clear();
        } else {
            let current_csv = rel_arr.join(",");
            for c in &parsed_required_cases {
                if validate_receipt_covers_paths(&current_csv, std::slice::from_ref(&c.file))
                    .is_some()
                    && !rel_arr.iter().any(|p| p == &c.file)
                {
                    rel_arr.push(c.file.clone());
                }
            }
        }
    }

    if eff_scope.eq_ignore_ascii_case("full")
        && !rel_arr.is_empty()
        && !rel_arr.iter().any(|p| p == ".")
    {
        return Err(fail(
            "VERIFY_RUN_FAIL: --scope full cannot be narrowed with --relevant-paths",
            1,
        ));
    }

    let eff_timeout_ms = resolve_verify_timeout_ms(timeout_ms)?;

    let has_reuse = !reuse_from.trim().is_empty();
    if has_reuse {
        check_case_collision(&full_receipt, "receipt")?;
        check_dest_receipt_task_id(&full_receipt, &eff_task_id, &receipt_rel)?;
    }

    // All run-local publications reserve their receipt and log destinations.
    // Auto-reuse additionally reserves the execution identity before scanning
    // completed evidence. A distinct command/tree may still execute in parallel
    // when its destinations are distinct, but cannot replace an active writer.
    if case_opts.recoverable_prelaunch
        && (!cfg!(windows)
            || !matches!(
                &write_lease,
                super::paths::VerifyWriteLease::Parent {
                    bound_attempt: None,
                    ..
                }
            )
            || receipt_run.is_none()
            || has_reuse
            || !parsed_required_cases.is_empty())
    {
        return Err(fail(
            "VERIFY_RECOVERY_FAIL: recoverable-prelaunch requires Windows inline Parent, run-local destinations, no reuse or required/raw results",
            2,
        ));
    }
    // Declared before member claim guards: custody survives their cleanup.
    #[cfg(windows)]
    let mut recoverable_group = None;
    let (destination_claims, execution_claim, coordinated_key) = if let Some(run_dir) =
        receipt_run.as_deref()
    {
        let invocation = if reuse_from.trim() == "auto" || case_opts.recoverable_prelaunch {
            let snapshot = get_tree_fingerprint_snapshot(
                &repo_root,
                &rel_arr,
                &ignored,
                "",
                true,
                read_ign_cfg,
            )?;
            Some(verify_execution_claim_key(
                &repo_root,
                &snapshot,
                verify_cmd,
                &eff_scope,
                &ignored,
                eff_timeout_ms,
                &parsed_required_cases,
                &case_opts,
            )?)
        } else {
            None
        };
        let key = if reuse_from.trim() == "auto" {
            invocation.clone()
        } else {
            None
        };
        let ns_dir = verify_run_lock_dir(&repo_root, &full_receipt)?
            .ok_or_else(|| fail("VERIFY_RUN_FAIL: run has no validated namespace lock", 1))?;
        // Serialize admission with dispatch, replacement, adoption and
        // prune in the existing repo→namespace lock order. The actual
        // command and terminal publication hold no repository lock.
        let (_repo_lock, _ns_lock) =
            super::runs::acquire_repo_and_ns_locks(&ns_dir, "VERIFY_RUN_FAIL")?;
        recheck_write_targets()?;
        let state_root = ns_dir
            .parent()
            .ok_or_else(|| fail("VERIFY_RUN_FAIL: run has no state root", 1))?;
        let ns = ns_dir
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| fail("VERIFY_RUN_FAIL: run has no namespace identity", 1))?;
        let wt_root = super::paths::checked_wt_root(&repo_root)?;
        super::runs::ensure_worktree_not_reserved_by_active_dispatch(
            state_root,
            &wt_root,
            Some((ns, &dest_run_id)),
            matches!(&write_lease, super::paths::VerifyWriteLease::Worker { .. }),
            false,
            "VERIFY_RUN_FAIL",
        )?;
        #[cfg(windows)]
        if case_opts.recoverable_prelaunch {
            recoverable_group = Some(recovery::Guard::create(
                run_dir,
                &wt_root,
                &full_receipt,
                &full_log,
                &eff_task_id,
                invocation
                    .as_deref()
                    .ok_or_else(|| fail("VERIFY_RECOVERY_FAIL: missing invocation identity", 2))?,
            )?);
        }
        let execution_claim = key
            .as_ref()
            .map(|key| VerifyExecutionClaim::acquire(run_dir, key, &wt_root))
            .transpose()?;
        let lease_case_ins = cfg!(any(windows, target_os = "macos")) || repo_case_ins;
        #[cfg(windows)]
        let recoverable_members = recoverable_group
            .as_ref()
            .map(|group| group.acquire_members(run_dir))
            .transpose()?;
        #[cfg(not(windows))]
        let recoverable_members: Option<(VerifyExecutionClaim, VerifyExecutionClaim)> = None;
        let (receipt_claim, log_claim) = if let Some(members) = recoverable_members {
            members
        } else {
            let receipt_claim = VerifyExecutionClaim::acquire_destination_for_root(
                run_dir,
                &full_receipt,
                bound_dispatch_rec.as_ref(),
                lease_case_ins,
                Some(&wt_root),
            )?;
            let log_claim = VerifyExecutionClaim::acquire_destination_for_root(
                run_dir,
                &full_log,
                bound_dispatch_rec.as_ref(),
                lease_case_ins,
                Some(&wt_root),
            )?;
            (receipt_claim, log_claim)
        };
        (Some((receipt_claim, log_claim)), execution_claim, key)
    } else {
        (None, None, None)
    };
    // No managed artifact mutation or command execution can occur before
    // this durable transition. Process death before it is recoverable;
    // anything after it remains fail-closed without descendant proof.
    #[cfg(windows)]
    if let Some(group) = &recoverable_group {
        #[cfg(test)]
        recovery_test_prelaunch_barrier();
        let _ns_lock = acquire_verify_mutation_lock()?;
        recheck_write_targets()?;
        group.arm()?;
    }
    let coordinated = coordinated_key.is_some();
    let recheck_reservations = || {
        #[cfg(windows)]
        if let Some(group) = &recoverable_group {
            group.validate_armed()?;
        }
        validate_verify_reservations(
            receipt_run.is_some(),
            coordinated,
            destination_claims.as_ref(),
            execution_claim.as_ref(),
        )
    };
    let recheck_reserved_write_targets = || -> Result<bool, B3Error> {
        recheck_reservations()?;
        recheck_write_targets()
    };

    // An explicit raw results destination requires fresh execution and
    // the existing path validation/lock below. A completed receipt cannot
    // prove that output was materialized or safely owned at this path.
    if has_reuse && case_opts.test_results_file.trim().is_empty() {
        let req_paths_str = if rel_arr.is_empty() {
            "ALL".to_string()
        } else {
            rel_arr.join(",")
        };
        let mut candidates: Vec<String> = Vec::new();
        let mut push_cand = |c: String| {
            if !c.is_empty() && !candidates.iter().any(|existing| existing == &c) {
                candidates.push(c);
            }
        };
        for raw_cand in reuse_from
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if raw_cand == "self" {
                push_cand(receipt_rel.clone());
            } else if raw_cand == "auto" {
                push_cand(receipt_rel.clone());
                if let Some(ev_dir) = full_receipt.parent() {
                    if let Ok(dir_meta) = std::fs::symlink_metadata(ev_dir) {
                        if !is_reparse_or_symlink_meta(&dir_meta) && dir_meta.is_dir() {
                            if let Ok(rd) = std::fs::read_dir(ev_dir) {
                                let mut sibs: Vec<String> = Vec::new();
                                for ent in rd.flatten() {
                                    let p = ent.path();
                                    let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                                        continue;
                                    };
                                    let low = name.to_ascii_lowercase();
                                    if !(low.ends_with(".verify") || low.ends_with(".receipt")) {
                                        continue;
                                    }
                                    if let Ok(em) = std::fs::symlink_metadata(&p) {
                                        if !is_reparse_or_symlink_meta(&em) && em.is_file() {
                                            sibs.push(super::paths::display_clean(&p));
                                        }
                                    }
                                }
                                for s in sort_ordinal(sibs, false) {
                                    push_cand(s);
                                }
                            }
                        }
                    }
                }
            } else {
                push_cand(raw_cand.to_string());
            }
        }

        let expected_cmd_sha = command_sha256(verify_cmd);
        let cur_env_hash = compute_verify_env_hash();
        let eligible: Vec<(&str, Vec<String>)> = candidates
            .iter()
            .filter_map(|cand| {
                prefilter_reuse_candidate(
                    &repo_root,
                    cand,
                    &expected_cmd_sha,
                    &cur_env_hash,
                    &req_paths_str,
                    &eff_scope,
                    &parsed_required_cases,
                )
                .map(|rel_spec| (cand.as_str(), rel_spec))
            })
            .collect();

        // Collect a shared TreeFingerprintMaps snapshot ONLY when >=2 metadata-eligible
        // candidates remain, scoped to the union of their relevant_paths unless one needs ALL.
        let shared_maps = if eligible.len() >= 2 {
            let any_all = eligible.iter().any(|(_, spec)| spec.is_empty());
            let union_scope: Vec<String> = if any_all {
                Vec::new()
            } else {
                sort_ordinal(
                    eligible.iter().flat_map(|(_, spec)| spec.iter().cloned()),
                    false,
                )
            };
            collect_tree_fingerprint_maps_inner(&repo_root, &union_scope, &ignored, "", true).ok()
        } else {
            None
        };
        let shared_head = shared_maps.as_ref().map(|m| m.head_sha.as_str());

        for (cand, _) in &eligible {
            let (vr, parsed, _) = test_verify_receipt_inner(
                &repo_root,
                cand,
                &ignored,
                verify_cmd,
                &req_paths_str,
                "",
                &eff_scope,
                true,
                false,
                shared_maps.as_ref(),
                shared_head,
                &parsed_required_cases,
                "",
                Some(ReuseDestCtx {
                    dest_run_dir: receipt_run.as_deref(),
                    dest_task_id: &eff_task_id,
                    dest_attempt_seq: bound_dispatch_rec.as_ref().and_then(|b| b.attempt_seq),
                    dest_contract_fp: &dest_contract_fp,
                }),
                None,
            );
            if vr.code == 0 {
                if let Some(ParsedVerifyReceipt {
                    full_path: cand_full,
                    disp_path: cand_disp,
                    kv,
                    cur_head_sha,
                    ..
                }) = parsed
                {
                    // Required case identities alone do not prove that the
                    // explicitly requested parser accepted the report.
                    // Legacy proofs remain inspectable, but decline ambiguous
                    // completed reuse under a specified parser.
                    let requested_parser = case_opts.test_results_format.trim();
                    if !parsed_required_cases.is_empty()
                        && !requested_parser.is_empty()
                        && !TestResultsFormat::parse(requested_parser).is_some_and(|parser| {
                            kv.get("proven_cases_parser").map(String::as_str)
                                == Some(parser.as_str())
                        })
                    {
                        continue;
                    }
                    let existing_task = kv.get("task_id").map(String::as_str).unwrap_or("unknown");
                    let same_task = existing_task == eff_task_id;
                    let same_file = cand_disp == receipt_rel
                        || (full_receipt.exists()
                            && matches!(
                                (
                                    std::fs::canonicalize(&cand_full),
                                    std::fs::canonicalize(&full_receipt),
                                ),
                                (Ok(a), Ok(b)) if a == b
                            ));
                    if same_file && !same_task {
                        return Err(fail(
                            format!(
                                "VERIFY_RUN_FAIL: destination receipt {receipt_rel} belongs to task {existing_task} (requested {eff_task_id}); refusing to overwrite existing evidence"
                            ),
                            1,
                        ));
                    }
                    check_case_collision(&full_receipt, "receipt")?;
                    // Recheck destination non-link status and ownership unconditionally (even when
                    // `same_file` matched via `canonicalize`) to guard against concurrent symlink swaps.
                    check_dest_receipt_task_id(&full_receipt, &eff_task_id, &receipt_rel)?;
                    let same_file_identity_matches = !emit_v2_identity
                        || (match bound_dispatch_rec.as_ref().and_then(|b| b.attempt_seq) {
                            Some(seq) => {
                                kv.get("attempt_seq")
                                    .and_then(|s| super::paths::parse_canonical_attempt_seq(s))
                                    == Some(seq)
                            }
                            None => true,
                        } && (dest_run_id.is_empty()
                            || kv
                                .get("run_id")
                                .is_some_and(|rid| super::paths::run_id_eq(rid, &dest_run_id)))
                            && (dest_contract_fp.is_empty()
                                || kv.get("contract_fingerprint").map(String::as_str)
                                    == Some(dest_contract_fp.as_str()))
                            && (dest_plan_fp.is_empty()
                                || kv.get("plan_fingerprint").map(String::as_str)
                                    == Some(dest_plan_fp.as_str()))
                            && kv.get("fp_version").map(String::as_str)
                                == Some(super::fingerprint::CANONICAL_FINGERPRINT_VERSION)
                            && kv.get("verifier_kind").is_some_and(|v| !v.is_empty()));
                    let cand_is_active_self = bound_dispatch_rec.as_ref().is_some_and(|b| {
                        b.state.is_active()
                            && b.attempt_seq.is_some()
                            && existing_task == eff_task_id
                            && kv
                                .get("attempt_seq")
                                .and_then(|s| super::paths::parse_canonical_attempt_seq(s))
                                == b.attempt_seq
                            && super::paths::run_dir_for_artifact(&repo_root, &cand_full)
                                .is_some_and(|cr| {
                                    receipt_run
                                        .as_deref()
                                        .is_some_and(|dr| is_same_run_dir(dr, &cr))
                                })
                    });
                    if cand_is_active_self && (!same_file || !same_file_identity_matches) {
                        continue;
                    }
                    // F02: Resolve source dispatch read provenance and enforce freshness BEFORE
                    // accepting first reuse (fresh receipts have no reused_read_paths yet) or
                    // self-reuse. Stale or unresolvable provenance declines the candidate so
                    // verify-run falls through to fresh execution instead of publishing a stale receipt.
                    let need_prov_check =
                        emit_v2_identity || kv.get("attempt_id").is_some_and(|s| !s.is_empty());
                    let reuse_read_prov = if need_prov_check {
                        match resolve_reuse_read_provenance(&repo_root, &cand_full, &kv) {
                            Some(p) => Some(p),
                            None => continue,
                        }
                    } else {
                        None
                    };
                    if let Some((ref rbase, ref rreads)) = reuse_read_prov {
                        if !rreads.is_empty() {
                            let already_checked = kv.get("reused_base_sha").map(String::as_str)
                                == Some(rbase.as_str())
                                && kv.get("reused_read_paths").map(String::as_str)
                                    == Some(rreads.join(",").as_str());
                            if !already_checked {
                                let cand_rel_spec = if kv["relevant_paths"].trim() == "ALL" {
                                    Vec::new()
                                } else {
                                    valid_receipt_rel_list(&kv["relevant_paths"])
                                        .unwrap_or_default()
                                };
                                let cand_owned: &[String] = if kv["relevant_paths"].trim() == "ALL"
                                    || cand_rel_spec.iter().any(|p| p == ".")
                                {
                                    &[]
                                } else {
                                    &cand_rel_spec
                                };
                                if check_reused_read_paths_freshness(
                                    &repo_root,
                                    &cur_head_sha,
                                    rbase,
                                    rreads,
                                    cand_owned,
                                    &ignored,
                                    "",
                                    shared_maps.as_ref(),
                                    repo_case_ins,
                                )
                                .is_err()
                                {
                                    continue;
                                }
                            }
                        }
                    }
                    if !same_file || !same_file_identity_matches {
                        let reused_log_path = kv["log_path"].trim();
                        let reused_log_sha = (!reused_log_path.eq_ignore_ascii_case("none"))
                            .then(|| kv.get("log_sha256").cloned())
                            .flatten();
                        let mut wrote_cross_run_log = false;
                        let mut cross_run_log_existed = false;
                        let mut written_cross_run_log_sha = String::new();
                        let mut reuse_ns_lock: Option<super::runs::StateLockGuard> = None;
                        let (dest_log_path, dest_log_owner) = if !reused_log_path
                            .eq_ignore_ascii_case("none")
                        {
                            let Some(ref expected_lsha) = reused_log_sha else {
                                continue;
                            };
                            let Some((cand_log_full, cand_log_rel)) = resolve_artifact_path(
                                &repo_root,
                                reused_log_path,
                                ArtifactPurpose::VerifyLog,
                            ) else {
                                return Err(fail(
                                    format!(
                                        "VERIFY_RUN_FAIL: cannot resolve original log owner for reused log {reused_log_path}"
                                    ),
                                    1,
                                ));
                            };
                            let same_run = match (
                                super::paths::run_dir_for_artifact(&repo_root, &cand_log_full),
                                super::paths::run_dir_for_artifact(&repo_root, &full_receipt),
                            ) {
                                (Some(a), Some(b)) => is_same_run_dir(&a, &b),
                                (None, None) => true,
                                _ => false,
                            };
                            if same_run {
                                reuse_ns_lock = acquire_verify_mutation_lock()?;
                                recheck_reserved_write_targets()?;
                                let mut cand_log_file =
                                    match super::paths::open_nonlink_file_unbounded(
                                        &cand_log_full,
                                        &cand_log_rel,
                                        "VERIFY_RUN_FAIL",
                                    ) {
                                        Ok(f) => f,
                                        Err(_) => {
                                            drop(reuse_ns_lock);
                                            continue;
                                        }
                                    };
                                let actual_sha =
                                    match crate::fs::sha256_reader_hex(&mut cand_log_file) {
                                        Ok(h) => h,
                                        Err(_) => {
                                            drop(reuse_ns_lock);
                                            continue;
                                        }
                                    };
                                if actual_sha != *expected_lsha {
                                    drop(reuse_ns_lock);
                                    continue;
                                }
                                let resolved_owner = resolve_dest_log_owner(
                                    &repo_root,
                                    &cand_log_full,
                                    &cand_full,
                                    &cand_log_rel,
                                    Some(&kv),
                                    false,
                                )?;
                                (kv["log_path"].clone(), resolved_owner)
                            } else {
                                // A10b: Cross-run reuse materializes an independent copy of the
                                // source log inside the destination run so `b3 guard prune` of
                                // the source run never leaves the destination receipt broken.
                                reuse_ns_lock = acquire_verify_mutation_lock()?;
                                recheck_reserved_write_targets()?;
                                check_case_collision(&full_receipt, "receipt")?;
                                let pre_own = check_dest_receipt_task_id(
                                    &full_receipt,
                                    &eff_task_id,
                                    &receipt_rel,
                                )?;
                                check_case_collision(&full_log, "log")?;
                                let dest_log_existed = match std::fs::symlink_metadata(&full_log) {
                                    Ok(_) => true,
                                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
                                    Err(e) => {
                                        return Err(fail(
                                            format!(
                                                "VERIFY_RUN_FAIL: failed to inspect destination log {log_rel}: {e}"
                                            ),
                                            1,
                                        ));
                                    }
                                };
                                check_dest_log_ownership(
                                    &repo_root,
                                    &full_log,
                                    &full_receipt,
                                    &eff_task_id,
                                    &log_rel,
                                    pre_own.as_ref(),
                                    dest_log_existed,
                                )?;
                                cross_run_log_existed = dest_log_existed;
                                let mut src_file = match super::paths::open_nonlink_file_unbounded(
                                    &cand_log_full,
                                    &cand_log_rel,
                                    "VERIFY_RUN_FAIL",
                                ) {
                                    Ok(f) => f,
                                    Err(_) => {
                                        drop(reuse_ns_lock);
                                        continue;
                                    }
                                };
                                let mut log_hash_mismatch = false;
                                let copy_res = write_atomic_streamed(&full_log, |writer| {
                                    let mut hw = HashingWriter {
                                        inner: writer,
                                        hasher: crate::fs::Sha256Hasher::new(),
                                    };
                                    std::io::copy(&mut src_file, &mut hw)?;
                                    if hw.hasher.finalize_hex() != *expected_lsha {
                                        log_hash_mismatch = true;
                                        return Err(std::io::Error::new(
                                            std::io::ErrorKind::InvalidData,
                                            "source log changed during reuse",
                                        ));
                                    }
                                    Ok(())
                                });
                                if log_hash_mismatch {
                                    drop(reuse_ns_lock);
                                    continue;
                                }
                                copy_res?;
                                wrote_cross_run_log = true;
                                written_cross_run_log_sha = expected_lsha.clone();
                                (log_rel.clone(), Some(eff_task_id.clone()))
                            }
                        } else {
                            (kv["log_path"].clone(), None)
                        };
                        const REUSE_PROVENANCE_KEYS: &[&str] = &[
                            "reused_from_receipt",
                            "reused_from_run_id",
                            "reused_from_task_id",
                            "reused_from_attempt_id",
                            "origin_receipt",
                            "origin_run_id",
                            "origin_attempt_id",
                            "reused_read_paths",
                            "reused_base_sha",
                            "reused_at_utc",
                        ];
                        let same_attempt_in_place = same_file
                            && match bound_dispatch_rec.as_ref().and_then(|b| b.attempt_seq) {
                                Some(seq) => {
                                    kv.get("attempt_seq")
                                        .and_then(|s| super::paths::parse_canonical_attempt_seq(s))
                                        == Some(seq)
                                }
                                None => kv.get("attempt_seq").map_or(true, |s| s.trim().is_empty()),
                            };
                        let cand_is_reused = kv.get("verifier_kind").map(String::as_str)
                            == Some("reused_receipt")
                            || REUSE_PROVENANCE_KEYS
                                .iter()
                                .any(|k| kv.get(*k).is_some_and(|s| !s.is_empty()));
                        if emit_v2_identity
                            && same_attempt_in_place
                            && cand_is_reused
                            && (kv.get("reused_from_receipt").map_or(true, |s| s.is_empty())
                                || kv.get("origin_receipt").map_or(true, |s| s.is_empty()))
                        {
                            // Decline in-place restamp of partial/legacy reuse metadata missing
                            // required V2 provenance so it cannot downgrade to `fresh` or emit
                            // incomplete `reused_receipt` metadata.
                            drop(reuse_ns_lock);
                            continue;
                        }
                        let restamp_fresh_in_place = same_attempt_in_place && !cand_is_reused;
                        let mut receipt_fields = vec![
                            "schema=b3-verify-v1".to_string(),
                            format!("task_id={eff_task_id}"),
                            format!("scope={}", kv["scope"]),
                            format!("head_sha={}", kv["head_sha"]),
                            format!("tree_hash={}", kv["tree_hash"]),
                            format!("relevant_paths={}", kv["relevant_paths"]),
                            format!("exit_code={}", kv["exit_code"]),
                            format!("status={}", kv["status"]),
                            format!(
                                "duration_ms={}",
                                if restamp_fresh_in_place {
                                    kv.get("duration_ms").map(String::as_str).unwrap_or("0")
                                } else {
                                    "0"
                                }
                            ),
                            format!("command={}", kv["command"]),
                            format!("command_sha256={}", kv["command_sha256"]),
                            format!("env_hash={}", kv["env_hash"]),
                            format!("log_path={dest_log_path}"),
                        ];
                        if let Some(ref lsha) = reused_log_sha {
                            receipt_fields.push(format!("log_sha256={lsha}"));
                        }
                        if let Some(owner) = dest_log_owner {
                            receipt_fields.push(format!("log_owner={owner}"));
                        }
                        if let Some(fmt) = kv.get("proven_cases_format") {
                            receipt_fields.push(format!("proven_cases_format={fmt}"));
                        }
                        if let Some(parser) = kv.get("proven_cases_parser") {
                            receipt_fields.push(format!("proven_cases_parser={parser}"));
                        }
                        if let (Some(pc), Some(psha)) =
                            (kv.get("proven_cases"), kv.get("proven_cases_sha256"))
                        {
                            receipt_fields.push(format!("proven_cases={pc}"));
                            receipt_fields.push(format!("proven_cases_sha256={psha}"));
                        }
                        if let Some(policy) = kv.get("verify_gate_policy").filter(|s| !s.is_empty())
                        {
                            receipt_fields.push(format!("verify_gate_policy={policy}"));
                        }
                        if emit_v2_identity {
                            if restamp_fresh_in_place {
                                // IA-27: In-place metadata restamp on a fresh receipt (e.g. unrelated
                                // plan_fingerprint bump) preserves `fresh` provenance without writing
                                // a self-referential `reused_from_receipt=origin_receipt=<self>` cycle.
                                append_v2_receipt_identity_fields(
                                    &mut receipt_fields,
                                    &dest_run_id,
                                    bound_dispatch_rec.as_ref(),
                                    &dest_plan_fp,
                                    &dest_contract_fp,
                                    "fresh",
                                );
                            } else {
                                append_v2_receipt_identity_fields(
                                    &mut receipt_fields,
                                    &dest_run_id,
                                    bound_dispatch_rec.as_ref(),
                                    &dest_plan_fp,
                                    &dest_contract_fp,
                                    "reused_receipt",
                                );
                                if same_attempt_in_place && cand_is_reused {
                                    for key in REUSE_PROVENANCE_KEYS {
                                        if let Some(val) = kv.get(*key).filter(|s| !s.is_empty()) {
                                            receipt_fields.push(format!("{key}={val}"));
                                        }
                                    }
                                } else {
                                    let src_run_id =
                                        kv.get("run_id")
                                            .filter(|s| !s.is_empty())
                                            .cloned()
                                            .or_else(|| {
                                                super::paths::run_dir_for_artifact(
                                                    &repo_root, &cand_full,
                                                )
                                                .and_then(|d| {
                                                    d.file_name()
                                                        .map(|n| n.to_string_lossy().into_owned())
                                                })
                                            })
                                            .unwrap_or_default();
                                    let src_attempt_id =
                                        kv.get("attempt_id").cloned().unwrap_or_default();
                                    // P1 #2: When candidate is already a reused receipt, propagate origin_*
                                    // verbatim without mixing intermediate hop's run_id/attempt_id into origin.
                                    let (orig_receipt, orig_run_id, orig_attempt_id) =
                                        if cand_is_reused {
                                            (
                                                kv.get("origin_receipt")
                                                    .filter(|s| !s.is_empty())
                                                    .cloned()
                                                    .unwrap_or_else(|| cand_disp.clone()),
                                                kv.get("origin_run_id")
                                                    .cloned()
                                                    .unwrap_or_default(),
                                                kv.get("origin_attempt_id")
                                                    .cloned()
                                                    .unwrap_or_default(),
                                            )
                                        } else {
                                            (
                                                cand_disp.clone(),
                                                src_run_id.clone(),
                                                src_attempt_id.clone(),
                                            )
                                        };
                                    receipt_fields.push(format!("reused_from_receipt={cand_disp}"));
                                    if !src_run_id.is_empty() {
                                        receipt_fields
                                            .push(format!("reused_from_run_id={src_run_id}"));
                                    }
                                    receipt_fields
                                        .push(format!("reused_from_task_id={existing_task}"));
                                    if !src_attempt_id.is_empty() {
                                        receipt_fields.push(format!(
                                            "reused_from_attempt_id={src_attempt_id}"
                                        ));
                                    }
                                    receipt_fields.push(format!("origin_receipt={orig_receipt}"));
                                    if !orig_run_id.is_empty() {
                                        receipt_fields.push(format!("origin_run_id={orig_run_id}"));
                                    }
                                    if !orig_attempt_id.is_empty() {
                                        receipt_fields
                                            .push(format!("origin_attempt_id={orig_attempt_id}"));
                                    }
                                    if let Some((ref rbase, ref rreads)) = reuse_read_prov {
                                        if !rreads.is_empty() {
                                            receipt_fields.push(format!(
                                                "reused_read_paths={}",
                                                rreads.join(",")
                                            ));
                                            receipt_fields.push(format!("reused_base_sha={rbase}"));
                                        }
                                    }
                                    receipt_fields.push(format!(
                                        "reused_at_utc={}",
                                        format_utc_iso8601_now()
                                    ));
                                }
                            }
                        }
                        receipt_fields.push(format!("timestamp_utc={}", kv["timestamp_utc"]));
                        let receipt_body = receipt_fields.join("\n") + "\n";
                        let already_locked_and_checked = reuse_ns_lock.is_some();
                        if reuse_ns_lock.is_none() {
                            reuse_ns_lock = acquire_verify_mutation_lock()?;
                        }
                        let publish_res = (|| -> Result<(), B3Error> {
                            if !already_locked_and_checked || wrote_cross_run_log {
                                recheck_write_targets()?;
                            }
                            check_case_collision(&full_receipt, "receipt")?;
                            check_dest_receipt_task_id(&full_receipt, &eff_task_id, &receipt_rel)?;
                            recheck_reservations()?;
                            write_atomic_lf(&full_receipt, &receipt_body)?;
                            Ok(())
                        })();
                        if let Err(e) = publish_res {
                            if wrote_cross_run_log
                                && !cross_run_log_existed
                                && recheck_reservations().is_ok()
                            {
                                rollback_created_log_if_safe(
                                    &full_log,
                                    &full_receipt,
                                    &written_cross_run_log_sha,
                                );
                            }
                            return Err(e);
                        }
                        drop(reuse_ns_lock);
                    } else {
                        let _ns_lock = acquire_verify_mutation_lock()?;
                        recheck_reserved_write_targets()?;
                    }
                    let short_tree = &kv["tree_hash"][..12];
                    return Ok((
                        format!(
                            "VERIFY_REUSED: receipt={receipt_rel} from={cand_disp} tree={short_tree} task={eff_task_id} scope={}",
                            kv["scope"]
                        ),
                        0,
                    ));
                }
            }
        }
    }

    // Validate and exclusively lock --test-results-file BEFORE invalidating any prior destination
    // receipt so invalid paths or concurrent collisions never destroy valid prior evidence or a
    // peer worker's active results file (R1-4).
    let (explicit_results_path, explicit_results_lock) =
        if !case_opts.test_results_file.trim().is_empty() {
            let p = resolve_safe_test_results_file(
                &repo_root,
                &full_receipt,
                &full_log,
                case_opts.test_results_file,
            )?;
            let lock = ExplicitResultsFileLock::acquire(&p)?;
            (Some(p), Some(lock))
        } else {
            (None, None)
        };

    let (enforce_dest_owner, pre_existing_own_receipt) = {
        let _ns_lock = acquire_verify_mutation_lock()?;
        let has_registered_tasks_pre = recheck_reserved_write_targets()?;
        // Reject case-insensitive filename collisions (e.g. existing `t1.verify` vs target `T1.verify`)
        // before deleting or writing so sibling case-variant task proofs/logs are never destroyed.
        check_case_collision(&full_receipt, "receipt")?;
        check_case_collision(&full_log, "log")?;

        // Invalidate any prior destination PASS receipt before fresh execution so
        // interruption, spawn error, ownership loss, or write failure cannot leave stale proof.
        // Enforce destination receipt ownership on all reuse paths and on runs with registered tasks
        // (preserving single-owner untracked generic receipts while blocking R03 cross-task overwrites).
        let log_existed_pre = match std::fs::symlink_metadata(&full_log) {
            Ok(_) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => {
                return Err(fail(
                    format!("VERIFY_RUN_FAIL: failed to inspect destination log {log_rel}: {e}"),
                    1,
                ));
            }
        };
        let enforce_dest_owner = has_reuse || has_registered_tasks_pre;
        let pre_existing_own_receipt = if enforce_dest_owner {
            let own_kv = check_dest_receipt_task_id(&full_receipt, &eff_task_id, &receipt_rel)?;
            check_dest_log_ownership(
                &repo_root,
                &full_log,
                &full_receipt,
                &eff_task_id,
                &log_rel,
                None,
                log_existed_pre,
            )?;
            own_kv
        } else {
            None
        };
        match std::fs::symlink_metadata(&full_receipt) {
            Ok(meta) => {
                if is_reparse_or_symlink_meta(&meta) || meta.is_dir() {
                    return Err(fail("VERIFY_RUN_FAIL: invalid receipt_path", 1));
                }
                std::fs::remove_file(&full_receipt).map_err(|e| {
                    fail(
                        format!("VERIFY_RUN_FAIL: failed to invalidate prior receipt: {e}"),
                        1,
                    )
                })?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(fail(
                    format!("VERIFY_RUN_FAIL: failed to inspect prior receipt: {e}"),
                    1,
                ));
            }
        }
        (enforce_dest_owner, pre_existing_own_receipt)
    };

    let pre_snapshot =
        get_tree_fingerprint_snapshot(&repo_root, &rel_arr, &ignored, "", true, read_ign_cfg)?;
    // The claim observation is not the pre-execution freshness boundary.
    // Auto-reuse discovery and destination invalidation may have taken time.
    // Never run under a claim whose effective inputs have already changed.
    if let Some(expected) = coordinated_key {
        let actual = verify_execution_claim_key(
            &repo_root,
            &pre_snapshot,
            verify_cmd,
            &eff_scope,
            &ignored,
            eff_timeout_ms,
            &parsed_required_cases,
            &case_opts,
        )?;
        if actual != expected {
            return Err(fail(
                "VERIFY_RUN_FAIL: coordinated execution inputs changed before command; retry with fresh inputs",
                1,
            ));
        }
    }
    let PreVerifySnapshot {
        fp: pre_fp,
        cached_all: pre_cached_all,
        is_clean: pre_was_clean,
        cfg_tracked: pre_cfg_tracked,
        cfg_mode: pre_cfg_mode,
        ignored_cfg: pre_ign_cfg,
    } = pre_snapshot;
    let pre_env_hash = compute_verify_env_hash();

    let spool_source = SpillDirSource::Lazy {
        repo_root: repo_root.clone(),
        full_log: full_log.clone(),
        resolved: Arc::new(OnceLock::new()),
    };
    let out_sink = Arc::new(Mutex::new(SpillStream::new_with_source(
        spool_source.clone(),
        full_log.clone(),
        "out",
    )));
    let err_sink = Arc::new(Mutex::new(SpillStream::new_with_source(
        spool_source.clone(),
        full_log.clone(),
        "err",
    )));
    let out_cb_sink = Arc::clone(&out_sink);
    let err_cb_sink = Arc::clone(&err_sink);

    if let Some(ref p) = explicit_results_path {
        let _ns_lock = acquire_verify_mutation_lock()?;
        recheck_reserved_write_targets()?;
        // Invalidate any pre-existing results file before execution so stale/static files cannot
        // be replayed as proof of the current run.
        match std::fs::symlink_metadata(p) {
            Ok(meta) => {
                if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
                    return Err(fail(
                        "VERIFY_RUN_FAIL: --test-results-file is symlink or non-file",
                        1,
                    ));
                }
                std::fs::remove_file(p).map_err(|e| {
                    fail(
                        format!("VERIFY_RUN_FAIL: failed to clear prior --test-results-file: {e}"),
                        1,
                    )
                })?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(fail(
                    format!("VERIFY_RUN_FAIL: cannot inspect --test-results-file: {e}"),
                    1,
                ));
            }
        }
    }

    let temp_results_guard = if !parsed_required_cases.is_empty() && explicit_results_path.is_none()
    {
        Some(TempResultsFileGuard::new_in_spool(&repo_root, &full_log)?)
    } else {
        None
    };
    let temp_results_path_str = explicit_results_path
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .or_else(|| {
            temp_results_guard
                .as_ref()
                .map(|g| g.path.to_string_lossy().into_owned())
        });

    let sw = Instant::now();
    let spawn_res = {
        #[cfg(windows)]
        {
            // C1: Wrap verify_cmd in `try { ... } finally { ... }` so early `return` cannot
            // mask a failing `$?`/`$LASTEXITCODE`. Never set `$ErrorActionPreference = 'Stop'`
            // globally, because native stderr output (e.g. `cargo test`) becomes a terminating
            // NativeCommandError when redirected under PowerShell 5.1.
            let mut ps_env_owned = resolve_powershell_temp_overrides(
                &repo_root,
                &spool_source,
                std::env::var_os("TMP").as_deref(),
                std::env::var_os("TEMP").as_deref(),
                std::env::var_os("USERPROFILE").as_deref(),
            );
            if let Some(ref p) = temp_results_path_str {
                ps_env_owned.push(("B3_VERIFY_RESULTS_PATH", p.clone()));
            }
            let ps_env: Vec<(&str, &str)> =
                ps_env_owned.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let wrapper = format!(
                "$global:LASTEXITCODE = 0\n$script:__b3_ok = $true\n& {{\ntry {{\n{verify_cmd}\n}} finally {{\n$script:__b3_ok = $?\n}}\n}}\nif (-not $script:__b3_ok -or -not $?) {{ if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) {{ exit $LASTEXITCODE }} else {{ exit 1 }} }}\nif ($LASTEXITCODE -and $LASTEXITCODE -ne 0) {{ exit $LASTEXITCODE }}\nexit 0"
            );
            let mut utf16 = Vec::with_capacity(wrapper.len() * 2);
            for u in wrapper.encode_utf16() {
                utf16.push((u & 0xFF) as u8);
                utf16.push((u >> 8) as u8);
            }
            let enc = base64_encode(&utf16);
            run_command_streaming(
                std::ffi::OsStr::new("powershell"),
                &[
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-EncodedCommand",
                    &enc,
                ],
                Some(&repo_root),
                &ps_env,
                &[],
                None,
                eff_timeout_ms,
                move |chunk| {
                    out_cb_sink
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .write_chunk(chunk)
                },
                move |chunk| {
                    err_cb_sink
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .write_chunk(chunk)
                },
            )
        }
        #[cfg(not(windows))]
        {
            // C1 + F02: Require a verified `pipefail`-capable POSIX shell (`-e -o pipefail -c`)
            // and fail closed if none is available rather than masking pipeline failures via `sh -e -c`.
            let mut unix_env: Vec<(&str, &str)> = Vec::new();
            if let Some(ref p) = temp_results_path_str {
                unix_env.push(("B3_VERIFY_RESULTS_PATH", p.as_str()));
            }
            let candidates = collect_unix_pipefail_shell_candidates();
            resolve_unix_pipefail_shell(&candidates, probe_shell_supports_pipefail).and_then(
                |shell_prog| {
                    run_command_streaming(
                        shell_prog.as_os_str(),
                        &["-e", "-o", "pipefail", "-c", verify_cmd],
                        Some(&repo_root),
                        &unix_env,
                        &[],
                        None,
                        eff_timeout_ms,
                        move |chunk| {
                            out_cb_sink
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .write_chunk(chunk)
                        },
                        move |chunk| {
                            err_cb_sink
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .write_chunk(chunk)
                        },
                    )
                },
            )
        }
    };
    let (cmd_exit, timed_out) =
        spawn_res.map_err(|e| fail(format!("VERIFY_INFRA_FAIL: {e}"), 1))?;
    let duration_ms = sw.elapsed().as_millis();

    let (out_buf, mut out_file) = out_sink
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .finish_and_into_source()?;
    let (err_buf, mut err_file) = err_sink
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .finish_and_into_source()?;
    let summary = summarize_captured_streams(
        &out_buf,
        &mut out_file,
        &err_buf,
        &mut err_file,
        cmd_exit,
        timed_out,
    )?;

    // Read structured results (and clean up temp results file) BEFORE post-execution tree
    // fingerprinting so temp files never trigger spurious INPUT_MUTATED.
    let captured_case_results: Option<Result<String, String>> =
        if !parsed_required_cases.is_empty() && !timed_out && cmd_exit == 0 {
            let fmt_trim = case_opts.test_results_format.trim();
            if !fmt_trim.is_empty() && TestResultsFormat::parse(fmt_trim).is_some() {
                if let Some(ref resolved) = explicit_results_path {
                    Some(read_bounded_utf8_file(resolved, MAX_TEST_RESULTS_BYTES))
                } else if let Some(ref guard) = temp_results_guard {
                    match std::fs::symlink_metadata(&guard.path) {
                        Ok(meta) if is_reparse_or_symlink_meta(&meta) || !meta.is_file() => {
                            Some(Err("unsafe_results_file".to_string()))
                        }
                        Ok(meta) if meta.len() > 0 => {
                            Some(read_bounded_utf8_file(&guard.path, MAX_TEST_RESULTS_BYTES))
                        }
                        Ok(_) => Some(read_captured_stdout_bounded(
                            &out_buf,
                            &mut out_file,
                            MAX_TEST_RESULTS_BYTES,
                        )),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                            Some(read_captured_stdout_bounded(
                                &out_buf,
                                &mut out_file,
                                MAX_TEST_RESULTS_BYTES,
                            ))
                        }
                        Err(_) => Some(Err("unsafe_results_file".to_string())),
                    }
                } else {
                    Some(read_captured_stdout_bounded(
                        &out_buf,
                        &mut out_file,
                        MAX_TEST_RESULTS_BYTES,
                    ))
                }
            } else {
                None
            }
        } else {
            None
        };
    drop(temp_results_guard);
    drop(explicit_results_lock);

    let mut post_cfg_mismatch = false;
    let (post_fp, head_changed, tree_changed) = if pre_was_clean
        && fast_clean_tree_unchanged(&repo_root, &pre_fp.head_sha, &ignored)
        && (pre_cfg_tracked || {
            let same = read_ign_cfg(&repo_root, &ignored, pre_cfg_mode)? == pre_ign_cfg;
            if !same {
                post_cfg_mismatch = true;
            }
            same
        }) {
        (pre_fp.clone(), false, false)
    } else {
        let post_snap =
            get_tree_fingerprint_snapshot(&repo_root, &rel_arr, &ignored, "", true, read_ign_cfg)?;
        let hc = post_snap.fp.head_sha != pre_fp.head_sha;
        let index_changed = post_snap.cached_all != pre_cached_all
            || post_snap.fp.unstaged_in_scope != pre_fp.unstaged_in_scope
            || post_snap.fp.unstaged_manifests != pre_fp.unstaged_manifests;
        let tc = post_snap.fp.tree_hash != pre_fp.tree_hash || index_changed || post_cfg_mismatch;
        (post_snap.fp, hc, tc)
    };
    let post_env_hash = compute_verify_env_hash();
    let env_changed = post_env_hash != pre_env_hash;
    let input_mutated = head_changed || tree_changed || env_changed;

    let tool_unavailable = summary.tool_unavailable;
    let mut proven_cases_meta: Option<(TestResultsFormat, String, String, String, usize)> = None;
    let mut unproven_reason: Option<String> = None;

    let (status_val, failure_kind): (&str, Option<&str>) = if timed_out {
        ("TIMEOUT", Some("timeout"))
    } else if input_mutated {
        ("INPUT_MUTATED", Some("input_mutated"))
    } else if cmd_exit != 0 {
        if tool_unavailable {
            ("FAIL", Some("tool_unavailable"))
        } else {
            ("FAIL", Some("command_failed"))
        }
    } else if !parsed_required_cases.is_empty() {
        let fmt_trim = case_opts.test_results_format.trim();
        if fmt_trim.is_empty() {
            unproven_reason = Some("missing_structured_results".to_string());
            ("UNPROVEN", Some("case_unproven"))
        } else if let Some(fmt) = TestResultsFormat::parse(fmt_trim) {
            let raw_results = captured_case_results
                .unwrap_or_else(|| Err("missing_structured_results".to_string()));
            match raw_results {
                Ok(raw_text) => {
                    let report = parse_structured_results(fmt, &repo_root, &raw_text);
                    match evaluate_required_cases(&parsed_required_cases, &report, cmd_exit) {
                        RequiredCaseProofOutcome::Proven {
                            runner,
                            proven_cases,
                        } => {
                            let enc = encode_proven_cases_field(&proven_cases);
                            let sha = hash_proven_cases(&proven_cases);
                            proven_cases_meta = Some((fmt, runner, enc, sha, proven_cases.len()));
                            ("PASS", None)
                        }
                        RequiredCaseProofOutcome::Unproven { reason } => {
                            unproven_reason = Some(reason);
                            ("UNPROVEN", Some("case_unproven"))
                        }
                        RequiredCaseProofOutcome::SuiteFailed { reason } => {
                            unproven_reason = Some(reason);
                            ("FAIL", Some("command_failed"))
                        }
                    }
                }
                Err(reason) => {
                    unproven_reason = Some(reason);
                    ("UNPROVEN", Some("case_unproven"))
                }
            }
        } else {
            unproven_reason = Some(format!(
                "unsupported_results_format({})",
                normalize_single_line_ws(&strip_unsafe_control_chars(fmt_trim))
            ));
            ("UNPROVEN", Some("case_unproven"))
        }
    } else if let Some(reason) = check_zero_test_execution(verify_cmd, &summary.test_exec) {
        unproven_reason = Some(reason.to_string());
        ("UNPROVEN", Some("case_unproven"))
    } else {
        ("PASS", None)
    };

    let Some((post_receipt, _)) =
        resolve_artifact_path(&repo_root, receipt_path, ArtifactPurpose::VerifyReceipt)
    else {
        return Err(fail("VERIFY_RUN_FAIL: invalid receipt_path", 1));
    };
    let Some((post_log, _)) =
        resolve_artifact_path(&repo_root, &eff_log_arg, ArtifactPurpose::VerifyLog)
    else {
        return Err(fail("VERIFY_RUN_FAIL: invalid log_path", 1));
    };
    let same_paths = if cfg!(windows) {
        post_receipt
            .to_string_lossy()
            .eq_ignore_ascii_case(&full_receipt.to_string_lossy())
            && post_log
                .to_string_lossy()
                .eq_ignore_ascii_case(&full_log.to_string_lossy())
    } else {
        post_receipt == full_receipt && post_log == full_log
    };
    if !same_paths || post_receipt.is_dir() || post_log.is_dir() {
        return Err(fail(
            "VERIFY_RUN_FAIL: artifact target changed during execution",
            1,
        ));
    }
    let log_disp = {
        let _ns_lock = acquire_verify_mutation_lock()?;
        let has_registered_tasks_now = recheck_reserved_write_targets()?;

        // Recheck receipt case collision and ownership before writing the sibling log so a rejected
        // destination receipt never clobbers its log file.
        check_case_collision(&full_receipt, "receipt")?;
        let log_existed_now = match std::fs::symlink_metadata(&full_log) {
            Ok(_) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => {
                return Err(fail(
                    format!("VERIFY_RUN_FAIL: failed to inspect destination log {log_rel}: {e}"),
                    1,
                ));
            }
        };
        let enforce_dest_owner_now = enforce_dest_owner || has_registered_tasks_now;
        if enforce_dest_owner_now {
            check_dest_receipt_task_id(&full_receipt, &eff_task_id, &receipt_rel)?;
            check_dest_log_ownership(
                &repo_root,
                &full_log,
                &full_receipt,
                &eff_task_id,
                &log_rel,
                pre_existing_own_receipt.as_ref(),
                log_existed_now,
            )?;
        }

        let mut fresh_log_sha: Option<String> = None;
        let log_disp_now = if status_val != "PASS"
            || summary.total_lines > MAX_COMPACT_EXCERPT_LINES
            || summary.raw_bytes > MAX_COMPACT_EXCERPT_BYTES
        {
            check_case_collision(&full_log, "log")?;
            let mut captured_sha = String::new();
            write_atomic_streamed(&full_log, |writer| {
                let mut hw = HashingWriter {
                    inner: writer,
                    hasher: crate::fs::Sha256Hasher::new(),
                };
                stream_normalized_crlf_to_lf(
                    &out_buf,
                    &mut out_file,
                    &err_buf,
                    &mut err_file,
                    &mut hw,
                )?;
                captured_sha = hw.hasher.finalize_hex();
                Ok(())
            })?;
            fresh_log_sha = Some(captured_sha);
            log_rel.clone()
        } else {
            "none".to_string()
        };

        let single_cmd = normalize_single_line_ws(verify_cmd);
        let cmd_sha = command_sha256(verify_cmd);
        let ts_utc = format_utc_iso8601_now();
        let mut receipt_fields = vec![
            "schema=b3-verify-v1".to_string(),
            format!("task_id={eff_task_id}"),
            format!("scope={eff_scope}"),
            format!("head_sha={}", pre_fp.head_sha),
            format!("tree_hash={}", pre_fp.tree_hash),
            format!("relevant_paths={}", pre_fp.paths_csv),
            format!("exit_code={cmd_exit}"),
            format!("status={status_val}"),
            format!("duration_ms={duration_ms}"),
        ];
        if let Some(fk) = failure_kind {
            receipt_fields.push(format!("failure_kind={fk}"));
        }
        if let Some(ref reason) = unproven_reason {
            receipt_fields.push(format!(
                "unproven_reason={}",
                sanitize_receipt_single_line(reason)
            ));
        }
        if let Some((parser, ref runner, ref enc, ref sha, _)) = proven_cases_meta {
            receipt_fields.push(format!("proven_cases_parser={}", parser.as_str()));
            receipt_fields.push(format!(
                "proven_cases_format={}",
                sanitize_receipt_single_line(runner)
            ));
            receipt_fields.push(format!("proven_cases={enc}"));
            receipt_fields.push(format!("proven_cases_sha256={sha}"));
        }
        if let Some(ms) = eff_timeout_ms {
            receipt_fields.push(format!("timeout_ms={ms}"));
        }
        receipt_fields.extend([
            format!("command={single_cmd}"),
            format!("command_sha256={cmd_sha}"),
            format!("env_hash={pre_env_hash}"),
            format!("log_path={log_disp_now}"),
        ]);
        if let Some(ref lsha) = fresh_log_sha {
            receipt_fields.push(format!("log_sha256={lsha}"));
        }
        if status_val == "PASS"
            && proven_cases_meta.is_none()
            && (detect_test_runners(verify_cmd).requires_r08_gate_policy()
                || (cmd_sha != command_sha256(&single_cmd)
                    && command_mentions_test_runner_token(&single_cmd)))
        {
            receipt_fields.push(format!("verify_gate_policy={VERIFY_GATE_POLICY_R08}"));
        }
        if emit_v2_identity {
            append_v2_receipt_identity_fields(
                &mut receipt_fields,
                &dest_run_id,
                bound_dispatch_rec.as_ref(),
                &dest_plan_fp,
                &dest_contract_fp,
                "fresh",
            );
        }
        receipt_fields.push(format!("timestamp_utc={ts_utc}"));
        if !log_disp_now.eq_ignore_ascii_case("none") {
            receipt_fields.push(format!("log_owner={eff_task_id}"));
        }
        let receipt_body = receipt_fields.join("\n") + "\n";
        let wrote_fresh_log = !log_disp_now.eq_ignore_ascii_case("none");
        let publish_res = (|| -> Result<(), B3Error> {
            // When no log was written, `_ns_lock` has remained held with zero intervening I/O
            // since the post-exec recheck above; only re-run ownership checks after log streaming.
            if wrote_fresh_log {
                recheck_write_targets()?;
                check_case_collision(&full_receipt, "receipt")?;
                if enforce_dest_owner_now {
                    check_dest_receipt_task_id(&full_receipt, &eff_task_id, &receipt_rel)?;
                    check_dest_log_ownership(
                        &repo_root,
                        &full_log,
                        &full_receipt,
                        &eff_task_id,
                        &log_rel,
                        pre_existing_own_receipt.as_ref(),
                        log_existed_now,
                    )?;
                }
            }
            recheck_reservations()?;
            write_atomic_lf(&full_receipt, &receipt_body)?;
            Ok(())
        })();
        if let Err(e) = publish_res {
            if wrote_fresh_log && !log_existed_now && recheck_reservations().is_ok() {
                rollback_created_log_if_safe(
                    &full_log,
                    &full_receipt,
                    fresh_log_sha.as_deref().unwrap_or(""),
                );
            }
            return Err(e);
        }
        log_disp_now
    };
    drop(out_file);
    drop(err_file);
    let raw_bytes = summary.raw_bytes;

    let short_tree = &pre_fp.tree_hash[..12];
    if status_val == "PASS" {
        let extra = match proven_cases_meta {
            Some((_, _, _, _, n)) => format!(" proven_cases={n}"),
            None => String::new(),
        };
        return Ok((
            format!(
                "VERIFY_PASS: exit=0 tree={short_tree} receipt={receipt_rel} duration_ms={duration_ms}{extra}"
            ),
            0,
        ));
    }

    let mut header = match status_val {
        "UNPROVEN" => {
            let reason_disp = unproven_reason
                .as_deref()
                .map(normalize_single_line_ws)
                .unwrap_or_else(|| "required_case_unproven".to_string());
            format!(
                "VERIFY_CASE_UNPROVEN: reason={reason_disp} command_exit={cmd_exit} tree={short_tree} receipt={receipt_rel} log={log_disp} duration_ms={duration_ms}"
            )
        }
        "TIMEOUT" => {
            let tmo_disp = eff_timeout_ms
                .map(|m| m.to_string())
                .unwrap_or_else(|| "0".to_string());
            format!(
                "VERIFY_TIMEOUT: exit=124 tree={short_tree} receipt={receipt_rel} log={log_disp} duration_ms={duration_ms} timeout_ms={tmo_disp}"
            )
        }
        "INPUT_MUTATED" => {
            let short_post = &post_fp.tree_hash[..12];
            format!(
                "VERIFY_INPUT_MUTATED: exit={cmd_exit} pre_tree={short_tree} post_tree={short_post} head_changed={head_changed} env_changed={env_changed} receipt={receipt_rel} log={log_disp} duration_ms={duration_ms}"
            )
        }
        _ if tool_unavailable => format!(
            "VERIFY_TOOL_UNAVAILABLE: exit={cmd_exit} tree={short_tree} receipt={receipt_rel} log={log_disp} duration_ms={duration_ms}"
        ),
        _ => format!(
            "VERIFY_FAIL: exit={cmd_exit} tree={short_tree} receipt={receipt_rel} log={log_disp} duration_ms={duration_ms}"
        ),
    };
    let excerpt = match summary.small_lines.as_deref() {
        Some(lines) => format_compact_failure_excerpt(lines, MAX_COMPACT_EXCERPT_LINES, &log_disp),
        None => format_large_stream_excerpt(&summary, &log_disp),
    };
    let excerpt_bytes = if excerpt.is_empty() {
        0
    } else {
        excerpt.iter().map(|l| l.len()).sum::<usize>() + excerpt.len() - 1
    };
    let is_truncated = summary.total_lines > MAX_COMPACT_EXCERPT_LINES
        || raw_bytes > MAX_COMPACT_EXCERPT_BYTES
        || excerpt
            .iter()
            .any(|l| l.contains("... [truncated:") || l.contains("...[truncated "));
    if is_truncated {
        header.push_str(&format!(
            " excerpt_bytes={excerpt_bytes} raw_bytes={raw_bytes}"
        ));
    }
    let mut msg_lines = Vec::with_capacity(1 + excerpt.len());
    msg_lines.push(header);
    msg_lines.extend(excerpt);
    let exit_ret = if status_val == "TIMEOUT" { 124 } else { 1 };
    Ok((msg_lines.join("\n"), exit_ret))
}

/// Validates a `b3-verify-v1` receipt for `verify-check`.
pub fn verify_check(
    repo_root_raw: &str,
    receipt_path: &str,
    expected_cmd: &str,
    relevant_paths: &str,
    ignore_dirty_paths: &str,
    target_commit_sha: &str,
    has_target_commit_sha: bool,
) -> Result<(String, i32), B3Error> {
    verify_check_with_scope(
        repo_root_raw,
        receipt_path,
        expected_cmd,
        relevant_paths,
        ignore_dirty_paths,
        target_commit_sha,
        has_target_commit_sha,
        "",
    )
}

/// Validates a `b3-verify-v1` receipt for `verify-check` with optional `--expected-scope`.
#[allow(clippy::too_many_arguments)]
pub fn verify_check_with_scope(
    repo_root_raw: &str,
    receipt_path: &str,
    expected_cmd: &str,
    relevant_paths: &str,
    ignore_dirty_paths: &str,
    target_commit_sha: &str,
    has_target_commit_sha: bool,
    expected_scope: &str,
) -> Result<(String, i32), B3Error> {
    verify_check_with_case_options(
        repo_root_raw,
        receipt_path,
        expected_cmd,
        relevant_paths,
        ignore_dirty_paths,
        target_commit_sha,
        has_target_commit_sha,
        expected_scope,
        &[],
    )
}

/// Validates a `b3-verify-v1` receipt for `verify-check` with optional `--expected-scope`
/// and repeatable `--required-case` targets.
#[allow(clippy::too_many_arguments)]
pub fn verify_check_with_case_options(
    repo_root_raw: &str,
    receipt_path: &str,
    expected_cmd: &str,
    relevant_paths: &str,
    ignore_dirty_paths: &str,
    target_commit_sha: &str,
    has_target_commit_sha: bool,
    expected_scope: &str,
    required_cases_raw: &[String],
) -> Result<(String, i32), B3Error> {
    verify_check_with_case_and_attempt_options(
        repo_root_raw,
        receipt_path,
        expected_cmd,
        relevant_paths,
        ignore_dirty_paths,
        target_commit_sha,
        has_target_commit_sha,
        expected_scope,
        required_cases_raw,
        "",
    )
}

/// Validates a `b3-verify-v1` receipt for `verify-check` with optional `--expected-scope`,
/// repeatable `--required-case` targets, and optional `--attempt-id` binding.
#[allow(clippy::too_many_arguments)]
pub fn verify_check_with_case_and_attempt_options(
    repo_root_raw: &str,
    receipt_path: &str,
    expected_cmd: &str,
    relevant_paths: &str,
    ignore_dirty_paths: &str,
    target_commit_sha: &str,
    has_target_commit_sha: bool,
    expected_scope: &str,
    required_cases_raw: &[String],
    expected_attempt_id: &str,
) -> Result<(String, i32), B3Error> {
    if has_target_commit_sha && target_commit_sha.trim().is_empty() {
        return Err(fail("VERIFY_CHECK_FAIL: empty --target-commit-sha", 1));
    }
    let parsed_required_cases = parse_required_cases(required_cases_raw).map_err(|e| {
        fail(
            format!("VERIFY_CHECK_FAIL: invalid --required-case: {e}"),
            1,
        )
    })?;
    let ignored = split_path_csv_checked(ignore_dirty_paths, "VERIFY_CHECK_FAIL", true, None)?;
    let repo_root = normalize_repo_root(repo_root_raw)?;
    let canonical_rel_paths =
        if relevant_paths.trim().is_empty() || relevant_paths.trim().eq_ignore_ascii_case("ALL") {
            relevant_paths.to_string()
        } else if let Some(parsed) = valid_cli_receipt_rel_list(relevant_paths) {
            parsed.join(",")
        } else {
            // Preserve receipt-first error precedence in `test_verify_receipt_inner`, while ensuring
            // an invalid CLI list cannot accidentally parse as a literal canonical path.
            "invalid:*".to_string()
        };
    let res = test_verify_receipt_checked_with_cases_and_attempt(
        &repo_root,
        receipt_path,
        &ignored,
        expected_cmd,
        &canonical_rel_paths,
        target_commit_sha,
        expected_scope,
        &parsed_required_cases,
        expected_attempt_id,
    );
    Ok((res.message, res.code))
}

#[cfg(test)]
mod tests {
    use super::{
        is_dependency_or_config_manifest, manifest_git_pathspecs, MANIFEST_EXACT_NAMES,
        MANIFEST_EXTS, MANIFEST_GLOB_PATTERNS,
    };

    #[test]
    fn manifest_matcher_accepts_exact_lint_and_analyzer_configs() {
        for path in [
            ".cargo/config",
            "nested/.cargo/config",
            ".cargo/config.toml",
            "nested/.cargo/config.toml",
            "nested/.CARGO/CONFIG",
            "clippy.toml",
            ".clippy.toml",
            "rustfmt.toml",
            ".rustfmt.toml",
            "biome.json",
            "biome.jsonc",
            "knip.json",
            "knip.jsonc",
            ".editorconfig",
            "jsconfig.json",
            "ruff.toml",
            ".ruff.toml",
            "pyrightconfig.json",
            "mypy.ini",
            ".flake8",
            "setup.cfg",
            ".golangci.yml",
            ".golangci.yaml",
            ".shellcheckrc",
            ".yamllint",
            ".yamllint.yml",
            ".yamllint.yaml",
            ".markdownlint.json",
            ".markdownlint.yaml",
            ".markdownlint.yml",
            ".markdownlint-cli2.jsonc",
            ".markdownlint-cli2.yaml",
            ".pre-commit-config.yaml",
            ".eslintrc",
            ".eslintignore",
            ".stylelintrc",
            ".stylelintignore",
            ".prettierrc",
            ".prettierignore",
            "Makefile",
            ".npmrc",
            "pnpm-workspace.yaml",
            "packages/app/.ruff.toml",
            r".\SubDir\Clippy.TOML",
            ".cargo/config.toml",
            "services/api/Api.csproj",
            "MyApp.sln",
        ] {
            assert!(
                is_dependency_or_config_manifest(path),
                "expected manifest match for {path}"
            );
        }
    }

    #[test]
    fn manifest_matcher_accepts_glob_config_patterns() {
        for path in [
            "eslint.config.mjs",
            "apps/web/eslint.config.ts",
            ".eslintrc.cjs",
            ".eslintrc.json",
            "tsconfig.app.json",
            "packages/ui/tsconfig.build.json",
            "knip.config.ts",
            ".stylelintrc.json",
            "stylelint.config.mjs",
            "prettier.config.mjs",
            ".prettierrc.json",
            ".PrettierRC.YAML",
        ] {
            assert!(
                is_dependency_or_config_manifest(path),
                "expected glob manifest match for {path}"
            );
        }
    }

    #[test]
    fn manifest_matcher_rejects_non_manifest_files() {
        for path in [
            "src/config",
            "src/other/config",
            ".cargo/config.bak",
            "nested/.cargo/config-example",
            "",
            "src/main.rs",
            "eslint.config",
            "notes/tsconfig.txt",
            "tsconfig.json.bak",
            "docs/clippy.toml.md",
            "prettier.config",
            "knip.config",
        ] {
            assert!(
                !is_dependency_or_config_manifest(path),
                "expected non-manifest rejection for {path}"
            );
        }
    }

    #[test]
    fn manifest_git_pathspecs_contains_all_exact_glob_and_ext_patterns() {
        let specs = manifest_git_pathspecs();
        assert!(specs.contains(&":(icase,glob)**/.cargo/config.toml".to_string()));
        assert!(specs.contains(&":(icase,glob)**/.cargo/config".to_string()));
        for name in MANIFEST_EXACT_NAMES {
            let expected = format!(":(icase,glob)**/{name}");
            assert!(
                specs.contains(&expected),
                "missing exact pathspec {expected}"
            );
        }
        for pat in MANIFEST_GLOB_PATTERNS {
            let expected = format!(":(icase,glob)**/{pat}");
            assert!(
                specs.contains(&expected),
                "missing glob pathspec {expected}"
            );
        }
        for ext in MANIFEST_EXTS {
            let expected = format!(":(icase,glob)**/*.{ext}");
            assert!(specs.contains(&expected), "missing ext pathspec {expected}");
        }
        assert!(specs.contains(&":(icase,glob)**/.github/workflows/**/*.yml".to_string()));
        assert!(specs.contains(&":(icase,glob)**/.github/workflows/**/*.yaml".to_string()));
        assert!(specs.contains(&":(icase,glob)**/.b3/config.toml".to_string()));
        assert!(specs.contains(&":(icase,glob)**/.b3/policy.toml".to_string()));
        assert!(specs.contains(&":(icase,glob)**/.b3/home".to_string()));
        assert!(specs.contains(&":(icase,glob)**/.b3/hooks/**".to_string()));
        assert_eq!(
            specs.len(),
            8 + MANIFEST_EXACT_NAMES.len() + MANIFEST_GLOB_PATTERNS.len() + MANIFEST_EXTS.len()
        );
    }

    #[test]
    fn batch_hash_object_matches_single_and_handles_crlf_and_spaces() {
        use super::{git_hash_object_file, git_hash_object_files_batch, is_stdin_paths_safe};
        use crate::guard::test_support::{git_ok, TempDirGuard};
        use std::fs;

        let tmp = TempDirGuard::new("verify-batch-hash");
        fs::create_dir_all(tmp.join("dir with spaces")).expect("mkdir spaces");
        fs::create_dir_all(tmp.join("sub")).expect("mkdir sub");
        git_ok(&tmp, &["init"]);

        // Empty batch returns empty map without errors
        let empty =
            git_hash_object_files_batch(&tmp, &[], "git hash-object failed").expect("empty batch");
        assert!(empty.is_empty());

        // Partitioning guard checks
        assert!(!is_stdin_paths_safe(""));
        assert!(!is_stdin_paths_safe("\"leading_quote.txt"));
        assert!(!is_stdin_paths_safe("bad\nline.txt"));
        assert!(!is_stdin_paths_safe("bad\rline.txt"));
        assert!(!is_stdin_paths_safe("bad\0nul.txt"));
        assert!(is_stdin_paths_safe("dir with spaces/file name.txt"));

        let space_rel = "dir with spaces/file name.txt".to_string();
        let crlf_rel = "sub/crlf_file.txt".to_string();
        let plain_rel = "plain.txt".to_string();

        fs::write(
            tmp.join("dir with spaces").join("file name.txt"),
            b"hello spaces\n",
        )
        .expect("write space file");
        fs::write(tmp.join("sub").join("crlf_file.txt"), b"line1\r\nline2\r\n")
            .expect("write crlf file");
        fs::write(tmp.join("plain.txt"), b"plain content\n").expect("write plain file");

        // Single-item + duplicate path (deduplicated to len 1)
        let single_dup = git_hash_object_files_batch(
            &tmp,
            &[plain_rel.clone(), plain_rel.clone()],
            "git hash-object failed",
        )
        .expect("single dup batch");
        assert_eq!(single_dup.len(), 1);
        assert_eq!(
            single_dup[&plain_rel],
            git_hash_object_file(&tmp, &plain_rel, "single").expect("single plain")
        );

        // Multi-file batch with spaces, CRLF content, and duplicates
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut inputs = vec![
            space_rel.clone(),
            crlf_rel.clone(),
            plain_rel.clone(),
            space_rel.clone(),
            crlf_rel.clone(),
        ];

        #[cfg(unix)]
        let quoted_rel = "\"quoted_name.txt".to_string();
        #[cfg(unix)]
        {
            fs::write(tmp.join("\"quoted_name.txt"), b"quoted content\n")
                .expect("write quoted file");
            inputs.push(quoted_rel.clone());
        }

        let batched = git_hash_object_files_batch(&tmp, &inputs, "git hash-object failed")
            .expect("multi batch");
        assert_eq!(batched.len(), if cfg!(unix) { 4 } else { 3 });
        for p in [&space_rel, &crlf_rel, &plain_rel] {
            let expected =
                git_hash_object_file(&tmp, p, &format!("git hash-object failed for {p}"))
                    .expect("single hash");
            assert_eq!(batched[p], expected, "mismatch for {p}");
        }
        #[cfg(unix)]
        {
            let expected_q = git_hash_object_file(
                &tmp,
                &quoted_rel,
                &format!("git hash-object failed for {quoted_rel}"),
            )
            .expect("single quoted hash");
            assert_eq!(batched[&quoted_rel], expected_q);
        }

        // Leading-quote unsafe path routes directly to git_hash_object_file and preserves error
        let quoted_err = git_hash_object_files_batch(
            &tmp,
            &[plain_rel.clone(), "\"nonexistent_quoted.txt".to_string()],
            "git hash-object failed",
        )
        .unwrap_err();
        assert!(
            quoted_err
                .message
                .starts_with("GIT_ERROR: git hash-object failed for \"nonexistent_quoted.txt:"),
            "unexpected quoted error: {}",
            quoted_err.message
        );

        // Missing file in multi-file safe batch triggers per-file fallback error
        let missing_err = git_hash_object_files_batch(
            &tmp,
            &[plain_rel, "sub/does_not_exist.txt".to_string()],
            "git hash-object failed",
        )
        .unwrap_err();
        assert!(
            missing_err
                .message
                .starts_with("GIT_ERROR: git hash-object failed for sub/does_not_exist.txt:"),
            "unexpected missing error: {}",
            missing_err.message
        );
    }

    #[test]
    fn scope_satisfies_and_all_coverage_contracts() {
        use super::{scope_satisfies, validate_receipt_covers_paths};

        assert!(scope_satisfies("scoped", ""));
        assert!(scope_satisfies("scoped", "scoped"));
        assert!(scope_satisfies("batch", "scoped"));
        assert!(scope_satisfies("full", "scoped"));
        assert!(scope_satisfies("FULL", "batch"));
        assert!(scope_satisfies("full", "full"));

        assert!(!scope_satisfies("", "scoped"));
        assert!(!scope_satisfies("scoped", "batch"));
        assert!(!scope_satisfies("scoped", "full"));
        assert!(!scope_satisfies("batch", "full"));
        assert!(!scope_satisfies("unit", "integration"));
        assert!(scope_satisfies("unit", "unit"));

        assert_eq!(
            validate_receipt_covers_paths("ALL", &["src/a.rs".to_string()]),
            None
        );
        assert_eq!(
            validate_receipt_covers_paths(".", &["src/a.rs".to_string()]),
            None
        );
        assert_eq!(
            validate_receipt_covers_paths("src/a.rs", &["src/a.rs".to_string()]),
            None
        );
        assert_eq!(
            validate_receipt_covers_paths(
                "src/a.rs",
                &["src/a.rs".to_string(), "src/b.rs".to_string()]
            ),
            Some(vec!["src/b.rs".to_string()])
        );
        assert_eq!(validate_receipt_covers_paths("src/a.rs", &[]), Some(vec![]));

        // Standalone root-level dynamic-route directories round-trip canonically in persisted
        // receipt CSV without outer-bracket list stripping, while CLI `--relevant-paths` keeps
        // bracket-list grammar parity (`./[id]` -> `[id]`, `[a,b]` -> `a,b`).
        for dir in ["[id]", "[...slug]", "[[...slug]]"] {
            assert_eq!(
                super::valid_receipt_rel_list(dir),
                Some(vec![dir.to_string()])
            );
            assert_eq!(
                validate_receipt_covers_paths(dir, &[format!("{dir}/page.tsx")]),
                None
            );
            assert_eq!(
                super::valid_cli_receipt_rel_list(&format!("./{dir}")),
                Some(vec![dir.to_string()])
            );
        }
        assert_eq!(
            super::valid_receipt_rel_list("[id],src/a.rs"),
            Some(vec!["[id]".to_string(), "src/a.rs".to_string()])
        );
        assert_eq!(super::valid_receipt_rel_list("[]"), None);
        assert_eq!(
            super::valid_cli_receipt_rel_list("[src/a.rs,src/b.rs]"),
            Some(vec!["src/a.rs".to_string(), "src/b.rs".to_string()])
        );
        assert_eq!(
            super::valid_cli_receipt_rel_list("[id]"),
            Some(vec!["id".to_string()])
        );
    }

    #[test]
    fn timeout_resolution_and_failure_excerpt_sanitization() {
        use super::{
            format_compact_failure_excerpt, has_tool_unavailable_marker, redact_sensitive_text,
            resolve_verify_timeout_ms, sanitize_and_redact_line, DEFAULT_VERIFY_TIMEOUT_MS,
            MAX_VERIFY_TIMEOUT_MS,
        };

        assert_eq!(
            resolve_verify_timeout_ms(None).unwrap(),
            Some(DEFAULT_VERIFY_TIMEOUT_MS)
        );
        assert_eq!(resolve_verify_timeout_ms(Some(0)).unwrap(), None);
        assert_eq!(
            resolve_verify_timeout_ms(Some(12_345)).unwrap(),
            Some(12_345)
        );
        assert!(resolve_verify_timeout_ms(Some(MAX_VERIFY_TIMEOUT_MS + 1)).is_err());

        assert_eq!(
            redact_sensitive_text("token ghp_1234567890abcdef here"),
            "token [REDACTED] here"
        );
        assert_eq!(
            redact_sensitive_text("Authorization: Bearer super_secret_token_123"),
            "Authorization: Bearer [REDACTED]"
        );
        assert_eq!(
            redact_sensitive_text("https://alice:hunter2@example.com/repo.git"),
            "https://[REDACTED]@example.com/repo.git"
        );
        assert_eq!(
            redact_sensitive_text("-----BEGIN RSA PRIVATE KEY-----"),
            "[REDACTED:PRIVATE_KEY]"
        );
        assert_eq!(
            redact_sensitive_text("info secret; SECRET=topsecret123"),
            "info secret; SECRET=[REDACTED]"
        );
        assert_eq!(
            redact_sensitive_text("{\"token\":\"secret123\"}"),
            "{\"token\":\"[REDACTED]\"}"
        );
        assert_eq!(
            redact_sensitive_text("TOKEN=a status=500 API_KEY=b"),
            "TOKEN=[REDACTED] status=500 API_KEY=[REDACTED]"
        );
        assert_eq!(
            redact_sensitive_text("{\"token\":\"a\",\"user\":\"bob\",\"secret\":\"b\"}"),
            "{\"token\":\"[REDACTED]\",\"user\":\"bob\",\"secret\":\"[REDACTED]\"}"
        );
        assert_eq!(
            redact_sensitive_text("SECRET=1 SECRET=2"),
            "SECRET=[REDACTED] SECRET=[REDACTED]"
        );
        assert_eq!(
            redact_sensitive_text("token=\"escaped \\\"val\\\" here\" ok=1 password='pw'"),
            "token=\"[REDACTED]\" ok=1 password='[REDACTED]'"
        );
        assert_eq!(
            redact_sensitive_text("token:raw_no_space"),
            "token:[REDACTED]"
        );
        assert_eq!(
            redact_sensitive_text("Authorization: Basic dXNlcjpwYXNzMTIz"),
            "Authorization: Basic [REDACTED]"
        );
        assert_eq!(
            redact_sensitive_text("aws ASIA1234567890ABCDEF and sk_live_1234567890abcdef"),
            "aws [REDACTED] and [REDACTED]"
        );
        assert_eq!(
            redact_sensitive_text("jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjMifQ.sig123456"),
            "jwt [REDACTED]"
        );
        assert_eq!(
            redact_sensitive_text("café secret=val_utf8"),
            "café secret=[REDACTED]"
        );

        let sanitized = sanitize_and_redact_line(
            "\x1b[31merror: bad\x1b[0m\x07\u{009B}31m\u{2028}sk-1234567890abcdef12",
        );
        assert!(!sanitized.contains("[31m"), "sanitized={sanitized:?}");
        assert!(!sanitized.contains('\x07'), "sanitized={sanitized:?}");
        assert!(
            !sanitized.contains('\u{009B}') && !sanitized.contains('\u{2028}'),
            "sanitized={sanitized:?}"
        );
        assert!(
            sanitized.contains("error: bad [REDACTED]"),
            "sanitized={sanitized:?}"
        );

        let long_sanitized = sanitize_and_redact_line(&"x".repeat(650));
        assert!(long_sanitized.contains("...[truncated "));
        assert!(long_sanitized.ends_with("B]"));
        assert!(long_sanitized.len() <= super::MAX_EXCERPT_LINE_BYTES);

        let pem_lines = vec![
            "-----BEGIN RSA PRIVATE KEY-----".to_string(),
            "MIIEowIBAAKCAQEAsecretkeymaterial".to_string(),
            "-----END RSA PRIVATE KEY-----".to_string(),
        ];
        let pem_excerpt = format_compact_failure_excerpt(&pem_lines, 35, "none").join("\n");
        assert!(
            !pem_excerpt.contains("MIIEowIBAAKCAQEAsecretkeymaterial"),
            "PEM body leaked: {pem_excerpt}"
        );

        let mut raw_lines: Vec<String> = (1..=80).map(|i| format!("noise line {i}")).collect();
        raw_lines[42] = "\x1b[31merror: late broken symbol ghp_abcdef1234567890\x1b[0m".to_string();
        raw_lines[79] = "final failure summary line".to_string();
        let excerpt = format_compact_failure_excerpt(&raw_lines, 35, "evidence/t.verify.log");
        assert!(excerpt.len() <= 35, "len={}", excerpt.len());
        let joined = excerpt.join("\n");
        assert!(joined.contains("... [truncated: showing "), "{joined}");
        assert!(
            joined.contains("full log: evidence/t.verify.log"),
            "{joined}"
        );
        assert!(
            joined.contains("error: late broken symbol [REDACTED]"),
            "{joined}"
        );
        assert!(!joined.contains("ghp_abcdef1234567890"), "{joined}");
        assert!(joined.contains("final failure summary line"), "{joined}");

        assert!(!has_tool_unavailable_marker("command not found", 0));
        assert!(has_tool_unavailable_marker("anything", 127));
        assert!(has_tool_unavailable_marker(
            "sh: 1: cargo_missing: command not found",
            1
        ));
    }

    #[test]
    fn corrupt_receipt_metadata_and_non_pass_statuses_fail_closed() {
        use super::{test_verify_receipt, DEFAULT_VERIFY_TIMEOUT_MS, MAX_VERIFY_TIMEOUT_MS};
        use crate::fs::write_atomic_lf;
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;
        use std::path::Path;

        let (tmp, _state) = init_test_repo("verify-receipt-status");
        fs::write(tmp.join("a.txt"), "ok\n").expect("write a.txt");
        git_ok(&tmp, &["add", "a.txt"]);
        git_ok(&tmp, &["commit", "-m", "init"]);
        let head_sha = git_ok(&tmp, &["rev-parse", "HEAD"]);
        let fp = super::get_tree_fingerprint(&tmp, &[], &[], "").unwrap();

        let tmp_str = tmp.as_str();
        let run_id =
            crate::guard::runs::new_run(&tmp_str, "unit-status", "20261201-0001", "ship").unwrap();
        let run_dir = crate::guard::runs::resolve_run(&tmp_str, &run_id, "ship", false).unwrap();
        let rec_path = format!("{run_dir}/evidence/u.verify");
        let log_path = format!("{run_dir}/evidence/u.verify.log");
        write_atomic_lf(Path::new(&log_path), "raw log\n").unwrap();

        let cur_env = super::compute_verify_env_hash();
        let mk = |status: &str, exit_code: i32, extra: &str| {
            format!(
                "schema=b3-verify-v1\ntask_id=T1\nscope=scoped\nhead_sha={head_sha}\ntree_hash={}\nrelevant_paths=ALL\nexit_code={exit_code}\nstatus={status}\nduration_ms=5\n{extra}command=echo ok\nenv_hash={cur_env}\nlog_path={log_path}\nrun_id={run_id}\nfp_version=b3-fp-v1\nverifier_kind=fresh\ntimestamp_utc=2026-12-01T00:00:00Z\n",
                fp.tree_hash
            )
        };

        for (status, exit_code, fk) in [
            ("TIMEOUT", 124, "failure_kind=timeout\ntimeout_ms=800\n"),
            ("INPUT_MUTATED", 0, "failure_kind=input_mutated\n"),
        ] {
            write_atomic_lf(Path::new(&rec_path), &mk(status, exit_code, fk)).unwrap();
            let res = test_verify_receipt(&tmp, &rec_path, &[], "", "", "");
            assert_eq!(res.code, 1);
            assert!(
                res.message.contains("VERIFY_FAILED_RECEIPT:"),
                "unexpected: {}",
                res.message
            );
        }

        write_atomic_lf(
            Path::new(&rec_path),
            &mk("PASS", 0, "failure_kind=command_failed\n"),
        )
        .unwrap();
        assert!(test_verify_receipt(&tmp, &rec_path, &[], "", "", "")
            .message
            .contains("VERIFY_CORRUPT: PASS receipt cannot set failure_kind"));

        write_atomic_lf(
            Path::new(&rec_path),
            &mk("FAIL", 1, "failure_kind=bogus_kind\n"),
        )
        .unwrap();
        assert!(test_verify_receipt(&tmp, &rec_path, &[], "", "", "")
            .message
            .contains("VERIFY_CORRUPT: invalid failure_kind"));

        write_atomic_lf(
            Path::new(&rec_path),
            &mk(
                "FAIL",
                1,
                &format!("timeout_ms={}\n", MAX_VERIFY_TIMEOUT_MS + 1),
            ),
        )
        .unwrap();
        assert!(test_verify_receipt(&tmp, &rec_path, &[], "", "", "")
            .message
            .contains("VERIFY_CORRUPT: invalid timeout_ms"));

        write_atomic_lf(
            Path::new(&rec_path),
            &mk(
                "PASS",
                0,
                &format!("timeout_ms={DEFAULT_VERIFY_TIMEOUT_MS}\n"),
            ),
        )
        .unwrap();
        assert_eq!(
            test_verify_receipt(&tmp, &rec_path, &[], "", "", "").code,
            0
        );

        let mismatched_env = "0".repeat(64);
        write_atomic_lf(
            Path::new(&rec_path),
            &format!(
                "schema=b3-verify-v1\ntask_id=T1\nscope=scoped\nhead_sha={head_sha}\ntree_hash={}\nrelevant_paths=ALL\nexit_code=0\nstatus=PASS\nduration_ms=5\ncommand=echo ok\nenv_hash={mismatched_env}\nlog_path={log_path}\nrun_id={run_id}\nfp_version=b3-fp-v1\nverifier_kind=fresh\ntimestamp_utc=2026-12-01T00:00:00Z\n",
                fp.tree_hash
            ),
        )
        .unwrap();
        let cur_env_res = test_verify_receipt(&tmp, &rec_path, &[], "", "", "");
        assert_eq!(cur_env_res.code, 1);
        assert!(
            cur_env_res
                .message
                .contains("VERIFY_MISMATCH: execution environment mismatch"),
            "{}",
            cur_env_res.message
        );
        let hist_res = test_verify_receipt(&tmp, &rec_path, &[], "", "", &head_sha);
        assert_eq!(hist_res.code, 0, "{}", hist_res.message);
    }

    #[test]
    fn verify_receipt_with_maps_matches_standalone_on_all_and_scoped_with_manifests() {
        use super::{
            collect_tree_fingerprint_maps, read_compact_log_excerpt,
            test_verify_receipt_for_commit_or_ancestor, test_verify_receipt_with_maps, verify_run,
        };
        use crate::fs::write_atomic_lf;
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;
        use std::path::Path;

        let (tmp, _state) = init_test_repo("verify-with-maps");
        fs::create_dir_all(tmp.join("src")).expect("mkdir src");
        fs::create_dir_all(tmp.join("docs")).expect("mkdir docs");

        write_atomic_lf(&tmp.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
        write_atomic_lf(&tmp.join("src/lib.rs"), "pub fn a() -> i32 { 1 }\n").unwrap();
        write_atomic_lf(&tmp.join("docs/readme.md"), "hello\n").unwrap();
        git_ok(&tmp, &["add", "Cargo.toml", "src/lib.rs", "docs/readme.md"]);
        git_ok(&tmp, &["commit", "-m", "init"]);

        let tmp_str = tmp.as_str();
        let run_id =
            crate::guard::runs::new_run(&tmp_str, "maps-eq", "20261201-0002", "ship").unwrap();
        let run_dir = crate::guard::runs::resolve_run(&tmp_str, &run_id, "ship", false).unwrap();
        let all_rec = format!("{run_dir}/evidence/all.verify");
        let scoped_rec = format!("{run_dir}/evidence/scoped.verify");
        let fail_rec = format!("{run_dir}/evidence/fail.verify");
        let fail_log = format!("{run_dir}/evidence/fail.verify.log");

        assert_eq!(
            verify_run(&tmp_str, "echo all", &all_rec, "T1", "full", "", "", "")
                .unwrap()
                .1,
            0
        );
        assert_eq!(
            verify_run(
                &tmp_str,
                "echo scoped",
                &scoped_rec,
                "T2",
                "scoped",
                "src/lib.rs",
                "",
                ""
            )
            .unwrap()
            .1,
            0
        );

        let assert_eq_results = |rec: &str, maps: &super::TreeFingerprintMaps| {
            let (standalone, _) = test_verify_receipt_for_commit_or_ancestor(&tmp, rec, &[], "");
            let (with_maps, summary) = test_verify_receipt_with_maps(
                &tmp,
                rec,
                &[],
                "",
                "",
                "",
                "",
                true,
                Some(maps),
                Some(&maps.head_sha),
            );
            assert_eq!(with_maps.code, standalone.code, "rec={rec}");
            assert_eq!(with_maps.message, standalone.message, "rec={rec}");
            assert_eq!(
                with_maps.relevant_paths_csv, standalone.relevant_paths_csv,
                "rec={rec}"
            );
            assert_eq!(
                with_maps.unstaged_in_scope, standalone.unstaged_in_scope,
                "rec={rec}"
            );
            assert!(summary.is_some(), "expected summary for {rec}");
        };

        // 1. Clean working tree: both ALL and scoped match standalone PASS.
        let maps_clean = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        assert_eq_results(&all_rec, &maps_clean);
        assert_eq_results(&scoped_rec, &maps_clean);

        // 2. Empty commit advances HEAD while tree matches (ancestor head allowed).
        git_ok(&tmp, &["commit", "--allow-empty", "-m", "empty"]);
        let maps_anc = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        assert_eq_results(&all_rec, &maps_anc);
        assert_eq_results(&scoped_rec, &maps_anc);

        // 3. Unstaged edit outside scope (docs/readme.md): ALL becomes STALE, scoped stays PASS.
        write_atomic_lf(&tmp.join("docs/readme.md"), "changed\n").unwrap();
        let maps_docs = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        assert_eq_results(&all_rec, &maps_docs);
        assert_eq_results(&scoped_rec, &maps_docs);

        // 4. Restore docs/readme.md and modify Cargo.toml (manifest outside src/lib.rs):
        //    both ALL and scoped become STALE identically!
        write_atomic_lf(&tmp.join("docs/readme.md"), "hello\n").unwrap();
        write_atomic_lf(
            &tmp.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.2.0\"\n",
        )
        .unwrap();
        let maps_manifest = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        let (sc_standalone, _) =
            test_verify_receipt_for_commit_or_ancestor(&tmp, &scoped_rec, &[], "");
        assert_eq!(sc_standalone.code, 2, "manifest change must stale scoped");
        assert_eq_results(&all_rec, &maps_manifest);
        assert_eq_results(&scoped_rec, &maps_manifest);

        // 5. Failed receipt summary + compact log excerpt redaction.
        write_atomic_lf(
            Path::new(&fail_log),
            "line 1 ok\nerror: bad token ghp_1234567890abcdef\n",
        )
        .unwrap();
        let cur_env = super::compute_verify_env_hash();
        write_atomic_lf(
            Path::new(&fail_rec),
            &format!(
                "schema=b3-verify-v1\ntask_id=T3\nscope=scoped\nhead_sha={}\ntree_hash={}\nrelevant_paths=src/lib.rs\nexit_code=1\nstatus=FAIL\nfailure_kind=command_failed\ncommand=cargo test\nenv_hash={cur_env}\nlog_path={fail_log}\ntimestamp_utc=2026-12-01T00:00:00Z\n",
                maps_manifest.head_sha,
                "a".repeat(40)
            ),
        )
        .unwrap();
        let (fail_res, fail_sum) = test_verify_receipt_with_maps(
            &tmp,
            &fail_rec,
            &[],
            "",
            "",
            "",
            "",
            true,
            Some(&maps_manifest),
            Some(&maps_manifest.head_sha),
        );
        assert_eq!(fail_res.code, 1);
        let fail_sum = fail_sum.expect("summary for non-corrupt FAIL receipt");
        assert_eq!(fail_sum.task_id, "T3");
        assert_eq!(fail_sum.status, "FAIL");
        assert_eq!(fail_sum.exit_code, 1);
        assert_eq!(fail_sum.failure_kind, "command_failed");
        assert_eq!(fail_sum.log_path, fail_log);
        let excerpt = read_compact_log_excerpt(&tmp, &fail_sum.log_path, 5).expect("excerpt");
        assert!(excerpt.contains("[REDACTED]"), "{excerpt}");
        assert!(!excerpt.contains("ghp_1234567890abcdef"), "{excerpt}");
        assert!(read_compact_log_excerpt(&tmp, "../escape.log", 5).is_none());
    }

    #[test]
    fn test_verify_receipt_with_maps_and_target_commit_matches_ignored_b3_config() {
        use super::{
            collect_tree_fingerprint_maps, test_verify_receipt_for_commit_or_ancestor,
            test_verify_receipt_with_maps, verify_run,
        };
        use crate::fs::write_atomic_lf;
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;

        let (tmp, _state) = init_test_repo("verify-maps-ign-cfg");
        fs::create_dir_all(tmp.join("src")).expect("mkdir src");
        fs::create_dir_all(tmp.join(".b3")).expect("mkdir .b3");
        write_atomic_lf(&tmp.join(".gitignore"), ".b3/config.toml\n").unwrap();
        write_atomic_lf(&tmp.join("src/lib.rs"), "pub fn a() -> i32 { 1 }\n").unwrap();
        write_atomic_lf(&tmp.join(".b3/config.toml"), "[review]\nbugbot = \"off\"\n").unwrap();
        git_ok(&tmp, &["add", ".gitignore", "src/lib.rs"]);
        git_ok(&tmp, &["commit", "-m", "init"]);

        let tmp_str = tmp.as_str();
        let run_id =
            crate::guard::runs::new_run(&tmp_str, "maps-ign", "20261201-0003", "ship").unwrap();
        let run_dir = crate::guard::runs::resolve_run(&tmp_str, &run_id, "ship", false).unwrap();
        let all_rec = format!("{run_dir}/evidence/all.verify");
        let scoped_rec = format!("{run_dir}/evidence/scoped.verify");

        assert_eq!(
            verify_run(&tmp_str, "echo all", &all_rec, "T1", "full", "", "", "")
                .unwrap()
                .1,
            0
        );
        assert_eq!(
            verify_run(
                &tmp_str,
                "echo scoped",
                &scoped_rec,
                "T2",
                "scoped",
                "src/lib.rs",
                "",
                ""
            )
            .unwrap()
            .1,
            0
        );

        let wt_maps = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        let head_sha = wt_maps.head_sha.clone();
        for rec in [&all_rec, &scoped_rec] {
            let (with_maps, _) = test_verify_receipt_with_maps(
                &tmp,
                rec,
                &[],
                "",
                "",
                "",
                "",
                true,
                Some(&wt_maps),
                Some(&head_sha),
            );
            assert_eq!(
                with_maps.code, 0,
                "wt_maps must pass for {rec}: {}",
                with_maps.message
            );
            let (commit_res, exact) =
                test_verify_receipt_for_commit_or_ancestor(&tmp, rec, &[], &head_sha);
            assert_eq!(
                commit_res.code, 0,
                "target_commit must pass for {rec}: {}",
                commit_res.message
            );
            assert!(exact);
        }

        // Appending/editing orchestration-only sections ([parallel], [context]) in gitignored
        // .b3/config.toml must keep both wt_maps and target_commit receipts valid.
        write_atomic_lf(
            &tmp.join(".b3/config.toml"),
            "[review]\nbugbot = \"off\"\n[parallel]\nmax_concurrency = 1\n[context]\npacket_max_bytes = 1024\n",
        )
        .unwrap();
        let wt_maps_orch = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        for rec in [&all_rec, &scoped_rec] {
            let (with_maps, _) = test_verify_receipt_with_maps(
                &tmp,
                rec,
                &[],
                "",
                "",
                "",
                "",
                true,
                Some(&wt_maps_orch),
                Some(&head_sha),
            );
            assert_eq!(
                with_maps.code, 0,
                "orchestration-only edit must keep wt_maps valid for {rec}: {}",
                with_maps.message
            );
            let (commit_res, exact) =
                test_verify_receipt_for_commit_or_ancestor(&tmp, rec, &[], &head_sha);
            assert_eq!(
                commit_res.code, 0,
                "orchestration-only edit must keep target_commit valid for {rec}: {}",
                commit_res.message
            );
            assert!(exact);
        }

        // Editing verification-relevant [review] in gitignored .b3/config.toml must stale both.
        write_atomic_lf(
            &tmp.join(".b3/config.toml"),
            "[review]\nbugbot = \"required\"\n",
        )
        .unwrap();
        let wt_maps_mut = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        for rec in [&all_rec, &scoped_rec] {
            let (with_maps, _) = test_verify_receipt_with_maps(
                &tmp,
                rec,
                &[],
                "",
                "",
                "",
                "",
                true,
                Some(&wt_maps_mut),
                Some(&head_sha),
            );
            assert_eq!(
                with_maps.code, 2,
                "mutated ignored config must stale wt_maps: {}",
                with_maps.message
            );
            let (commit_res, _) =
                test_verify_receipt_for_commit_or_ancestor(&tmp, rec, &[], &head_sha);
            assert_eq!(
                commit_res.code, 2,
                "mutated ignored config must stale target_commit: {}",
                commit_res.message
            );
        }
    }

    #[test]
    fn read_ignored_b3_config_entry_uses_strict_toml_case_sensitivity_and_bounds() {
        use super::read_ignored_b3_config_entry;
        use crate::guard::test_support::TempDirGuard;
        use crate::toml_lite::MAX_TOML_BYTES;
        use std::collections::BTreeSet;
        use std::fs;

        // Zero-Git plain directory (no `.git` directory or git subprocesses).
        let plain = TempDirGuard::new("f08-cfg-strict");
        let cfg = plain.path.join(".b3/config.toml");

        assert_eq!(
            read_ignored_b3_config_entry(&plain.path, &[]).unwrap(),
            None
        );

        fs::create_dir_all(plain.path.join(".b3")).expect("mkdir .b3");
        assert_eq!(
            read_ignored_b3_config_entry(&plain.path, &[]).unwrap(),
            None
        );

        // Comments-only or valid orchestration-only sections yield None.
        for empty_or_orch in [
            "".to_string(),
            "# comment only\n\n".to_string(),
            "[models]\nrouting = \"balanced\"\n[models.tiers]\neconomy = \"fast\"\n[models.roles]\nmain = [\"balanced\"]\n[models.hosts.codex]\neconomy = \"fast\"\n[models.hosts.codex.roles]\nmain = [\"balanced\"]\n[models.hosts.codex.reasoning]\nbalanced = \"high\"\n[planning]\nunderstanding_threshold = 80\n[parallel]\nmax_concurrency = 4\n[context]\npacket_max_bytes = 4096\n[hooks]\nenabled = true\n".to_string(),
        ] {
            fs::write(&cfg, empty_or_orch).unwrap();
            assert_eq!(
                read_ignored_b3_config_entry(&plain.path, &[]).unwrap(),
                None
            );
        }

        // Semantic distinctions must never collide across case, array-of-tables, root vs table,
        // empty non-orchestration table, or invalid syntax (including inside orchestration tables).
        let distinct_cases: &[(&str, &[u8], &str)] = &[
            (
                "lower_review",
                b"[review]\nbugbot = \"required\"\n",
                "100644 cfg-v1 ",
            ),
            (
                "upper_review",
                b"[Review]\nbugbot = \"required\"\n",
                "100644 cfg-v1 ",
            ),
            (
                "array_review",
                b"[[review]]\nbugbot = \"required\"\n",
                "100644 cfg-invalid ",
            ),
            (
                "valid_plus_broken_orch",
                b"[review]\nbugbot = \"required\"\n[parallel]\n!!!broken\n",
                "100644 cfg-invalid ",
            ),
            (
                "broken_orch_only",
                b"[parallel]\n!!!broken\n",
                "100644 cfg-invalid ",
            ),
            (
                "upper_parallel",
                b"[Parallel]\nmax_concurrency = 2\n",
                "100644 cfg-v1 ",
            ),
            (
                "upper_key",
                b"[review]\nBugbot = \"required\"\n",
                "100644 cfg-v1 ",
            ),
            ("root_key", b"bugbot = \"required\"\n", "100644 cfg-v1 "),
            ("empty_review_tbl", b"[review]\n", "100644 cfg-v1 "),
            (
                "dup_key",
                b"[review]\nbugbot = \"off\"\nbugbot = \"required\"\n",
                "100644 cfg-invalid ",
            ),
            (
                "dup_table",
                b"[review]\nbugbot = \"off\"\n[review]\nmax_iterations = 2\n",
                "100644 cfg-invalid ",
            ),
            ("non_utf8", b"[review]\n\xff\xfe\n", "100644 cfg-invalid "),
        ];
        let mut seen = BTreeSet::new();
        for (label, raw, expected_prefix) in distinct_cases {
            fs::write(&cfg, raw).unwrap();
            let (rel, val) = read_ignored_b3_config_entry(&plain.path, &[])
                .unwrap()
                .unwrap_or_else(|| panic!("{label} must yield a fingerprint entry"));
            assert_eq!(rel, ".b3/config.toml", "{label}");
            assert!(
                val.starts_with(expected_prefix),
                "{label}: expected prefix '{expected_prefix}', got '{val}'"
            );
            assert!(
                seen.insert(val.clone()),
                "semantic collision detected for {label}: {val}"
            );
        }

        // Equivalent supported configs (BOM, CRLF, comments, quotes, key/table order, dotted spacing,
        // integer underscores, and orchestration-only sections) must match canonically.
        fs::write(
            &cfg,
            "[review]\nmax_iterations = 1000\nbugbot = \"required\"\n[review.sizing]\nxs_max_loc = 100\n",
        )
        .unwrap();
        let canon = read_ignored_b3_config_entry(&plain.path, &[])
            .unwrap()
            .expect("baseline canon");
        fs::write(
            &cfg,
            "\u{FEFF}# leading comment\r\n\
            [models]\r\nrouting = 'balanced'\r\n\
            [models.tiers]\r\neconomy = 'fast'\r\n\
            [models.roles]\r\nmain = ['balanced']\r\n\
            [models.hosts.codex]\r\neconomy = 'fast'\r\n\
            [models.hosts.codex.roles]\r\nmain = ['balanced']\r\n\
            [models.hosts.codex.reasoning]\r\nbalanced = 'high'\r\n\
            [planning]\r\nunderstanding_threshold = 80\r\n\
            [ review . sizing ]\r\nxs_max_loc = 1_00 # eq 100\r\n\
            [parallel]\r\nmax_concurrency = 2\r\n\
            [context]\r\npacket_max_bytes = 4096\r\n\
            [review]\r\nbugbot = 'required'\r\nmax_iterations = 1_000\r\n\
            [hooks]\r\nenabled = true\r\n",
        )
        .unwrap();
        let equiv = read_ignored_b3_config_entry(&plain.path, &[])
            .unwrap()
            .expect("equivalent canon");
        assert_eq!(canon, equiv);

        // ignore-dirty-paths skips .b3/config.toml when matched.
        assert_eq!(
            read_ignored_b3_config_entry(&plain.path, &[".b3/config.toml".to_string()]).unwrap(),
            None
        );

        // Exact MAX_TOML_BYTES boundary is accepted; MAX_TOML_BYTES + 1 fails closed.
        let base_cfg = b"[review]\nbugbot = \"off\"\n";
        fs::write(&cfg, base_cfg).unwrap();
        let base_fp = read_ignored_b3_config_entry(&plain.path, &[]).unwrap();

        let mut at_limit = Vec::from(&base_cfg[..]);
        at_limit.push(b'#');
        at_limit.resize(MAX_TOML_BYTES, b'a');
        fs::write(&cfg, &at_limit).unwrap();
        assert_eq!(
            read_ignored_b3_config_entry(&plain.path, &[]).unwrap(),
            base_fp
        );

        let mut over_limit = at_limit;
        over_limit.push(b'b');
        fs::write(&cfg, &over_limit).unwrap();
        let err = read_ignored_b3_config_entry(&plain.path, &[]).unwrap_err();
        assert_eq!(err.code, 2, "{err}");
        assert!(err.message.contains("exceeds max size"), "{err}");

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let secret_outside = plain.path.join("outside.toml");
            fs::write(&secret_outside, "[review]\nbugbot = \"off\"\n").unwrap();
            let _ = fs::remove_file(&cfg);
            symlink(&secret_outside, &cfg).unwrap();
            let err_file = read_ignored_b3_config_entry(&plain.path, &[]).unwrap_err();
            assert_eq!(err_file.code, 2, "{err_file}");
            assert!(err_file.message.contains("unsafe"), "{err_file}");

            let _ = fs::remove_dir_all(plain.path.join(".b3"));
            let outside_dir = plain.path.join("outside_dir");
            fs::create_dir_all(&outside_dir).unwrap();
            symlink(&outside_dir, plain.path.join(".b3")).unwrap();
            let err_dir = read_ignored_b3_config_entry(&plain.path, &[]).unwrap_err();
            assert_eq!(err_dir.code, 2, "{err_dir}");
            assert!(err_dir.message.contains("symlinked .b3"), "{err_dir}");
        }
    }

    #[test]
    fn f08_ignored_b3_config_semantic_changes_and_reuse_parity() {
        use super::{
            collect_tree_fingerprint_maps, test_verify_receipt,
            test_verify_receipt_for_commit_or_ancestor, test_verify_receipt_with_maps, verify_run,
            verify_run_with_options,
        };
        use crate::fs::write_atomic_lf;
        use crate::guard::test_support::{git_ok, init_test_repo};
        use crate::toml_lite::MAX_TOML_BYTES;
        use std::fs;

        let (tmp, _state) = init_test_repo("f08-cfg-parity");
        fs::create_dir_all(tmp.join("src")).unwrap();
        fs::create_dir_all(tmp.join("docs")).unwrap();
        fs::create_dir_all(tmp.join(".b3")).unwrap();
        write_atomic_lf(&tmp.join(".gitignore"), ".b3/config.toml\n").unwrap();
        write_atomic_lf(&tmp.join("src/lib.rs"), "pub fn a() -> i32 { 1 }\n").unwrap();
        git_ok(&tmp, &["add", ".gitignore", "src/lib.rs"]);
        git_ok(&tmp, &["commit", "-m", "init"]);

        let secret_marker = "f08_private_secret_never_leak";
        let base_cfg = format!("[review]\nbugbot = \"off\"\n# {secret_marker}\n");
        write_atomic_lf(&tmp.join(".b3/config.toml"), &base_cfg).unwrap();

        let tmp_str = tmp.as_str();
        let run_id =
            crate::guard::runs::new_run(&tmp_str, "f08-parity", "20261201-0004", "ship").unwrap();
        let run_dir = crate::guard::runs::resolve_run(&tmp_str, &run_id, "ship", false).unwrap();
        let all_rec = format!("{run_dir}/evidence/all.verify");
        let scoped_rec = format!("{run_dir}/evidence/scoped.verify");
        let reuse_rec = format!("{run_dir}/evidence/reuse.verify");

        assert_eq!(
            verify_run(&tmp_str, "echo all", &all_rec, "T1", "full", "", "", "")
                .unwrap()
                .1,
            0
        );
        assert_eq!(
            verify_run(
                &tmp_str,
                "echo scoped",
                &scoped_rec,
                "T2",
                "scoped",
                "src/lib.rs",
                "",
                ""
            )
            .unwrap()
            .1,
            0
        );
        let c1_maps = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        let c1_sha = c1_maps.head_sha.clone();

        // Equivalent formatting + orchestration-only edits still reuse & validate at c1.
        fs::write(
            tmp.join(".b3/config.toml"),
            "\u{FEFF}[parallel]\r\nmax_concurrency = 2\r\n[review]\r\nbugbot = 'off'\r\n[context]\r\npacket_max_bytes = 2048\r\n",
        )
        .unwrap();
        let (reused_msg, reused_code) = verify_run_with_options(
            &tmp_str,
            "echo scoped",
            &reuse_rec,
            "T2",
            "scoped",
            "src/lib.rs",
            "",
            "",
            &scoped_rec,
            None,
        )
        .unwrap();
        assert_eq!(reused_code, 0, "{reused_msg}");
        assert!(reused_msg.contains("VERIFY_REUSED:"), "{reused_msg}");
        assert!(!fs::read_to_string(&scoped_rec)
            .unwrap()
            .contains(secret_marker));
        assert!(!fs::read_to_string(&reuse_rec)
            .unwrap()
            .contains(secret_marker));

        // Advance HEAD with an unrelated doc commit so c1 is a true ancestor for scoped_rec.
        write_atomic_lf(&tmp.join("docs/readme.md"), "notes\n").unwrap();
        git_ok(&tmp, &["add", "docs/readme.md"]);
        git_ok(&tmp, &["commit", "-m", "docs"]);
        fs::write(tmp.join(".b3/config.toml"), &base_cfg).unwrap();

        let anc_maps = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        let c2_sha = anc_maps.head_sha.clone();
        assert_ne!(c1_sha, c2_sha);

        // Equivalent config at c2 preserves wt, wt_maps (ancestor), c1 target, and c2 ancestor.
        fs::write(
            tmp.join(".b3/config.toml"),
            "[models.tiers]\neconomy = \"fast\"\n[review]\nbugbot = 'off'\n[hooks]\nenabled = true\n",
        )
        .unwrap();
        let anc_maps_equiv = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        assert_eq!(
            test_verify_receipt(&tmp, &scoped_rec, &[], "", "", "").code,
            0
        );
        let (maps_ok, _) = test_verify_receipt_with_maps(
            &tmp,
            &scoped_rec,
            &[],
            "",
            "",
            "",
            "",
            true,
            Some(&anc_maps_equiv),
            Some(&c2_sha),
        );
        assert_eq!(maps_ok.code, 0, "{}", maps_ok.message);
        let (c1_ok, c1_exact) =
            test_verify_receipt_for_commit_or_ancestor(&tmp, &all_rec, &[], &c1_sha);
        assert_eq!(c1_ok.code, 0, "{}", c1_ok.message);
        assert!(c1_exact);
        let (c2_ok, c2_exact) =
            test_verify_receipt_for_commit_or_ancestor(&tmp, &scoped_rec, &[], &c2_sha);
        assert_eq!(c2_ok.code, 0, "{}", c2_ok.message);
        assert!(!c2_exact);

        // Semantic case changes, invalid syntax (even inside [parallel]), non-UTF-8, and
        // semantic edits must stale across wt, wt_maps, target_commit, and ancestor, and block reuse.
        let invalid_or_changed: &[(&str, Vec<u8>)] = &[
            (
                "upper_review",
                format!("[Review]\nbugbot = \"off\"\n# {secret_marker}\n").into_bytes(),
            ),
            (
                "array_review",
                format!("[[review]]\nbugbot = \"off\"\n# {secret_marker}\n").into_bytes(),
            ),
            (
                "broken_orch",
                format!("[review]\nbugbot = \"off\"\n[parallel]\n!!!{secret_marker}\n")
                    .into_bytes(),
            ),
            (
                "non_utf8",
                format!("[review]\nbugbot = \"off\"\n# {secret_marker}\n")
                    .into_bytes()
                    .into_iter()
                    .chain([0xff, 0xfe])
                    .collect(),
            ),
            (
                "semantic_change",
                format!("[review]\nbugbot = \"required\"\n# {secret_marker}\n").into_bytes(),
            ),
        ];
        for (label, raw) in invalid_or_changed {
            fs::write(tmp.join(".b3/config.toml"), raw).unwrap();
            let wt_res = test_verify_receipt(&tmp, &scoped_rec, &[], "", "", "");
            assert_eq!(wt_res.code, 2, "{label} wt: {}", wt_res.message);
            assert!(
                wt_res.message.contains("VERIFY_STALE"),
                "{label}: {}",
                wt_res.message
            );
            assert!(!wt_res.message.contains(secret_marker));

            let wt_maps_bad = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
            let (maps_res, _) = test_verify_receipt_with_maps(
                &tmp,
                &scoped_rec,
                &[],
                "",
                "",
                "",
                "",
                true,
                Some(&wt_maps_bad),
                Some(&c2_sha),
            );
            assert_eq!(maps_res.code, 2, "{label} maps: {}", maps_res.message);
            assert!(maps_res.message.contains("VERIFY_STALE"), "{label}");
            assert!(!maps_res.message.contains(secret_marker));

            for (rcpt, sha) in [(&all_rec, &c1_sha), (&scoped_rec, &c2_sha)] {
                let (c_res, _) = test_verify_receipt_for_commit_or_ancestor(&tmp, rcpt, &[], sha);
                assert_eq!(c_res.code, 2, "{label} commit {sha}: {}", c_res.message);
                assert!(c_res.message.contains("VERIFY_STALE"), "{label}");
                assert!(!c_res.message.contains(secret_marker));
            }

            let (no_reuse_msg, _) = verify_run_with_options(
                &tmp_str,
                "echo scoped",
                &reuse_rec,
                "T2",
                "scoped",
                "src/lib.rs",
                "",
                "",
                &scoped_rec,
                None,
            )
            .unwrap();
            assert!(
                !no_reuse_msg.contains("VERIFY_REUSED:"),
                "{label} must not reuse stale receipt: {no_reuse_msg}"
            );
            assert!(!no_reuse_msg.contains(secret_marker));
            assert!(!fs::read_to_string(&reuse_rec)
                .unwrap()
                .contains(secret_marker));
        }

        // Oversized config (> MAX_TOML_BYTES) must fail closed without reusing or leaking secrets.
        let mut huge = format!("[review]\nbugbot = \"off\"\n# {secret_marker}\n# ").into_bytes();
        huge.resize(MAX_TOML_BYTES + 1, b'x');
        fs::write(tmp.join(".b3/config.toml"), &huge).unwrap();
        let wt_huge = test_verify_receipt(&tmp, &scoped_rec, &[], "", "", "");
        assert_ne!(wt_huge.code, 0, "oversized config must fail closed");
        assert!(
            wt_huge.message.contains("exceeds max size"),
            "{}",
            wt_huge.message
        );
        assert!(!wt_huge.message.contains(secret_marker));
        let (maps_huge, _) = test_verify_receipt_with_maps(
            &tmp,
            &scoped_rec,
            &[],
            "",
            "",
            "",
            "",
            true,
            Some(&anc_maps),
            Some(&c2_sha),
        );
        assert_ne!(maps_huge.code, 0);
        assert!(!maps_huge.message.contains(secret_marker));
        let (c1_huge, _) = test_verify_receipt_for_commit_or_ancestor(&tmp, &all_rec, &[], &c1_sha);
        assert_ne!(c1_huge.code, 0);
        assert!(!c1_huge.message.contains(secret_marker));
        let err_huge = verify_run_with_options(
            &tmp_str,
            "echo scoped",
            &reuse_rec,
            "T2",
            "scoped",
            "src/lib.rs",
            "",
            "",
            &scoped_rec,
            None,
        )
        .unwrap_err();
        assert!(!err_huge.message.contains(secret_marker));
    }

    #[test]
    fn v299_f03_destination_claims_are_exclusive_and_released() {
        use super::{active_verification_claims, VerifyExecutionClaim};
        use crate::guard::test_support::TempDirGuard;

        let tmp = TempDirGuard::new("verify-destination-reservation");
        let receipt = tmp.join("T001.verify");
        let log = tmp.join("T001.log");
        let owner = VerifyExecutionClaim::acquire_destination(&tmp, &receipt, None, false).unwrap();
        let owner_log = VerifyExecutionClaim::acquire_destination(&tmp, &log, None, false).unwrap();
        for destination in [&receipt, &tmp.join("t001.verify"), &log] {
            let denied = VerifyExecutionClaim::acquire_destination(&tmp, destination, None, false)
                .err()
                .unwrap();
            assert_eq!(denied.code, 2, "{}", denied.message);
            assert!(denied.message.contains("artifact destination is reserved"));
        }
        let unicode = VerifyExecutionClaim::acquire_destination(
            &tmp,
            &tmp.join("Épreuve.verify"),
            None,
            false,
        )
        .unwrap();
        let denied = VerifyExecutionClaim::acquire_destination(
            &tmp,
            &tmp.join("épreuve.verify"),
            None,
            false,
        )
        .err()
        .unwrap();
        assert_eq!(denied.code, 2, "{}", denied.message);
        let disjoint =
            VerifyExecutionClaim::acquire_destination(&tmp, &tmp.join("T002.verify"), None, false)
                .unwrap();
        assert_eq!(active_verification_claims(&tmp).unwrap().len(), 4);
        drop(disjoint);
        drop(unicode);
        drop(owner_log);
        drop(owner);
        assert!(active_verification_claims(&tmp).unwrap().is_empty());
        let _next = VerifyExecutionClaim::acquire_destination(&tmp, &receipt, None, false).unwrap();
    }

    #[test]
    fn v2910_f11_f13_exact_reservation_cohort_rejects_changed_members() {
        use super::{validate_verify_reservations, VerifyExecutionClaim};
        use crate::guard::test_support::TempDirGuard;

        let tmp = TempDirGuard::new("verify-exact-reservation-cohort");
        let receipt = tmp.join("T001.verify");
        let log = tmp.join("T001.log");
        let destinations = (
            VerifyExecutionClaim::acquire_destination(&tmp, &receipt, None, false).unwrap(),
            VerifyExecutionClaim::acquire_destination(&tmp, &log, None, false).unwrap(),
        );
        let execution_key = "a".repeat(64);
        let execution = VerifyExecutionClaim::acquire_with_prefix(
            &tmp,
            super::ACTIVE_CLAIM_PREFIX,
            &execution_key,
            None,
        )
        .unwrap();
        let validate =
            |execution| validate_verify_reservations(true, true, Some(&destinations), execution);
        let reject = |result: Result<(), crate::error::B3Error>| {
            let err = result.unwrap_err();
            assert_eq!(err.code, 1);
            assert!(err
                .message
                .contains("exact verification reservation set changed"));
        };

        assert!(validate_verify_reservations(false, false, None, None).is_ok());
        assert!(validate_verify_reservations(true, false, Some(&destinations), None).is_ok());
        assert!(validate(Some(&execution)).is_ok());
        reject(validate(None));
        reject(validate_verify_reservations(true, false, None, None));
        reject(validate_verify_reservations(
            false,
            false,
            Some(&destinations),
            None,
        ));
        reject(validate_verify_reservations(
            true,
            false,
            Some(&destinations),
            Some(&execution),
        ));

        // A valid token in the wrong reserved path is insufficient. Losing
        // any member fences the whole cohort, even when the other two survive.
        for (claim, different) in [
            (&destinations.0, &destinations.1.token),
            (&destinations.1, &execution.token),
            (&execution, &destinations.0.token),
        ] {
            std::fs::remove_file(&claim.path).unwrap();
            reject(validate(Some(&execution)));
            std::fs::write(&claim.path, different).unwrap();
            reject(validate(Some(&execution)));
            std::fs::write(&claim.path, "malformed").unwrap();
            reject(validate(Some(&execution)));
            std::fs::write(&claim.path, &claim.token).unwrap();
            assert!(validate(Some(&execution)).is_ok());
        }

        // This simulates a later writer in a disposable fixture, not a native
        // recovery operation. Dropping the old reservation must not remove it.
        std::fs::remove_file(&destinations.0.path).unwrap();
        let next = VerifyExecutionClaim::acquire_destination(&tmp, &receipt, None, false).unwrap();
        reject(validate(Some(&execution)));
        drop(destinations);
        assert!(next.is_current());
    }

    #[cfg(windows)]
    #[test]
    fn v2910_f10_prelaunch_native_process_recovery() {
        use crate::guard::{
            paths,
            test_support::{git_ok, init_test_repo},
        };
        use std::{
            fs,
            path::Path,
            process::{Child, Command},
            time::{Duration, Instant},
        };

        const TEST: &str = "guard::verify::tests::v2910_f10_prelaunch_native_process_recovery";
        const CMD: &str =
            "Set-Content -LiteralPath '.b3/spawned' 'ran'; Write-Output ('x' * 20000)";
        const ENV: &str = "B3_INTERNAL_PRELAUNCH_TEST_ROOT";
        const POST_CMD: &str = "Set-Content -LiteralPath '.b3/armed-child' 'ran'; Start-Sleep -Seconds 10; Write-Output owned-child";
        // Run the actual verifier in a separate test process. The only test
        // hook is a thread-local barrier immediately before the real arm.
        // No claim file is fabricated or forcibly replaced by the fixture.
        if let Some(root) = std::env::var_os(ENV) {
            let root = root.to_string_lossy();
            let receipt = std::env::var("B3_INTERNAL_PRELAUNCH_TEST_RECEIPT").unwrap();
            let log = format!("{receipt}.log");
            if std::env::var_os("B3_INTERNAL_PRELAUNCH_TEST_POSTLAUNCH").is_some() {
                super::verify_run_with_case_options(
                    &root,
                    POST_CMD,
                    &receipt,
                    "T002",
                    "full",
                    "",
                    "",
                    &log,
                    "",
                    Some(30000),
                    super::VerifyCaseOptions {
                        recoverable_prelaunch: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                panic!("fixture verifier must be interrupted during owned child execution");
            }
            if let Ok(generation) = std::env::var("B3_INTERNAL_PRELAUNCH_TEST_RECOVERY") {
                let run_id = std::env::var("B3_INTERNAL_PRELAUNCH_TEST_RUN").unwrap();
                let barrier = Path::new(root.as_ref()).join(".b3/recovery-ready");
                super::RECOVERY_TEST_RELEASE_BARRIER.with(|h| {
                    *h.borrow_mut() = Some(Box::new(move || {
                        fs::write(barrier, b"ready").unwrap();
                        loop {
                            std::thread::sleep(Duration::from_millis(25));
                        }
                    }));
                });
                super::recover_verification_prelaunch(
                    &root,
                    "ship",
                    &run_id,
                    &receipt,
                    &log,
                    &generation,
                    false,
                )
                .unwrap();
                panic!("fixture recovery must be interrupted after first member release");
            }
            let barrier = Path::new(root.as_ref()).join(".b3/prelaunch-ready");
            super::RECOVERY_TEST_BARRIER.with(|h| {
                *h.borrow_mut() = Some(Box::new(move || {
                    fs::write(barrier, b"ready").unwrap();
                    loop {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                }));
            });
            super::verify_run_with_case_options(
                &root,
                CMD,
                &receipt,
                "T001",
                "full",
                "",
                "",
                &log,
                "",
                None,
                super::VerifyCaseOptions {
                    recoverable_prelaunch: true,
                    ..Default::default()
                },
            )
            .unwrap();
            panic!("the fixture supervisor must be interrupted at its prelaunch barrier");
        }

        struct ChildGuard(Child);
        impl Drop for ChildGuard {
            fn drop(&mut self) {
                if self.0.try_wait().ok().flatten().is_none() {
                    let _ = self.0.kill();
                    let _ = self.0.wait();
                }
            }
        }
        let (tmp, _state) = init_test_repo("native-prelaunch-recovery");
        fs::create_dir_all(tmp.join(".b3")).unwrap();
        fs::write(
            tmp.join(".gitignore"),
            ".b3/spawned\n.b3/prelaunch-ready\n.b3/recovery-ready\n.b3/armed-child\n",
        )
        .unwrap();
        fs::write(tmp.join("source.txt"), "seed\n").unwrap();
        git_ok(&tmp, &["add", ".gitignore", "source.txt"]);
        git_ok(&tmp, &["commit", "-m", "seed"]);
        let root = tmp.as_str();
        let run_id =
            crate::guard::runs::new_run(&root, "native-prelaunch", "20261231-0100", "ship")
                .unwrap();
        let run = crate::guard::runs::resolve_run(&root, &run_id, "ship", false).unwrap();
        let run = Path::new(&run);
        let receipt = run.join("evidence/T001.verify");
        fs::create_dir_all(receipt.parent().unwrap()).unwrap();
        let receipt = receipt.to_str().unwrap();
        let log = format!("{receipt}.log");
        let state = paths::resolve_base_state_dir().unwrap();
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", TEST, "--nocapture"])
            .env(ENV, &root)
            .env("B3_INTERNAL_PRELAUNCH_TEST_RECEIPT", receipt)
            .env("B3_STATE_DIR", &state)
            .env_remove("B3_DISPATCH_ATTEMPT_ID")
            .env_remove("B3_RUN_ID")
            .spawn()
            .unwrap();
        let mut child = ChildGuard(child);
        let deadline = Instant::now() + Duration::from_secs(30);
        while !tmp.join(".b3/prelaunch-ready").is_file() {
            assert!(
                child.0.try_wait().unwrap().is_none(),
                "verifier exited before barrier"
            );
            assert!(Instant::now() < deadline, "prelaunch barrier timeout");
            std::thread::sleep(Duration::from_millis(25));
        }
        let claims = super::active_verification_claims(run).unwrap();
        assert_eq!(claims.len(), 3, "{claims:?}");
        let (marker_name, generation) = claims
            .iter()
            .find(|(name, _)| name.starts_with(".verify-active-"))
            .unwrap();
        assert_eq!(marker_name, &format!(".verify-active-{generation}.lock"));
        assert!(!tmp.join(".b3/spawned").exists());
        assert!(!Path::new(receipt).exists());
        assert!(!Path::new(&log).exists());
        let recover = |preview, generation: &str, selected_log: &str| {
            super::recover_verification_prelaunch(
                &root,
                "ship",
                &run_id,
                receipt,
                selected_log,
                generation,
                preview,
            )
        };
        let denied = recover(true, generation, &log).unwrap_err();
        assert_eq!(denied.code, 2);
        assert!(
            denied.message.contains("custody unavailable"),
            "{}",
            denied.message
        );
        assert_eq!(super::active_verification_claims(run).unwrap(), claims);

        // When an exact prior release artifact is supplied independently,
        // prove actual mixed binary refusal, not merely parser resemblance.
        if let Some(old) = std::env::var_os("B3_PREVIOUS_TEST_BINARY") {
            let old_receipt = run.join("evidence/T002.verify");
            let out = Command::new(old)
                .args([
                    "guard",
                    "verify-run",
                    "--repo-root",
                    &root,
                    "--task-id",
                    "T002",
                    "--scope",
                    "full",
                    "--verify-cmd",
                    "Write-Output old-binary",
                    "--receipt-path",
                    old_receipt.to_str().unwrap(),
                ])
                .env("B3_STATE_DIR", &state)
                .env_remove("B3_DISPATCH_ATTEMPT_ID")
                .env_remove("B3_RUN_ID")
                .output()
                .unwrap();
            assert!(
                !out.status.success(),
                "old binary unexpectedly admitted a write"
            );
            let observed = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(
                observed.contains("malformed active verification claim"),
                "{observed}"
            );
            assert!(!old_receipt.exists());
            eprintln!(
                "actual prior binary refused V3 generation (RC {:?})",
                out.status.code()
            );
        }
        child.0.kill().unwrap();
        child.0.wait().unwrap();
        assert!(!tmp.join(".b3/spawned").exists());
        let wrong = recover(true, generation, &format!("{log}.wrong.log")).unwrap_err();
        assert_eq!(wrong.code, 2);
        assert_eq!(super::active_verification_claims(run).unwrap(), claims);
        let branch = git_ok(&tmp, &["symbolic-ref", "--short", "HEAD"]);
        git_ok(&tmp, &["checkout", "-b", "other-recovery-branch"]);
        let changed_branch = recover(true, generation, &log).unwrap_err();
        assert_eq!(changed_branch.code, 2);
        assert_eq!(super::active_verification_claims(run).unwrap(), claims);
        git_ok(&tmp, &["checkout", &branch]);
        let preview = recover(true, generation, &log).unwrap();
        assert_eq!(preview.1, 0);
        assert!(preview.0.contains("VERIFY_RECOVERY_PREVIEW_OK"));
        assert_eq!(super::active_verification_claims(run).unwrap(), claims);
        // Crash an actual recovery process after the durable audit and first
        // member release. The surviving marker logically reserves both paths.
        let recovery_child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", TEST, "--nocapture"])
            .env(ENV, &root)
            .env("B3_INTERNAL_PRELAUNCH_TEST_RECOVERY", generation)
            .env("B3_INTERNAL_PRELAUNCH_TEST_RUN", &run_id)
            .env("B3_INTERNAL_PRELAUNCH_TEST_RECEIPT", receipt)
            .env("B3_STATE_DIR", &state)
            .env_remove("B3_DISPATCH_ATTEMPT_ID")
            .env_remove("B3_RUN_ID")
            .spawn()
            .unwrap();
        let mut recovery_child = ChildGuard(recovery_child);
        let deadline = Instant::now() + Duration::from_secs(30);
        while !tmp.join(".b3/recovery-ready").is_file() {
            assert!(
                recovery_child.0.try_wait().unwrap().is_none(),
                "recovery exited before barrier"
            );
            assert!(Instant::now() < deadline, "recovery barrier timeout");
            std::thread::sleep(Duration::from_millis(25));
        }
        let remaining = super::active_verification_claims(run).unwrap();
        assert_eq!(remaining.len(), 2);
        assert!(remaining.contains(&(marker_name.clone(), generation.clone())));
        let audit = run.join(format!(".verify-cohort-{generation}.recovery"));
        let original_audit = fs::read(&audit).unwrap();
        recovery_child.0.kill().unwrap();
        recovery_child.0.wait().unwrap();
        let different_receipt = run.join("evidence/T002.verify");
        let denied = super::verify_run_with_options(
            &root,
            CMD,
            different_receipt.to_str().unwrap(),
            "T002",
            "full",
            "",
            "",
            &log,
            "",
            None,
        )
        .unwrap_err();
        assert_eq!(denied.code, 2);
        assert!(
            denied.message.contains("reserved by recoverable cohort"),
            "{}",
            denied.message
        );
        assert_eq!(super::active_verification_claims(run).unwrap(), remaining);
        assert!(!different_receipt.exists());
        let cli = std::env::var_os("B3_CURRENT_TEST_BINARY");
        let invoke = |args: &[&str]| {
            let cli = cli.as_ref().expect("current binary explicitly supplied");
            let out = Command::new(cli)
                .args(args)
                .env("B3_STATE_DIR", &state)
                .env_remove("B3_DISPATCH_ATTEMPT_ID")
                .env_remove("B3_RUN_ID")
                .output()
                .unwrap();
            let observed = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(
                out.status.success(),
                "native CLI RC {:?}: {observed}",
                out.status.code()
            );
            observed
        };
        let recovered = if let Some(current_cli) = &cli {
            // Discover the original destinations from native status alone.
            // No receipt/log arguments are supplied, even after the first
            // member has been released by the interrupted recovery.
            let status = Command::new(current_cli)
                .args([
                    "guard",
                    "verify-recovery",
                    "--repo-root",
                    &root,
                    "--namespace",
                    "ship",
                    "--run-id",
                    &run_id,
                    "--action",
                    "status",
                ])
                .env("B3_STATE_DIR", &state)
                .env_remove("B3_DISPATCH_ATTEMPT_ID")
                .env_remove("B3_RUN_ID")
                .output()
                .unwrap();
            let status_text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&status.stdout),
                String::from_utf8_lossy(&status.stderr)
            );
            assert_eq!(status.status.code(), Some(2), "{status_text}");
            let want_receipt = paths::canonical_display_path(Path::new(receipt)).replace('\\', "/");
            let want_log = paths::canonical_display_path(Path::new(&log)).replace('\\', "/");
            assert!(status_text.contains(&format!("recorded_generation={generation}|recorded_receipt={want_receipt:?}|recorded_log={want_log:?}")),
                "{status_text}");
            assert_eq!(super::active_verification_claims(run).unwrap(), remaining);
            eprintln!("actual CLI status discovered exact original V3 generation and both destinations (RC2)");
            let call = |action| {
                invoke(&[
                    "guard",
                    "verify-recovery",
                    "--repo-root",
                    &root,
                    "--namespace",
                    "ship",
                    "--run-id",
                    &run_id,
                    "--action",
                    action,
                    "--generation",
                    generation,
                    "--receipt-path",
                    receipt,
                    "--log-path",
                    &log,
                ])
            };
            assert!(call("preview").contains("VERIFY_RECOVERY_PREVIEW_OK"));
            assert_eq!(super::active_verification_claims(run).unwrap(), remaining);
            let result = call("recover");
            eprintln!("actual CLI preview/recover: RC0");
            (result, 0)
        } else {
            recover(false, generation, &log).unwrap()
        };
        assert_eq!(recovered.1, 0);
        assert!(recovered.0.contains("VERIFY_RECOVERY_OK"));
        assert!(super::active_verification_claims(run).unwrap().is_empty());
        assert!(!Path::new(receipt).exists());
        assert!(!Path::new(&log).exists());
        let audit = run.join(format!(".verify-cohort-{generation}.recovery"));
        let audit_bytes = fs::read(&audit).unwrap();
        assert_eq!(audit_bytes, original_audit);
        assert!(String::from_utf8_lossy(&audit_bytes).contains("b3-verify-cohort-v3"));
        assert!(recover(false, generation, &log)
            .unwrap()
            .0
            .contains("ALREADY_COMPLETE"));

        let fresh = if cli.is_some() {
            let observed = invoke(&[
                "guard",
                "verify-run",
                "--repo-root",
                &root,
                "--task-id",
                "T001",
                "--scope",
                "full",
                "--verify-cmd",
                CMD,
                "--receipt-path",
                receipt,
                "--log-path",
                &log,
                "--recoverable-prelaunch",
            ]);
            assert!(invoke(&[
                "guard",
                "verify-check",
                "--repo-root",
                &root,
                "--receipt-path",
                receipt,
                "--expected-cmd",
                CMD,
                "--expected-scope",
                "full"
            ])
            .contains("VERIFY_VALID"));
            eprintln!("actual CLI fresh verification and exact receipt check: RC0");
            (observed, 0)
        } else {
            super::verify_run_with_case_options(
                &root,
                CMD,
                receipt,
                "T001",
                "full",
                "",
                "",
                &log,
                "",
                None,
                super::VerifyCaseOptions {
                    recoverable_prelaunch: true,
                    ..Default::default()
                },
            )
            .unwrap()
        };
        assert_eq!(fresh.1, 0, "{}", fresh.0);
        assert!(tmp.join(".b3/spawned").is_file());
        let checked = super::test_verify_receipt(&tmp, receipt, &[], CMD, "", "");
        assert_eq!(checked.code, 0, "{}", checked.message);
        let fresh_bytes = fs::read(receipt).unwrap();
        let fresh_log = fs::read(&log).unwrap();
        assert!(recover(false, generation, &log)
            .unwrap()
            .0
            .contains("ALREADY_COMPLETE"));
        assert_eq!(fs::read(receipt).unwrap(), fresh_bytes);
        assert_eq!(fs::read(&log).unwrap(), fresh_log);
        assert_eq!(fs::read(audit).unwrap(), audit_bytes);
        assert!(super::active_verification_claims(run).unwrap().is_empty());
        for suffix in ["phase", "custody", "recovery", "verify", "log"] {
            let name = format!(".verify-cohort-{generation}.{suffix}");
            assert_eq!(
                paths::classify_state_rel_path(&format!("ship/runs/{run_id}/{name}")),
                paths::StatePathClass::NativeOwned
            );
            for purpose in [
                paths::ArtifactPurpose::VerifyReceipt,
                paths::ArtifactPurpose::VerifyLog,
                paths::ArtifactPurpose::RunArtifact,
                paths::ArtifactPurpose::EvidenceSource,
            ] {
                assert!(paths::resolve_artifact_path(
                    &tmp,
                    run.join(&name).to_str().unwrap(),
                    purpose
                )
                .is_none());
            }
        }

        // A separate real child process is admitted only after MAY_WRITE.
        // Its benign command has a finite wall-clock lifetime and no detached
        // descendants; killing its owned verifier is a controlled fixture.
        let post_receipt = run.join("evidence/T002.verify");
        let post_receipt = post_receipt.to_str().unwrap();
        let post_log = format!("{post_receipt}.log");
        let post = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", TEST, "--nocapture"])
            .env(ENV, &root)
            .env("B3_INTERNAL_PRELAUNCH_TEST_POSTLAUNCH", "1")
            .env("B3_INTERNAL_PRELAUNCH_TEST_RECEIPT", post_receipt)
            .env("B3_STATE_DIR", &state)
            .env_remove("B3_DISPATCH_ATTEMPT_ID")
            .env_remove("B3_RUN_ID")
            .spawn()
            .unwrap();
        let mut post = ChildGuard(post);
        let deadline = Instant::now() + Duration::from_secs(30);
        while !tmp.join(".b3/armed-child").is_file() {
            assert!(
                post.0.try_wait().unwrap().is_none(),
                "postlaunch verifier exited before child marker"
            );
            assert!(Instant::now() < deadline, "owned child marker timeout");
            std::thread::sleep(Duration::from_millis(25));
        }
        let armed_claims = super::active_verification_claims(run).unwrap();
        assert_eq!(armed_claims.len(), 3);
        let (_, armed_gen) = armed_claims
            .iter()
            .find(|(name, _)| name.starts_with(".verify-active-"))
            .unwrap();
        assert_eq!(
            fs::read_to_string(run.join(format!(".verify-cohort-{armed_gen}.phase"))).unwrap(),
            format!("MAY_WRITE:{armed_gen}")
        );
        post.0.kill().unwrap();
        post.0.wait().unwrap();
        let denied = super::recover_verification_prelaunch(
            &root,
            "ship",
            &run_id,
            post_receipt,
            &post_log,
            armed_gen,
            false,
        )
        .unwrap_err();
        assert_eq!(denied.code, 2);
        assert!(
            denied
                .message
                .contains("external writer may have been admitted"),
            "{}",
            denied.message
        );
        assert_eq!(
            super::active_verification_claims(run).unwrap(),
            armed_claims
        );
        assert!(!Path::new(post_receipt).exists());
        assert!(!Path::new(&post_log).exists());
    }

    #[test]
    fn v2910_f11_f13_late_publication_preserves_replacement_evidence() {
        use super::{
            active_verification_claims, read_ignored_b3_config_entry_with_mode,
            verify_run_with_options_with_cfg_reader, IgnoredB3ConfigMode, VerifyExecutionClaim,
        };
        use crate::fs::write_atomic_lf;
        use crate::guard::test_support::{git_ok, init_test_repo, TempDirGuard};
        use std::path::Path;

        let (tmp, _state) = init_test_repo("verify-late-reservation-change");
        std::fs::create_dir_all(tmp.join(".b3")).unwrap();
        write_atomic_lf(&tmp.join(".gitignore"), ".b3/config.toml\n.b3/spawned\n").unwrap();
        write_atomic_lf(&tmp.join("source.txt"), "seed\n").unwrap();
        git_ok(&tmp, &["add", ".gitignore", "source.txt"]);
        git_ok(&tmp, &["commit", "-m", "seed"]);
        write_atomic_lf(&tmp.join(".b3/config.toml"), "[review]\nbugbot = 'off'\n").unwrap();
        let root = tmp.as_str();
        let id = crate::guard::runs::new_run(&root, "late-claim", "20261231-0100", "ship").unwrap();
        let run = crate::guard::runs::resolve_run(&root, &id, "ship", false).unwrap();
        let receipt = format!("{run}/evidence/late.verify");
        let log = format!("{receipt}.log");
        std::fs::create_dir_all(Path::new(&receipt).parent().unwrap()).unwrap();
        let command = if cfg!(windows) {
            "Set-Content -LiteralPath '.b3/spawned' 'ran'; Write-Output 'old'; exit 1"
        } else {
            "printf ran > .b3/spawned; printf old; exit 1"
        };
        let token_dir = TempDirGuard::new("verify-late-reservation-token");
        let wt_root = crate::guard::paths::checked_wt_root(Path::new(&root)).unwrap();
        let replacement = VerifyExecutionClaim::acquire_with_prefix(
            &token_dir,
            super::DESTINATION_CLAIM_PREFIX,
            &"a".repeat(64),
            Some(&wt_root),
        )
        .unwrap();
        let mut reads = 0;
        let mut replaced_path = None;
        let mut reader = |repo: &Path, ignored: &[String], mode: IgnoredB3ConfigMode| {
            reads += 1;
            let observed = read_ignored_b3_config_entry_with_mode(repo, ignored, mode);
            if reads == 2 {
                assert!(tmp.join(".b3/spawned").is_file(), "command has executed");
                let claims = active_verification_claims(Path::new(&run)).unwrap();
                assert_eq!(claims.len(), 2);
                let path = Path::new(&run).join(&claims[0].0);
                // Test-only interleave in an isolated fixture after the old
                // command exits; never a supported claim recovery operation.
                std::fs::write(&path, &replacement.token).unwrap();
                replaced_path = Some(path);
                std::fs::write(&receipt, "replacement receipt").unwrap();
                std::fs::write(&log, "replacement log").unwrap();
            }
            observed
        };
        let err = verify_run_with_options_with_cfg_reader(
            &root,
            command,
            &receipt,
            "T001",
            "full",
            "",
            "",
            "",
            "",
            None,
            &mut reader,
        )
        .unwrap_err();
        assert_eq!(reads, 2);
        assert_eq!(err.code, 1);
        assert!(err
            .message
            .contains("exact verification reservation set changed"));
        assert_eq!(
            std::fs::read_to_string(&receipt).unwrap(),
            "replacement receipt"
        );
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "replacement log");
        assert_eq!(
            std::fs::read_to_string(replaced_path.unwrap()).unwrap(),
            replacement.token
        );
    }

    #[test]
    fn v299_f03_destination_succession_requires_terminal_same_task_attempt() {
        use super::{active_verification_claims, VerifyExecutionClaim};
        use crate::guard::paths::{
            load_dispatch_records, write_run_schema_v2, BoundDispatchRecord,
        };
        use crate::guard::test_support::TempDirGuard;

        let tmp = TempDirGuard::new("verify-destination-succession");
        let run_id = "20261230-0000-attempt";
        let run = tmp.join(run_id);
        let dispatches = run.join("dispatches");
        std::fs::create_dir_all(&dispatches).unwrap();
        write_run_schema_v2(&run).unwrap();
        let write_record = |task: &str, seq: u64, terminal: Option<&str>| {
            let (state, outcome, exited) = match terminal {
                None => ("active", "none", "none"),
                Some(outcome) => ("exited", outcome, "2026-12-30T00:00:01Z"),
            };
            std::fs::write(
                dispatches.join(format!("{task}-{seq}.dispatch")),
                format!(
                    "schema=b3-dispatch-v1\nrun_id={run_id}\nattempt_seq={seq}\nattempt_id={task}#{seq}\nstate={state}\ntask_id={task}\nagent_id=w{seq}\ndispatch_plan_version=1\ndispatch_fingerprint={}\nmode=SHARED_DISJOINT_WRITES\nworker_root={}\nbase_sha={}\nwrite_paths=a.rs\nread_paths=none\nstage=execution\nrecorded_at_utc=2026-12-30T00:00:00Z\nexit_outcome={outcome}\nexited_at_utc={exited}\n",
                    "a".repeat(64), tmp.to_string_lossy(), "b".repeat(40),
                ),
            ).unwrap();
        };
        let bound = |seq| {
            let records = load_dispatch_records(&run).unwrap();
            BoundDispatchRecord::from_record(
                records.iter().find(|r| r.attempt_seq == Some(seq)).unwrap(),
            )
        };
        write_record("T001", 1, None);
        let first = bound(1);
        let receipt = run.join("T001.verify");
        let old =
            VerifyExecutionClaim::acquire_destination(&run, &receipt, Some(&first), false).unwrap();
        let old_token = std::fs::read(&old.path).unwrap();
        let alternate = run.join("T001-alt.verify");
        let old_alt =
            VerifyExecutionClaim::acquire_destination(&run, &alternate, Some(&first), false)
                .unwrap();
        assert!(
            VerifyExecutionClaim::acquire_destination(&run, &receipt, Some(&first), false).is_err()
        );
        assert!(VerifyExecutionClaim::acquire_destination(&run, &receipt, None, false).is_err());

        // A live predecessor or unrelated task cannot confer succession.
        write_record("T001", 2, None);
        assert!(
            VerifyExecutionClaim::acquire_destination(&run, &receipt, Some(&bound(2)), false)
                .is_err()
        );
        write_record("T002", 3, None);
        assert!(
            VerifyExecutionClaim::acquire_destination(&run, &receipt, Some(&bound(3)), false)
                .is_err()
        );
        // Native terminal predecessor evidence permits precisely its new
        // authorized same-task attempt, without altering the old token.
        write_record("T001", 1, Some("cancelled"));
        assert!(
            VerifyExecutionClaim::acquire_destination(&run, &receipt, Some(&bound(3)), false)
                .is_err()
        );
        let next =
            VerifyExecutionClaim::acquire_destination(&run, &receipt, Some(&bound(2)), false)
                .unwrap();
        assert_eq!(std::fs::read(&old.path).unwrap(), old_token);
        assert_eq!(active_verification_claims(&run).unwrap().len(), 3);
        assert!(
            VerifyExecutionClaim::acquire_destination(&run, &receipt, Some(&bound(2)), false)
                .is_err()
        );
        drop(old);
        assert!(next.path.exists());
        drop(next);

        // Parent may remain bound across a native Active→Completed transition;
        // Worker strict identity would reject it at the preceding lease check.
        // The completed current record cannot succeed another retained owner.
        let parent_before = bound(2);
        write_record("T001", 2, Some("completed"));
        let completed = bound(2);
        assert!(completed.same_record_for_parent_lease(&parent_before, false));
        assert!(!completed.same_record(&parent_before, false));
        assert!(VerifyExecutionClaim::acquire_destination(
            &run,
            &alternate,
            Some(&parent_before),
            false
        )
        .is_err());
        drop(old_alt);
        let parent = VerifyExecutionClaim::acquire_destination(
            &run,
            &alternate,
            Some(&parent_before),
            false,
        )
        .unwrap();
        drop(parent);
        assert!(active_verification_claims(&run).unwrap().is_empty());

        // Unbound publication has no attempt lineage and remains exclusive.
        let unbound =
            VerifyExecutionClaim::acquire_destination(&run, &receipt, None, false).unwrap();
        assert!(
            VerifyExecutionClaim::acquire_destination(&run, &receipt, Some(&bound(2)), false)
                .is_err()
        );
        drop(unbound);
    }

    #[test]
    fn v299_t005_claim_snapshot_drift_before_spawn_fails_closed() {
        use super::{
            read_ignored_b3_config_entry_with_mode, verify_run_with_options,
            verify_run_with_options_with_cfg_reader, IgnoredB3ConfigMode,
        };
        use crate::fs::write_atomic_lf;
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;
        use std::path::Path;

        let (tmp, _state) = init_test_repo("v299-t005-claim-drift");
        fs::create_dir_all(tmp.join(".b3")).unwrap();
        write_atomic_lf(&tmp.join(".gitignore"), ".b3/config.toml\n.b3/spawned\n").unwrap();
        write_atomic_lf(&tmp.join("source.txt"), "seed\n").unwrap();
        git_ok(&tmp, &["add", ".gitignore", "source.txt"]);
        git_ok(&tmp, &["commit", "-m", "seed"]);
        fs::write(tmp.join(".b3/config.toml"), "[review]\nbugbot = \"off\"\n").unwrap();

        let root = tmp.as_str();
        let id =
            crate::guard::runs::new_run(&root, "v299-t005-drift", "20261230-0100", "ship").unwrap();
        let run = crate::guard::runs::resolve_run(&root, &id, "ship", false).unwrap();
        let receipt = format!("{run}/evidence/v299-t005.verify");
        let command = if cfg!(windows) {
            "Set-Content -LiteralPath '.b3/spawned' 'ran'"
        } else {
            "printf ran > .b3/spawned"
        };
        let mut reads = 0;
        let mut reader = |root: &Path, ignored: &[String], mode: IgnoredB3ConfigMode| {
            reads += 1;
            let observed = read_ignored_b3_config_entry_with_mode(root, ignored, mode);
            if reads == 1 {
                fs::write(
                    root.join(".b3/config.toml"),
                    "[review]\nbugbot = \"required\"\n",
                )
                .unwrap();
            }
            observed
        };
        let err = verify_run_with_options_with_cfg_reader(
            &root,
            command,
            &receipt,
            "T005",
            "full",
            "",
            "",
            "",
            "auto",
            None,
            &mut reader,
        )
        .unwrap_err();
        assert_ne!(err.code, 0);
        assert!(
            err.message
                .contains("coordinated execution inputs changed before command"),
            "{}",
            err.message
        );
        assert_eq!(reads, 2, "separate claim and pre-exec observations");
        assert!(
            !tmp.join(".b3/spawned").exists(),
            "drifted command must never execute"
        );
        assert!(
            !Path::new(&receipt).exists(),
            "claim cannot publish evidence"
        );
        assert!(!fs::read_dir(&run).unwrap().flatten().any(|e| e
            .file_name()
            .to_string_lossy()
            .starts_with(".verify-active-")));

        let (msg, code) = verify_run_with_options(
            &root, command, &receipt, "T005", "full", "", "", "", "auto", None,
        )
        .unwrap();
        assert_eq!(code, 0, "{msg}");
        assert!(msg.contains("VERIFY_PASS:"), "{msg}");
        assert!(tmp.join(".b3/spawned").exists(), "stable retry executes");
    }

    #[test]
    fn f09_verify_run_single_pre_config_snapshot_detects_interleaving() {
        use super::{
            read_ignored_b3_config_entry_with_mode, test_verify_receipt, verify_run_with_options,
            verify_run_with_options_with_cfg_reader, IgnoredB3ConfigMode,
        };
        use crate::fs::write_atomic_lf;
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;
        use std::path::Path;

        let (tmp, _state) = init_test_repo("f09-cfg-snapshot");
        fs::create_dir_all(tmp.join("src")).unwrap();
        fs::create_dir_all(tmp.join(".b3")).unwrap();
        write_atomic_lf(&tmp.join(".gitignore"), ".b3/config.toml\n").unwrap();
        write_atomic_lf(&tmp.join("src/lib.rs"), "pub fn f09() -> i32 { 1 }\n").unwrap();
        git_ok(&tmp, &["add", ".gitignore", "src/lib.rs"]);
        git_ok(&tmp, &["commit", "-m", "init"]);

        let tmp_str = tmp.as_str();
        let run_id =
            crate::guard::runs::new_run(&tmp_str, "f09-snap", "20261218-0009", "ship").unwrap();
        let run_dir = crate::guard::runs::resolve_run(&tmp_str, &run_id, "ship", false).unwrap();

        let cfg_a = "[review]\nbugbot = \"off\"\n";
        let cfg_b = "[review]\nbugbot = \"required\"\n";
        let cfg_orch = "[parallel]\nmax_concurrency = 2\n";
        let cfg_equiv = "# comment\n[parallel]\nmax_concurrency = 4\n[review]\nbugbot = 'off'\n";
        let secret_marker = "b3_secret_f09_do_not_leak";
        let cfg_malformed =
            format!("[review]\nbugbot = \"off\"\n[parallel]\n!!!broken_flag {secret_marker}\n");

        let check_token_cmd = |token: &str| -> String {
            #[cfg(windows)]
            {
                format!("if (-not (Select-String -Quiet '{token}' .b3/config.toml)) {{ exit 1 }}")
            }
            #[cfg(not(windows))]
            {
                format!("grep -q '{token}' .b3/config.toml")
            }
        };

        let mut rec_seq = 0usize;
        let mut run_case = |initial_cfg: &str,
                            interleave_after_call1: Option<&str>,
                            interleave_after_call2: Option<&str>,
                            scope: &str,
                            rel_paths: &str,
                            verify_cmd: &str|
         -> (String, i32, String, usize) {
            rec_seq += 1;
            let rec_path = format!("{run_dir}/evidence/f09-{rec_seq}.verify");
            fs::write(tmp.join(".b3/config.toml"), initial_cfg).unwrap();
            let mut reads = 0usize;
            let mut reader = |root: &Path, ign: &[String], mode: IgnoredB3ConfigMode| {
                reads += 1;
                let res = read_ignored_b3_config_entry_with_mode(root, ign, mode);
                if reads == 1 {
                    if let Some(next_cfg) = interleave_after_call1 {
                        fs::write(root.join(".b3/config.toml"), next_cfg).unwrap();
                    }
                } else if reads == 2 {
                    if let Some(revert_cfg) = interleave_after_call2 {
                        fs::write(root.join(".b3/config.toml"), revert_cfg).unwrap();
                    }
                }
                res
            };
            let (msg, code) = verify_run_with_options_with_cfg_reader(
                &tmp_str,
                verify_cmd,
                &rec_path,
                "F09",
                scope,
                rel_paths,
                "",
                "",
                "",
                None,
                &mut reader,
            )
            .unwrap();
            (msg, code, rec_path, reads)
        };

        // 1. Unchanged clean tree with ignored config: scoped & full PASS with exactly 2 reads (1 pre + 1 post).
        for (scope, rels) in [("scoped", "src/lib.rs"), ("full", "")] {
            let cmd = check_token_cmd("off");
            let (msg, code, rec, reads) = run_case(cfg_a, None, None, scope, rels, &cmd);
            assert_eq!(code, 0, "{scope}: {msg}");
            assert!(msg.contains("VERIFY_PASS:"), "{scope}: {msg}");
            assert_eq!(reads, 2, "{scope} must perform 1 pre + 1 post read");
            assert_eq!(test_verify_receipt(&tmp, &rec, &[], "", "", "").code, 0);
        }

        // 2. Interleaving Config A -> Config B after Call #1 (scoped & full) fails closed as INPUT_MUTATED.
        for (scope, rels) in [("scoped", "src/lib.rs"), ("full", "")] {
            let cmd = check_token_cmd("required");
            let (msg, code, rec, reads) = run_case(cfg_a, Some(cfg_b), None, scope, rels, &cmd);
            assert_eq!(code, 1, "{scope}: {msg}");
            assert!(msg.contains("VERIFY_INPUT_MUTATED:"), "{scope}: {msg}");
            assert_eq!(reads, 3, "{scope}: 1 pre + 1 post fast check + 1 fallback");
            let body = fs::read_to_string(&rec).unwrap();
            assert!(body.contains("status=INPUT_MUTATED"), "{body}");
            assert!(body.contains("failure_kind=input_mutated"), "{body}");
            assert!(!body.contains("status=PASS"), "{body}");
            assert_eq!(test_verify_receipt(&tmp, &rec, &[], "", "", "").code, 1);
        }

        // ABA revert between post fast-path check and fallback post snapshot still fails closed.
        let (aba_msg, aba_code, aba_rec, aba_reads) = run_case(
            cfg_a,
            Some(cfg_b),
            Some(cfg_a),
            "scoped",
            "src/lib.rs",
            &check_token_cmd("required"),
        );
        assert_eq!(aba_code, 1, "{aba_msg}");
        assert!(aba_msg.contains("VERIFY_INPUT_MUTATED:"), "{aba_msg}");
        assert_eq!(aba_reads, 3);
        assert_eq!(test_verify_receipt(&tmp, &aba_rec, &[], "", "", "").code, 1);

        // 3. Interleaving orchestration-only (None) -> Config B after Call #1 -> INPUT_MUTATED.
        let (m3, c3, r3, rd3) = run_case(
            cfg_orch,
            Some(cfg_b),
            None,
            "scoped",
            "src/lib.rs",
            &check_token_cmd("required"),
        );
        assert_eq!(c3, 1, "{m3}");
        assert!(m3.contains("VERIFY_INPUT_MUTATED:"), "{m3}");
        assert_eq!(rd3, 3);
        assert!(fs::read_to_string(&r3)
            .unwrap()
            .contains("status=INPUT_MUTATED"));

        // 4. Interleaving Config A -> orchestration-only (None) after Call #1 -> INPUT_MUTATED.
        let (m4, c4, r4, rd4) = run_case(
            cfg_a,
            Some(cfg_orch),
            None,
            "scoped",
            "src/lib.rs",
            &check_token_cmd("max_concurrency"),
        );
        assert_eq!(c4, 1, "{m4}");
        assert!(m4.contains("VERIFY_INPUT_MUTATED:"), "{m4}");
        assert_eq!(rd4, 3);
        assert!(fs::read_to_string(&r4)
            .unwrap()
            .contains("status=INPUT_MUTATED"));

        // 5. Interleaving Config A -> malformed TOML with secret marker -> INPUT_MUTATED without leakage.
        let (m5, c5, r5, rd5) = run_case(
            cfg_a,
            Some(&cfg_malformed),
            None,
            "scoped",
            "src/lib.rs",
            &check_token_cmd("broken_flag"),
        );
        assert_eq!(c5, 1, "{m5}");
        assert!(m5.contains("VERIFY_INPUT_MUTATED:"), "{m5}");
        assert_eq!(rd5, 3);
        assert!(!m5.contains(secret_marker));
        let r5_body = fs::read_to_string(&r5).unwrap();
        assert!(r5_body.contains("status=INPUT_MUTATED"));
        assert!(!r5_body.contains(secret_marker));

        // 6a. Unrelated check preserves orchestration-only reuse across cfg_a <-> cfg_equiv.
        let (m6a, c6a, r6a, rd6a) = run_case(
            cfg_a,
            Some(cfg_equiv),
            None,
            "scoped",
            "src/lib.rs",
            "echo unrelated_ok",
        );
        assert_eq!(c6a, 0, "{m6a}");
        assert!(m6a.contains("VERIFY_PASS:"), "{m6a}");
        assert_eq!(rd6a, 2);
        fs::write(tmp.join(".b3/config.toml"), cfg_a).unwrap();
        assert_eq!(test_verify_receipt(&tmp, &r6a, &[], "", "", "").code, 0);

        // 6b. Config-dependent check explicitly including .b3/config.toml binds to exact bytes:
        //     interleaving cfg_a -> cfg_equiv fails closed, and restoring cfg_a invalidates reuse.
        for (idx, rels) in ["src/lib.rs,.b3/config.toml", ".b3/config.toml"]
            .into_iter()
            .enumerate()
        {
            let cmd = check_token_cmd("max_concurrency");
            let (m_int, c_int, r_int, rd_int) =
                run_case(cfg_a, Some(cfg_equiv), None, "scoped", rels, &cmd);
            assert_eq!(c_int, 1, "{rels}: {m_int}");
            assert!(m_int.contains("VERIFY_INPUT_MUTATED:"), "{rels}: {m_int}");
            assert_eq!(rd_int, 3, "{rels}: expected 3 reads on mutation");
            assert!(fs::read_to_string(&r_int)
                .unwrap()
                .contains("status=INPUT_MUTATED"));

            let (m_ok, c_ok, r_ok, rd_ok) = run_case(cfg_equiv, None, None, "scoped", rels, &cmd);
            assert_eq!(c_ok, 0, "{rels}: {m_ok}");
            assert!(m_ok.contains("VERIFY_PASS:"), "{rels}: {m_ok}");
            assert_eq!(rd_ok, 2, "{rels}: expected 2 reads when unchanged");

            fs::write(tmp.join(".b3/config.toml"), cfg_a).unwrap();
            let stale_res = test_verify_receipt(&tmp, &r_ok, &[], &cmd, rels, "");
            assert_eq!(stale_res.code, 2, "{rels}: {}", stale_res.message);
            assert!(
                stale_res.message.contains("VERIFY_STALE:"),
                "{rels}: {}",
                stale_res.message
            );

            let reuse_dest = format!("{run_dir}/evidence/f09-no-reuse-{idx}.verify");
            let (m_fail, c_fail) = verify_run_with_options(
                &tmp_str,
                &cmd,
                &reuse_dest,
                "F09",
                "scoped",
                rels,
                "",
                "",
                &r_ok,
                None,
            )
            .unwrap();
            assert_eq!(c_fail, 1, "{rels}: {m_fail}");
            assert!(
                !m_fail.contains("VERIFY_REUSED:"),
                "{rels} must not reuse stale receipt: {m_fail}"
            );
            assert!(m_fail.contains("VERIFY_FAIL:"), "{rels}: {m_fail}");
        }

        // 7. Tracked .b3/config.toml on clean tree preserves 0 ignored-config reads.
        write_atomic_lf(&tmp.join(".gitignore"), "").unwrap();
        write_atomic_lf(&tmp.join(".b3/config.toml"), cfg_a).unwrap();
        git_ok(&tmp, &["add", "-f", ".gitignore", ".b3/config.toml"]);
        git_ok(&tmp, &["commit", "-m", "track b3 config"]);
        for (scope, rels) in [("scoped", "src/lib.rs"), ("full", "")] {
            let cmd = check_token_cmd("off");
            let (mt, ct, rt, rdt) = run_case(cfg_a, None, None, scope, rels, &cmd);
            assert_eq!(ct, 0, "{scope}: {mt}");
            assert!(mt.contains("VERIFY_PASS:"), "{scope}: {mt}");
            assert_eq!(
                rdt, 0,
                "{scope} tracked config must not read ignored config"
            );
            assert_eq!(test_verify_receipt(&tmp, &rt, &[], "", "", "").code, 0);
        }
    }

    #[test]
    fn f11_explicit_b3_config_relevant_path_parity_and_reuse_safety() {
        use super::{
            collect_tree_fingerprint_maps, read_ignored_b3_config_entry_with_mode,
            test_verify_receipt, test_verify_receipt_for_commit_or_ancestor,
            test_verify_receipt_with_maps, verify_run, verify_run_with_options,
            IgnoredB3ConfigMode,
        };
        use crate::fs::write_atomic_lf;
        use crate::guard::test_support::{git_ok, init_test_repo};
        use crate::toml_lite::MAX_TOML_BYTES;
        use std::fs;

        let (tmp, _state) = init_test_repo("f11-explicit-cfg");
        fs::create_dir_all(tmp.join("src")).unwrap();
        fs::create_dir_all(tmp.join("docs")).unwrap();
        fs::create_dir_all(tmp.join(".b3")).unwrap();
        write_atomic_lf(&tmp.join(".gitignore"), ".b3/config.toml\n").unwrap();
        write_atomic_lf(&tmp.join("src/lib.rs"), "pub fn f11() -> i32 { 1 }\n").unwrap();
        git_ok(&tmp, &["add", ".gitignore", "src/lib.rs"]);
        git_ok(&tmp, &["commit", "-m", "init"]);

        let cfg_a = "[review]\nbugbot = \"off\"\n";
        let cfg_equiv = "# comment\n[parallel]\nmax_concurrency = 4\n[review]\nbugbot = 'off'\n";
        let cfg_par2 = "[parallel]\nmax_concurrency = 2\n[review]\nbugbot = 'off'\n";
        fs::write(tmp.join(".b3/config.toml"), cfg_equiv).unwrap();

        let check_token_cmd = |token: &str| -> String {
            #[cfg(windows)]
            {
                format!("if (-not (Select-String -Quiet '{token}' .b3/config.toml)) {{ exit 1 }}")
            }
            #[cfg(not(windows))]
            {
                format!("grep -q '{token}' .b3/config.toml")
            }
        };
        let mc_cmd = check_token_cmd("max_concurrency");

        let tmp_str = tmp.as_str();
        let run_id =
            crate::guard::runs::new_run(&tmp_str, "f11-cfg", "20261218-0011", "ship").unwrap();
        let run_dir = crate::guard::runs::resolve_run(&tmp_str, &run_id, "ship", false).unwrap();

        let cfg_rec = format!("{run_dir}/evidence/f11-cfg.verify");
        let dir_rec = format!("{run_dir}/evidence/f11-dir.verify");
        let src_rec = format!("{run_dir}/evidence/f11-src.verify");
        let full_rec = format!("{run_dir}/evidence/f11-full.verify");

        for (rcpt, scope, rels, cmd) in [
            (&cfg_rec, "scoped", "src/lib.rs,.b3/config.toml", &mc_cmd),
            (&dir_rec, "scoped", ".b3", &mc_cmd),
            (
                &src_rec,
                "scoped",
                "src/lib.rs",
                &"echo unrelated".to_string(),
            ),
            (&full_rec, "full", "", &mc_cmd),
        ] {
            let (msg, code) = verify_run(&tmp_str, cmd, rcpt, "F11", scope, rels, "", "").unwrap();
            assert_eq!(code, 0, "{rcpt}: {msg}");
        }

        let c1_sha = collect_tree_fingerprint_maps(&tmp, &[], &[], "")
            .unwrap()
            .head_sha;
        write_atomic_lf(&tmp.join("docs/notes.md"), "unrelated\n").unwrap();
        git_ok(&tmp, &["add", "docs/notes.md"]);
        git_ok(&tmp, &["commit", "-m", "docs"]);

        let check_all_four_paths = |rcpt: &str, cmd: &str, expected_rels: &str, want_code: i32| {
            let maps = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
            let c2_sha = maps.head_sha.clone();

            let live = test_verify_receipt(&tmp, rcpt, &[], cmd, expected_rels, "");
            assert_eq!(live.code, want_code, "live {rcpt}: {}", live.message);

            let (cached, _) = test_verify_receipt_with_maps(
                &tmp,
                rcpt,
                &[],
                cmd,
                expected_rels,
                "",
                "",
                true,
                Some(&maps),
                Some(&c2_sha),
            );
            assert_eq!(cached.code, want_code, "cached {rcpt}: {}", cached.message);

            let committed = test_verify_receipt(&tmp, rcpt, &[], cmd, expected_rels, &c1_sha);
            assert_eq!(
                committed.code, want_code,
                "committed {rcpt}: {}",
                committed.message
            );

            let (anc, exact) = test_verify_receipt_for_commit_or_ancestor(&tmp, rcpt, &[], &c2_sha);
            assert_eq!(anc.code, want_code, "ancestor {rcpt}: {}", anc.message);
            if want_code == 0 {
                assert!(!exact, "{rcpt} must validate via ancestor c1 -> c2");
            }
        };

        // 1. Positive parity across live, cached, committed, and ancestor under unchanged cfg_equiv.
        check_all_four_paths(&cfg_rec, &mc_cmd, "src/lib.rs,.b3/config.toml", 0);
        check_all_four_paths(&dir_rec, &mc_cmd, ".b3", 0);
        check_all_four_paths(&src_rec, "echo unrelated", "src/lib.rs", 0);

        // Mixed shared_maps reuse (full_rec + cfg_rec) rejects full_rec and reuses cfg_rec.
        let mixed_ok_rec = format!("{run_dir}/evidence/f11-mixed-ok.verify");
        let mixed_csv = format!("{full_rec},{cfg_rec}");
        let (reused_msg, reused_code) = verify_run_with_options(
            &tmp_str,
            &mc_cmd,
            &mixed_ok_rec,
            "F11",
            "scoped",
            "src/lib.rs,.b3/config.toml",
            "",
            "",
            &mixed_csv,
            None,
        )
        .unwrap();
        assert_eq!(reused_code, 0, "{reused_msg}");
        assert!(
            reused_msg.contains("VERIFY_REUSED:") && reused_msg.contains(&cfg_rec),
            "expected reuse from {cfg_rec}, got: {reused_msg}"
        );

        // 2. Restoring cfg_a or changing parallel.max_concurrency stales explicit config receipts
        //    across all 4 validation paths while keeping unrelated src_rec valid and reusable.
        for (label, mutated_cfg) in [
            ("restore_cfg_a", cfg_a),
            ("change_max_concurrency", cfg_par2),
        ] {
            fs::write(tmp.join(".b3/config.toml"), mutated_cfg).unwrap();
            check_all_four_paths(&cfg_rec, &mc_cmd, "src/lib.rs,.b3/config.toml", 2);
            check_all_four_paths(&dir_rec, &mc_cmd, ".b3", 2);
            check_all_four_paths(&src_rec, "echo unrelated", "src/lib.rs", 0);

            let src_reuse_dest = format!("{run_dir}/evidence/f11-src-reuse-{label}.verify");
            let (src_reuse_msg, src_reuse_code) = verify_run_with_options(
                &tmp_str,
                "echo unrelated",
                &src_reuse_dest,
                "F11",
                "scoped",
                "src/lib.rs",
                "",
                "",
                &src_rec,
                None,
            )
            .unwrap();
            assert_eq!(src_reuse_code, 0, "{label}: {src_reuse_msg}");
            assert!(
                src_reuse_msg.contains("VERIFY_REUSED:"),
                "{label}: {src_reuse_msg}"
            );
        }

        // 3. Under restored cfg_a (where max_concurrency check fails):
        //    - full_rec (ALL) must NOT satisfy or be reused for explicit .b3/config.toml.
        //    - Neither cfg_rec, full_rec, nor mixed shared_maps may reuse a stale/uncovered PASS.
        fs::write(tmp.join(".b3/config.toml"), cfg_a).unwrap();
        let full_cov = test_verify_receipt(&tmp, &full_rec, &[], &mc_cmd, ".b3/config.toml", "");
        assert_eq!(full_cov.code, 1, "{}", full_cov.message);
        assert!(
            full_cov
                .message
                .contains("VERIFY_SCOPE_MISMATCH: uncovered path (.b3/config.toml)"),
            "{}",
            full_cov.message
        );

        for (tag, cand_csv) in [
            ("cfg", cfg_rec.as_str()),
            ("full", full_rec.as_str()),
            ("mixed", mixed_csv.as_str()),
        ] {
            let dest = format!("{run_dir}/evidence/f11-fail-{tag}.verify");
            let (m_fail, c_fail) = verify_run_with_options(
                &tmp_str,
                &mc_cmd,
                &dest,
                "F11",
                "scoped",
                "src/lib.rs,.b3/config.toml",
                "",
                "",
                cand_csv,
                None,
            )
            .unwrap();
            assert_eq!(c_fail, 1, "{tag}: {m_fail}");
            assert!(
                !m_fail.contains("VERIFY_REUSED:"),
                "{tag} must never reuse stale or uncovered PASS: {m_fail}"
            );
            assert!(m_fail.contains("VERIFY_FAIL:"), "{tag}: {m_fail}");
        }

        // 4. ExactBytes mode still enforces MAX_TOML_BYTES and symlink/reparse checks without leaks.
        let secret_marker = "b3_secret_f11_exact_bounds";
        let mut huge =
            format!("[parallel]\nmax_concurrency = 4\n# {secret_marker}\n# ").into_bytes();
        huge.resize(MAX_TOML_BYTES + 1, b'x');
        fs::write(tmp.join(".b3/config.toml"), &huge).unwrap();
        let huge_err =
            read_ignored_b3_config_entry_with_mode(&tmp, &[], IgnoredB3ConfigMode::ExactBytes)
                .unwrap_err();
        assert!(
            huge_err.message.contains("exceeds max size"),
            "{huge_err:?}"
        );
        assert!(!huge_err.message.contains(secret_marker));

        #[cfg(unix)]
        {
            fs::remove_file(tmp.join(".b3/config.toml")).unwrap();
            std::os::unix::fs::symlink(tmp.join("src/lib.rs"), tmp.join(".b3/config.toml"))
                .unwrap();
            let link_err =
                read_ignored_b3_config_entry_with_mode(&tmp, &[], IgnoredB3ConfigMode::ExactBytes)
                    .unwrap_err();
            assert!(
                link_err.message.contains("unsafe .b3/config.toml"),
                "{link_err:?}"
            );
            fs::remove_file(tmp.join(".b3/config.toml")).unwrap();
        }

        // 5. Tracked .b3/config.toml compatibility: ALL receipt covers .b3/config.toml.
        write_atomic_lf(&tmp.join(".gitignore"), "").unwrap();
        write_atomic_lf(&tmp.join(".b3/config.toml"), cfg_a).unwrap();
        git_ok(&tmp, &["add", "-f", ".gitignore", ".b3/config.toml"]);
        git_ok(&tmp, &["commit", "-m", "track cfg"]);
        let tracked_full_rec = format!("{run_dir}/evidence/f11-tracked-full.verify");
        let off_cmd = check_token_cmd("off");
        let (tm, tc) = verify_run(
            &tmp_str,
            &off_cmd,
            &tracked_full_rec,
            "F11",
            "full",
            "",
            "",
            "",
        )
        .unwrap();
        assert_eq!(tc, 0, "{tm}");
        let tracked_cov = test_verify_receipt(
            &tmp,
            &tracked_full_rec,
            &[],
            &off_cmd,
            ".b3/config.toml",
            "",
        );
        assert_eq!(tracked_cov.code, 0, "{}", tracked_cov.message);
    }

    #[test]
    fn f11b_full_closure_explicit_b3_config_reuse_and_finalize() {
        use super::{
            collect_tree_fingerprint_maps, read_ignored_b3_config_entry_with_mode,
            test_verify_receipt, test_verify_receipt_for_commit_or_ancestor,
            test_verify_receipt_with_maps, verify_check_with_scope, verify_run,
            verify_run_with_options, verify_run_with_options_with_cfg_reader, IgnoredB3ConfigMode,
        };
        use crate::fs::write_atomic_lf;
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;
        use std::path::Path;

        let (tmp, _state) = init_test_repo("f11b-full-cfg");
        fs::create_dir_all(tmp.join("src")).unwrap();
        fs::create_dir_all(tmp.join(".b3")).unwrap();
        write_atomic_lf(&tmp.join(".gitignore"), ".b3/config.toml\n").unwrap();
        write_atomic_lf(&tmp.join("src/lib.rs"), "pub fn f11b() -> i32 { 1 }\n").unwrap();
        git_ok(&tmp, &["add", ".gitignore", "src/lib.rs"]);
        git_ok(&tmp, &["commit", "-m", "init"]);

        let cfg_a = "[review]\nbugbot = \"off\"\n";
        let cfg_equiv = "# comment\n[parallel]\nmax_concurrency = 4\n[review]\nbugbot = 'off'\n";
        let cfg_par2 = "[parallel]\nmax_concurrency = 2\n[review]\nbugbot = 'off'\n";
        fs::write(tmp.join(".b3/config.toml"), cfg_equiv).unwrap();

        let check_token_cmd = |token: &str| -> String {
            #[cfg(windows)]
            {
                format!("if (-not (Select-String -Quiet '{token}' .b3/config.toml)) {{ exit 1 }}")
            }
            #[cfg(not(windows))]
            {
                format!("grep -q '{token}' .b3/config.toml")
            }
        };
        let mc_cmd = check_token_cmd("max_concurrency");

        let c1_sha = collect_tree_fingerprint_maps(&tmp, &[], &[], "")
            .unwrap()
            .head_sha;
        // Create an ancestor-descendant commit c2_empty with identical tree while keeping HEAD == c1_sha.
        git_ok(
            &tmp,
            &["commit", "--allow-empty", "-m", "empty ancestor check"],
        );
        let c2_empty_sha = collect_tree_fingerprint_maps(&tmp, &[], &[], "")
            .unwrap()
            .head_sha;
        git_ok(&tmp, &["branch", "f11b-anc", &c2_empty_sha]);
        git_ok(&tmp, &["reset", "--soft", &c1_sha]);
        assert_ne!(c1_sha, c2_empty_sha);

        let tmp_str = tmp.as_str();
        let run_id =
            crate::guard::runs::new_run(&tmp_str, "f11b-cfg", "20261218-0112", "ship").unwrap();
        let run_dir = crate::guard::runs::resolve_run(&tmp_str, &run_id, "ship", false).unwrap();

        // 1. Reproduce same-HEAD implicit ALL full-to-full reuse under stripped orchestration section.
        let full_all = format!("{run_dir}/evidence/f11b-full-all.verify");
        let (m_all, c_all) =
            verify_run(&tmp_str, &mc_cmd, &full_all, "F11B", "full", "", "", "").unwrap();
        assert_eq!(c_all, 0, "{m_all}");
        assert!(m_all.contains("VERIFY_PASS:"), "{m_all}");
        assert!(fs::read_to_string(&full_all)
            .unwrap()
            .contains("relevant_paths=ALL\n"));

        fs::write(tmp.join(".b3/config.toml"), cfg_a).unwrap();
        let full_all_reused = format!("{run_dir}/evidence/f11b-full-all-reused.verify");
        let (m_all_reuse, c_all_reuse) = verify_run_with_options(
            &tmp_str,
            &mc_cmd,
            &full_all_reused,
            "F11B",
            "full",
            "",
            "",
            "",
            &full_all,
            None,
        )
        .unwrap();
        assert_eq!(c_all_reuse, 0, "{m_all_reuse}");
        assert!(
            m_all_reuse.contains("VERIFY_REUSED:"),
            "implicit ALL strips parallel.* so same-HEAD ALL reuse still succeeds: {m_all_reuse}"
        );
        let (m_fin_all, c_fin_all) =
            verify_check_with_scope(&tmp_str, &full_all, &mc_cmd, "ALL", "", "", false, "full")
                .unwrap();
        assert_eq!(c_fin_all, 0, "{m_fin_all}");
        assert!(m_fin_all.contains("VERIFY_VALID:"), "{m_fin_all}");

        // 2. Contrast with explicit full closure (.,.b3/config.toml) under unchanged cfg_equiv.
        fs::write(tmp.join(".b3/config.toml"), cfg_equiv).unwrap();
        let narrowed_err = verify_run(
            &tmp_str,
            &mc_cmd,
            &format!("{run_dir}/evidence/f11b-narrow.verify"),
            "F11B",
            "full",
            ".b3/config.toml",
            "",
            "",
        )
        .unwrap_err();
        assert!(
            narrowed_err
                .message
                .contains("--scope full cannot be narrowed"),
            "{narrowed_err:?}"
        );

        let full_cfg = format!("{run_dir}/evidence/f11b-full-cfg.verify");
        let (m_cfg, c_cfg) = verify_run(
            &tmp_str,
            &mc_cmd,
            &full_cfg,
            "F11B",
            "full",
            ".,.b3/config.toml",
            "",
            "",
        )
        .unwrap();
        assert_eq!(c_cfg, 0, "{m_cfg}");
        assert!(m_cfg.contains("VERIFY_PASS:"), "{m_cfg}");
        let full_cfg_body = fs::read_to_string(&full_cfg).unwrap();
        assert!(full_cfg_body.contains("scope=full\n"), "{full_cfg_body}");
        assert!(
            full_cfg_body.contains("relevant_paths=.,.b3/config.toml\n"),
            "{full_cfg_body}"
        );
        let full_cfg_tree_line = full_cfg_body
            .lines()
            .find(|l| l.starts_with("tree_hash="))
            .unwrap()
            .to_string();

        // Same-HEAD full-to-full unchanged-config reuse succeeds and preserves exact closure.
        let full_cfg_reused = format!("{run_dir}/evidence/f11b-full-cfg-reused.verify");
        let (m_cfg_reuse, c_cfg_reuse) = verify_run_with_options(
            &tmp_str,
            &mc_cmd,
            &full_cfg_reused,
            "F11B",
            "full",
            ".,.b3/config.toml",
            "",
            "",
            &full_cfg,
            None,
        )
        .unwrap();
        assert_eq!(c_cfg_reuse, 0, "{m_cfg_reuse}");
        assert!(m_cfg_reuse.contains("VERIFY_REUSED:"), "{m_cfg_reuse}");
        let full_cfg_reused_body = fs::read_to_string(&full_cfg_reused).unwrap();
        assert!(
            full_cfg_reused_body.contains("scope=full\n"),
            "{full_cfg_reused_body}"
        );
        assert!(
            full_cfg_reused_body.contains("relevant_paths=.,.b3/config.toml\n"),
            "{full_cfg_reused_body}"
        );
        assert!(
            full_cfg_reused_body.contains(&full_cfg_tree_line),
            "{full_cfg_reused_body}"
        );

        // Mixed shared_maps reuse rejects full_all and reuses full_cfg.
        let mixed_csv = format!("{full_all},{full_cfg}");
        let mixed_ok = format!("{run_dir}/evidence/f11b-mixed-ok.verify");
        let (m_mix_ok, c_mix_ok) = verify_run_with_options(
            &tmp_str,
            &mc_cmd,
            &mixed_ok,
            "F11B",
            "full",
            ".,.b3/config.toml",
            "",
            "",
            &mixed_csv,
            None,
        )
        .unwrap();
        assert_eq!(c_mix_ok, 0, "{m_mix_ok}");
        assert!(
            m_mix_ok.contains("VERIFY_REUSED:") && m_mix_ok.contains(&full_cfg),
            "expected mixed full reuse from {full_cfg}, got: {m_mix_ok}"
        );

        // Direct reuse from full_all fails scope check and executes fresh for explicit full closure.
        let no_reuse_from_all = format!("{run_dir}/evidence/f11b-fresh-from-all.verify");
        let (m_from_all, c_from_all) = verify_run_with_options(
            &tmp_str,
            &mc_cmd,
            &no_reuse_from_all,
            "F11B",
            "full",
            ".,.b3/config.toml",
            "",
            "",
            &full_all,
            None,
        )
        .unwrap();
        assert_eq!(c_from_all, 0, "{m_from_all}");
        assert!(!m_from_all.contains("VERIFY_REUSED:"), "{m_from_all}");
        assert!(m_from_all.contains("VERIFY_PASS:"), "{m_from_all}");
        assert!(fs::read_to_string(&no_reuse_from_all)
            .unwrap()
            .contains("relevant_paths=.,.b3/config.toml\n"));

        // Finalize verify_check_with_scope acceptance and implicit-ALL rejection.
        for rcpt in [&full_cfg, &full_cfg_reused] {
            for rels in [".,.b3/config.toml", "ALL"] {
                let (m_fin, c_fin) =
                    verify_check_with_scope(&tmp_str, rcpt, &mc_cmd, rels, "", "", false, "full")
                        .unwrap();
                assert_eq!(c_fin, 0, "{rcpt} ({rels}): {m_fin}");
                assert!(m_fin.contains("VERIFY_VALID:"), "{rcpt} ({rels}): {m_fin}");
            }
        }
        let (m_fin_rej, c_fin_rej) = verify_check_with_scope(
            &tmp_str,
            &full_all,
            &mc_cmd,
            ".,.b3/config.toml",
            "",
            "",
            false,
            "full",
        )
        .unwrap();
        assert_eq!(c_fin_rej, 1, "{m_fin_rej}");
        assert!(
            m_fin_rej.contains("VERIFY_SCOPE_MISMATCH: uncovered path (.b3/config.toml)"),
            "{m_fin_rej}"
        );

        let check_all_paths = |rcpt: &str, want_code: i32| {
            let maps = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
            let live = test_verify_receipt(&tmp, rcpt, &[], &mc_cmd, ".,.b3/config.toml", "");
            assert_eq!(live.code, want_code, "live {rcpt}: {}", live.message);

            let (cached, _) = test_verify_receipt_with_maps(
                &tmp,
                rcpt,
                &[],
                &mc_cmd,
                ".,.b3/config.toml",
                "",
                "full",
                false,
                Some(&maps),
                Some(&c1_sha),
            );
            assert_eq!(cached.code, want_code, "cached {rcpt}: {}", cached.message);

            let committed =
                test_verify_receipt(&tmp, rcpt, &[], &mc_cmd, ".,.b3/config.toml", &c1_sha);
            assert_eq!(
                committed.code, want_code,
                "committed {rcpt}: {}",
                committed.message
            );

            let (anc, exact) =
                test_verify_receipt_for_commit_or_ancestor(&tmp, rcpt, &[], &c2_empty_sha);
            assert_eq!(anc.code, want_code, "ancestor {rcpt}: {}", anc.message);
            if want_code == 0 {
                assert!(!exact, "{rcpt} must validate via ancestor c1 -> c2_empty");
            }
        };
        check_all_paths(&full_cfg, 0);
        check_all_paths(&full_cfg_reused, 0);

        // 3. Config mutation on same HEAD: stale PASS rejection across verification, reuse, and Finalize.
        fs::write(tmp.join(".b3/config.toml"), cfg_a).unwrap();
        for rcpt in [&full_cfg, &full_cfg_reused] {
            check_all_paths(rcpt, 2);
            for rels in [".,.b3/config.toml", "ALL"] {
                let (mf, cf) =
                    verify_check_with_scope(&tmp_str, rcpt, &mc_cmd, rels, "", "", false, "full")
                        .unwrap();
                assert_eq!(cf, 2, "{rcpt} ({rels}): {mf}");
                assert!(mf.contains("VERIFY_STALE:"), "{rcpt} ({rels}): {mf}");
            }
        }

        let self_stale = format!("{run_dir}/evidence/f11b-self-stale.verify");
        fs::copy(&full_cfg, &self_stale).unwrap();
        for (tag, dest_rec, cand_csv, req_rels) in [
            (
                "cfg",
                format!("{run_dir}/evidence/f11b-stale-cfg.verify"),
                full_cfg.as_str(),
                ".,.b3/config.toml",
            ),
            (
                "all",
                format!("{run_dir}/evidence/f11b-stale-all.verify"),
                full_all.as_str(),
                ".,.b3/config.toml",
            ),
            (
                "mixed",
                format!("{run_dir}/evidence/f11b-stale-mixed.verify"),
                mixed_csv.as_str(),
                ".,.b3/config.toml",
            ),
            ("self", self_stale.clone(), "self", ".,.b3/config.toml"),
            (
                "finalize_all",
                format!("{run_dir}/evidence/f11b-stale-fin-all.verify"),
                full_cfg.as_str(),
                "",
            ),
        ] {
            let (m_fail, c_fail) = verify_run_with_options(
                &tmp_str, &mc_cmd, &dest_rec, "F11B", "full", req_rels, "", "", cand_csv, None,
            )
            .unwrap();
            assert_eq!(c_fail, 1, "{tag}: {m_fail}");
            assert!(
                !m_fail.contains("VERIFY_REUSED:"),
                "{tag} must refuse stale/uncovered PASS reuse: {m_fail}"
            );
            assert!(m_fail.contains("VERIFY_FAIL:"), "{tag}: {m_fail}");
            assert!(fs::read_to_string(&dest_rec)
                .unwrap()
                .contains("status=FAIL\n"));
        }

        // Mutating max_concurrency from 4 to 2 (command still passes) stales full_cfg, forces fresh PASS,
        // and the new receipt stales when config reverts.
        fs::write(tmp.join(".b3/config.toml"), cfg_par2).unwrap();
        check_all_paths(&full_cfg, 2);
        let (m_par2_fin, c_par2_fin) = verify_check_with_scope(
            &tmp_str,
            &full_cfg,
            &mc_cmd,
            ".,.b3/config.toml",
            "",
            "",
            false,
            "full",
        )
        .unwrap();
        assert_eq!(c_par2_fin, 2, "{m_par2_fin}");
        assert!(m_par2_fin.contains("VERIFY_STALE:"), "{m_par2_fin}");

        let par2_rec = format!("{run_dir}/evidence/f11b-par2.verify");
        let (m_par2_run, c_par2_run) = verify_run_with_options(
            &tmp_str,
            &mc_cmd,
            &par2_rec,
            "F11B",
            "full",
            ".,.b3/config.toml",
            "",
            "",
            &full_cfg,
            None,
        )
        .unwrap();
        assert_eq!(c_par2_run, 0, "{m_par2_run}");
        assert!(!m_par2_run.contains("VERIFY_REUSED:"), "{m_par2_run}");
        assert!(m_par2_run.contains("VERIFY_PASS:"), "{m_par2_run}");
        assert!(fs::read_to_string(&par2_rec)
            .unwrap()
            .contains("relevant_paths=.,.b3/config.toml\n"));

        for revert_cfg in [cfg_equiv, cfg_a] {
            fs::write(tmp.join(".b3/config.toml"), revert_cfg).unwrap();
            let res = test_verify_receipt(&tmp, &par2_rec, &[], &mc_cmd, ".,.b3/config.toml", "");
            assert_eq!(res.code, 2, "{}", res.message);
            assert!(res.message.contains("VERIFY_STALE:"), "{}", res.message);
        }

        // 4. Full-scope explicit closure pre/post interleaving fails closed as INPUT_MUTATED.
        fs::write(tmp.join(".b3/config.toml"), cfg_a).unwrap();
        let mut interleave_reads = 0usize;
        let mut interleave_reader = |root: &Path, ign: &[String], mode: IgnoredB3ConfigMode| {
            interleave_reads += 1;
            let res = read_ignored_b3_config_entry_with_mode(root, ign, mode);
            if interleave_reads == 1 {
                fs::write(root.join(".b3/config.toml"), cfg_equiv).unwrap();
            }
            res
        };
        let mut_rec = format!("{run_dir}/evidence/f11b-mutated.verify");
        let (m_mut, c_mut) = verify_run_with_options_with_cfg_reader(
            &tmp_str,
            &mc_cmd,
            &mut_rec,
            "F11B",
            "full",
            ".,.b3/config.toml",
            "",
            "",
            "",
            None,
            &mut interleave_reader,
        )
        .unwrap();
        assert_eq!(c_mut, 1, "{m_mut}");
        assert!(m_mut.contains("VERIFY_INPUT_MUTATED:"), "{m_mut}");
        assert!(fs::read_to_string(&mut_rec)
            .unwrap()
            .contains("status=INPUT_MUTATED\n"));

        // 5. Unrelated full checks (implicit ALL) preserve orchestration-only reuse across config edits.
        fs::write(tmp.join(".b3/config.toml"), cfg_equiv).unwrap();
        let unrelated_full = format!("{run_dir}/evidence/f11b-unrelated-full.verify");
        let (m_unrel, c_unrel) = verify_run(
            &tmp_str,
            "echo unrelated_full",
            &unrelated_full,
            "F11B",
            "full",
            "",
            "",
            "",
        )
        .unwrap();
        assert_eq!(c_unrel, 0, "{m_unrel}");
        for (tag, mutated_cfg) in [("cfg_a", cfg_a), ("cfg_par2", cfg_par2)] {
            fs::write(tmp.join(".b3/config.toml"), mutated_cfg).unwrap();
            let (m_u_fin, c_u_fin) = verify_check_with_scope(
                &tmp_str,
                &unrelated_full,
                "echo unrelated_full",
                "ALL",
                "",
                "",
                false,
                "full",
            )
            .unwrap();
            assert_eq!(c_u_fin, 0, "{tag}: {m_u_fin}");
            assert!(m_u_fin.contains("VERIFY_VALID:"), "{tag}: {m_u_fin}");

            let u_dest = format!("{run_dir}/evidence/f11b-unrelated-reused-{tag}.verify");
            let (m_u_reuse, c_u_reuse) = verify_run_with_options(
                &tmp_str,
                "echo unrelated_full",
                &u_dest,
                "F11B",
                "full",
                "",
                "",
                "",
                &unrelated_full,
                None,
            )
            .unwrap();
            assert_eq!(c_u_reuse, 0, "{tag}: {m_u_reuse}");
            assert!(m_u_reuse.contains("VERIFY_REUSED:"), "{tag}: {m_u_reuse}");
        }
    }

    #[test]
    fn bounded_excerpt_utf8_single_line_64k_tail_diag_and_short_output() {
        use super::{
            format_compact_failure_excerpt, truncate_utf8_bytes, verify_run_with_options,
            MAX_COMPACT_EXCERPT_BYTES, MAX_EXCERPT_LINE_BYTES,
        };
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;

        // 1. MSRV-safe truncate_utf8_bytes across 1..4-byte UTF-8 boundaries.
        let s = "aéb中🦀z"; // byte offsets: a(0..1), é(1..3), b(3..4), 中(4..7), 🦀(7..11), z(11..12)
        assert_eq!(truncate_utf8_bytes(s, 0), "");
        assert_eq!(truncate_utf8_bytes(s, 1), "a");
        assert_eq!(truncate_utf8_bytes(s, 2), "a");
        assert_eq!(truncate_utf8_bytes(s, 3), "aé");
        assert_eq!(truncate_utf8_bytes(s, 6), "aéb");
        assert_eq!(truncate_utf8_bytes(s, 7), "aéb中");
        assert_eq!(truncate_utf8_bytes(s, 10), "aéb中");
        assert_eq!(truncate_utf8_bytes(s, 11), "aéb中🦀");
        assert_eq!(truncate_utf8_bytes(s, 64), s);

        // 2. Short normal output has no truncation banner and preserves exact lines.
        let short = vec!["running 2 tests".to_string(), "test ok ... ok".to_string()];
        let short_ex = format_compact_failure_excerpt(&short, 35, "none");
        assert_eq!(short_ex, short);

        // 3. Multi-byte UTF-8 boundary on a single long line stays valid UTF-8 and <= MAX_EXCERPT_LINE_BYTES.
        let emoji_line = vec!["🦀".repeat(200)]; // 800 bytes
        let emoji_ex = format_compact_failure_excerpt(&emoji_line, 35, "evidence/e.verify.log");
        assert!(emoji_ex.len() == 2, "{emoji_ex:?}");
        assert!(emoji_ex[0].len() <= MAX_EXCERPT_LINE_BYTES);
        assert!(emoji_ex[0].contains("...[truncated "));
        assert!(emoji_ex[1].contains("B omitted; full log: evidence/e.verify.log"));

        // 4. 64KB single-line failure is bounded per-line and total-bytes with explicit omitted-byte summary.
        let huge_single = vec![format!("error: {}", "x".repeat(65_536))];
        let huge_ex = format_compact_failure_excerpt(&huge_single, 35, "evidence/big1.verify.log");
        let huge_joined = huge_ex.join("\n");
        assert!(huge_joined.len() <= MAX_COMPACT_EXCERPT_BYTES);
        for line in &huge_ex {
            assert!(
                line.len() <= MAX_EXCERPT_LINE_BYTES,
                "line len {}",
                line.len()
            );
        }
        assert!(huge_joined.contains("error: "), "{huge_joined}");
        assert!(huge_joined.contains("...[truncated "), "{huge_joined}");
        assert!(
            huge_joined.contains("showing 1 of 1 lines")
                && huge_joined.contains("B omitted; full log: evidence/big1.verify.log"),
            "{huge_joined}"
        );

        // 5. Line count <= max_lines (30 <= 35) but total bytes > 8192 triggers byte-budget truncation
        //    preserving initial lines, diagnostic matches, and tail lines.
        let mut wide_lines: Vec<String> = (0..30)
            .map(|i| format!("row-{i:02} {}", "p".repeat(440)))
            .collect();
        wide_lines[14] = format!("error: middle diag {}", "d".repeat(420));
        wide_lines[29] = "final tail failure marker".to_string();
        let wide_ex = format_compact_failure_excerpt(&wide_lines, 35, "evidence/wide.verify.log");
        let wide_joined = wide_ex.join("\n");
        assert!(
            wide_joined.len() <= MAX_COMPACT_EXCERPT_BYTES,
            "joined len {} > {}",
            wide_joined.len(),
            MAX_COMPACT_EXCERPT_BYTES
        );
        for line in &wide_ex {
            assert!(line.len() <= MAX_EXCERPT_LINE_BYTES);
        }
        assert!(wide_joined.contains("row-00 "), "{wide_joined}");
        assert!(wide_joined.contains("error: middle diag "), "{wide_joined}");
        assert!(
            wide_joined.contains("final tail failure marker"),
            "{wide_joined}"
        );
        assert!(wide_joined.contains("B omitted; full log: evidence/wide.verify.log"));

        // 6. Tail diagnostics when > max_lines and long lines (>8KB total) preserve tail & total byte cap.
        let mut tail_diag_lines: Vec<String> = (0..90)
            .map(|i| format!("step-{i:02} {}", "n".repeat(420)))
            .collect();
        tail_diag_lines[85] = "error: tail diagnostic failure".to_string();
        tail_diag_lines[89] = "summary: exit 1".to_string();
        let td_ex = format_compact_failure_excerpt(&tail_diag_lines, 35, "evidence/td.verify.log");
        let td_joined = td_ex.join("\n");
        assert!(td_ex.len() <= 35);
        assert!(td_joined.len() <= MAX_COMPACT_EXCERPT_BYTES);
        assert!(
            td_joined.contains("error: tail diagnostic failure"),
            "{td_joined}"
        );
        assert!(td_joined.contains("summary: exit 1"), "{td_joined}");

        // 7. Mixed stdout/stderr + 64KB single-line verify_run_with_options preserves full raw log on disk.
        let (tmp, _state) = init_test_repo("verify-bounded-excerpt");
        fs::write(tmp.join("a.txt"), "ok\n").expect("write a.txt");
        git_ok(&tmp, &["add", "a.txt"]);
        git_ok(&tmp, &["commit", "-m", "init"]);
        let root_s = tmp.as_str();
        let run_id =
            crate::guard::runs::new_run(&root_s, "unit-bounded", "20261202-0001", "ship").unwrap();
        let run_dir = crate::guard::runs::resolve_run(&root_s, &run_id, "ship", false).unwrap();
        let rec_path = format!("{run_dir}/evidence/huge_single.verify");
        let cmd = if cfg!(windows) {
            "[Console]::Out.WriteLine(('A' * 65536)); [Console]::Error.WriteLine('stderr: fatal failure'); exit 2"
        } else {
            "awk 'BEGIN{s=\"\"; for(i=0;i<65536;i++) s=s \"A\"; print s}'; echo 'stderr: fatal failure' >&2; exit 2"
        };
        let (msg, code) = verify_run_with_options(
            &root_s, cmd, &rec_path, "T_HUGE", "full", "", "", "", "", None,
        )
        .expect("verify_run_with_options");
        assert_eq!(code, 1, "msg={msg}");
        assert!(msg.starts_with("VERIFY_FAIL: exit=2 "), "msg={msg}");
        assert!(msg.contains("raw_bytes="), "msg={msg}");
        assert!(msg.contains("excerpt_bytes="), "msg={msg}");
        assert!(msg.contains("stderr: fatal failure"), "msg={msg}");
        assert!(
            msg.len() <= MAX_COMPACT_EXCERPT_BYTES + 512,
            "msg len {} too large",
            msg.len()
        );
        let log_body = fs::read_to_string(format!("{rec_path}.log")).expect("read full log");
        assert!(
            log_body.len() >= 65_536,
            "raw log truncated: {}",
            log_body.len()
        );
        assert!(log_body.contains("stderr: fatal failure"));

        // 8. PASS with single 64KB line (> MAX_COMPACT_EXCERPT_BYTES) still persists full raw log.
        let pass_rec = format!("{run_dir}/evidence/huge_pass.verify");
        let pass_cmd = if cfg!(windows) {
            "[Console]::Out.WriteLine(('P' * 16384)); exit 0"
        } else {
            "awk 'BEGIN{s=\"\"; for(i=0;i<16384;i++) s=s \"P\"; print s}'; exit 0"
        };
        let (pmsg, pcode) = verify_run_with_options(
            &root_s,
            pass_cmd,
            &pass_rec,
            "T_PASS_HUGE",
            "full",
            "",
            "",
            "",
            "",
            None,
        )
        .expect("verify_run_with_options pass");
        assert_eq!(pcode, 0, "pmsg={pmsg}");
        assert!(pmsg.starts_with("VERIFY_PASS:"), "pmsg={pmsg}");
        let pass_rec_body = fs::read_to_string(&pass_rec).expect("read pass receipt");
        assert!(!pass_rec_body.contains("log_path=none"), "{pass_rec_body}");
        let pass_log_body = fs::read_to_string(format!("{pass_rec}.log")).expect("read pass log");
        assert!(
            pass_log_body.len() >= 16_384,
            "pass log len {}",
            pass_log_body.len()
        );

        // 9. Oversized verify receipt (>2 MiB) fails closed with VERIFY_CORRUPT.
        let big_rec = format!("{run_dir}/evidence/oversize.verify");
        fs::write(
            &big_rec,
            format!(
                "schema=b3-verify-v1\npad={}\n",
                "V".repeat((crate::guard::paths::MAX_CHECKPOINT_BYTES as usize) + 128)
            ),
        )
        .expect("write oversized receipt");
        let (big_res, _) = super::test_verify_receipt_with_maps(
            &tmp.path,
            &big_rec,
            &[],
            "",
            "",
            "",
            "",
            true,
            None,
            None,
        );
        assert_eq!(big_res.code, 1, "{}", big_res.message);
        assert!(
            big_res.message.contains("VERIFY_CORRUPT"),
            "{}",
            big_res.message
        );
    }

    #[test]
    fn spilled_streaming_capture_and_fast_clean_tree_check_work_accurately() {
        use super::{
            fast_clean_tree_unchanged, format_large_stream_excerpt, summarize_captured_streams,
            SpillStream,
        };
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;

        let (tmp, _state) = init_test_repo("verify-spill-stream");
        fs::write(tmp.join("ok.txt"), "hello\n").expect("write ok.txt");
        git_ok(&tmp, &["add", "ok.txt"]);
        git_ok(&tmp, &["commit", "-m", "init"]);
        let head_sha = git_ok(&tmp, &["rev-parse", "HEAD"]);

        assert!(fast_clean_tree_unchanged(&tmp, &head_sha, &[]));
        assert!(!fast_clean_tree_unchanged(&tmp, &"0".repeat(40), &[]));
        fs::write(tmp.join("ignored.tmp"), "tmp\n").expect("write ignored");
        assert!(!fast_clean_tree_unchanged(&tmp, &head_sha, &[]));
        assert!(fast_clean_tree_unchanged(
            &tmp,
            &head_sha,
            &["ignored.tmp".to_string()]
        ));

        let anchor = tmp.join("anchor.verify.log");
        let temp_path_created: std::path::PathBuf;
        {
            let mut out_sink = SpillStream::new(anchor.clone(), "out");
            let mut err_sink = SpillStream::new(anchor, "err");
            out_sink
                .write_chunk(b"first build line\n")
                .expect("write head");
            out_sink
                .write_chunk(b"-----BEGIN PRIVATE KEY-----INLINEKEY-----END PRIVATE KEY-----\n")
                .expect("write single-line pem");
            out_sink
                .write_chunk(b"-----BEGIN RSA PRIVATE KEY-----\nTOPSECRETKEYDATA\n-----END RSA PRIVATE KEY-----\n")
                .expect("write pem");
            let filler = "noise output line padding xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\n";
            for _ in 0..2200 {
                out_sink.write_chunk(filler.as_bytes()).expect("write fill");
            }
            err_sink
                .write_chunk(b"error: middle stream failure\nfinal tail line\n")
                .expect("write err");
            temp_path_created = out_sink
                .temp_path
                .clone()
                .expect("expected SpillStream to spill >16KiB to disk");
            assert!(temp_path_created.is_file());

            let (ob, mut of) = out_sink.finish_and_into_source().expect("finish out");
            let (eb, mut ef) = err_sink.finish_and_into_source().expect("finish err");
            let summary = summarize_captured_streams(&ob, &mut of, &eb, &mut ef, 1, false)
                .expect("summarize");
            assert!(summary.small_lines.is_none());
            assert!(summary.total_lines > 2200);
            let excerpt = format_large_stream_excerpt(&summary, "evidence/big.verify.log");
            let joined = excerpt.join("\n");
            assert!(!joined.contains("INLINEKEY"), "{joined}");
            assert!(!joined.contains("TOPSECRETKEYDATA"), "{joined}");
            assert!(joined.contains("first build line"), "{joined}");
            assert!(joined.contains("error: middle stream failure"), "{joined}");
            assert!(joined.contains("final tail line"), "{joined}");
            assert!(joined.contains("evidence/big.verify.log"), "{joined}");
        }
        assert!(
            !temp_path_created.exists(),
            "SpillStream temp file should clean up on Drop"
        );
    }

    #[test]
    fn git_hash_object_honors_external_core_attributes_file() {
        use super::{git_hash_object_file, git_hash_object_files_batch};
        use crate::guard::test_support::{git_ok, init_test_repo, TempDirGuard};
        use std::fs;

        let (tmp, _state) = init_test_repo("verify-ext-attrs");
        let ext_dir = TempDirGuard::new("ext-attrs");
        let ext_attrs = ext_dir.path.join("global.attributes");
        fs::write(&ext_attrs, "* ident\n").expect("write external attributes");
        let ext_str = ext_attrs.to_string_lossy().replace('\\', "/");
        git_ok(&tmp, &["config", "core.attributesFile", &ext_str]);

        // No .gitattributes inside the repo and zero '\r' bytes in input files.
        assert!(!tmp.join(".gitattributes").exists());
        fs::write(tmp.join("a.txt"), b"hello $Id: deadbeef$\n").expect("write a.txt");
        fs::write(tmp.join("b.txt"), b"second $Id: cafebabe$\n").expect("write b.txt");

        let raw_oid = git_ok(&tmp, &["hash-object", "--no-filters", "--", "a.txt"]);
        let git_a = git_ok(&tmp, &["hash-object", "--", "a.txt"]);
        let git_b = git_ok(&tmp, &["hash-object", "--", "b.txt"]);
        assert_ne!(
            raw_oid, git_a,
            "external core.attributesFile ident should normalize $Id$ OID"
        );

        let single_a = git_hash_object_file(&tmp, "a.txt", "a.txt").expect("single hash");
        assert_eq!(single_a, git_a);

        let batch =
            git_hash_object_files_batch(&tmp, &["a.txt".to_string(), "b.txt".to_string()], "batch")
                .expect("batch hash");
        assert_eq!(batch.get("a.txt").map(String::as_str), Some(git_a.as_str()));
        assert_eq!(batch.get("b.txt").map(String::as_str), Some(git_b.as_str()));
    }

    #[test]
    fn huge_single_line_zero_newline_stream_keeps_bounded_memory_and_full_log() {
        use super::{
            format_large_stream_excerpt, stream_normalized_crlf_to_lf, summarize_captured_streams,
            SpillStream, MAX_CAPTURED_LINE_BYTES, MAX_COMPACT_EXCERPT_BYTES,
        };
        use crate::guard::test_support::TempDirGuard;
        use std::fs;

        let dir = TempDirGuard::new("verify-huge-1line");
        let anchor = dir.path.join("huge1.verify.log");
        let mut out_sink = SpillStream::new(anchor.clone(), "out");
        let mut err_sink = SpillStream::new(anchor.clone(), "err");

        // Write >2 MiB single line without '\n' containing a diagnostic prefix and trailing CRLF marker.
        out_sink
            .write_chunk(b"error: minified json bundle failure token=ghp_1234567890abcdef1234567890abcdef1234 ")
            .expect("write prefix");
        let chunk = [b'x'; 64 * 1024];
        for _ in 0..32 {
            out_sink.write_chunk(&chunk).expect("write 64KiB block");
        }
        err_sink
            .write_chunk(b"stderr: command not found\r\n")
            .expect("write stderr");

        let (ob, mut of) = out_sink.finish_and_into_source().expect("finish out");
        let (eb, mut ef) = err_sink.finish_and_into_source().expect("finish err");

        let summary =
            summarize_captured_streams(&ob, &mut of, &eb, &mut ef, 1, false).expect("summarize");
        assert!(summary.small_lines.is_none());
        assert!(summary.tool_unavailable);
        assert_eq!(summary.total_lines, 2);
        assert!(summary.raw_bytes > 2 * 1024 * 1024);
        for (_, _, line) in &summary.large_head {
            assert!(
                line.len() <= MAX_CAPTURED_LINE_BYTES,
                "retained head line exceeded cap: {}",
                line.len()
            );
        }
        for (_, _, _, line) in &summary.large_tail {
            assert!(
                line.len() <= MAX_CAPTURED_LINE_BYTES,
                "retained tail line exceeded cap: {}",
                line.len()
            );
        }

        let excerpt = format_large_stream_excerpt(&summary, "evidence/huge1.verify.log");
        let joined = excerpt.join("\n");
        assert!(joined.len() <= MAX_COMPACT_EXCERPT_BYTES);
        assert!(!joined.contains("ghp_1234567890"), "{joined}");
        assert!(
            joined.contains("error: minified json bundle failure"),
            "{joined}"
        );
        assert!(joined.contains("stderr: command not found"), "{joined}");

        let persisted = dir.path.join("persisted.log");
        crate::fs::write_atomic_streamed(&persisted, |writer| {
            stream_normalized_crlf_to_lf(&ob, &mut of, &eb, &mut ef, writer)
        })
        .expect("persist full log");
        let meta = fs::metadata(&persisted).expect("persisted metadata");
        assert!(
            meta.len() > 2 * 1024 * 1024,
            "full log must not be truncated: {}",
            meta.len()
        );

        // Regression (R1): trailing `\n\r` in stdout before stderr must not insert blank line.
        let mut nrout = SpillStream::new(anchor.clone(), "nr-out");
        let mut nrerr = SpillStream::new(anchor.clone(), "nr-err");
        nrout.write_chunk(b"stdout-line\n\r").unwrap();
        nrerr.write_chunk(b"stderr-line\n").unwrap();
        let (nob, mut nof) = nrout.finish_and_into_source().unwrap();
        let (neb, mut nef) = nrerr.finish_and_into_source().unwrap();
        let nr_log = dir.path.join("nr.log");
        crate::fs::write_atomic_streamed(&nr_log, |w| {
            stream_normalized_crlf_to_lf(&nob, &mut nof, &neb, &mut nef, w)
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(&nr_log).unwrap(),
            "stdout-line\nstderr-line\n"
        );

        // Regression (SEC-1 / R2): PEM `-----BEGIN ` straddling/past byte 4096 redacts block & next line.
        let mut pem_out = SpillStream::new(anchor.clone(), "pem-out");
        let pem_err = SpillStream::new(anchor.clone(), "pem-err");
        let pad = vec![b'z'; MAX_CAPTURED_LINE_BYTES - 7];
        pem_out.write_chunk(&pad).unwrap();
        pem_out
            .write_chunk(b"-----BEGIN PRIVATE KEY-----\nFOLLOWING_PEM_SECRET\n-----END PRIVATE KEY-----\nafter-pem\n")
            .unwrap();
        let (pob, mut pof) = pem_out.finish_and_into_source().unwrap();
        let (peb, mut pef) = (Vec::new(), None);
        drop(pem_err);
        let pem_summary =
            summarize_captured_streams(&pob, &mut pof, &peb, &mut pef, 1, false).unwrap();
        let pem_joined = format_large_stream_excerpt(&pem_summary, "evidence/pem.log").join("\n");
        assert!(!pem_joined.contains("FOLLOWING_PEM_SECRET"), "{pem_joined}");
        assert!(
            pem_joined.contains("[REDACTED:PRIVATE_KEY]"),
            "{pem_joined}"
        );
        assert!(pem_joined.contains("after-pem"), "{pem_joined}");

        // Regression (SEC-2): ANSI escape sequence followed by truncated `ghp_` straddling byte 4096.
        let mut ansi_out = SpillStream::new(anchor, "ansi-out");
        for _ in 0..1020 {
            ansi_out.write_chunk(b"\x1b[0m").unwrap();
        }
        ansi_out.write_chunk(b" ghp_1234567890abcdef\n").unwrap();
        let (aob, mut aof) = ansi_out.finish_and_into_source().unwrap();
        let (aeb, mut aef) = (Vec::new(), None);
        let ansi_summary =
            summarize_captured_streams(&aob, &mut aof, &aeb, &mut aef, 1, false).unwrap();
        let ansi_joined =
            format_large_stream_excerpt(&ansi_summary, "evidence/ansi.log").join("\n");
        assert!(!ansi_joined.contains("ghp_"), "{ansi_joined}");
        assert!(!ansi_joined.contains("1234"), "{ansi_joined}");
        assert!(ansi_joined.contains("[REDACTED]"), "{ansi_joined}");
    }

    #[test]
    fn prefilter_reuse_candidate_filters_cheap_metadata_without_git() {
        use super::{command_sha256, compute_verify_env_hash, prefilter_reuse_candidate};
        let base = crate::guard::test_support::TempDirGuard::new_non_git("prefilter-f06");
        let repo = base.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let _state_guard = crate::guard::test_support::StateDirGuard::new("prefilter-f06");
        let state_root = crate::guard::paths::resolve_repo_state_root(&repo).unwrap();
        let ev_dir = state_root.join("ship/runs/20261215-1820-f06/evidence");
        std::fs::create_dir_all(&ev_dir).unwrap();

        let cmd = "cargo test --lib";
        let cmd_sha = command_sha256(cmd);
        let env_h = compute_verify_env_hash();

        let write_rec = |name: &str, status: &str, scope: &str, rels: &str, csha: &str| {
            let p = ev_dir.join(name);
            let body = format!(
                "schema=b3-verify-v1\ntask_id=T1\nscope={scope}\nhead_sha={}\ntree_hash={}\nrelevant_paths={rels}\nexit_code={}\nstatus={status}\ncommand={cmd}\ncommand_sha256={csha}\nenv_hash={env_h}\nlog_path=none\ntimestamp_utc=2026-12-15T11:20:00Z\n",
                "a".repeat(40),
                "b".repeat(40),
                if status == "PASS" { "0" } else { "1" }
            );
            std::fs::write(&p, body).unwrap();
            crate::guard::paths::display_clean(&p)
        };

        let scoped_ok = write_rec(
            "ok-scoped.verify",
            "PASS",
            "scoped",
            "src/a.rs,src/b.rs",
            &cmd_sha,
        );
        let full_ok = write_rec("ok-full.verify", "PASS", "full", "ALL", &cmd_sha);
        let wrong_cmd = write_rec(
            "wrong-cmd.verify",
            "PASS",
            "full",
            "ALL",
            &command_sha256("other"),
        );
        let failed = write_rec("failed.verify", "FAIL", "full", "ALL", &cmd_sha);

        // Wrong cmd, FAIL status, uncovered path, and scope upgrade are all rejected cheaply (0 Git calls).
        assert!(prefilter_reuse_candidate(
            &repo,
            &wrong_cmd,
            &cmd_sha,
            &env_h,
            "src/a.rs",
            "scoped",
            &[]
        )
        .is_none());
        assert!(prefilter_reuse_candidate(
            &repo,
            &failed,
            &cmd_sha,
            &env_h,
            "src/a.rs",
            "scoped",
            &[]
        )
        .is_none());
        assert!(prefilter_reuse_candidate(
            &repo,
            &scoped_ok,
            &cmd_sha,
            &env_h,
            "src/c.rs",
            "scoped",
            &[]
        )
        .is_none());
        assert!(
            prefilter_reuse_candidate(&repo, &scoped_ok, &cmd_sha, &env_h, "ALL", "full", &[])
                .is_none()
        );

        // Matching scoped receipt returns its exact rel_spec (not repo-wide ALL); full returns empty (= ALL).
        assert_eq!(
            prefilter_reuse_candidate(
                &repo,
                &scoped_ok,
                &cmd_sha,
                &env_h,
                "src/a.rs",
                "scoped",
                &[]
            ),
            Some(vec!["src/a.rs".to_string(), "src/b.rs".to_string()])
        );
        assert_eq!(
            prefilter_reuse_candidate(&repo, &full_ok, &cmd_sha, &env_h, "src/a.rs", "scoped", &[]),
            Some(Vec::new())
        );
    }

    #[test]
    fn c1_verify_run_does_not_mask_early_return_or_pipeline_failure() {
        let base = std::env::temp_dir().join(format!("b3-c1-verify-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let no_env: [(&str, &str); 0] = [];
        for args in [
            &["init", "-q"][..],
            &["config", "user.name", "b3"][..],
            &["config", "user.email", "b3@example.com"][..],
        ] {
            assert_eq!(
                crate::git::run_git(&repo, args, &no_env, None)
                    .unwrap()
                    .exit_code,
                0
            );
        }
        std::fs::write(repo.join("a.txt"), "v1\n").unwrap();
        assert_eq!(
            crate::git::run_git(&repo, &["add", "a.txt"], &no_env, None)
                .unwrap()
                .exit_code,
            0
        );
        assert_eq!(
            crate::git::run_git(&repo, &["commit", "-qm", "init"], &no_env, None)
                .unwrap()
                .exit_code,
            0
        );

        let state_root = crate::guard::paths::resolve_repo_state_root(&repo).unwrap();
        let run_dir = state_root.join("ship/runs/20261216-0800-c1");
        std::fs::create_dir_all(&run_dir).unwrap();
        let cur_dir = state_root.join("ship/current");
        std::fs::create_dir_all(&cur_dir).unwrap();
        std::fs::write(
            cur_dir.join(crate::guard::paths::worktree_key(&repo)),
            "20261216-0800-c1\n",
        )
        .unwrap();
        let receipt = run_dir.join("evidence/C1.verify");
        let log = run_dir.join("logs/C1.log");
        #[cfg(windows)]
        let failing_cmd = "cmd /c exit 7; return";
        #[cfg(not(windows))]
        let failing_cmd = "false | cat";

        let (out, code) = super::verify_run_with_options(
            repo.to_str().unwrap(),
            failing_cmd,
            receipt.to_str().unwrap(),
            "C1",
            "full",
            "",
            "",
            log.to_str().unwrap(),
            "",
            None,
        )
        .expect("verify_run_with_options");
        assert_ne!(
            code, 0,
            "C1: early return / pipeline failure must NOT produce VERIFY_PASS: {out}"
        );
        assert!(out.contains("VERIFY_FAIL"), "{out}");
        let _ = std::fs::remove_dir_all(&state_root);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn f02_unix_pipefail_shell_resolution_covers_bash_fallback_and_fail_closed() {
        use std::path::PathBuf;
        let bash = PathBuf::from("/usr/bin/bash");
        let zsh = PathBuf::from("/bin/zsh");
        let sh = PathBuf::from("/bin/sh");

        // Bash passing probe wins immediately.
        let picked =
            super::resolve_unix_pipefail_shell(&[bash.clone(), zsh.clone(), sh.clone()], |p| {
                p == bash.as_path() || p == zsh.as_path()
            })
            .expect("bash should pass probe");
        assert_eq!(picked, bash);

        // When bash is absent/failing probe, fall back only to a shell passing pipefail probe.
        let picked_fallback =
            super::resolve_unix_pipefail_shell(&[bash, zsh.clone(), sh.clone()], |p| {
                p == zsh.as_path()
            })
            .expect("zsh passing probe should be selected");
        assert_eq!(picked_fallback, zsh);

        // When no candidate passes pipefail probe (e.g. only sh without pipefail), fail closed.
        let err = super::resolve_unix_pipefail_shell(&[sh], |_| false)
            .expect_err("must fail closed when no shell supports -o pipefail");
        assert!(
            err.to_string().contains("-e -o pipefail"),
            "unexpected error: {err}"
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn f02_unix_probe_rejects_masking_shell_and_verify_run_blocks_false_pipe_cat() {
        use std::os::unix::fs::PermissionsExt;

        let base = std::env::temp_dir().join(format!("b3-f02-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        // Mock shell 1: rejects `-o pipefail` just like dash/sh.
        let reject_sh = base.join("reject-sh");
        std::fs::write(
            &reject_sh,
            "#!/bin/sh\necho 'Illegal option -o pipefail' >&2\nexit 2\n",
        )
        .unwrap();
        let mut perm = std::fs::metadata(&reject_sh).unwrap().permissions();
        perm.set_mode(0o755);
        std::fs::set_permissions(&reject_sh, perm).unwrap();
        assert!(
            !super::probe_shell_supports_pipefail(&reject_sh),
            "probe must reject shells failing -o pipefail"
        );

        // Mock shell 2: accepts `-o pipefail` flag as a no-op and silently masks `false | true`.
        let masking_sh = base.join("masking-sh");
        std::fs::write(
            &masking_sh,
            "#!/bin/sh\n# Grab last arg (-c command) and run with plain sh -e without pipefail\ncmd=''\nfor a in \"$@\"; do cmd=\"$a\"; done\nexec /bin/sh -e -c \"$cmd\"\n",
        )
        .unwrap();
        let mut perm2 = std::fs::metadata(&masking_sh).unwrap().permissions();
        perm2.set_mode(0o755);
        std::fs::set_permissions(&masking_sh, perm2).unwrap();
        assert!(
            !super::probe_shell_supports_pipefail(&masking_sh),
            "probe must reject shells that ignore -o pipefail and mask false | true"
        );

        // Verify live host candidate selection + `true | cat` pass (`false | cat` already verified in c1 test).
        let candidates = super::collect_unix_pipefail_shell_candidates();
        let selected =
            super::resolve_unix_pipefail_shell(&candidates, super::probe_shell_supports_pipefail)
                .expect("Unix test host must provide at least one pipefail-capable shell");
        let no_env: [(&str, &str); 0] = [];
        let pass_out = crate::process::run_command_timeout(
            selected.as_os_str(),
            &["-e", "-o", "pipefail", "-c", "true | cat"],
            None,
            &no_env,
            &[],
            None,
            Some(5_000),
        )
        .expect("true | cat");
        assert_eq!(pass_out.exit_code, 0);

        let fail_out = crate::process::run_command_timeout(
            selected.as_os_str(),
            &["-e", "-o", "pipefail", "-c", "false | cat"],
            None,
            &no_env,
            &[],
            None,
            Some(5_000),
        )
        .expect("false | cat");
        assert_ne!(fail_out.exit_code, 0);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn v27_read_compact_log_excerpt_streams_oversized_log_over_2mb_with_redaction_and_raw_ref() {
        let (repo, _state) = crate::guard::test_support::init_test_repo("v27-oversized-log");
        let repo_s = repo.path.to_string_lossy().to_string();
        let run_id = crate::guard::runs::new_run(&repo_s, "v27-oversized-log", "", "ship").unwrap();
        let run_dir = std::path::PathBuf::from(
            crate::guard::runs::resolve_run(&repo_s, &run_id, "ship", false).unwrap(),
        );
        let log_dir = run_dir.join("logs");
        std::fs::create_dir_all(&log_dir).unwrap();
        let log_file = log_dir.join("T001.log");
        let mut big = String::with_capacity(2_500_000);
        big.push_str("starting build with token ghp_1234567890abcdef1234567890abcdef1234\n");
        for i in 0..45_000 {
            big.push_str(&format!(
                "compiling module_{i:05} ok padding_line_for_size_test\n"
            ));
        }
        big.push_str("error[E0308]: mismatched types in src/context.rs:42\n");
        big.push_str("test result: FAILED. 0 passed; 1 failed;\n");
        assert!(big.len() > 2 * 1024 * 1024);
        std::fs::write(&log_file, &big).unwrap();

        let log_s = log_file.to_string_lossy().replace('\\', "/");
        let excerpt = super::read_compact_log_excerpt(&repo.path, &log_s, 35)
            .expect("oversized log >2 MiB must return bounded excerpt instead of None");
        assert!(
            excerpt.contains("error[E0308]: mismatched types"),
            "tail diagnostic missing: {excerpt}"
        );
        assert!(
            !excerpt.contains("ghp_1234567890abcdef1234567890abcdef1234"),
            "secret token must be redacted: {excerpt}"
        );
        assert!(
            excerpt.contains("T001.log"),
            "raw log reference must be preserved: {excerpt}"
        );
        assert!(
            excerpt.len() <= super::MAX_COMPACT_EXCERPT_BYTES + 256,
            "excerpt must remain bounded: {} B",
            excerpt.len()
        );

        // SEC-01 regression: PEM private key starting in omitted middle and ending in tail
        // must be redacted without leaking the key body.
        let pem_log = log_dir.join("T002.log");
        let mut pem_big = String::with_capacity(2_300_000);
        pem_big.push_str("build started\n");
        for i in 0..48_000 {
            pem_big.push_str(&format!(
                "step_{i:05} ok padding_line_for_pem_middle_test\n"
            ));
        }
        pem_big.push_str("-----BEGIN RSA PRIVATE KEY-----\n");
        for _ in 0..1_800 {
            pem_big.push_str("MIIEowIBAAKCAQEASECRETKEYBODYLINE1234567890abcdef\n");
        }
        pem_big.push_str("SUPER_SECRET_PEM_TAIL_LINE_MUST_NOT_LEAK\n");
        pem_big.push_str("-----END RSA PRIVATE KEY-----\n");
        pem_big.push_str("error: auth setup failed\n");
        assert!(pem_big.len() > 2 * 1024 * 1024);
        std::fs::write(&pem_log, &pem_big).unwrap();
        let pem_s = pem_log.to_string_lossy().replace('\\', "/");
        let pem_exc = super::read_compact_log_excerpt(&repo.path, &pem_s, 35)
            .expect("oversized pem log excerpt");
        assert!(
            !pem_exc.contains("SUPER_SECRET_PEM_TAIL_LINE_MUST_NOT_LEAK"),
            "PEM tail body must be redacted when BEGIN was omitted: {pem_exc}"
        );
        assert!(
            pem_exc.contains("[REDACTED_PEM_BLOCK]"),
            "expected [REDACTED_PEM_BLOCK] marker: {pem_exc}"
        );

        // F3/F04 regression: single-line >2 MiB logs ending with no newline, LF, and CRLF
        // (plus multibyte UTF-8 near the boundary) all preserve tail failure text.
        for (idx, suffix) in [
            ("none", " SINGLE_LINE_TAIL_FAILURE_MARKER_NONE"),
            ("lf", " SINGLE_LINE_TAIL_FAILURE_MARKER_LF\n"),
            ("crlf", " SINGLE_LINE_TAIL_FAILURE_MARKER_CRLF\r\n"),
        ]
        .iter()
        .enumerate()
        {
            let single_log = log_dir.join(format!("T003_{idx}_{}.log", suffix.0));
            let mut single_big = "é".repeat(1_100_000); // 2.2 MB multibyte UTF-8
            single_big.push_str(suffix.1);
            std::fs::write(&single_log, &single_big).unwrap();
            let single_s = single_log.to_string_lossy().replace('\\', "/");
            let single_exc = super::read_compact_log_excerpt(&repo.path, &single_s, 35)
                .expect("single-line oversized log excerpt");
            let expected = suffix.1.trim();
            assert!(
                single_exc.contains(expected),
                "single-line >2 MiB log ({}) must preserve tail marker: {single_exc}",
                suffix.0
            );
        }

        // F01 regression A: truncated sensitive value straddling the 480 B single-line tail cut
        // must be redacted (zero raw secret suffix leaked), while subsequent diagnostic stays intact.
        let tok_log = log_dir.join("T004_tok.log");
        let mut tok_big = "x".repeat(2_200_000);
        tok_big.push_str(" Authorization: Bearer SECRET_TOKEN_BODY_SHOULD_NOT_LEAK_1234567890 ");
        tok_big.push_str(&"p".repeat(420));
        tok_big.push_str(" TAIL_DIAG_OK\n");
        std::fs::write(&tok_log, &tok_big).unwrap();
        let tok_s = tok_log.to_string_lossy().replace('\\', "/");
        let tok_exc =
            super::read_compact_log_excerpt(&repo.path, &tok_s, 35).expect("token boundary log");
        assert!(
            !tok_exc.contains("SECRET_TOKEN_BODY_SHOULD_NOT_LEAK"),
            "partial secret straddling tail slice must not leak: {tok_exc}"
        );
        assert!(
            tok_exc.contains("TAIL_DIAG_OK"),
            "diagnostic after redacted secret must be preserved: {tok_exc}"
        );

        // F01 regression B: solid unbroken >2 MiB secret blob with no whitespace must return
        // [REDACTED_TRUNCATED_TOKEN] rather than raw mid-token bytes.
        let blob_log = log_dir.join("T005_blob.log");
        let mut blob_big = "A".repeat(2_200_000);
        blob_big.push_str("UNBROKEN_RAW_SECRET_SUFFIX_999999");
        std::fs::write(&blob_log, &blob_big).unwrap();
        let blob_s = blob_log.to_string_lossy().replace('\\', "/");
        let blob_exc =
            super::read_compact_log_excerpt(&repo.path, &blob_s, 35).expect("solid blob log");
        assert!(
            !blob_exc.contains("UNBROKEN_RAW_SECRET_SUFFIX_999999"),
            "solid unbroken secret tail must not leak: {blob_exc}"
        );
        assert!(
            blob_exc.contains("[REDACTED_TRUNCATED_TOKEN]"),
            "expected [REDACTED_TRUNCATED_TOKEN]: {blob_exc}"
        );

        // F01 regression C: unclosed PEM block in head_buf that closes in the omitted middle
        // must redact the head block without swallowing unrelated tail diagnostics.
        let head_pem_log = log_dir.join("T006_head_pem.log");
        let mut hp_big = String::with_capacity(2_300_000);
        hp_big.push_str("-----BEGIN PRIVATE KEY-----\n");
        hp_big.push_str("HEAD_SECRET_PEM_BODY_MUST_NOT_LEAK\n");
        for i in 0..4_000 {
            hp_big.push_str(&format!(
                "line_{i:05} padding_past_head_sample_window_now\n"
            ));
        }
        hp_big.push_str("-----END PRIVATE KEY-----\n");
        for i in 4_000..48_000 {
            hp_big.push_str(&format!(
                "line_{i:05} padding_to_exceed_two_megabytes_now\n"
            ));
        }
        hp_big.push_str("TAIL_UNRELATED_FAILURE_MUST_SURVIVE\n");
        std::fs::write(&head_pem_log, &hp_big).unwrap();
        let hp_s = head_pem_log.to_string_lossy().replace('\\', "/");
        let hp_exc =
            super::read_compact_log_excerpt(&repo.path, &hp_s, 35).expect("head unclosed pem log");
        assert!(
            !hp_exc.contains("HEAD_SECRET_PEM_BODY_MUST_NOT_LEAK"),
            "head unclosed PEM body must not leak: {hp_exc}"
        );
        assert!(
            hp_exc.contains("TAIL_UNRELATED_FAILURE_MUST_SURVIVE"),
            "unrelated tail failure must survive unclosed head PEM: {hp_exc}"
        );

        // F01 parameterized regression: shifting the 64 KiB tail window to begin anywhere inside
        // an unterminated PEM header or body (+0, +10, +16, +48 bytes relative to the partial PEM
        // fixture) must redact all PEM body lines without relying on header suffix heuristics.
        for shift in [0usize, 10, 16, 48] {
            let partial_pem_log = log_dir.join(format!("T007_partial_pem_shift_{shift}.log"));
            let mut pp_big = String::with_capacity(2_300_000);
            let prefix_len = 2_200_000usize;
            pp_big.push_str(&"x\n".repeat(prefix_len / 2));
            pp_big.push_str("-----BEGIN PRIVATE KEY-----\n");
            for _ in 0..1365 {
                pp_big.push_str("PARTIAL_TAIL_PEM_SECRET_BODY_DO_NOT_LEAK_ABCDEF\n");
            }
            if shift > 0 {
                pp_big.push_str(&"z".repeat(shift));
            }
            std::fs::write(&partial_pem_log, &pp_big).unwrap();
            let pp_s = partial_pem_log.to_string_lossy().replace('\\', "/");
            let pp_exc = super::read_compact_log_excerpt(&repo.path, &pp_s, 35)
                .expect("partial pem boundary log");
            assert!(
                !pp_exc.contains("PARTIAL_TAIL_PEM_SECRET_BODY_DO_NOT_LEAK_ABCDEF"),
                "PEM body leaked at shift +{shift}: {pp_exc}"
            );
            assert!(
                pp_exc.contains("[REDACTED_PEM_BLOCK]"),
                "shift +{shift} must trigger [REDACTED_PEM_BLOCK]: {pp_exc}"
            );
        }

        // Unrelated diagnostic after a PEM block whose BEGIN was cut inside tail_start must survive.
        let pp_term_log = log_dir.join("T007_partial_pem_terminated.log");
        let mut ppt_big = String::with_capacity(2_300_000);
        ppt_big.push_str(&"x\n".repeat(1_100_000));
        ppt_big.push_str("-----BEGIN PRIVATE KEY-----\n");
        for _ in 0..1365 {
            ppt_big.push_str("TERM_PEM_SECRET_BODY_DO_NOT_LEAK\n");
        }
        ppt_big.push_str("-----END PRIVATE KEY-----\n");
        ppt_big.push_str("UNRELATED_DIAG_AFTER_SHIFTED_PEM\n");
        std::fs::write(&pp_term_log, &ppt_big).unwrap();
        let ppt_s = pp_term_log.to_string_lossy().replace('\\', "/");
        let ppt_exc = super::read_compact_log_excerpt(&repo.path, &ppt_s, 35)
            .expect("terminated shifted pem log");
        assert!(
            !ppt_exc.contains("TERM_PEM_SECRET_BODY_DO_NOT_LEAK"),
            "terminated shifted PEM body must not leak: {ppt_exc}"
        );
        assert!(
            ppt_exc.contains("UNRELATED_DIAG_AFTER_SHIFTED_PEM"),
            "unrelated diagnostic after terminated PEM must survive: {ppt_exc}"
        );

        // F05 parameterized regression: oversized single-line log starting with synthetic URL
        // userinfo credentials cut before the authority terminator `@` at various positions
        // relative to the 480 B head slice (including >128 B before cut and @ past 480 B).
        for (idx, url_pad) in [0usize, 100, 260, 440, 600].iter().enumerate() {
            let f05_log = log_dir.join(format!("T008_head_url_{idx}.log"));
            let mut body = String::with_capacity(2_300_000);
            body.push_str(&format!("start_{idx} https://svc_user:SYNTH_PASS_{idx}_"));
            body.push_str(&"p".repeat(*url_pad));
            body.push_str("@example.invalid/api/v1 ");
            body.push_str(&"d".repeat(2_200_000));
            body.push_str(" TAIL_DIAG_F05_OK\n");
            std::fs::write(&f05_log, &body).unwrap();
            let f05_s = f05_log.to_string_lossy().replace('\\', "/");
            let exc = super::read_compact_log_excerpt(&repo.path, &f05_s, 35)
                .expect("f05 head url log excerpt");
            assert!(
                !exc.contains(&format!("SYNTH_PASS_{idx}_")),
                "F05 URL password leaked in head slice (pad={url_pad}): {exc}"
            );
            assert!(
                !exc.contains("svc_user:"),
                "F05 URL userinfo leaked in head slice (pad={url_pad}): {exc}"
            );
            assert!(
                exc.contains("TAIL_DIAG_F05_OK"),
                "F05 tail diagnostic must survive (pad={url_pad}): {exc}"
            );
        }
    }

    #[test]
    fn f09_same_destination_reuse_preserves_task_identity() {
        use super::{verify_run, verify_run_with_options};
        use crate::fs::write_atomic_lf;
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;

        let (repo, _state) = init_test_repo("f09-reuse-identity");
        fs::create_dir_all(repo.join("src")).unwrap();
        write_atomic_lf(&repo.join("src/lib.rs"), "pub fn f09() -> i32 { 1 }\n").unwrap();
        git_ok(&repo, &["add", "src/lib.rs"]);
        git_ok(&repo, &["commit", "-m", "init"]);

        let repo_s = repo.as_str();
        let run_id =
            crate::guard::runs::new_run(&repo_s, "f09-reuse", "20261219-0009", "ship").unwrap();
        let run_dir = crate::guard::runs::resolve_run(&repo_s, &run_id, "ship", false).unwrap();
        let t0_rec = format!("{run_dir}/evidence/T0.verify");
        let t1_rec = format!("{run_dir}/evidence/T1.verify");
        let t2_rec = format!("{run_dir}/evidence/T2.verify");
        let full_rec = format!("{run_dir}/evidence/FULL.verify");
        let t3_rec = format!("{run_dir}/evidence/T3.verify");

        // Seed T0 (sibling) and T1 (destination under test).
        assert_eq!(
            verify_run(
                &repo_s,
                "echo ok",
                &t0_rec,
                "T0",
                "scoped",
                "src/lib.rs",
                "",
                ""
            )
            .unwrap()
            .1,
            0
        );
        assert_eq!(
            verify_run(
                &repo_s,
                "echo ok",
                &t1_rec,
                "T1",
                "scoped",
                "src/lib.rs",
                "",
                ""
            )
            .unwrap()
            .1,
            0
        );
        let orig_t1 = fs::read_to_string(&t1_rec).unwrap();
        assert!(orig_t1.contains("task_id=T1\n"), "{orig_t1}");

        // Same-destination reuse with omitted or conflicting task_id must fail closed and keep T1 intact.
        for (reuse_from, req_tid) in [("self", ""), ("self", "T2"), ("auto", ""), ("auto", "T2")] {
            let res = verify_run_with_options(
                &repo_s,
                "echo ok",
                &t1_rec,
                req_tid,
                "scoped",
                "src/lib.rs",
                "",
                "",
                reuse_from,
                None,
            );
            assert!(
                res.is_err(),
                "reuse_from={reuse_from} task_id={req_tid:?} must reject overwriting T1.verify, got {res:?}"
            );
            let after_t1 = fs::read_to_string(&t1_rec).unwrap();
            assert_eq!(
                after_t1, orig_t1,
                "T1.verify was modified on rejected reuse_from={reuse_from} task_id={req_tid:?}"
            );
        }

        // Same-destination reuse with matching task_id succeeds without modifying T1.verify.
        for reuse_from in ["self", "auto"] {
            let (msg, code) = verify_run_with_options(
                &repo_s,
                "echo ok",
                &t1_rec,
                "T1",
                "scoped",
                "src/lib.rs",
                "",
                "",
                reuse_from,
                None,
            )
            .unwrap();
            assert_eq!(code, 0, "{msg}");
            assert!(msg.starts_with("VERIFY_REUSED:"), "{msg}");
            assert_eq!(fs::read_to_string(&t1_rec).unwrap(), orig_t1);
        }

        // Distinct-destination cross-task reuse preserves source identity and writes target identity.
        let (msg2, code2) = verify_run_with_options(
            &repo_s,
            "echo ok",
            &t2_rec,
            "T2",
            "scoped",
            "src/lib.rs",
            "",
            "",
            &t1_rec,
            None,
        )
        .unwrap();
        assert_eq!(code2, 0, "{msg2}");
        assert!(msg2.starts_with("VERIFY_REUSED:"), "{msg2}");
        assert_eq!(fs::read_to_string(&t1_rec).unwrap(), orig_t1);
        assert!(fs::read_to_string(&t2_rec)
            .unwrap()
            .contains("task_id=T2\n"));

        // Distinct-destination FULL reuse via auto preserves FULL.verify identity.
        assert_eq!(
            verify_run(&repo_s, "echo full", &full_rec, "FULL", "full", "", "", "")
                .unwrap()
                .1,
            0
        );
        let orig_full = fs::read_to_string(&full_rec).unwrap();
        let (msg3, code3) = verify_run_with_options(
            &repo_s,
            "echo full",
            &t3_rec,
            "T3",
            "scoped",
            "src/lib.rs",
            "",
            "",
            "auto",
            None,
        )
        .unwrap();
        assert_eq!(code3, 0, "{msg3}");
        assert!(msg3.starts_with("VERIFY_REUSED:"), "{msg3}");
        assert_eq!(fs::read_to_string(&full_rec).unwrap(), orig_full);
        assert!(fs::read_to_string(&t3_rec)
            .unwrap()
            .contains("task_id=T3\n"));

        // SEC-01: When destination T1.verify fails prefilter (different command) while sibling
        // FULL.verify matches, `--reuse-from auto` MUST refuse to overwrite T1.verify for T2.
        let sec01 = verify_run_with_options(
            &repo_s,
            "echo full",
            &t1_rec,
            "T2",
            "scoped",
            "src/lib.rs",
            "",
            "",
            "auto",
            None,
        );
        assert!(
            sec01.is_err(),
            "auto reuse matching sibling FULL.verify must not overwrite T1.verify, got {sec01:?}"
        );
        assert_eq!(fs::read_to_string(&t1_rec).unwrap(), orig_t1);

        // Non-matching `--reuse-from self` with conflicting task_id must also preserve T1.verify.
        let sec01_self = verify_run_with_options(
            &repo_s,
            "echo different",
            &t1_rec,
            "T2",
            "scoped",
            "src/lib.rs",
            "",
            "",
            "self",
            None,
        );
        assert!(
            sec01_self.is_err(),
            "non-matching self reuse must not delete/overwrite T1.verify, got {sec01_self:?}"
        );
        assert_eq!(fs::read_to_string(&t1_rec).unwrap(), orig_t1);
    }

    #[test]
    fn f12_case_collision_respects_fs_case_sensitivity_and_dir_errors() {
        use super::check_case_collision_with_mode;
        use crate::guard::test_support::init_test_repo;
        use std::fs;

        let (dir_guard, _state) = init_test_repo("f12-case-collision");
        let dir = &dir_guard.path;
        fs::write(dir.join("t1.verify"), "ok\n").unwrap();

        // Case-insensitive mode rejects case-variant sibling.
        let ci_err = check_case_collision_with_mode(&dir.join("T1.verify"), "receipt", Some(true));
        assert!(
            ci_err
                .as_ref()
                .is_err_and(|e| e.message.contains("collision")),
            "expected collision error on case-insensitive FS, got {ci_err:?}"
        );
        // Case-sensitive mode allows genuinely distinct case-variant filename.
        assert!(
            check_case_collision_with_mode(&dir.join("T1.verify"), "receipt", Some(false)).is_ok(),
            "case-sensitive FS must permit distinct T1.verify alongside t1.verify"
        );
        // Identical filename is always permitted in both modes.
        assert!(
            check_case_collision_with_mode(&dir.join("t1.verify"), "receipt", Some(true)).is_ok()
        );
        assert!(
            check_case_collision_with_mode(&dir.join("t1.verify"), "receipt", Some(false)).is_ok()
        );
        // Non-existent parent directory is safe (NotFound).
        assert!(check_case_collision_with_mode(
            &dir.join("missing").join("T1.verify"),
            "receipt",
            Some(true),
        )
        .is_ok());
        // Non-NotFound directory inspection error (parent is a regular file) fails closed.
        let not_a_dir = dir.join("not_a_dir");
        fs::write(&not_a_dir, "file\n").unwrap();
        let err = check_case_collision_with_mode(&not_a_dir.join("T1.verify"), "receipt", None);
        assert!(
            err.is_err(),
            "non-NotFound read_dir error must fail closed, got {err:?}"
        );
    }

    #[test]
    fn f09_r1_dest_receipt_ownership_canonical_parser_and_rechecks() {
        use super::{verify_run, verify_run_with_options};
        use crate::fs::write_atomic_lf;
        use crate::guard::paths::MAX_CHECKPOINT_BYTES;
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;

        let (repo, _state) = init_test_repo("f09-r1-ownership");
        fs::create_dir_all(repo.join("src")).unwrap();
        write_atomic_lf(&repo.join("src/lib.rs"), "pub fn f09r1() -> i32 { 1 }\n").unwrap();
        git_ok(&repo, &["add", "src/lib.rs"]);
        git_ok(&repo, &["commit", "-m", "init"]);

        let repo_s = repo.as_str();
        let run_id =
            crate::guard::runs::new_run(&repo_s, "f09-r1", "20261219-0010", "ship").unwrap();
        let run_dir = crate::guard::runs::resolve_run(&repo_s, &run_id, "ship", false).unwrap();
        let dest = format!("{run_dir}/evidence/T2.verify");
        let t1_rec = format!("{run_dir}/evidence/T1.verify");

        // Seed valid sibling T1.verify for distinct-destination reuse checks.
        assert_eq!(
            verify_run(
                &repo_s,
                "echo ok",
                &t1_rec,
                "T1",
                "scoped",
                "src/lib.rs",
                "",
                ""
            )
            .unwrap()
            .1,
            0
        );

        let oversized = format!(
            "schema=b3-verify-v1\ntask_id=T2\ncommand={}\n",
            "x".repeat(MAX_CHECKPOINT_BYTES as usize + 64)
        );
        let bad_cases: Vec<(&str, Vec<u8>)> = vec![
            (
                "whitespace_task_id_other",
                b"schema=b3-verify-v1\n  task_id = T1  \n".to_vec(),
            ),
            (
                "duplicate_task_id_first_matches",
                b"schema=b3-verify-v1\ntask_id=T2\ntask_id=T1\n".to_vec(),
            ),
            (
                "missing_task_id",
                b"schema=b3-verify-v1\nstatus=PASS\n".to_vec(),
            ),
            ("empty_task_id", b"schema=b3-verify-v1\ntask_id=\n".to_vec()),
            (
                "malformed_line",
                b"schema=b3-verify-v1\ntask_id=T2\nnot_a_kv_line\n".to_vec(),
            ),
            ("invalid_utf8", b"task_id=T2\n\xff\xfe\n".to_vec()),
            ("oversized_receipt", oversized.into_bytes()),
        ];

        // On BOTH reuse-hit (`echo ok` matches T1.verify) and reuse-fallback-to-fresh (`echo fresh`),
        // every ambiguous/unreadable/conflicting destination receipt must fail closed with bytes preserved.
        for (label, bytes) in &bad_cases {
            fs::write(&dest, bytes).unwrap();
            for (reuse_from, cmd) in [("auto", "echo ok"), ("self", "echo fresh")] {
                let res = verify_run_with_options(
                    &repo_s,
                    cmd,
                    &dest,
                    "T2",
                    "scoped",
                    "src/lib.rs",
                    "",
                    "",
                    reuse_from,
                    None,
                );
                assert!(
                    res.is_err(),
                    "case={label} reuse_from={reuse_from} must fail closed, got {res:?}"
                );
                let after = fs::read(&dest).unwrap();
                assert_eq!(
                    &after, bytes,
                    "case={label} reuse_from={reuse_from} modified original destination bytes"
                );
            }
        }

        // Canonical parser accepts whitespace-padded matching task_id=T2 on auto reuse.
        fs::write(&dest, "schema=b3-verify-v1\n  task_id = T2  \n").unwrap();
        let (msg_ok, code_ok) = verify_run_with_options(
            &repo_s,
            "echo ok",
            &dest,
            "T2",
            "scoped",
            "src/lib.rs",
            "",
            "",
            "auto",
            None,
        )
        .unwrap();
        assert_eq!(code_ok, 0, "{msg_ok}");
        assert!(msg_ok.starts_with("VERIFY_REUSED:"), "{msg_ok}");
        assert!(fs::read_to_string(&dest).unwrap().contains("task_id=T2\n"));

        // Final-publication ownership recheck: if another task's receipt appears during fresh
        // execution after `--reuse-from self` fallback, refuse to overwrite it.
        // (`verify-run` executes via PowerShell on Windows and POSIX `bash`/`sh` on Unix.)
        let race_dest = format!("{run_dir}/evidence/RACE.verify");
        let _ = fs::remove_file(&race_dest);
        let race_cmd = if cfg!(windows) {
            format!(
                "Set-Content -NoNewline -Encoding Ascii -Path '{race_dest}' -Value 'task_id=OTHER'"
            )
        } else {
            format!("printf 'task_id=OTHER\\n' > '{race_dest}'")
        };
        let race_res = verify_run_with_options(
            &repo_s,
            &race_cmd,
            &race_dest,
            "RACE",
            "scoped",
            "src/lib.rs",
            "",
            "",
            "self",
            None,
        );
        assert!(
            race_res.is_err(),
            "final publication must refuse to overwrite concurrent OTHER receipt, got {race_res:?}"
        );
        let race_after = fs::read_to_string(&race_dest).unwrap();
        assert!(
            race_after.contains("task_id=OTHER"),
            "OTHER receipt must remain intact: {race_after}"
        );
    }

    #[test]
    fn pr102_r4_rollback_created_log_if_safe_guards_newer_and_linked_logs() {
        use super::rollback_created_log_if_safe;
        use crate::fs::sha256_bytes_hex;
        use crate::guard::test_support::TempDirGuard;
        use std::fs;

        let dir = TempDirGuard::new("r4-rollback-safe");
        let receipt = dir.path.join("T001.verify");
        let log = dir.path.join("T001.verify.log");
        let body = b"my-created-log\n";
        let body_sha = sha256_bytes_hex(body);

        // Preserves log when receipt exists.
        fs::write(&log, body).unwrap();
        fs::write(&receipt, "schema=b3-verify-v1\n").unwrap();
        rollback_created_log_if_safe(&log, &receipt, &body_sha);
        assert!(log.is_file(), "must preserve log when receipt exists");

        // Preserves newer log when SHA differs (even if receipt absent).
        fs::remove_file(&receipt).unwrap();
        fs::write(&log, b"newer-log\n").unwrap();
        rollback_created_log_if_safe(&log, &receipt, &body_sha);
        assert!(log.is_file(), "must preserve log with mismatched sha256");

        // Removes unreferenced matching-SHA regular log.
        fs::write(&log, body).unwrap();
        rollback_created_log_if_safe(&log, &receipt, &body_sha);
        assert!(
            !log.exists(),
            "must remove orphaned matching-SHA regular log"
        );

        // Ignores symlinks (Unix).
        #[cfg(unix)]
        {
            let target = dir.path.join("target.log");
            fs::write(&target, body).unwrap();
            std::os::unix::fs::symlink(&target, &log).unwrap();
            rollback_created_log_if_safe(&log, &receipt, &body_sha);
            assert!(
                fs::symlink_metadata(&log).is_ok() && target.is_file(),
                "must ignore symlinked log on rollback"
            );
        }
    }

    #[test]
    fn pr102_r4_path_containment_and_resolve_verify_spool_dir() {
        use super::{path_is_same_or_descendant, resolve_verify_spool_dir};
        use crate::guard::test_support::{init_test_repo, TempDirGuard};
        use std::fs;

        let base = TempDirGuard::new("r4-contain");
        let repo = base.path.join("repo");
        let nested = repo.join("sub").join("tmp");
        let sibling = base.path.join("repo_other");
        fs::create_dir_all(&nested).unwrap();
        fs::create_dir_all(&sibling).unwrap();

        assert!(path_is_same_or_descendant(&repo, &repo, false));
        assert!(path_is_same_or_descendant(&nested, &repo, false));
        assert!(
            path_is_same_or_descendant(&repo.join("nonexistent/deep"), &repo, false),
            "non-existent descendant must still match"
        );
        assert!(
            !path_is_same_or_descendant(&sibling, &repo, false),
            "sibling prefix must not match"
        );
        assert!(
            !path_is_same_or_descendant(&base.path, &repo, false),
            "parent dir must not match child repo"
        );
        assert!(path_is_same_or_descendant(
            &repo.join("SUB").join("TMP"),
            &repo,
            true
        ));

        #[cfg(unix)]
        {
            let link = base.path.join("link-into-repo");
            std::os::unix::fs::symlink(&nested, &link).unwrap();
            assert!(
                path_is_same_or_descendant(&link, &repo, false),
                "symlink resolving into repo must match"
            );
        }

        // resolve_verify_spool_dir always returns a directory outside repo and log parent.
        let (test_repo, _state) = init_test_repo("r4-spool-resolve");
        let state_root = crate::guard::paths::resolve_repo_state_root(&test_repo).unwrap();
        let ev_dir = state_root.join("ship/runs/20261221-0000-r4/evidence");
        fs::create_dir_all(&ev_dir).unwrap();
        let log_path = ev_dir.join("T001.verify.log");
        let chosen = resolve_verify_spool_dir(&test_repo, &log_path).expect("safe spool dir");
        assert!(!path_is_same_or_descendant(&chosen, &test_repo, false));
        assert!(!path_is_same_or_descendant(&chosen, &ev_dir, false));

        // SpillStream fails closed instead of spilling into an unsafe directory when None.
        let mut no_spool = super::SpillStream::new_in_dir(None, log_path, "out");
        let big = vec![b'x'; super::VERIFY_STREAM_SPILL_BYTES + 128];
        assert!(
            no_spool.write_chunk(&big).is_err(),
            "SpillStream must fail closed when no safe spool dir is available"
        );
    }

    #[test]
    fn pr102_r5_linked_worktree_spool_and_lazy_resolution() {
        use super::{
            collect_same_repo_checkout_roots, is_inside_same_repo_checkout, SpillDirSource,
            SpillStream, VERIFY_STREAM_SPILL_BYTES,
        };
        use crate::guard::test_support::{git_ok, init_test_repo, TempDirGuard};
        use std::fs;
        use std::sync::{Arc, OnceLock};

        let (primary, _state) = init_test_repo("r5-spool-roots");
        fs::write(primary.join("a.rs"), "pub fn a() {}\n").unwrap();
        fs::create_dir_all(primary.join("tmp_work")).unwrap();
        fs::write(primary.join("tmp_work/.keep"), "").unwrap();
        git_ok(&primary, &["add", "a.rs", "tmp_work/.keep"]);
        git_ok(&primary, &["commit", "-m", "seed"]);

        let wt_parent = TempDirGuard::new("r5-spool-wt");
        let linked = wt_parent.path.join("linked");
        let linked_s = linked.to_string_lossy().into_owned();
        git_ok(&primary, &["worktree", "add", "-b", "feat/r5", &linked_s]);

        // Both primary and linked worktree (including subdirectories) discover one another via pure-FS metadata.
        let linked_sub = linked.join("sub").join("dir");
        fs::create_dir_all(&linked_sub).unwrap();
        let (cd_sub, roots_sub) = collect_same_repo_checkout_roots(&linked_sub);
        assert!(is_inside_same_repo_checkout(
            &primary.join("tmp_work"),
            &roots_sub,
            cd_sub.as_deref(),
            false
        ));
        assert!(is_inside_same_repo_checkout(
            &linked.join("tmp_work"),
            &roots_sub,
            cd_sub.as_deref(),
            false
        ));
        let (cd_l, roots_l) = collect_same_repo_checkout_roots(&linked);
        assert!(is_inside_same_repo_checkout(
            &primary.join("tmp_work"),
            &roots_l,
            cd_l.as_deref(),
            false
        ));
        let (cd_p, roots_p) = collect_same_repo_checkout_roots(&primary);
        assert!(is_inside_same_repo_checkout(
            &linked.join("tmp_work"),
            &roots_p,
            cd_p.as_deref(),
            false
        ));
        assert!(!is_inside_same_repo_checkout(
            wt_parent.path.as_path(),
            &roots_p,
            cd_p.as_deref(),
            false
        ));

        // Lazy SpillDirSource stays uninitialized for output <= 16 KiB and initializes only past threshold.
        let resolved = Arc::new(OnceLock::new());
        let src = SpillDirSource::Lazy {
            repo_root: linked.clone(),
            full_log: wt_parent.path.join("T001.verify.log"),
            resolved: Arc::clone(&resolved),
        };
        let mut s =
            SpillStream::new_with_source(src, wt_parent.path.join("T001.verify.log"), "out");
        s.write_chunk(&vec![b'a'; VERIFY_STREAM_SPILL_BYTES])
            .unwrap();
        assert!(
            resolved.get().is_none(),
            "spool dir must not resolve for <= 16 KiB output"
        );
        s.write_chunk(b"b").unwrap();
        let chosen = resolved
            .get()
            .expect("spool dir must resolve past 16 KiB")
            .as_ref()
            .expect("expected safe spool dir");
        assert!(!is_inside_same_repo_checkout(
            chosen,
            &roots_l,
            cd_l.as_deref(),
            false
        ));
    }

    #[test]
    fn pr104r8_powershell_temp_overrides_isolate_repo_and_linked_checkouts() {
        use super::{
            collect_same_repo_checkout_roots, is_inside_same_repo_checkout,
            resolve_powershell_temp_overrides, SpillDirSource,
        };
        use crate::guard::test_support::{git_ok, init_test_repo, TempDirGuard};
        use std::fs;
        use std::sync::{Arc, OnceLock};

        let (primary, _state) = init_test_repo("r8-ps-tmp");
        fs::create_dir_all(primary.join("tmp_work")).unwrap();
        fs::write(primary.join("tmp_work/.keep"), "").unwrap();
        git_ok(&primary, &["add", "tmp_work/.keep"]);
        git_ok(&primary, &["commit", "-m", "seed"]);

        let outside = TempDirGuard::new("r8-ps-outside");
        let linked = outside.path.join("linked");
        let linked_s = linked.to_string_lossy().into_owned();
        git_ok(
            &primary,
            &["worktree", "add", "-b", "feat/r8-ps", &linked_s],
        );
        let linked_tmp = linked.join("tmp_work");
        fs::create_dir_all(&linked_tmp).unwrap();
        let ext_tmp = outside.path.join("ext-tmp");
        fs::create_dir_all(&ext_tmp).unwrap();

        let (cd_p, roots_p) = collect_same_repo_checkout_roots(&primary);
        let log_path = outside.path.join("T001.verify.log");

        // Outside TMP/TEMP: no override and lazy spool source remains uninitialized.
        let resolved_ext = Arc::new(OnceLock::new());
        let src_ext = SpillDirSource::Lazy {
            repo_root: primary.path.clone(),
            full_log: log_path.clone(),
            resolved: Arc::clone(&resolved_ext),
        };
        assert!(resolve_powershell_temp_overrides(
            &primary,
            &src_ext,
            Some(ext_tmp.as_os_str()),
            Some(ext_tmp.as_os_str()),
            None,
        )
        .is_empty());
        assert!(resolved_ext.get().is_none());

        // Unset TMP/TEMP with outside USERPROFILE: no override and lazy spool stays uninitialized.
        assert!(resolve_powershell_temp_overrides(
            &primary,
            &src_ext,
            None,
            None,
            Some(ext_tmp.as_os_str()),
        )
        .is_empty());
        assert!(resolved_ext.get().is_none());

        // Inside primary checkout: both TMP and TEMP redirect outside all checkouts.
        let resolved_pri = Arc::new(OnceLock::new());
        let src_pri = SpillDirSource::Lazy {
            repo_root: primary.path.clone(),
            full_log: log_path.clone(),
            resolved: Arc::clone(&resolved_pri),
        };
        let ov_pri = resolve_powershell_temp_overrides(
            &primary,
            &src_pri,
            Some(primary.join("tmp_work").as_os_str()),
            Some(ext_tmp.as_os_str()),
            None,
        );
        assert_eq!(ov_pri.len(), 2);
        assert_eq!(ov_pri[0].0, "TMP");
        assert_eq!(ov_pri[1].0, "TEMP");
        assert_eq!(ov_pri[0].1, ov_pri[1].1);
        assert!(!is_inside_same_repo_checkout(
            std::path::Path::new(&ov_pri[0].1),
            &roots_p,
            cd_p.as_deref(),
            false
        ));

        // Unset TMP/TEMP with in-repo USERPROFILE: redirect both TMP and TEMP outside checkouts.
        let ov_prof = resolve_powershell_temp_overrides(
            &primary,
            &src_pri,
            None,
            None,
            Some(primary.join("tmp_work").as_os_str()),
        );
        assert_eq!(ov_prof.len(), 2);
        assert_eq!(ov_prof[0].0, "TMP");
        assert_eq!(ov_prof[1].0, "TEMP");
        assert_eq!(ov_prof[0].1, ov_prof[1].1);
        assert!(!is_inside_same_repo_checkout(
            std::path::Path::new(&ov_prof[0].1),
            &roots_p,
            cd_p.as_deref(),
            false
        ));

        // Inside linked worktree: both TMP and TEMP redirect outside all checkouts.
        let ov_lnk = resolve_powershell_temp_overrides(
            &primary,
            &src_pri,
            Some(ext_tmp.as_os_str()),
            Some(linked_tmp.as_os_str()),
            None,
        );
        assert_eq!(ov_lnk.len(), 2);
        assert!(!is_inside_same_repo_checkout(
            std::path::Path::new(&ov_lnk[0].1),
            &roots_p,
            cd_p.as_deref(),
            false
        ));

        #[cfg(unix)]
        {
            let link_tmp = outside.path.join("link-to-primary-tmp");
            std::os::unix::fs::symlink(primary.join("tmp_work"), &link_tmp).unwrap();
            let ov_sym = resolve_powershell_temp_overrides(
                &primary,
                &src_pri,
                Some(link_tmp.as_os_str()),
                Some(ext_tmp.as_os_str()),
                None,
            );
            assert_eq!(ov_sym.len(), 2);
            assert!(!is_inside_same_repo_checkout(
                std::path::Path::new(&ov_sym[0].1),
                &roots_p,
                cd_p.as_deref(),
                false
            ));
        }

        // Relative TMP/TEMP paths (e.g. "tmp_work", ".") resolve against repo_root, not caller cwd.
        for rel in ["tmp_work", "."] {
            let ov_rel = resolve_powershell_temp_overrides(
                &primary,
                &src_pri,
                Some(std::ffi::OsStr::new(rel)),
                Some(ext_tmp.as_os_str()),
                None,
            );
            assert_eq!(ov_rel.len(), 2, "relative TMP={rel} must redirect");
            assert_eq!(ov_rel[0].0, "TMP");
            assert_eq!(ov_rel[1].0, "TEMP");
            assert_eq!(ov_rel[0].1, ov_rel[1].1);
            assert!(!is_inside_same_repo_checkout(
                std::path::Path::new(&ov_rel[0].1),
                &roots_p,
                cd_p.as_deref(),
                false
            ));
        }

        // Drive-relative Windows syntax (SEC-04): same drive resolves against repo_root; other drive stays intact.
        let win_root = std::path::Path::new(r"C:\repo");
        assert_eq!(
            super::resolve_temp_candidate_path(win_root, std::ffi::OsStr::new("C:tmp_work")),
            win_root.join("tmp_work")
        );
        assert_eq!(
            super::resolve_temp_candidate_path(win_root, std::ffi::OsStr::new("c:")),
            win_root
        );
        assert_eq!(
            super::resolve_temp_candidate_path(win_root, std::ffi::OsStr::new("D:tmp_work")),
            std::path::PathBuf::from("D:tmp_work")
        );
    }

    #[test]
    fn v293_prc_verification_state_matrix() {
        use super::{FailureKind, ReceiptStatus, VerificationState, VerifierKind};

        assert_eq!(
            VerificationState::from_valid_verifier_kind(Some("fresh")),
            VerificationState::FreshPass
        );
        assert_eq!(
            VerificationState::from_valid_verifier_kind(Some("reused_receipt")),
            VerificationState::ValidatedReuse
        );
        assert_eq!(
            VerificationState::from_valid_verifier_kind(None),
            VerificationState::FreshPass
        );
        assert!(VerificationState::FreshPass.is_valid());
        assert!(VerificationState::ValidatedReuse.is_valid());
        assert!(ReceiptStatus::parse("PASS").is_some_and(ReceiptStatus::is_pass));
        assert!(FailureKind::parse("timeout").is_some());
        assert_eq!(
            VerifierKind::parse("reused_receipt"),
            Some(VerifierKind::ReusedReceipt)
        );

        for (code, msg, status, expected) in [
            (
                2,
                "VERIFY_STALE: tree changed",
                None,
                VerificationState::Stale,
            ),
            (
                1,
                "VERIFY_CONTRACT_MISMATCH: ac changed",
                None,
                VerificationState::Stale,
            ),
            (
                1,
                "VERIFY_MISSING: absent",
                None,
                VerificationState::Missing,
            ),
            (
                1,
                "VERIFY_CORRUPT: bad json",
                None,
                VerificationState::Corrupt,
            ),
            (
                1,
                "VERIFY_FAILED: timeout",
                Some("TIMEOUT"),
                VerificationState::Timeout,
            ),
            (
                1,
                "VERIFY_FAILED: mutated",
                Some("INPUT_MUTATED"),
                VerificationState::InputMutated,
            ),
            (
                1,
                "VERIFY_FAILED: exit 1",
                Some("FAIL"),
                VerificationState::Failed,
            ),
            (
                1,
                "VERIFY_CASE_UNPROVEN: missing",
                Some("UNPROVEN"),
                VerificationState::Unproven,
            ),
        ] {
            let st = VerificationState::from_check_failure(code, msg, status);
            assert_eq!(st, expected, "code={code} msg={msg} status={status:?}");
            assert!(!st.is_valid());
        }
    }

    #[test]
    fn v293_pre_f01_verify_run_rejects_unsafe_approach_dir_and_files() {
        use crate::fs::write_atomic_lf;
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;
        use std::path::Path;

        let (tmp, _state) = init_test_repo("v293-pre-f01-approach");
        fs::create_dir_all(tmp.join("src")).unwrap();
        write_atomic_lf(&tmp.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n").unwrap();
        git_ok(&tmp, &["add", "src/a.rs"]);
        git_ok(&tmp, &["commit", "-m", "init"]);
        let base_sha = git_ok(&tmp, &["rev-parse", "HEAD"]);
        let tmp_str = tmp.as_str();

        let run_id =
            crate::guard::runs::new_run(&tmp_str, "f01-approach", "20261224-0001", "ship").unwrap();
        let run_dir = crate::guard::runs::resolve_run(&tmp_str, &run_id, "ship", false).unwrap();
        let run_path = Path::new(&run_dir);
        let plan_md = concat!(
            "# Master Plan\n- plan_id: f01\n- version: 1\n\n## Tasks\n",
            "### T001\n- depends_on: []\n- scope: src/a.rs\n",
            "- acceptance_criteria:\n  - AC1: a\n- verification: echo ok\n",
        );
        write_atomic_lf(&run_path.join("master-plan.md"), plan_md).unwrap();
        let prog_md = format!(
            "# Progress\n- run_id: {run_id}\n- plan_version: 1\n- run_base_sha: {base_sha}\n- run_status: running\n\
             ## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n\
             |---|---|---|---|---|---|---|---|---|---|---|---|---|\n\
             |T001|in_progress|SHARED_DISJOINT_WRITES|{tmp_str}|{base_sha}|src/a.rs|||pending|pending|inline|1||\n"
        );
        write_atomic_lf(&run_path.join("progress.md"), &prog_md).unwrap();
        let approach_dir = run_path.join("approach");
        fs::create_dir_all(&approach_dir).unwrap();
        write_atomic_lf(
            &approach_dir.join("T001.md"),
            "# Approach T001\n- readiness: ready\n- plan_version: 1\n",
        )
        .unwrap();

        let ok_rcpt = format!("{run_dir}/evidence/T001-ok.verify");
        let ok_log = format!("{run_dir}/evidence/T001-ok.verify.log");
        let ok_res = super::verify_run(
            &tmp_str, "echo ok", &ok_rcpt, "T001", "scoped", "src/a.rs", "", &ok_log,
        );
        assert!(
            ok_res.is_ok(),
            "positive baseline with valid approach/T001.md must pass: {ok_res:?}"
        );
        assert!(Path::new(&ok_rcpt).is_file());

        // Case 1: invalid UTF-8 / unreadable approach/<task>.md must fail closed without writing receipt.
        fs::write(approach_dir.join("T001.md"), [0xFFu8, 0xFE, 0x00]).unwrap();
        let bad_file_rcpt = format!("{run_dir}/evidence/T001-badfile.verify");
        let bad_file_log = format!("{run_dir}/evidence/T001-badfile.verify.log");
        let bad_file_res = super::verify_run(
            &tmp_str,
            "echo ok",
            &bad_file_rcpt,
            "T001",
            "scoped",
            "src/a.rs",
            "",
            &bad_file_log,
        );
        assert!(
            bad_file_res.is_err(),
            "corrupt/unreadable approach/T001.md must fail closed in verify-run: {bad_file_res:?}"
        );
        assert!(
            !Path::new(&bad_file_rcpt).exists(),
            "failed approach check must not publish receipt"
        );

        // Case 2: approach/<task>.md replaced with a directory must fail closed.
        fs::remove_file(approach_dir.join("T001.md")).unwrap();
        fs::create_dir_all(approach_dir.join("T001.md")).unwrap();
        let bad_entry_rcpt = format!("{run_dir}/evidence/T001-badentry.verify");
        let bad_entry_log = format!("{run_dir}/evidence/T001-badentry.verify.log");
        let bad_entry_res = super::verify_run(
            &tmp_str,
            "echo ok",
            &bad_entry_rcpt,
            "T001",
            "scoped",
            "src/a.rs",
            "",
            &bad_entry_log,
        );
        assert!(
            bad_entry_res.is_err(),
            "non-file approach/T001.md directory must fail closed in verify-run: {bad_entry_res:?}"
        );
        assert!(!Path::new(&bad_entry_rcpt).exists());

        // Case 3: approach/ replaced with a regular file (unsafe approach directory) must fail closed.
        fs::remove_dir_all(&approach_dir).unwrap();
        write_atomic_lf(&approach_dir, "not a directory\n").unwrap();
        let bad_dir_rcpt = format!("{run_dir}/evidence/T001-baddir.verify");
        let bad_dir_log = format!("{run_dir}/evidence/T001-baddir.verify.log");
        let bad_dir_res = super::verify_run(
            &tmp_str,
            "echo ok",
            &bad_dir_rcpt,
            "T001",
            "scoped",
            "src/a.rs",
            "",
            &bad_dir_log,
        );
        assert!(
            bad_dir_res.is_err(),
            "non-directory approach path must fail closed in verify-run: {bad_dir_res:?}"
        );
        assert!(
            bad_dir_res
                .unwrap_err()
                .message
                .contains("unsafe approach directory"),
            "expected unsafe approach directory error"
        );
        assert!(!Path::new(&bad_dir_rcpt).exists());

        // Case 4: symlinked/junction approach directory must fail closed.
        fs::remove_file(&approach_dir).unwrap();
        let link_target = tmp.join("outside_approach_target");
        fs::create_dir_all(&link_target).unwrap();
        let linked_ok = {
            #[cfg(windows)]
            {
                let link_win = approach_dir.to_string_lossy().replace('/', "\\");
                let target_win = link_target.to_string_lossy().replace('/', "\\");
                std::process::Command::new("cmd")
                    .args(["/C", "mklink", "/J", &link_win, &target_win])
                    .output()
                    .is_ok_and(|o| o.status.success())
            }
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(&link_target, &approach_dir).is_ok()
            }
        };
        assert!(
            linked_ok,
            "must create junction/symlink for approach/ link test"
        );
        let link_rcpt = format!("{run_dir}/evidence/T001-link.verify");
        let link_log = format!("{run_dir}/evidence/T001-link.verify.log");
        let link_res = super::verify_run(
            &tmp_str, "echo ok", &link_rcpt, "T001", "scoped", "src/a.rs", "", &link_log,
        );
        assert!(
            link_res.is_err(),
            "symlink/junction approach/ directory must fail closed in verify-run: {link_res:?}"
        );
        assert!(
            link_res
                .unwrap_err()
                .message
                .contains("unsafe approach directory"),
            "expected unsafe approach directory error for junction/symlink"
        );
        assert!(!Path::new(&link_rcpt).exists());

        // Case 5: LegacyV1 run with comma-containing relevant_paths must also fail closed on unsafe approach/.
        fs::remove_file(run_path.join(crate::guard::paths::RUN_SCHEMA_FILENAME)).unwrap();
        let leg_rcpt = format!("{run_dir}/evidence/T001-leg.verify");
        let leg_log = format!("{run_dir}/evidence/T001-leg.verify.log");
        let leg_res = super::verify_run(
            &tmp_str,
            "echo ok",
            &leg_rcpt,
            "T001",
            "scoped",
            "src/a.rs,src/b.rs",
            "",
            &leg_log,
        );
        assert!(
            leg_res.is_err(),
            "LegacyV1 verify-run with comma relevant_paths must also reject unsafe approach/: {leg_res:?}"
        );
        assert!(!Path::new(&leg_rcpt).exists());
    }

    #[test]
    fn ia11_reused_read_paths_freshness_enforced_across_consumers() {
        use super::{verify_check, verify_run_with_options};
        use crate::fs::write_atomic_lf;
        use crate::guard::runs::{run_dispatch, RunDispatchOptions};
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;
        use std::path::Path;

        let (repo, _state) = init_test_repo("ia11-reused-reads");
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::create_dir_all(repo.join(".b3")).unwrap();
        write_atomic_lf(
            &repo.join(".b3/policy.toml"),
            "auto_merge = \"authorized\"\nauto_merge_max_risk = \"MEDIUM\"\nrequire_ci = false\nrequire_review = true\n",
        )
        .unwrap();
        write_atomic_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n").unwrap();
        write_atomic_lf(&repo.join("src/dep.txt"), "dep=v1\n").unwrap();
        write_atomic_lf(&repo.join("src/other.txt"), "other=v1\n").unwrap();
        git_ok(&repo, &["add", "."]);
        git_ok(&repo, &["commit", "-m", "base"]);
        git_ok(&repo, &["branch", "-M", "main"]);
        let b0 = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        git_ok(&repo, &["checkout", "-b", "feat/ia11"]);

        // Advance HEAD with a scoped commit to src/a.rs so review-ledger and merge-policy have a non-empty diff.
        write_atomic_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 2 }\n").unwrap();
        git_ok(&repo, &["add", "src/a.rs"]);
        git_ok(&repo, &["commit", "-m", "edit a"]);
        let head1 = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();

        let repo_s = repo.as_str();
        // Run 1: dispatch T001 with out-of-scope read_only_deps=src/dep.txt and verify it.
        let r1_id =
            crate::guard::runs::new_run(&repo_s, "ia11-r1", "20261224-0011", "ship").unwrap();
        let r1_dir = crate::guard::runs::resolve_run(&repo_s, &r1_id, "ship", false).unwrap();
        write_atomic_lf(
            &Path::new(&r1_dir).join("master-plan.md"),
            "# Plan R1\n- version: 1\n\n## Tasks\n\n### T001\n- depends_on: []\n- scope: src/a.rs\n- read_only_deps: [src/dep.txt]\n- acceptance_criteria:\n  - AC1: works\n- verification: echo ok\n",
        )
        .unwrap();
        write_atomic_lf(
            &Path::new(&r1_dir).join("progress.md"),
            &format!("# Progress\n- run_id: {r1_id}\n- run_base_sha: {b0}\n\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n|T001|pending||||||||||||\n"),
        )
        .unwrap();
        let r1_fp = crate::guard::paths::load_live_plan_task_fps(Path::new(&r1_dir), false)
            .unwrap()
            .unwrap()["T001"]
            .clone();
        let (_dm, dc) = run_dispatch(&RunDispatchOptions {
            repo_root: &repo_s,
            namespace: "ship",
            run_id: &r1_id,
            action: "record",
            task_id: "T001",
            agent_id: "worker-1",
            plan_version: "1",
            fingerprint: &r1_fp,
            mode: "SEQUENTIAL",
            worker_root: &repo_s,
            base_sha: &b0,
            write_paths: "src/a.rs",
            read_paths: "src/dep.txt",
            stage: "",
            host_confirmed: false,
            outcome: "",
            attempt_id: "",
        })
        .unwrap();
        assert_eq!(dc, 0);
        let r1_rec = format!("{r1_dir}/evidence/T001.verify");
        let (vm1, vc1) = verify_run_with_options(
            &repo_s, "echo ok", &r1_rec, "T001", "scoped", "src/a.rs", "", "", "none", None,
        )
        .unwrap();
        assert_eq!(vc1, 0, "{vm1}");
        let (_em, ec) = run_dispatch(&RunDispatchOptions {
            repo_root: &repo_s,
            namespace: "ship",
            run_id: &r1_id,
            action: "exit",
            task_id: "T001",
            agent_id: "worker-1",
            plan_version: "",
            fingerprint: "",
            mode: "",
            worker_root: "",
            base_sha: "",
            write_paths: "",
            read_paths: "",
            stage: "",
            host_confirmed: true,
            outcome: "completed",
            attempt_id: "T001#1",
        })
        .unwrap();
        assert_eq!(ec, 0);

        // Run 2: cross-run reuse from R1 -> R2 receipt embeds reused_base_sha + reused_read_paths=src/dep.txt.
        let r2_id =
            crate::guard::runs::new_run(&repo_s, "ia11-r2", "20261224-0012", "ship").unwrap();
        let r2_dir = crate::guard::runs::resolve_run(&repo_s, &r2_id, "ship", false).unwrap();
        let r2_rec = format!("{r2_dir}/evidence/T001.verify");
        let (vm2, vc2) = verify_run_with_options(
            &repo_s, "echo ok", &r2_rec, "T001", "scoped", "src/a.rs", "", "", &r1_rec, None,
        )
        .unwrap();
        assert_eq!(vc2, 0, "{vm2}");
        assert!(vm2.starts_with("VERIFY_REUSED:"), "{vm2}");
        let r2_txt = fs::read_to_string(&r2_rec).unwrap();
        assert!(
            r2_txt.contains("reused_read_paths=src/dep.txt\n"),
            "{r2_txt}"
        );
        assert!(
            r2_txt.contains(&format!("reused_base_sha={b0}\n")),
            "{r2_txt}"
        );

        // Prepare Run 3 receipt path (for transitive reuse), review-ledger, and merge-policy.
        let r3_id =
            crate::guard::runs::new_run(&repo_s, "ia11-r3", "20261224-0013", "ship").unwrap();
        let r3_dir = crate::guard::runs::resolve_run(&repo_s, &r3_id, "ship", false).unwrap();
        let r3_rec = format!("{r3_dir}/evidence/T001.verify");

        let ledger_path = format!("{r3_dir}/review-loop/final/ledger.md");
        let (_, ic) = crate::guard::ledger::run(
            &repo_s,
            "init",
            &ledger_path,
            &b0,
            &head1,
            "",
            0,
            None,
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            None,
            false,
        )
        .unwrap();
        assert_eq!(ic, 0);
        let (_, uc) = crate::guard::ledger::run(
            &repo_s,
            "update",
            &ledger_path,
            &b0,
            &head1,
            "",
            0,
            None,
            "U01",
            "REVIEWED",
            "0",
            "none",
            "verified",
            &r2_rec,
            "N_A",
            "OK",
            "INDEPENDENT",
            "",
            "",
            "",
            "",
            "REVIEWED",
            None,
            false,
        )
        .unwrap();
        assert_eq!(uc, 0);

        let wt_ledger_path = format!("{r3_dir}/review-loop/wt/ledger.md");
        let (_, wt_ic) = crate::guard::ledger::run(
            &repo_s,
            "init",
            &wt_ledger_path,
            &b0,
            "",
            "",
            0,
            None,
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            None,
            false,
        )
        .unwrap();
        assert_eq!(wt_ic, 0);
        let (_, wt_uc) = crate::guard::ledger::run(
            &repo_s,
            "update",
            &wt_ledger_path,
            &b0,
            "",
            "",
            0,
            None,
            "U01",
            "REVIEWED",
            "0",
            "none",
            "verified",
            &r2_rec,
            "N_A",
            "OK",
            "INDEPENDENT",
            "",
            "",
            "",
            "",
            "REVIEWED",
            None,
            false,
        )
        .unwrap();
        assert_eq!(wt_uc, 0);

        let policy_path = ".b3/policy.toml".to_string();

        // 1. Positive baseline: verify-check, transitive reuse, review-ledger, and merge-policy all PASS.
        let (chk_ok, chk_code) =
            verify_check(&repo_s, &r2_rec, "echo ok", "src/a.rs", "", "", false).unwrap();
        assert_eq!(chk_code, 0, "{chk_ok}");
        let (vm3, vc3) = verify_run_with_options(
            &repo_s, "echo ok", &r3_rec, "T001", "scoped", "src/a.rs", "", "", &r2_rec, None,
        )
        .unwrap();
        assert_eq!(vc3, 0, "{vm3}");
        assert!(vm3.starts_with("VERIFY_REUSED:"), "{vm3}");
        let (_, lc_ok) = crate::guard::ledger::run(
            &repo_s,
            "check",
            &ledger_path,
            &b0,
            &head1,
            "",
            0,
            None,
            "",
            "",
            "",
            "",
            "",
            &r2_rec,
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            None,
            false,
        )
        .unwrap();
        assert_eq!(lc_ok, 0);
        let mp_ok = crate::guard::merge_policy::run(
            &repo_s,
            &policy_path,
            Some("OPEN"),
            Some("PASS"),
            Some("PASS"),
            0,
            "CLEAR",
            "src/a.rs",
            false,
            "",
            "",
            "refs/heads/main",
            "",
            &b0,
            &head1,
            &ledger_path,
            &r2_rec,
            "",
            "",
            "",
            "",
            true,
            false,
        )
        .expect_err("local_only eligible merge-policy returns LOCAL_ELIGIBLE_ONLY (code 2)");
        assert_eq!(mp_ok.code, 2, "{}", mp_ok.message);
        assert!(
            mp_ok
                .message
                .contains("LOCAL_ELIGIBLE_ONLY: engineering_ready=true"),
            "{}",
            mp_ok.message
        );

        // 2. Unrelated dirty edit preserves reuse & verify-check.
        write_atomic_lf(&repo.join("src/other.txt"), "other=dirty\n").unwrap();
        let (chk_unrel, code_unrel) =
            verify_check(&repo_s, &r2_rec, "echo ok", "src/a.rs", "", "", false).unwrap();
        assert_eq!(
            code_unrel, 0,
            "unrelated edit must not stale receipt: {chk_unrel}"
        );
        write_atomic_lf(&repo.join("src/other.txt"), "other=v1\n").unwrap();

        // 3. Uncommitted mutation to reused read dependency src/dep.txt fails closed everywhere.
        write_atomic_lf(&repo.join("src/dep.txt"), "dep=dirty\n").unwrap();
        let (msg_wt, code_wt) =
            verify_check(&repo_s, &r2_rec, "echo ok", "src/a.rs", "", "", false).unwrap();
        assert_eq!(
            code_wt, 2,
            "dirty reused_read_paths must return stale (2): {msg_wt}"
        );
        assert!(
            msg_wt.contains("VERIFY_STALE") && msg_wt.contains("reused_read_paths_changed"),
            "expected VERIFY_STALE(reused_read_paths_changed) on dirty reused read, got: {msg_wt}"
        );
        // Transitive verify-run --reuse-from R2 (both single-candidate and 2-candidate scoped
        // shared_maps path — F1) must NOT reuse stale R2 (must re-run fresh).
        let r3_wt_rec = format!("{r3_dir}/evidence/T001-wt.verify");
        let (vm_wt, vc_wt) = verify_run_with_options(
            &repo_s, "echo ok", &r3_wt_rec, "T001", "scoped", "src/a.rs", "", "", &r2_rec, None,
        )
        .unwrap();
        assert_eq!(vc_wt, 0, "{vm_wt}");
        assert!(
            !vm_wt.starts_with("VERIFY_REUSED:"),
            "dirty reused read must prevent transitive reuse: {vm_wt}"
        );
        // 2-candidate multi-candidate `--reuse-from` exercises scoped `shared_maps` (`indexed_scope = Some(...)`).
        let r2_rec_b = format!("{r2_dir}/evidence/T001-copy.verify");
        fs::copy(&r2_rec, &r2_rec_b).unwrap();
        let multi_cand = format!("{r2_rec},{r2_rec_b}");
        let r3_wt_multi = format!("{r3_dir}/evidence/T001-wt-multi.verify");
        let (vm_wt_m, vc_wt_m) = verify_run_with_options(
            &repo_s,
            "echo ok",
            &r3_wt_multi,
            "T001",
            "scoped",
            "src/a.rs",
            "",
            "",
            &multi_cand,
            None,
        )
        .unwrap();
        assert_eq!(vc_wt_m, 0, "{vm_wt_m}");
        assert!(
            !vm_wt_m.starts_with("VERIFY_REUSED:"),
            "multi-candidate scoped shared_maps must not bypass dirty reused_read_paths: {vm_wt_m}"
        );
        // Working-tree review-ledger check must reject stale reused_read_paths directly.
        let err_l_wt = crate::guard::ledger::run(
            &repo_s,
            "check",
            &wt_ledger_path,
            &b0,
            "",
            "",
            0,
            None,
            "",
            "",
            "",
            "",
            "",
            &r2_rec,
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            None,
            false,
        )
        .expect_err("dirty reused_read_paths must fail working-tree review-ledger");
        assert!(
            err_l_wt.message.contains("LEDGER_INCOMPLETE")
                || err_l_wt.message.contains("reused_read_paths_changed"),
            "expected LEDGER_INCOMPLETE or reused_read_paths_changed on dirty wt review-ledger, got: {}",
            err_l_wt.message
        );

        // 4. Committed mutation to reused read dependency src/dep.txt fails closed everywhere
        //    (including commit-bound verify-check, transitive reuse, review-ledger, and merge-policy).
        git_ok(&repo, &["add", "src/dep.txt"]);
        git_ok(&repo, &["commit", "-m", "mutate dep"]);
        let head2 = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();

        // Clean committed repo at head2: scoped tree_hash for src/a.rs still matches r2_rec,
        // so verify-check reaches IA-11 directly and rejects with reused_read_paths_changed.
        let (msg_c, code_c) =
            verify_check(&repo_s, &r2_rec, "echo ok", "src/a.rs", "", "", false).unwrap();
        assert_eq!(
            code_c, 2,
            "committed reused_read_paths change must return stale (2): {msg_c}"
        );
        assert!(
            msg_c.contains("VERIFY_STALE") && msg_c.contains("reused_read_paths_changed"),
            "expected VERIFY_STALE(reused_read_paths_changed) on committed reused read, got: {msg_c}"
        );
        let r3_c_rec = format!("{r3_dir}/evidence/T001-commit.verify");
        let (vm_c, vc_c) = verify_run_with_options(
            &repo_s, "echo ok", &r3_c_rec, "T001", "scoped", "src/a.rs", "", "", &r2_rec, None,
        )
        .unwrap();
        assert_eq!(vc_c, 0, "{vm_c}");
        assert!(
            !vm_c.starts_with("VERIFY_REUSED:"),
            "committed reused read mutation must prevent transitive reuse: {vm_c}"
        );
        // Non-vacuous commit-bound review-ledger & merge-policy proof at head2:
        // Positive baseline: full receipt at head2 passes BOTH commit-bound review-ledger AND merge-policy.
        let h2_clean_rec = format!("{r3_dir}/evidence/FULL.verify");
        assert_eq!(
            verify_run_with_options(
                &repo_s,
                "echo ok",
                &h2_clean_rec,
                "FULL",
                "full",
                "",
                "",
                "",
                "none",
                None,
            )
            .unwrap()
            .1,
            0
        );
        let h2_mp_ledger = format!("{r3_dir}/review-loop/head2-mp/ledger.md");
        assert_eq!(
            crate::guard::ledger::run(
                &repo_s,
                "init",
                &h2_mp_ledger,
                &b0,
                &head2,
                "",
                0,
                None,
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                None,
                false,
            )
            .unwrap()
            .1,
            0
        );
        assert_eq!(
            crate::guard::ledger::run(
                &repo_s,
                "update",
                &h2_mp_ledger,
                &b0,
                &head2,
                "",
                0,
                None,
                "U01",
                "REVIEWED",
                "0",
                "none",
                "verified",
                &h2_clean_rec,
                "N_A",
                "OK",
                "INDEPENDENT",
                "",
                "",
                "",
                "",
                "REVIEWED",
                None,
                false,
            )
            .unwrap()
            .1,
            0
        );
        let (_, h2_lc_ok) = crate::guard::ledger::run(
            &repo_s,
            "check",
            &h2_mp_ledger,
            &b0,
            &head2,
            "",
            0,
            None,
            "",
            "",
            "",
            "",
            "",
            &h2_clean_rec,
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            None,
            false,
        )
        .unwrap();
        assert_eq!(h2_lc_ok, 0);
        let mp_h2_ok = crate::guard::merge_policy::run(
            &repo_s,
            &policy_path,
            Some("OPEN"),
            Some("PASS"),
            Some("PASS"),
            0,
            "CLEAR",
            "src/a.rs,src/dep.txt",
            false,
            "",
            "",
            "refs/heads/main",
            "",
            &b0,
            &head2,
            &h2_mp_ledger,
            &h2_clean_rec,
            "",
            "",
            "",
            "",
            true,
            false,
        )
        .expect_err("head2 baseline with fresh receipt must reach LOCAL_ELIGIBLE_ONLY");
        assert_eq!(mp_h2_ok.code, 2, "{}", mp_h2_ok.message);

        // Single-variable mutation: stamp reused_base_sha=b0 + reused_read_paths=src/dep.txt onto
        // an otherwise head2-valid receipt (matching head_sha, tree_hash, scope=full, and valid provenance).
        // Both commit-bound review-ledger and merge-policy must reject with `reused_read_paths_changed`.
        let h2_stale_reuse_rec = format!("{r3_dir}/evidence/FULL-stale-reuse.verify");
        let h2_base_txt = fs::read_to_string(&h2_clean_rec).unwrap();
        let h2_mut_txt = h2_base_txt.replace(
            "verifier_kind=fresh\n",
            &format!(
                "verifier_kind=reused_receipt\nreused_from_receipt={r1_rec}\nreused_from_run_id={r1_id}\nreused_from_task_id=T001\nreused_from_attempt_id=T001#1\norigin_receipt={r1_rec}\norigin_run_id={r1_id}\norigin_attempt_id=T001#1\nreused_read_paths=src/dep.txt\nreused_base_sha={b0}\n"
            ),
        );
        write_atomic_lf(Path::new(&h2_stale_reuse_rec), &h2_mut_txt).unwrap();

        let h2_ledger = format!("{r3_dir}/review-loop/head2/ledger.md");
        assert_eq!(
            crate::guard::ledger::run(
                &repo_s, "init", &h2_ledger, &b0, &head2, "", 0, None, "", "", "", "", "", "", "",
                "", "", "", "", "", "", "", None, false,
            )
            .unwrap()
            .1,
            0
        );
        assert_eq!(
            crate::guard::ledger::run(
                &repo_s,
                "update",
                &h2_ledger,
                &b0,
                &head2,
                "",
                0,
                None,
                "U01",
                "REVIEWED",
                "0",
                "none",
                "verified",
                &h2_stale_reuse_rec,
                "N_A",
                "OK",
                "INDEPENDENT",
                "",
                "",
                "",
                "",
                "REVIEWED",
                None,
                false,
            )
            .unwrap()
            .1,
            0
        );
        let err_l_c = crate::guard::ledger::run(
            &repo_s,
            "check",
            &h2_ledger,
            &b0,
            &head2,
            "",
            0,
            None,
            "",
            "",
            "",
            "",
            "",
            &h2_stale_reuse_rec,
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            None,
            false,
        )
        .expect_err("committed reused_read_paths change must fail head2 review-ledger");
        assert!(
            err_l_c.message.contains("reused_read_paths_changed"),
            "expected reused_read_paths_changed on head2 review-ledger, got: {}",
            err_l_c.message
        );
        let err_mp_c = crate::guard::merge_policy::run(
            &repo_s,
            &policy_path,
            Some("OPEN"),
            Some("PASS"),
            Some("PASS"),
            0,
            "CLEAR",
            "src/a.rs,src/dep.txt",
            false,
            "",
            "",
            "refs/heads/main",
            "",
            &b0,
            &head2,
            &h2_mp_ledger,
            &h2_stale_reuse_rec,
            "",
            "",
            "",
            "",
            true,
            false,
        )
        .expect_err("committed reused_read_paths change must fail merge-policy");
        assert_eq!(err_mp_c.code, 1, "{}", err_mp_c.message);
        assert!(
            err_mp_c.message.contains("reused_read_paths_changed")
                && !err_mp_c.message.contains("LOCAL_ELIGIBLE_ONLY"),
            "expected merge-policy to reject via reused_read_paths_changed, got: {}",
            err_mp_c.message
        );
    }

    #[test]
    fn v299_t012_cancelled_dispatch_receipt_cannot_supply_completed_reuse() {
        use super::{verify_check, verify_run_with_options};
        use crate::fs::write_atomic_lf;
        use crate::guard::runs::{run_dispatch, RunDispatchOptions};
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;
        use std::path::Path;

        let (repo, _state) = init_test_repo("t012-cancelled-reuse");
        fs::create_dir_all(repo.join("src")).unwrap();
        write_atomic_lf(&repo.join("src/a.rs"), "pub fn a() {}\n").unwrap();
        git_ok(&repo, &["add", "."]);
        git_ok(&repo, &["commit", "-m", "base"]);
        let base = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        let repo_s = repo.as_str();
        let source_id =
            crate::guard::runs::new_run(&repo_s, "t012-source", "20261230-0201", "ship").unwrap();
        let source_dir =
            crate::guard::runs::resolve_run(&repo_s, &source_id, "ship", false).unwrap();
        write_atomic_lf(
            &Path::new(&source_dir).join("master-plan.md"),
            "# Plan T012\n- version: 1\n\n## Tasks\n\n### T001\n- depends_on: []\n- scope: src/a.rs\n- acceptance_criteria:\n  - AC1: works\n- verification: echo ok\n",
        )
        .unwrap();
        write_atomic_lf(
            &Path::new(&source_dir).join("progress.md"),
            &format!("# Progress\n- run_id: {source_id}\n- run_base_sha: {base}\n\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n|T001|pending||||||||||||\n"),
        )
        .unwrap();
        let fp = crate::guard::paths::load_live_plan_task_fps(Path::new(&source_dir), false)
            .unwrap()
            .unwrap()["T001"]
            .clone();
        let mut dispatch = RunDispatchOptions {
            repo_root: &repo_s,
            namespace: "ship",
            run_id: &source_id,
            action: "record",
            task_id: "T001",
            agent_id: "worker-1",
            plan_version: "1",
            fingerprint: &fp,
            mode: "SEQUENTIAL",
            worker_root: &repo_s,
            base_sha: &base,
            write_paths: "src/a.rs",
            read_paths: "",
            stage: "",
            host_confirmed: false,
            outcome: "",
            attempt_id: "",
        };
        assert_eq!(run_dispatch(&dispatch).unwrap().1, 0);
        let source = format!("{source_dir}/evidence/T001.verify");
        let (msg, code) = verify_run_with_options(
            &repo_s, "echo ok", &source, "T001", "scoped", "src/a.rs", "", "", "none", None,
        )
        .unwrap();
        assert_eq!(code, 0, "{msg}");
        assert!(msg.starts_with("VERIFY_PASS:"));
        let original = fs::read(&source).unwrap();
        // A native completed command is not completed dispatch acceptance.
        dispatch.action = "exit";
        dispatch.plan_version = "";
        dispatch.fingerprint = "";
        dispatch.mode = "";
        dispatch.worker_root = "";
        dispatch.base_sha = "";
        dispatch.write_paths = "";
        dispatch.host_confirmed = true;
        dispatch.outcome = "cancelled";
        dispatch.attempt_id = "T001#1";
        assert_eq!(run_dispatch(&dispatch).unwrap().1, 0);
        let (msg, code) =
            verify_check(&repo_s, &source, "echo ok", "src/a.rs", "", "", false).unwrap();
        assert_ne!(code, 0, "{msg}");
        assert!(msg.contains("VERIFY_ATTEMPT_MISMATCH"), "{msg}");

        let dest_id =
            crate::guard::runs::new_run(&repo_s, "t012-dest", "20261230-0202", "ship").unwrap();
        let dest_dir = crate::guard::runs::resolve_run(&repo_s, &dest_id, "ship", false).unwrap();
        let dest = format!("{dest_dir}/evidence/T001.verify");
        let (msg, code) = verify_run_with_options(
            &repo_s, "echo ok", &dest, "T001", "scoped", "src/a.rs", "", "", &source, None,
        )
        .unwrap();
        assert_eq!(code, 0, "{msg}");
        assert!(
            msg.starts_with("VERIFY_PASS:"),
            "cancelled source cannot be reused: {msg}"
        );
        assert_eq!(fs::read(&source).unwrap(), original);
    }

    #[test]
    fn pr115_f02_first_reuse_rejects_stale_fresh_source_read_dep() {
        use super::{verify_check, verify_run_with_options};
        use crate::fs::write_atomic_lf;
        use crate::guard::runs::{run_dispatch, RunDispatchOptions};
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;
        use std::path::Path;

        let (repo, _state) = init_test_repo("pr115-f02-first-reuse");
        fs::create_dir_all(repo.join("src")).unwrap();
        write_atomic_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n").unwrap();
        write_atomic_lf(&repo.join("src/dep.txt"), "dep=v1\n").unwrap();
        write_atomic_lf(&repo.join("src/other.txt"), "other=v1\n").unwrap();
        git_ok(&repo, &["add", "."]);
        git_ok(&repo, &["commit", "-m", "base"]);
        let b0 = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();

        let repo_s = repo.as_str();
        // Run 1: fresh receipt for T001 with out-of-scope read_paths=src/dep.txt (no reused_read_paths yet).
        let r1_id =
            crate::guard::runs::new_run(&repo_s, "f02-r1", "20261224-0201", "ship").unwrap();
        let r1_dir = crate::guard::runs::resolve_run(&repo_s, &r1_id, "ship", false).unwrap();
        write_atomic_lf(
            &Path::new(&r1_dir).join("master-plan.md"),
            "# Plan R1\n- version: 1\n\n## Tasks\n\n### T001\n- depends_on: []\n- scope: src/a.rs\n- read_only_deps: [src/dep.txt]\n- acceptance_criteria:\n  - AC1: works\n- verification: echo ok\n",
        )
        .unwrap();
        write_atomic_lf(
            &Path::new(&r1_dir).join("progress.md"),
            &format!("# Progress\n- run_id: {r1_id}\n- run_base_sha: {b0}\n\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n|T001|pending||||||||||||\n"),
        )
        .unwrap();
        let r1_fp = crate::guard::paths::load_live_plan_task_fps(Path::new(&r1_dir), false)
            .unwrap()
            .unwrap()["T001"]
            .clone();
        assert_eq!(
            run_dispatch(&RunDispatchOptions {
                repo_root: &repo_s,
                namespace: "ship",
                run_id: &r1_id,
                action: "record",
                task_id: "T001",
                agent_id: "worker-1",
                plan_version: "1",
                fingerprint: &r1_fp,
                mode: "SEQUENTIAL",
                worker_root: &repo_s,
                base_sha: &b0,
                write_paths: "src/a.rs",
                read_paths: "src/dep.txt",
                stage: "",
                host_confirmed: false,
                outcome: "",
                attempt_id: "",
            })
            .unwrap()
            .1,
            0
        );
        let r1_rec = format!("{r1_dir}/evidence/T001.verify");
        let (vm1, vc1) = verify_run_with_options(
            &repo_s, "echo ok", &r1_rec, "T001", "scoped", "src/a.rs", "", "", "none", None,
        )
        .unwrap();
        assert_eq!(vc1, 0, "{vm1}");
        let r1_txt = fs::read_to_string(&r1_rec).unwrap();
        assert!(
            !r1_txt.contains("reused_read_paths="),
            "fresh R1 receipt must not pre-populate reused_read_paths: {r1_txt}"
        );
        assert_eq!(
            run_dispatch(&RunDispatchOptions {
                repo_root: &repo_s,
                namespace: "ship",
                run_id: &r1_id,
                action: "exit",
                task_id: "T001",
                agent_id: "worker-1",
                plan_version: "",
                fingerprint: "",
                mode: "",
                worker_root: "",
                base_sha: "",
                write_paths: "",
                read_paths: "",
                stage: "",
                host_confirmed: true,
                outcome: "completed",
                attempt_id: "T001#1",
            })
            .unwrap()
            .1,
            0
        );

        // Positive control: unrelated edit to src/other.txt preserves first reuse from fresh R1.
        write_atomic_lf(&repo.join("src/other.txt"), "other=dirty\n").unwrap();
        let r_ok_id =
            crate::guard::runs::new_run(&repo_s, "f02-ok", "20261224-0202", "ship").unwrap();
        let r_ok_dir = crate::guard::runs::resolve_run(&repo_s, &r_ok_id, "ship", false).unwrap();
        let r_ok_rec = format!("{r_ok_dir}/evidence/T001.verify");
        let (m_ok, c_ok) = verify_run_with_options(
            &repo_s, "echo ok", &r_ok_rec, "T001", "scoped", "src/a.rs", "", "", &r1_rec, None,
        )
        .unwrap();
        assert_eq!(c_ok, 0, "{m_ok}");
        assert!(
            m_ok.starts_with("VERIFY_REUSED:"),
            "unrelated edit must preserve valid first reuse: {m_ok}"
        );
        assert_eq!(
            verify_check(&repo_s, &r_ok_rec, "echo ok", "src/a.rs", "", "", false)
                .unwrap()
                .1,
            0
        );
        write_atomic_lf(&repo.join("src/other.txt"), "other=v1\n").unwrap();

        // 1. Uncommitted edit to R1's read_paths (src/dep.txt) while src/a.rs is unchanged:
        //    first reuse R2 --reuse-from R1 MUST decline reuse and run fresh verification.
        write_atomic_lf(&repo.join("src/dep.txt"), "dep=dirty\n").unwrap();
        let r2_wt_id =
            crate::guard::runs::new_run(&repo_s, "f02-wt", "20261224-0203", "ship").unwrap();
        let r2_wt_dir = crate::guard::runs::resolve_run(&repo_s, &r2_wt_id, "ship", false).unwrap();
        let r2_wt_rec = format!("{r2_wt_dir}/evidence/T001.verify");
        let (m_wt, c_wt) = verify_run_with_options(
            &repo_s, "echo ok", &r2_wt_rec, "T001", "scoped", "src/a.rs", "", "", &r1_rec, None,
        )
        .unwrap();
        assert_eq!(c_wt, 0, "{m_wt}");
        assert!(
            !m_wt.starts_with("VERIFY_REUSED:"),
            "F02: dirty source read dep must decline first reuse from fresh R1: {m_wt}"
        );
        let (chk_wt, chk_wt_c) =
            verify_check(&repo_s, &r2_wt_rec, "echo ok", "src/a.rs", "", "", false).unwrap();
        assert_eq!(
            chk_wt_c, 0,
            "fresh fallback receipt after declining stale R1 must pass verify-check: {chk_wt}"
        );

        // 2. Committed edit to R1's read_paths (src/dep.txt) while src/a.rs is unchanged:
        //    first reuse R2 --reuse-from R1 MUST decline reuse and publish a valid fresh receipt.
        git_ok(&repo, &["add", "src/dep.txt"]);
        git_ok(&repo, &["commit", "-m", "edit dep"]);
        let r2_c_id =
            crate::guard::runs::new_run(&repo_s, "f02-commit", "20261224-0204", "ship").unwrap();
        let r2_c_dir = crate::guard::runs::resolve_run(&repo_s, &r2_c_id, "ship", false).unwrap();
        let r2_c_rec = format!("{r2_c_dir}/evidence/T001.verify");
        let (m_c, c_c) = verify_run_with_options(
            &repo_s, "echo ok", &r2_c_rec, "T001", "scoped", "src/a.rs", "", "", &r1_rec, None,
        )
        .unwrap();
        assert_eq!(c_c, 0, "{m_c}");
        assert!(
            !m_c.starts_with("VERIFY_REUSED:"),
            "F02: committed source read dep must decline first reuse from fresh R1: {m_c}"
        );
        let (chk_c, chk_c_code) =
            verify_check(&repo_s, &r2_c_rec, "echo ok", "src/a.rs", "", "", false).unwrap();
        assert_eq!(
            chk_c_code, 0,
            "fresh fallback receipt after committed source read drift must pass verify-check: {chk_c}"
        );

        // 3. Sibling check: `--reuse-from self` on R1 after committed source read drift must also
        //    decline reuse and re-run fresh verification instead of returning VERIFY_REUSED.
        crate::guard::runs::resolve_run(&repo_s, &r1_id, "ship", true).unwrap();
        let (m_self, c_self) = verify_run_with_options(
            &repo_s, "echo ok", &r1_rec, "T001", "scoped", "src/a.rs", "", "", "self", None,
        )
        .unwrap();
        assert_eq!(c_self, 0, "{m_self}");
        assert!(
            !m_self.starts_with("VERIFY_REUSED:"),
            "F02 sibling: stale source read dep must decline --reuse-from self: {m_self}"
        );
    }

    #[test]
    fn ia27_in_place_restamp_avoids_self_referential_provenance() {
        use super::{verify_check, verify_run, verify_run_with_options};
        use crate::fs::write_atomic_lf;
        use crate::guard::runs::{run_dispatch, RunDispatchOptions};
        use crate::guard::test_support::{git_ok, init_test_repo};
        use std::fs;
        use std::path::Path;

        let (repo, _state) = init_test_repo("ia27-restamp");
        fs::create_dir_all(repo.join("src")).unwrap();
        write_atomic_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n").unwrap();
        write_atomic_lf(&repo.join("src/b.rs"), "pub fn b() -> i32 { 1 }\n").unwrap();
        git_ok(&repo, &["add", "."]);
        git_ok(&repo, &["commit", "-m", "init"]);
        let b0 = git_ok(&repo, &["rev-parse", "HEAD"]).trim().to_string();

        let repo_s = repo.as_str();
        let run_id = crate::guard::runs::new_run(&repo_s, "ia27", "20261224-0027", "ship").unwrap();
        let run_dir = crate::guard::runs::resolve_run(&repo_s, &run_id, "ship", false).unwrap();
        let plan_path = Path::new(&run_dir).join("master-plan.md");
        write_atomic_lf(
            &plan_path,
            "# Plan\n- version: 1\n\n## Tasks\n\n### T001\n- depends_on: []\n- scope: src/a.rs\n- acceptance_criteria:\n  - AC1: works\n- verification: echo ok\n\n### T002\n- depends_on: []\n- scope: src/b.rs\n- acceptance_criteria:\n  - AC1: works\n- verification: echo ok\n",
        )
        .unwrap();

        let t1_rec = format!("{run_dir}/evidence/T001.verify");
        let t2_rec = format!("{run_dir}/evidence/T002.verify");
        assert_eq!(
            verify_run(&repo_s, "echo ok", &t1_rec, "T001", "scoped", "src/a.rs", "", "")
                .unwrap()
                .1,
            0
        );
        // Distinct-destination reuse T002 <- T001 so we also test restamping an already-reused receipt.
        let (m2, c2) = verify_run_with_options(
            &repo_s, "echo ok", &t2_rec, "T002", "scoped", "src/a.rs", "", "", &t1_rec, None,
        )
        .unwrap();
        assert_eq!(c2, 0, "{m2}");
        assert!(m2.starts_with("VERIFY_REUSED:"), "{m2}");

        // Bump plan version (changes plan_fingerprint while keeping T001 contract identical),
        // triggering in-place restamp on `--reuse-from self`.
        write_atomic_lf(
            &plan_path,
            "# Plan\n- version: 2\n\n## Tasks\n\n### T001\n- depends_on: []\n- scope: src/a.rs\n- acceptance_criteria:\n  - AC1: works\n- verification: echo ok\n\n### T002\n- depends_on: []\n- scope: src/b.rs\n- acceptance_criteria:\n  - AC1: works\n- verification: echo ok\n",
        )
        .unwrap();

        // 1. In-place restamp of fresh T001.verify must stay verifier_kind=fresh with NO self-referential fields.
        let (rs1, rc1) = verify_run_with_options(
            &repo_s, "echo ok", &t1_rec, "T001", "scoped", "src/a.rs", "", "", "self", None,
        )
        .unwrap();
        assert_eq!(rc1, 0, "{rs1}");
        let t1_after = fs::read_to_string(&t1_rec).unwrap();
        assert!(t1_after.contains("verifier_kind=fresh\n"), "{t1_after}");
        assert!(
            !t1_after.contains("reused_from_receipt="),
            "fresh in-place restamp must not emit self-referential reused_from_receipt:\n{t1_after}"
        );
        assert!(
            !t1_after.contains("origin_receipt="),
            "fresh in-place restamp must not emit self-referential origin_receipt:\n{t1_after}"
        );
        let (_, chk1) =
            verify_check(&repo_s, &t1_rec, "echo ok", "src/a.rs", "", "", false).unwrap();
        assert_eq!(chk1, 0);

        // 2. In-place restamp of already-reused T002.verify must preserve original provenance pointing to T001, not self.
        let (rs2, rc2) = verify_run_with_options(
            &repo_s, "echo ok", &t2_rec, "T002", "scoped", "src/a.rs", "", "", "self", None,
        )
        .unwrap();
        assert_eq!(rc2, 0, "{rs2}");
        let t2_after = fs::read_to_string(&t2_rec).unwrap();
        let t2_kv = super::parse_receipt_kv(&t2_after).unwrap();
        assert_eq!(
            t2_kv.get("verifier_kind").map(String::as_str),
            Some("reused_receipt"),
            "{t2_after}"
        );
        let rfr = t2_kv
            .get("reused_from_receipt")
            .map(String::as_str)
            .unwrap_or("");
        let org = t2_kv
            .get("origin_receipt")
            .map(String::as_str)
            .unwrap_or("");
        assert!(
            rfr.ends_with("/T001.verify") && !rfr.contains("T002.verify"),
            "already-reused in-place restamp must keep reused_from_receipt pointing to T001.verify, got: {rfr:?}\n{t2_after}"
        );
        assert!(
            org.ends_with("/T001.verify") && !org.contains("T002.verify"),
            "already-reused in-place restamp must keep origin_receipt pointing to T001.verify, got: {org:?}\n{t2_after}"
        );

        // 3. Cross-attempt same-path reuse (T001#2 reusing T001#1 at evidence/T001.verify)
        //    must STILL emit verifier_kind=reused_receipt and origin_attempt_id=T001#1.
        write_atomic_lf(
            &Path::new(&run_dir).join("progress.md"),
            &format!("# Progress\n- run_id: {run_id}\n- run_base_sha: {b0}\n\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n|T001|pending||||||||||||\n"),
        )
        .unwrap();
        let t1_fp = crate::guard::paths::load_live_plan_task_fps(Path::new(&run_dir), false)
            .unwrap()
            .unwrap()["T001"]
            .clone();
        assert_eq!(
            run_dispatch(&RunDispatchOptions {
                repo_root: &repo_s,
                namespace: "ship",
                run_id: &run_id,
                action: "record",
                task_id: "T001",
                agent_id: "worker-1",
                plan_version: "2",
                fingerprint: &t1_fp,
                mode: "SEQUENTIAL",
                worker_root: &repo_s,
                base_sha: &b0,
                write_paths: "src/a.rs",
                read_paths: "",
                stage: "",
                host_confirmed: false,
                outcome: "",
                attempt_id: "",
            })
            .unwrap()
            .1,
            0
        );
        assert_eq!(
            verify_run_with_options(
                &repo_s, "echo ok", &t1_rec, "T001", "scoped", "src/a.rs", "", "", "none", None,
            )
            .unwrap()
            .1,
            0
        );
        assert_eq!(
            run_dispatch(&RunDispatchOptions {
                repo_root: &repo_s,
                namespace: "ship",
                run_id: &run_id,
                action: "exit",
                task_id: "T001",
                agent_id: "worker-1",
                plan_version: "",
                fingerprint: "",
                mode: "",
                worker_root: "",
                base_sha: "",
                write_paths: "",
                read_paths: "",
                stage: "",
                host_confirmed: true,
                outcome: "completed",
                attempt_id: "T001#1",
            })
            .unwrap()
            .1,
            0
        );
        assert_eq!(
            run_dispatch(&RunDispatchOptions {
                repo_root: &repo_s,
                namespace: "ship",
                run_id: &run_id,
                action: "record",
                task_id: "T001",
                agent_id: "worker-2",
                plan_version: "2",
                fingerprint: &t1_fp,
                mode: "SEQUENTIAL",
                worker_root: &repo_s,
                base_sha: &b0,
                write_paths: "src/a.rs",
                read_paths: "",
                stage: "",
                host_confirmed: false,
                outcome: "",
                attempt_id: "",
            })
            .unwrap()
            .1,
            0
        );
        let (rs3, rc3) = verify_run_with_options(
            &repo_s, "echo ok", &t1_rec, "T001", "scoped", "src/a.rs", "", "", "self", None,
        )
        .unwrap();
        assert_eq!(rc3, 0, "{rs3}");
        assert!(rs3.starts_with("VERIFY_REUSED:"), "{rs3}");
        let t1_cross = fs::read_to_string(&t1_rec).unwrap();
        assert!(
            t1_cross.contains("verifier_kind=reused_receipt\n"),
            "{t1_cross}"
        );
        assert!(
            t1_cross.contains("attempt_id=T001#2\n")
                && t1_cross.contains("origin_attempt_id=T001#1\n"),
            "cross-attempt same-path reuse must bind attempt_id=T001#2 and origin_attempt_id=T001#1:\n{t1_cross}"
        );
    }

    #[test]
    fn v2911_r03_zero_test_detection_matrix() {
        use super::{
            check_zero_test_execution, is_dependency_or_config_manifest,
            observe_test_execution_line, TestExecutionSummary,
        };
        // A. Valid filter, executed > 0 -> PASS (None)
        let mut s_ok = TestExecutionSummary::default();
        observe_test_execution_line(
            &mut s_ok,
            "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 12 filtered out; finished in 0.05s",
        );
        assert_eq!(
            check_zero_test_execution("cargo test --offline --locked --lib v2911_", &s_ok),
            None
        );

        // B. Invalid filter, executed = 0, RC 0 -> UNPROVEN(zero_tests_executed)
        let mut s_zero = TestExecutionSummary::default();
        observe_test_execution_line(
            &mut s_zero,
            "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 45 filtered out; finished in 0.00s",
        );
        assert_eq!(
            check_zero_test_execution(
                "cargo test --offline --locked --test guard_security_and_behavior v2911_w9_",
                &s_zero
            ),
            Some("zero_tests_executed")
        );

        // D. All selected tests ignored -> UNPROVEN(all_tests_ignored)
        let mut s_ign = TestExecutionSummary::default();
        observe_test_execution_line(
            &mut s_ign,
            "\x1b[32mtest result: ok.\x1b[0m 0 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.00s",
        );
        assert_eq!(
            check_zero_test_execution("cargo test --test foo ignored_only", &s_ign),
            Some("all_tests_ignored")
        );

        // G. Test listing (-- --list) or --no-run emits 0 summary lines -> UNPROVEN(no_test_results_observed)
        let s_empty = TestExecutionSummary::default();
        assert_eq!(
            check_zero_test_execution("cargo test --offline --locked --lib -- --list", &s_empty),
            Some("no_test_results_observed")
        );
        assert_eq!(
            check_zero_test_execution("cargo +1.75.0 test --no-run", &s_empty),
            Some("no_test_results_observed")
        );

        // J. Valid non-test commands must NOT be rejected
        for non_test in [
            "cargo fmt --all -- --check",
            "cargo clippy --offline --locked --all-targets -- -D warnings",
            "git diff --check",
            "b3 context measure --strict",
            "b3 guard plan-check --plan-path research/validation/v2-9-11-master-plan.md",
            "echo \"cargo test\"",
        ] {
            assert_eq!(
                check_zero_test_execution(non_test, &s_empty),
                None,
                "non-test command falsely rejected: {non_test}"
            );
        }

        // K/L. Multi-binary Cargo execution: 0-test main.rs + >0 lib/integration -> PASS (None)
        let mut s_multi = TestExecutionSummary::default();
        observe_test_execution_line(
            &mut s_multi,
            "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s",
        );
        observe_test_execution_line(
            &mut s_multi,
            "test result: ok. 263 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.20s",
        );
        assert_eq!(
            check_zero_test_execution("cargo test --offline --locked", &s_multi),
            None
        );

        // M. Vitest zero-test pass (--passWithNoTests) -> UNPROVEN(zero_tests_executed)
        let mut s_vitest = TestExecutionSummary::default();
        observe_test_execution_line(&mut s_vitest, "No test files found, exiting with code 0");
        assert_eq!(
            check_zero_test_execution("npx vitest run --passWithNoTests nonexistent", &s_vitest),
            Some("zero_tests_executed")
        );

        // N. Node --test zero-test / all-skipped (both TAP `#` and spec `ℹ`) -> UNPROVEN
        let mut s_node_zero = TestExecutionSummary::default();
        observe_test_execution_line(&mut s_node_zero, "ℹ tests 0");
        observe_test_execution_line(&mut s_node_zero, "ℹ pass 0");
        assert_eq!(
            check_zero_test_execution("node --test empty.test.mjs", &s_node_zero),
            Some("zero_tests_executed")
        );
        let mut s_node_skip = TestExecutionSummary::default();
        observe_test_execution_line(&mut s_node_skip, "# tests 2");
        observe_test_execution_line(&mut s_node_skip, "# pass 0");
        observe_test_execution_line(&mut s_node_skip, "# skipped 2");
        assert_eq!(
            check_zero_test_execution("node --test skipped.test.mjs", &s_node_skip),
            Some("all_tests_ignored")
        );

        // Compound & shell-wrapper bypass controls (R03-2)
        assert_eq!(
            check_zero_test_execution("node --test a.test.mjs && cargo test -- --list", &s_empty),
            Some("no_test_results_observed")
        );
        assert_eq!(
            check_zero_test_execution("{ cargo test --no-run; }", &s_empty),
            Some("no_test_results_observed")
        );
        assert_eq!(
            check_zero_test_execution("env -- cargo test --no-run", &s_empty),
            Some("no_test_results_observed")
        );
        assert_eq!(
            check_zero_test_execution("sh -c \"cargo test --no-run\"", &s_empty),
            Some("no_test_results_observed")
        );
        // Passing cargo test printing "No tests found" in test log must NOT false-trigger
        let mut s_pass_msg = s_ok;
        observe_test_execution_line(&mut s_pass_msg, "No tests found");
        assert_eq!(
            check_zero_test_execution("cargo test --offline --locked --lib v2911_", &s_pass_msg),
            None
        );

        // R05 manifest escalation: JS/TS test configs escalate to full
        for cfg_path in [
            "vitest.config.ts",
            "jest.config.js",
            "vite.config.mts",
            "playwright.config.ts",
            "babel.config.cjs",
            "turbo.json",
            "bun.lock",
        ] {
            assert!(
                is_dependency_or_config_manifest(cfg_path),
                "expected manifest escalation for {cfg_path}"
            );
        }
    }

    #[test]
    fn v2911_r08_multi_command_and_jest_matrix() {
        use super::{check_zero_test_execution, observe_test_execution_line, TestExecutionSummary};
        let feed = |lines: &[&str]| {
            let mut s = TestExecutionSummary::default();
            for line in lines {
                observe_test_execution_line(&mut s, line);
            }
            s
        };

        // Case A: Single Cargo invocation, 2 binaries ([0, 10]) -> PASS.
        let s_a = feed(&[
            "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s",
            "test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s",
            "    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.12s",
            "     Running unittests src/main.rs (target/debug/deps/demo)",
            "     Running unittests src/lib.rs (target/debug/deps/demo)",
        ]);
        assert_eq!(
            check_zero_test_execution("cargo test --offline", &s_a),
            None
        );

        // Case B & C: Two Cargo invocations where one matches 0 (with & without stderr groups) -> UNPROVEN.
        let s_b = feed(&[
            "test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s",
            "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out; finished in 0.00s",
            "    Finished `test` profile target(s) in 0.10s",
            "     Running unittests src/lib.rs (target/debug/deps/demo)",
            "    Finished `test` profile target(s) in 0.02s",
            "     Running tests/empty.rs (target/debug/deps/empty)",
        ]);
        assert_eq!(
            check_zero_test_execution("cargo test --lib real && cargo test --test empty", &s_b),
            Some("zero_tests_executed")
        );
        let s_c = feed(&[
            "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out; finished in 0.00s",
            "test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s",
        ]);
        assert_eq!(
            check_zero_test_execution(
                "cargo test -q --test empty && cargo test -q --lib real",
                &s_c
            ),
            Some("zero_tests_executed")
        );
        let s_b_ign = feed(&[
            "test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s",
            "test result: ok. 0 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 0.00s",
        ]);
        assert_eq!(
            check_zero_test_execution("cargo test --lib real && cargo test --test ign", &s_b_ign),
            Some("all_tests_ignored")
        );

        // Case D: Two Cargo invocations both passing (quiet [10, 5] AND multi-binary [0, 10] + [5] with stderr groups).
        let s_d1 = feed(&[
            "test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s",
            "test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s",
        ]);
        assert_eq!(
            check_zero_test_execution("cargo test -q --lib a && cargo test -q --test b", &s_d1),
            None
        );
        let s_d2 = feed(&[
            "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s",
            "test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s",
            "test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s",
            "    Finished `dev` profile target(s) in 0.05s",
            "    Finished `test` profile target(s) in 0.10s",
            "     Running unittests src/main.rs (target/debug/deps/a)",
            "     Running unittests src/lib.rs (target/debug/deps/a)",
            "    Finished `test` profile target(s) in 0.04s",
            "     Running unittests src/lib.rs (target/debug/deps/b)",
        ]);
        assert_eq!(
            check_zero_test_execution("cargo clippy && cargo test -p a && cargo test -p b", &s_d2),
            None
        );
        // Same [0, 10, 5] under `-q` (no stderr groups) is ambiguous -> fail closed.
        let s_d2_q = feed(&[
            "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s",
            "test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s",
            "test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s",
        ]);
        assert_eq!(
            check_zero_test_execution("cargo test -q -p a && cargo test -q -p b", &s_d2_q),
            Some("zero_tests_executed")
        );

        // Case F: Multiple Vitest invocations + path-token safety (`tests/jest` does not trigger Jest).
        let s_f_bad = feed(&[
            "Tests  2 passed (2)",
            "No test files found, exiting with code 0",
        ]);
        assert_eq!(
            check_zero_test_execution(
                "npx vitest run a.test.ts && npx vitest run --passWithNoTests empty.test.ts",
                &s_f_bad
            ),
            Some("zero_tests_executed")
        );
        let s_f_skip = feed(&["Tests  2 passed (2)", "Tests  2 skipped (2)"]);
        assert_eq!(
            check_zero_test_execution(
                "npx vitest run a.test.ts && npx vitest run skipped.test.ts",
                &s_f_skip
            ),
            Some("all_tests_ignored")
        );
        let s_f_json = feed(&[
            "{\"numPassedTests\":2,\"numTotalTests\":2}",
            "{\"numPassedTests\":0,\"numTotalTests\":0}",
        ]);
        assert_eq!(
            check_zero_test_execution(
                "npx vitest run --reporter=json a.test.ts && npx vitest run --reporter=json empty.test.ts",
                &s_f_json
            ),
            Some("zero_tests_executed")
        );
        let s_f_ok = feed(&["Tests  2 passed (2)", "Tests  3 passed (3)"]);
        assert_eq!(
            check_zero_test_execution(
                "npx vitest run a.test.ts && npx vitest run b.test.ts",
                &s_f_ok
            ),
            None
        );
        let s_f_jest_path = feed(&["Tests  2 passed (2)"]);
        assert_eq!(
            check_zero_test_execution("npx vitest run tests/jest/helper.test.ts", &s_f_jest_path),
            None
        );

        // Case G: Node --test multi-invocation (spec & TAP).
        let s_g_bad = feed(&["ℹ tests 2", "ℹ pass 2", "ℹ tests 0", "ℹ pass 0"]);
        assert_eq!(
            check_zero_test_execution(
                "node --test a.test.mjs && node --test empty.test.mjs",
                &s_g_bad
            ),
            Some("zero_tests_executed")
        );
        let s_g_rev = feed(&["# tests 0", "# pass 0", "# tests 2", "# pass 2"]);
        assert_eq!(
            check_zero_test_execution(
                "node --test empty.test.mjs && node --test a.test.mjs",
                &s_g_rev
            ),
            Some("zero_tests_executed")
        );
        let s_g_skip = feed(&[
            "# tests 2",
            "# pass 2",
            "# tests 2",
            "# pass 0",
            "# skipped 2",
        ]);
        assert_eq!(
            check_zero_test_execution(
                "node --test a.test.mjs && node --test skipped.test.mjs",
                &s_g_skip
            ),
            Some("all_tests_ignored")
        );
        let s_g_ok = feed(&["ℹ tests 2", "ℹ pass 2", "ℹ tests 1", "ℹ pass 1"]);
        assert_eq!(
            check_zero_test_execution("node --test a.test.mjs && node --test b.test.mjs", &s_g_ok),
            None
        );

        // Case H: Mixed runners.
        let s_h_ok = feed(&[
            "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s",
            "ℹ tests 2",
            "ℹ pass 2",
        ]);
        assert_eq!(
            check_zero_test_execution("cargo test real && node --test a.test.mjs", &s_h_ok),
            None
        );
        let s_h_bad_vitest = feed(&[
            "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s",
            "No test files found, exiting with code 0",
        ]);
        assert_eq!(
            check_zero_test_execution(
                "cargo test real && npx vitest run --passWithNoTests empty",
                &s_h_bad_vitest
            ),
            Some("zero_tests_executed")
        );
        let s_h_bad_jest = feed(&[
            "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s",
            "No tests found, exiting with code 0",
        ]);
        assert_eq!(
            check_zero_test_execution(
                "cargo test real && npx jest --passWithNoTests empty",
                &s_h_bad_jest
            ),
            Some("zero_tests_executed")
        );

        // Case I: Non-test command combined with test command -> PASS.
        let s_i = feed(&[
            "test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s",
        ]);
        assert_eq!(
            check_zero_test_execution("cargo fmt --all -- --check && cargo test real", &s_i),
            None
        );

        // Case J: Discovery/compile-only command combined with real execution -> UNPROVEN.
        assert_eq!(
            check_zero_test_execution("cargo test -- --list && cargo test real", &s_d1),
            Some("no_test_results_observed")
        );
        assert_eq!(
            check_zero_test_execution("cargo test --no-run && cargo test real", &s_d1),
            Some("no_test_results_observed")
        );
        assert_eq!(
            check_zero_test_execution("sh -c \"cargo test -- --list && cargo test real\"", &s_d1),
            Some("no_test_results_observed")
        );
        assert_eq!(
            check_zero_test_execution(
                "npx vitest list && npx vitest run a.test.ts",
                &s_f_jest_path
            ),
            Some("no_test_results_observed")
        );

        // §6.3 Jest matrix (direct, wrappers, CLI, JSON, zero, all-skipped, discovery, multi).
        let s_j_ok = feed(&["Tests:       2 passed, 2 total"]);
        for cmd in [
            "jest a.test.ts",
            "npx jest a.test.ts",
            "pnpm exec jest a.test.ts",
            "yarn jest a.test.ts",
            "bunx jest a.test.ts",
        ] {
            assert_eq!(check_zero_test_execution(cmd, &s_j_ok), None, "{cmd}");
        }
        let s_j_json_ok = feed(&["{\"numPassedTests\":2,\"numTotalTests\":2}"]);
        assert_eq!(
            check_zero_test_execution("npx jest --json a.test.ts", &s_j_json_ok),
            None
        );
        let s_j_zero = feed(&["No tests found, exiting with code 0"]);
        assert_eq!(
            check_zero_test_execution("npx jest --passWithNoTests empty", &s_j_zero),
            Some("zero_tests_executed")
        );
        let s_j_zero_cli = feed(&["Tests:       0 total"]);
        assert_eq!(
            check_zero_test_execution("npx jest empty", &s_j_zero_cli),
            Some("zero_tests_executed")
        );
        let s_j_skip = feed(&["Tests:       2 skipped, 2 total"]);
        assert_eq!(
            check_zero_test_execution("npx jest skipped.test.ts", &s_j_skip),
            Some("all_tests_ignored")
        );
        let s_j_json_skip =
            feed(&["{\"numPassedTests\":0,\"numPendingTests\":2,\"numTotalTests\":2}"]);
        assert_eq!(
            check_zero_test_execution("npx jest --json skipped.test.ts", &s_j_json_skip),
            Some("all_tests_ignored")
        );
        assert_eq!(
            check_zero_test_execution("npx jest --listTests && npx jest a.test.ts", &s_j_ok),
            Some("no_test_results_observed")
        );
        let s_j_multi_bad = feed(&[
            "Tests:       2 passed, 2 total",
            "No tests found, exiting with code 0",
        ]);
        assert_eq!(
            check_zero_test_execution(
                "npx jest a.test.ts && npx jest --passWithNoTests empty",
                &s_j_multi_bad
            ),
            Some("zero_tests_executed")
        );
        let s_j_multi_ok = feed(&[
            "Tests:       2 passed, 2 total",
            "Tests:       1 passed, 1 total",
        ]);
        assert_eq!(
            check_zero_test_execution("npx jest a.test.ts && npx jest b.test.ts", &s_j_multi_ok),
            None
        );

        // F-R08-1: POSIX shell keywords (`if`/`then`/`else`/`do`/`!`/`time`) MUST NOT hide commands.
        assert_eq!(
            check_zero_test_execution("if true; then cargo test -- --list; fi", &s_d1),
            Some("no_test_results_observed")
        );
        assert_eq!(
            check_zero_test_execution(
                "if false; then cargo test --lib real && cargo test --test empty; fi",
                &s_b
            ),
            Some("zero_tests_executed")
        );
        assert_eq!(
            check_zero_test_execution("time -p cargo test -- --list", &s_d1),
            Some("no_test_results_observed")
        );

        // SEC-R08-2: Combined Unix shell flags (`-ec`, `-xc`, `-elc`) and depth > 2 fail closed.
        assert_eq!(
            check_zero_test_execution(
                "bash -ec \"cargo test --lib real && cargo test --test empty\"",
                &s_b
            ),
            Some("zero_tests_executed")
        );
        assert_eq!(
            check_zero_test_execution("sh -xc \"cargo test -- --list\"", &s_d1),
            Some("no_test_results_observed")
        );
        assert_eq!(
            check_zero_test_execution("sh -c \"sh -c 'sh -c \\\"cargo test real\\\"'\"", &s_i),
            Some("no_test_results_observed")
        );

        // SEC-R08-3: `npm <flag> exec`, `npx -c`, and `@version` package runners detected.
        assert_eq!(
            check_zero_test_execution("npm -s --prefix web exec jest --passWithNoTests", &s_j_zero),
            Some("zero_tests_executed")
        );
        assert_eq!(
            check_zero_test_execution(
                "npx -c \"jest a.test.ts && jest --passWithNoTests empty\"",
                &s_j_multi_bad
            ),
            Some("zero_tests_executed")
        );
        assert_eq!(
            check_zero_test_execution("npx vitest@3.0.0 run --passWithNoTests empty", &s_f_bad),
            Some("zero_tests_executed")
        );
        assert_eq!(
            check_zero_test_execution("npx jest@29.7.0 --passWithNoTests empty", &s_j_zero),
            Some("zero_tests_executed")
        );

        // SEC-R08-4 & F-R08-2: Jest `--json` CLI+JSON double-counting and cross-runner JSON theft blocked.
        let s_j_cli_and_json = feed(&[
            "Tests:       2 passed, 2 total",
            "{\"numPassedTests\":2,\"numTotalTests\":2}",
        ]);
        assert_eq!(
            check_zero_test_execution("npx jest --json a.test.ts", &s_j_cli_and_json),
            None
        );
        let s_j_only_changed = feed(&[
            "Tests:       2 passed, 2 total",
            "{\"numPassedTests\":2,\"numTotalTests\":2}",
            "No tests found related to files changed since last commit.",
        ]);
        assert_eq!(
            check_zero_test_execution(
                "npx jest --json a.test.ts && npx jest --onlyChanged",
                &s_j_only_changed
            ),
            Some("zero_tests_executed")
        );
        assert_eq!(
            check_zero_test_execution(
                "npx jest --json a.test.ts && npx jest silent.test.ts",
                &s_j_cli_and_json
            ),
            Some("no_test_results_observed")
        );
        let s_v_cli_and_json = feed(&[
            "Tests  2 passed (2)",
            "{\"numPassedTests\":2,\"numTotalTests\":2}",
        ]);
        assert_eq!(
            check_zero_test_execution(
                "npx vitest run --reporter=json a.test.ts && npx jest empty",
                &s_v_cli_and_json
            ),
            Some("no_test_results_observed")
        );

        // SEC-R08-1: Flattened multiline pre-R08 receipt command requires R08 policy even without expected_cmd.
        let raw_multi = "cargo test a\ncargo test empty";
        let flat_multi = super::normalize_single_line_ws(raw_multi);
        let multi_sha = super::command_sha256(raw_multi);
        assert!(super::receipt_command_requires_r08_policy(
            &flat_multi,
            Some(&multi_sha),
            ""
        ));
        let single_ok = "cargo test --offline --locked";
        let single_sha = super::command_sha256(single_ok);
        assert!(!super::receipt_command_requires_r08_policy(
            single_ok,
            Some(&single_sha),
            ""
        ));
    }
}
