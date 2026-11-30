use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::config::{
    resolve_effective_state_config, resolve_effective_state_from_config, StateConfig, StateLocation,
};
use crate::error::{fail, B3Error};
use crate::fs::{
    expand_windows_long_existing_prefix, find_reparse_in_path_hierarchy, get_repo_relative_path,
    has_control_chars, has_reparse_in_path_steps, is_reparse_or_symlink,
    is_reparse_or_symlink_meta, norm_cmp_path, normalize_repo_root, read_small_nonlink_file,
    remove_dir_tree_safely, resolve_safe_repo_write_path, sha256_bytes_hex, sort_ordinal,
    strip_windows_verbatim_prefix, test_contained_repo_path, test_secret_path, write_atomic_lf,
};
use crate::git::{
    find_git_top_level_pure_fs, is_hex40, merge_base_is_ancestor,
    resolve_verified_git_common_dir_pure_fs, run_git,
};
use crate::json::{parse_json, JsonValue};
use crate::pr::state::get_hostname;
use crate::process::{probe_pid_liveness, PidLiveness};

static LOCK_SEQ: AtomicU64 = AtomicU64::new(0);

/// Purpose separating cryptographic proof paths (receipts, ledgers, manifests)
/// from general run-owned agent/log artifacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactPurpose {
    Proof,
    RunArtifact,
}

/// Ownership classification of a relative path inside a repository's shared state directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatePathClass {
    /// Managed exclusively by native `b3` commands (`repo.json`, `current/*`, `meta.json`, root files).
    NativeOwned,
    /// Verification or evidence manifest path (`<ns>/runs/<run_id>/evidence/...`, `*.verify`, `review-ledger*.md`, `sources.manifest`).
    Evidence,
    /// Worktree-owned agent artifact inside `<ns>/runs/<run_id>/...` (excluding protected proof/native files).
    AgentRunFile { namespace: String, run_id: String },
}

fn is_protected_run_proof_file(leaf: &str) -> bool {
    let lower = leaf.to_ascii_lowercase();
    lower.ends_with(".verify")
        || (lower.starts_with("review-ledger") && lower.ends_with(".md"))
        || lower == "sources.manifest"
}

fn is_protected_repo_meta_rel(segs: &[&str]) -> bool {
    if segs.len() == 2
        && (segs[1].eq_ignore_ascii_case("policy.toml")
            || segs[1].eq_ignore_ascii_case("config.toml")
            || segs[1].eq_ignore_ascii_case("home"))
    {
        return true;
    }
    if segs.len() >= 3
        && (segs[1].eq_ignore_ascii_case("ship") || segs[1].eq_ignore_ascii_case("research-ship"))
    {
        if segs.len() == 3 && segs[2].eq_ignore_ascii_case("CURRENT") {
            return true;
        }
        if segs.len() == 5
            && segs[2].eq_ignore_ascii_case("runs")
            && segs[4].eq_ignore_ascii_case("meta.json")
        {
            return true;
        }
    }
    false
}

/// Returns `true` when an in-repo relative path targets any canonical proof location
/// or protected `.b3/` native metadata (`policy.toml`, `config.toml`, `home`, `CURRENT`, `meta.json`).
pub(crate) fn is_protected_repo_write_path(rel_slash: &str) -> bool {
    if is_canonical_repo_proof_rel(rel_slash) {
        return true;
    }
    let segs: Vec<&str> = rel_slash.split('/').filter(|s| !s.is_empty()).collect();
    segs.first().is_some_and(|s| s.eq_ignore_ascii_case(".b3")) && is_protected_repo_meta_rel(&segs)
}

/// Enforces canonical protected proof locations when operating on in-repo `.b3/` paths.
pub(crate) fn is_canonical_repo_proof_rel(rel_slash: &str) -> bool {
    let segs: Vec<&str> = rel_slash.split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() < 2 || !segs[0].eq_ignore_ascii_case(".b3") {
        return false;
    }
    if is_protected_repo_meta_rel(&segs) {
        return false;
    }
    if segs[1].eq_ignore_ascii_case("ship") || segs[1].eq_ignore_ascii_case("research-ship") {
        if segs.len() == 3 {
            let lower = segs[2].to_ascii_lowercase();
            return !segs[2].eq_ignore_ascii_case("CURRENT")
                && (lower.ends_with(".verify")
                    || lower.ends_with(".md")
                    || lower.ends_with(".manifest")
                    || lower.ends_with(".json"));
        }
        if segs.len() >= 4
            && (segs[2].eq_ignore_ascii_case("verify") || segs[2].eq_ignore_ascii_case("evidence"))
        {
            return true;
        }
        if segs.len() >= 4 && segs[2].eq_ignore_ascii_case("review-loop") {
            let leaf = segs[segs.len() - 1];
            let leaf_proof = is_protected_run_proof_file(leaf)
                || leaf.eq_ignore_ascii_case("ledger.md")
                || leaf.to_ascii_lowercase().ends_with("-ledger.md")
                || leaf.eq_ignore_ascii_case("evidence.manifest");
            return (segs.len() == 4 && leaf_proof)
                || (segs.len() >= 5
                    && !segs[3].is_empty()
                    && ((segs.len() >= 6 && segs[4].eq_ignore_ascii_case("evidence"))
                        || (segs.len() == 5 && leaf_proof)));
        }
        if segs.len() >= 5 && segs[2].eq_ignore_ascii_case("runs") && !segs[3].is_empty() {
            return segs[4].eq_ignore_ascii_case("evidence")
                || (segs.len() == 5
                    && (is_protected_run_proof_file(segs[4])
                        || segs[4].eq_ignore_ascii_case("ledger.md")
                        || segs[4].eq_ignore_ascii_case("evidence.manifest")));
        }
        return false;
    }
    segs.len() == 2
        && (is_protected_run_proof_file(segs[1]) || segs[1].eq_ignore_ascii_case("verify.json"))
}

/// Classifies a normalized forward-slash path relative to `<state_root>`.
pub fn classify_state_rel_path(rel_slash: &str) -> StatePathClass {
    let segs: Vec<&str> = rel_slash.split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() >= 4
        && (segs[0].eq_ignore_ascii_case("ship") || segs[0].eq_ignore_ascii_case("research-ship"))
        && segs[1].eq_ignore_ascii_case("runs")
        && valid_run_id(segs[2])
    {
        if segs[3].eq_ignore_ascii_case("evidence")
            || (segs.len() == 4 && is_protected_run_proof_file(segs[3]))
        {
            return StatePathClass::Evidence;
        }
        if segs[3].eq_ignore_ascii_case("meta.json") && segs.len() == 4 {
            return StatePathClass::NativeOwned;
        }
        return StatePathClass::AgentRunFile {
            namespace: segs[0].to_ascii_lowercase(),
            run_id: segs[2].to_string(),
        };
    }
    StatePathClass::NativeOwned
}

fn canonical_key_string(path: &Path) -> String {
    let resolved =
        fs::canonicalize(path).unwrap_or_else(|_| expand_windows_long_existing_prefix(path));
    let s = strip_windows_verbatim_prefix(&resolved.to_string_lossy());
    if cfg!(windows) {
        s.to_ascii_lowercase()
    } else {
        s
    }
}

pub(crate) fn canonical_repo_root(repo_root: &Path) -> PathBuf {
    find_git_top_level_pure_fs(repo_root).unwrap_or_else(|| repo_root.to_path_buf())
}

fn resolve_repo_name_and_common_key(
    repo_root: &Path,
) -> Result<(String, Option<String>, String), B3Error> {
    let wt_root = canonical_repo_root(repo_root);
    let dot_git_exists = fs::symlink_metadata(wt_root.join(".git")).is_ok();
    if let Some(common_dir) = resolve_verified_git_common_dir_pure_fs(&wt_root) {
        let common_disp = strip_windows_verbatim_prefix(
            &fs::canonicalize(&common_dir)
                .unwrap_or_else(|_| expand_windows_long_existing_prefix(&common_dir))
                .to_string_lossy(),
        );
        let common_norm = if cfg!(windows) {
            common_disp.to_ascii_lowercase()
        } else {
            common_disp.clone()
        };
        let raw_name = if common_dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(".git"))
        {
            common_dir
                .parent()
                .unwrap_or(&wt_root)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("repo")
        } else {
            let leaf = common_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("repo");
            leaf.strip_suffix(".git")
                .or_else(|| leaf.strip_suffix(".GIT"))
                .filter(|s| !s.is_empty())
                .unwrap_or(leaf)
        };
        let clean = sanitized_slug(raw_name);
        let repo_name = if clean.is_empty() {
            "repo".to_string()
        } else {
            clean
        };
        return Ok((repo_name, Some(common_disp), common_norm));
    }

    if dot_git_exists {
        return Err(fail(
            "STATE_UNSAFE: invalid or unverified git repository/worktree identity",
            1,
        ));
    }

    let key = canonical_key_string(&wt_root);
    let raw_name = wt_root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("repo");
    let clean = sanitized_slug(raw_name);
    let repo_name = if clean.is_empty() {
        "repo".to_string()
    } else {
        clean
    };
    Ok((repo_name, None, key))
}

fn state_root_from_location(
    repo_root: &Path,
    loc: StateLocation,
    base_state_dir: PathBuf,
) -> Result<Option<PathBuf>, B3Error> {
    if loc == StateLocation::Repo {
        return Ok(None);
    }

    if has_reparse_in_path_steps(&base_state_dir, &base_state_dir) {
        return Err(fail(
            format!(
                "STATE_UNSAFE: base state directory has symlink/reparse point: {}",
                base_state_dir.display()
            ),
            1,
        ));
    }

    let (repo_name, common_disp, key_input) = resolve_repo_name_and_common_key(repo_root)?;
    let digest = sha256_bytes_hex(key_input.as_bytes());
    let repo_key = format!("{repo_name}-{}", &digest[..16]);
    let state_root = base_state_dir.join(&repo_key);
    if is_reparse_or_symlink(&state_root) {
        return Err(fail(
            format!(
                "STATE_UNSAFE: repo state directory is a symlink/reparse point: {}",
                state_root.display()
            ),
            1,
        ));
    }
    let repo_json = state_root.join("repo.json");
    match fs::symlink_metadata(&repo_json) {
        Ok(meta) => {
            if !meta.is_file() || is_reparse_or_symlink_meta(&meta) || meta.len() > 4096 {
                return Err(fail(
                    format!(
                        "STATE_UNSAFE: invalid or symlinked repo.json ({})",
                        repo_json.display()
                    ),
                    1,
                ));
            }
            let Some(raw_json) = read_small_nonlink_file(&repo_json) else {
                return Err(fail(
                    format!(
                        "STATE_UNSAFE: unreadable repo.json ({})",
                        repo_json.display()
                    ),
                    1,
                ));
            };
            let JsonValue::Object(entries) = parse_json(&raw_json).map_err(|_| {
                fail(
                    format!(
                        "STATE_UNSAFE: malformed repo.json ({})",
                        repo_json.display()
                    ),
                    1,
                )
            })?
            else {
                return Err(fail(
                    format!(
                        "STATE_UNSAFE: malformed repo.json ({})",
                        repo_json.display()
                    ),
                    1,
                ));
            };
            let rec_name = entries
                .iter()
                .find(|(k, _)| k == "repoName")
                .and_then(|(_, v)| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let Some(r_name) = rec_name else {
                return Err(fail(
                    format!(
                        "STATE_UNSAFE: incomplete repo.json missing repoName ({})",
                        repo_json.display()
                    ),
                    1,
                ));
            };
            let Some((_, gcd_val)) = entries.iter().find(|(k, _)| k == "gitCommonDir") else {
                return Err(fail(
                    format!(
                        "STATE_UNSAFE: incomplete repo.json missing gitCommonDir ({})",
                        repo_json.display()
                    ),
                    1,
                ));
            };
            match (common_disp.as_deref(), gcd_val) {
                (Some(expected_common), JsonValue::String(recorded_common))
                    if !recorded_common.trim().is_empty() =>
                {
                    if norm_cmp_path(Path::new(recorded_common))
                        != norm_cmp_path(Path::new(expected_common))
                    {
                        return Err(fail(
                            format!(
                                "STATE_UNSAFE: repo state directory belongs to another repository ({})",
                                state_root.display()
                            ),
                            1,
                        ));
                    }
                }
                (None, JsonValue::Null) => {
                    if r_name != repo_name {
                        return Err(fail(
                            format!(
                                "STATE_UNSAFE: repo.json repoName mismatch ({})",
                                repo_json.display()
                            ),
                            1,
                        ));
                    }
                }
                _ => {
                    return Err(fail(
                        format!(
                            "STATE_UNSAFE: mismatched repo.json gitCommonDir ({})",
                            repo_json.display()
                        ),
                        1,
                    ));
                }
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => match fs::read_dir(&state_root) {
            Ok(mut entries) => {
                if entries.next().is_some() {
                    return Err(fail(
                        format!(
                            "STATE_UNSAFE: existing state directory missing repo.json ({})",
                            repo_json.display()
                        ),
                        1,
                    ));
                }
            }
            Err(de) if de.kind() == ErrorKind::NotFound => {}
            Err(de) => {
                return Err(fail(
                    format!(
                        "STATE_UNSAFE: cannot inspect repo state directory ({}): {de}",
                        state_root.display()
                    ),
                    1,
                ));
            }
        },
        Err(e) => {
            return Err(fail(
                format!(
                    "STATE_UNSAFE: cannot inspect repo.json ({}): {e}",
                    repo_json.display()
                ),
                1,
            ));
        }
    }
    Ok(Some(state_root))
}

/// Resolves the shared per-repo directory under `~/.b3/state/<repo-key>` when
/// `[state].location == "home"`; returns `Ok(None)` in `"repo"` mode (0 Git subprocesses).
pub fn resolve_repo_state_root(repo_root: &Path) -> Result<Option<PathBuf>, B3Error> {
    let wt_root = canonical_repo_root(repo_root);
    let (loc, base_state_dir) = resolve_effective_state_config(Some(&wt_root))?;
    state_root_from_location(&wt_root, loc, base_state_dir)
}

/// Resolves the shared repo state root from an already-parsed `StateConfig` (0 extra TOML reads,
/// 0 Git subprocesses, suitable for Tier-0 hot-path hooks).
pub fn resolve_repo_state_root_with_config(
    repo_root: &Path,
    state_cfg: &StateConfig,
) -> Result<Option<PathBuf>, B3Error> {
    let wt_root = canonical_repo_root(repo_root);
    let (loc, base_state_dir) = resolve_effective_state_from_config(state_cfg)?;
    state_root_from_location(&wt_root, loc, base_state_dir)
}

/// Resolves the shared `[state].dir` base directory (0 extra TOML reads, 0 Git subprocesses)
/// so hooks can detect nested `state.dir` writes targeting sibling repo keys.
pub(crate) fn resolve_base_state_dir_with_config(
    state_cfg: &StateConfig,
) -> Result<Option<PathBuf>, B3Error> {
    let (loc, base_state_dir) = resolve_effective_state_from_config(state_cfg)?;
    if loc == StateLocation::Repo {
        Ok(None)
    } else {
        Ok(Some(base_state_dir))
    }
}

/// Resolves and validates an artifact path against both the canonical repository root and any
/// configured `[state]` root according to `purpose`, normalizing relative, leading `./`,
/// and absolute paths through one security contract.
pub fn resolve_artifact_path(
    repo_root: &Path,
    path_arg: &str,
    purpose: ArtifactPurpose,
) -> Option<(PathBuf, String)> {
    if path_arg.is_empty() || has_control_chars(path_arg) || path_arg.ends_with(' ') {
        return None;
    }
    let trimmed = path_arg.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('~')
        || trimmed.contains('[')
        || trimmed.contains('*')
        || trimmed.contains('?')
    {
        return None;
    }

    let wt_root = canonical_repo_root(repo_root);
    let wt_eff = expand_windows_long_existing_prefix(&wt_root);
    let Ok(state_root) = resolve_repo_state_root(&wt_root) else {
        return None;
    };

    let is_abs_or_colon = Path::new(trimmed).is_absolute() || trimmed.contains(':');
    let full = if is_abs_or_colon {
        state_root
            .as_ref()
            .and_then(|sr| resolve_safe_repo_write_path(sr, trimmed).map(|(f, _)| f))
            .or_else(|| resolve_safe_repo_write_path(&wt_eff, trimmed).map(|(f, _)| f))?
    } else {
        test_contained_repo_path(&wt_eff, trimmed)
            .map(|(f, _)| expand_windows_long_existing_prefix(&f))?
    };

    let full_slash = strip_windows_verbatim_prefix(&full.to_string_lossy());
    if let Some(ref sr) = state_root {
        if let Some((_, sr_rel)) = resolve_safe_repo_write_path(sr, &full_slash) {
            if test_secret_path(&sr_rel) {
                return None;
            }
            match classify_state_rel_path(&sr_rel) {
                StatePathClass::NativeOwned => return None,
                StatePathClass::AgentRunFile { .. } => {
                    if purpose == ArtifactPurpose::Proof {
                        return None;
                    }
                }
                StatePathClass::Evidence => {}
            }
            return Some((full, full_slash));
        }
        if let Some(base_state_dir) = sr.parent() {
            if resolve_safe_repo_write_path(base_state_dir, &full_slash).is_some() {
                return None;
            }
        }
    }

    let repo_rel = get_repo_relative_path(&wt_eff, &full);
    if repo_rel.is_empty() || Path::new(&repo_rel).is_absolute() || test_secret_path(&repo_rel) {
        return None;
    }
    let repo_segs: Vec<&str> = repo_rel.split('/').filter(|s| !s.is_empty()).collect();
    if repo_segs
        .first()
        .is_some_and(|s| s.eq_ignore_ascii_case(".b3"))
        && is_protected_repo_meta_rel(&repo_segs)
    {
        return None;
    }
    if purpose == ArtifactPurpose::Proof && !is_canonical_repo_proof_rel(&repo_rel) {
        return None;
    }
    Some((full, repo_rel))
}

fn worktree_key(repo_root: &Path) -> String {
    let wt_root = canonical_repo_root(repo_root);
    let norm = canonical_key_string(&wt_root);
    sha256_bytes_hex(norm.as_bytes())[..12].to_string()
}

/// Pure-FS lookup returning the active run ID owned by `repo_root` inside `state_root`.
pub fn active_worktree_run_id_pure_fs(
    state_root: &Path,
    repo_root: &Path,
    namespace: &str,
) -> Option<String> {
    let ns_dir = state_root.join(namespace);
    let current_dir = ns_dir.join("current");
    let cur_file = current_dir.join(worktree_key(repo_root));
    if is_reparse_or_symlink(state_root)
        || is_reparse_or_symlink(&ns_dir)
        || is_reparse_or_symlink(&current_dir)
        || is_reparse_or_symlink(&cur_file)
    {
        return None;
    }
    let id = read_current_run_id_file(&cur_file)?;
    valid_run_id(&id).then_some(id)
}

struct RunLayout {
    ns_trim: String,
    ns_dir: PathBuf,
    runs_dir: PathBuf,
    current_file: PathBuf,
    current_dir: Option<PathBuf>,
    state_root: Option<PathBuf>,
    legacy_rel_prefix: Option<String>,
}

impl RunLayout {
    fn resolve(repo_root: &Path, namespace: &str, err_prefix: &str) -> Result<Self, B3Error> {
        let wt_root = canonical_repo_root(repo_root);
        let trimmed = if namespace.trim().is_empty() {
            "ship"
        } else {
            namespace.trim()
        };
        if !matches!(trimmed, "ship" | "research-ship") {
            return Err(fail(format!("INVALID_NAMESPACE: {trimmed}"), 1));
        }
        let ns_trim = trimmed.to_string();

        if let Some(state_root) = resolve_repo_state_root(&wt_root)? {
            let ns_dir = state_root.join(&ns_trim);
            let runs_dir = ns_dir.join("runs");
            let current_dir = ns_dir.join("current");
            let current_file = current_dir.join(worktree_key(&wt_root));
            if is_reparse_or_symlink(&state_root)
                || find_reparse_in_path_hierarchy(&state_root).is_some()
                || is_reparse_or_symlink(&ns_dir)
                || is_reparse_or_symlink(&runs_dir)
                || is_reparse_or_symlink(&current_dir)
                || is_reparse_or_symlink(&current_file)
            {
                return Err(fail(format!("{err_prefix}: runs directory is a link"), 1));
            }
            Ok(Self {
                ns_trim,
                ns_dir,
                runs_dir,
                current_file,
                current_dir: Some(current_dir),
                state_root: Some(state_root),
                legacy_rel_prefix: None,
            })
        } else {
            let dot_b3 = wt_root.join(".b3");
            let ns_dir = dot_b3.join(&ns_trim);
            let runs_dir = ns_dir.join("runs");
            let current_file = ns_dir.join("CURRENT");
            if is_reparse_or_symlink(&dot_b3)
                || is_reparse_or_symlink(&ns_dir)
                || is_reparse_or_symlink(&runs_dir)
                || is_reparse_or_symlink(&current_file)
            {
                return Err(fail(format!("{err_prefix}: runs directory is a link"), 1));
            }
            let legacy_rel_prefix = Some(format!(".b3/{ns_trim}"));
            Ok(Self {
                ns_trim,
                ns_dir,
                runs_dir,
                current_file,
                current_dir: None,
                state_root: None,
                legacy_rel_prefix,
            })
        }
    }

    fn format_run_output(&self, run_id: &str) -> String {
        if let Some(ref rel) = self.legacy_rel_prefix {
            format!("{rel}/runs/{run_id}")
        } else {
            strip_windows_verbatim_prefix(&self.runs_dir.join(run_id).to_string_lossy())
        }
    }
}

fn format_lock_body(pid: u32, host: &str, token: &str) -> String {
    JsonValue::Object(vec![
        ("pid".to_string(), JsonValue::num_u64(pid as u64)),
        ("host".to_string(), JsonValue::str(host)),
        ("token".to_string(), JsonValue::str(token)),
    ])
    .to_json_string()
        + "\n"
}

struct StateLockGuard {
    path: PathBuf,
    token: String,
}

impl Drop for StateLockGuard {
    fn drop(&mut self) {
        if let Some(raw) = read_small_nonlink_file(&self.path) {
            let matches_tok = parse_json(&raw)
                .ok()
                .and_then(|v| {
                    v.get("token")
                        .and_then(JsonValue::as_str)
                        .map(str::to_string)
                })
                .as_deref()
                == Some(self.token.as_str());
            if matches_tok {
                let _ = fs::remove_file(&self.path);
            }
        }
    }
}

impl StateLockGuard {
    fn acquire(lock_dir: &Path, err_prefix: &str) -> Result<Self, B3Error> {
        let lock_path = lock_dir.join(".state.lock");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = LOCK_SEQ.fetch_add(1, Ordering::Relaxed);
        let my_pid = std::process::id();
        let my_host = get_hostname();
        let token = format!("{my_pid}-{nanos}-{seq}");
        let lock_body = format_lock_body(my_pid, &my_host, &token);
        let mut last_owner_desc = "unknown owner".to_string();

        for _ in 0..200 {
            if is_reparse_or_symlink(&lock_path) {
                return Err(fail(
                    format!("{err_prefix}: state lock is a symlink/reparse point"),
                    1,
                ));
            }
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock_path)
            {
                Ok(mut f) => {
                    if let Err(e) = f.write_all(lock_body.as_bytes()) {
                        let _ = fs::remove_file(&lock_path);
                        return Err(fail(
                            format!("{err_prefix}: failed writing state lock: {e}"),
                            1,
                        ));
                    }
                    return Ok(Self {
                        path: lock_path,
                        token,
                    });
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    if let Some(raw) = read_small_nonlink_file(&lock_path) {
                        if let Ok(parsed) = parse_json(&raw) {
                            let ex_pid = parsed.get("pid").and_then(JsonValue::as_i64);
                            let ex_host =
                                parsed.get("host").and_then(JsonValue::as_str).unwrap_or("");
                            let same_host = !ex_host.is_empty() && ex_host == my_host;
                            let liveness = if same_host {
                                ex_pid.map_or(PidLiveness::Unknown, probe_pid_liveness)
                            } else {
                                PidLiveness::Unknown
                            };
                            let liveness_label = match liveness {
                                PidLiveness::Alive => "ALIVE",
                                PidLiveness::Dead => "DEAD",
                                PidLiveness::Unknown => "UNKNOWN",
                            };
                            last_owner_desc = format!(
                                "host={}, pid={}, state={}",
                                if ex_host.is_empty() {
                                    "unknown"
                                } else {
                                    ex_host
                                },
                                ex_pid.map_or_else(|| "unknown".to_string(), |p| p.to_string()),
                                liveness_label
                            );
                        } else {
                            last_owner_desc = "unrecognized lock format".to_string();
                        }
                    } else {
                        last_owner_desc = "unreadable lock".to_string();
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(e) => {
                    return Err(fail(
                        format!("{err_prefix}: failed to acquire state lock: {e}"),
                        1,
                    ));
                }
            }
        }
        Err(fail(
            format!(
                "{err_prefix}: state lock held by active or unverified owner ({last_owner_desc}) at {}; wait for the active command to finish or remove it manually only after confirming the process is dead",
                lock_path.display()
            ),
            1,
        ))
    }
}

const MAX_RUN_SUFFIX: u32 = 10_000;

fn allocate_run_dir(runs_dir: &Path, base_id: &str) -> Result<(String, PathBuf), B3Error> {
    let mut suffix = 1u32;
    loop {
        if suffix > MAX_RUN_SUFFIX {
            return Err(fail(
                format!("NEW_RUN_FAIL: exhausted run suffix attempts for '{base_id}'"),
                1,
            ));
        }
        let cand = if suffix == 1 {
            base_id.to_string()
        } else {
            format!("{base_id}-{suffix}")
        };
        let dir = runs_dir.join(&cand);
        match fs::create_dir(&dir) {
            Ok(()) => return Ok((cand, dir)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                suffix = suffix.checked_add(1).ok_or_else(|| {
                    fail(
                        format!("NEW_RUN_FAIL: exhausted run suffix attempts for '{base_id}'"),
                        1,
                    )
                })?;
            }
            Err(e) => {
                return Err(fail(
                    format!("NEW_RUN_FAIL: failed to create run directory: {e}"),
                    1,
                ));
            }
        }
    }
}

fn sanitized_slug(raw_slug: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for ch in raw_slug.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    let truncated = if trimmed.len() > 40 {
        &trimmed[..40]
    } else {
        trimmed
    };
    truncated.trim_matches('-').to_string()
}

fn valid_run_id(id: &str) -> bool {
    if id.is_empty() || id.contains("..") || id.contains('/') || id.contains('\\') {
        return false;
    }
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn valid_timestamp(ts: &str) -> bool {
    let b = ts.as_bytes();
    b.len() == 13
        && b[..8].iter().all(|c| c.is_ascii_digit())
        && b[8] == b'-'
        && b[9..13].iter().all(|c| c.is_ascii_digit())
}

fn current_local_timestamp() -> Result<String, B3Error> {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        extern "system" {
            fn GetLocalTime(lp_system_time: *mut SystemTime);
        }
        let mut st = SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        // SAFETY: `GetLocalTime` writes a valid `SYSTEMTIME` struct provided by caller.
        unsafe {
            GetLocalTime(&mut st);
        }
        Ok(format!(
            "{:04}{:02}{:02}-{:02}{:02}",
            st.year, st.month, st.day, st.hour, st.minute
        ))
    }

    #[cfg(unix)]
    {
        #[repr(C)]
        struct Tm {
            tm_sec: core::ffi::c_int,
            tm_min: core::ffi::c_int,
            tm_hour: core::ffi::c_int,
            tm_mday: core::ffi::c_int,
            tm_mon: core::ffi::c_int,
            tm_year: core::ffi::c_int,
            tm_wday: core::ffi::c_int,
            tm_yday: core::ffi::c_int,
            tm_isdst: core::ffi::c_int,
            tm_gmtoff: core::ffi::c_long,
            tm_zone: *const core::ffi::c_char,
        }
        extern "C" {
            fn time(tloc: *mut core::ffi::c_long) -> core::ffi::c_long;
            fn localtime_r(timep: *const core::ffi::c_long, result: *mut Tm) -> *mut Tm;
        }
        let mut now: core::ffi::c_long = 0;
        // SAFETY: `now` is a valid aligned stack slot for `time`.
        let t = unsafe { time(&mut now) };
        if t == -1 {
            return Err(fail("NEW_RUN_FAIL: unable to read clock", 1));
        }
        let mut tm = Tm {
            tm_sec: 0,
            tm_min: 0,
            tm_hour: 0,
            tm_mday: 0,
            tm_mon: 0,
            tm_year: 0,
            tm_wday: 0,
            tm_yday: 0,
            tm_isdst: 0,
            tm_gmtoff: 0,
            tm_zone: core::ptr::null(),
        };
        // SAFETY: `now` and `tm` are valid pointers for `localtime_r`.
        let ptr = unsafe { localtime_r(&now, &mut tm) };
        if ptr.is_null() {
            return Err(fail("NEW_RUN_FAIL: unable to format local timestamp", 1));
        }
        let ts = format!(
            "{:04}{:02}{:02}-{:02}{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min
        );
        if !valid_timestamp(&ts) {
            return Err(fail("NEW_RUN_FAIL: unable to format local timestamp", 1));
        }
        Ok(ts)
    }

    #[cfg(not(any(windows, unix)))]
    {
        Err(fail(
            "NEW_RUN_FAIL: unsupported target platform for local timestamp",
            1,
        ))
    }
}

fn read_current_pointer(cur_file: &Path) -> Option<(String, Option<String>)> {
    if !cur_file.is_file() || is_reparse_or_symlink(cur_file) {
        return None;
    }
    let raw = read_small_nonlink_file(cur_file)?;
    let mut lines = raw.lines();
    let run_id = lines.next()?.trim().to_string();
    if run_id.is_empty() {
        return None;
    }
    let wt_root = lines
        .find_map(|line| line.trim().strip_prefix("worktree_root="))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    Some((run_id, wt_root))
}

fn read_current_run_id_file(cur_file: &Path) -> Option<String> {
    read_current_pointer(cur_file).map(|(id, _)| id)
}

fn canonical_wt_disp(wt_root: &Path) -> String {
    strip_windows_verbatim_prefix(
        &fs::canonicalize(wt_root)
            .unwrap_or_else(|_| expand_windows_long_existing_prefix(wt_root))
            .to_string_lossy(),
    )
}

fn write_current_pointer(layout: &RunLayout, wt_root: &Path, run_id: &str) -> Result<(), B3Error> {
    let content = if layout.state_root.is_some() {
        format!("{run_id}\nworktree_root={}\n", canonical_wt_disp(wt_root))
    } else {
        format!("{run_id}\n")
    };
    write_atomic_lf(&layout.current_file, &content)
}

fn read_meta_worktree_root(run_dir: &Path) -> Option<String> {
    let raw = read_small_nonlink_file(&run_dir.join("meta.json"))?;
    let val = parse_json(&raw).ok()?;
    let wt = val.get("worktreeRoot")?.as_str()?.trim().to_string();
    (!wt.is_empty()).then_some(wt)
}

fn is_worktree_missing(wt_root: &str) -> bool {
    matches!(fs::symlink_metadata(wt_root), Err(e) if e.kind() == ErrorKind::NotFound)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum GitHeadIdentity {
    NonGit,
    Unborn { branch: String },
    Commit { branch: String, base_sha: String },
}

impl GitHeadIdentity {
    fn into_metadata_fields(self) -> (Option<String>, Option<String>) {
        match self {
            GitHeadIdentity::NonGit => (None, None),
            GitHeadIdentity::Unborn { branch } => (Some(branch), None),
            GitHeadIdentity::Commit { branch, base_sha } => (Some(branch), Some(base_sha)),
        }
    }
}

fn read_git_head_identity(
    repo_root: &Path,
    is_git_repo: bool,
    err_prefix: &str,
) -> Result<GitHeadIdentity, B3Error> {
    if !is_git_repo {
        return Ok(GitHeadIdentity::NonGit);
    }
    let no_env: [(&str, &str); 0] = [];
    let head_res =
        run_git(repo_root, &["rev-parse", "--verify", "HEAD"], &no_env, None).map_err(|e| {
            fail(
                format!("{err_prefix}: failed to inspect Git HEAD: {}", e.message),
                1,
            )
        })?;
    if head_res.exit_code == 0 {
        let base_sha = String::from_utf8_lossy(&head_res.stdout).trim().to_string();
        if !is_hex40(&base_sha) {
            return Err(fail(
                format!("{err_prefix}: invalid Git HEAD commit SHA '{base_sha}'"),
                1,
            ));
        }
        let br_res = run_git(
            repo_root,
            &["rev-parse", "--abbrev-ref", "HEAD"],
            &no_env,
            None,
        )
        .map_err(|e| {
            fail(
                format!("{err_prefix}: failed to read Git branch: {}", e.message),
                1,
            )
        })?;
        let branch = String::from_utf8_lossy(&br_res.stdout).trim().to_string();
        if br_res.exit_code != 0 || branch.is_empty() {
            return Err(fail(
                format!("{err_prefix}: failed to read Git branch name for HEAD"),
                1,
            ));
        }
        return Ok(GitHeadIdentity::Commit { branch, base_sha });
    }

    let git_dir_ok = run_git(repo_root, &["rev-parse", "--git-dir"], &no_env, None)
        .is_ok_and(|r| r.exit_code == 0);
    let sym_res = run_git(
        repo_root,
        &["symbolic-ref", "--short", "HEAD"],
        &no_env,
        None,
    )
    .ok();
    if git_dir_ok {
        if let Some(sr) = sym_res.filter(|r| r.exit_code == 0) {
            let branch = String::from_utf8_lossy(&sr.stdout).trim().to_string();
            if !branch.is_empty() {
                let ref_arg = format!("refs/heads/{branch}");
                let ref_exists = run_git(
                    repo_root,
                    &["rev-parse", "--verify", "--quiet", &ref_arg],
                    &no_env,
                    None,
                )
                .map_err(|e| {
                    fail(
                        format!(
                            "{err_prefix}: failed to verify unborn branch ref: {}",
                            e.message
                        ),
                        1,
                    )
                })?;
                if ref_exists.exit_code != 0 {
                    return Ok(GitHeadIdentity::Unborn { branch });
                }
            }
        }
    }

    Err(fail(
        format!("{err_prefix}: failed to verify Git repository HEAD identity"),
        1,
    ))
}

fn ensure_repo_json(wt_root: &Path, state_root: &Path) -> Result<(), B3Error> {
    let repo_json_path = state_root.join("repo.json");
    if is_reparse_or_symlink(&repo_json_path) {
        return Err(fail(
            format!(
                "STATE_UNSAFE: invalid or symlinked repo.json ({})",
                repo_json_path.display()
            ),
            1,
        ));
    }
    if repo_json_path.exists() {
        return Ok(());
    }
    fs::create_dir_all(state_root).map_err(|e| {
        fail(
            format!("NEW_RUN_FAIL: failed to create repo state directory: {e}"),
            1,
        )
    })?;
    let (repo_name, common_dir, _) = resolve_repo_name_and_common_key(wt_root)?;
    let repo_obj = JsonValue::Object(vec![
        ("repoName".to_string(), JsonValue::String(repo_name)),
        (
            "gitCommonDir".to_string(),
            common_dir.map(JsonValue::String).unwrap_or(JsonValue::Null),
        ),
    ]);
    write_atomic_lf(&repo_json_path, &(repo_obj.to_json_pretty() + "\n"))
}

fn write_run_metadata(
    wt_root: &Path,
    ns_trim: &str,
    run_id: &str,
    run_dir: &Path,
    branch: Option<String>,
    base_sha: Option<String>,
) -> Result<(), B3Error> {
    let wt_disp = canonical_wt_disp(wt_root);

    let meta_obj = JsonValue::Object(vec![
        ("runId".to_string(), JsonValue::String(run_id.to_string())),
        (
            "namespace".to_string(),
            JsonValue::String(ns_trim.to_string()),
        ),
        ("worktreeRoot".to_string(), JsonValue::String(wt_disp)),
        (
            "branch".to_string(),
            branch.map(JsonValue::String).unwrap_or(JsonValue::Null),
        ),
        (
            "baseSha".to_string(),
            base_sha.map(JsonValue::String).unwrap_or(JsonValue::Null),
        ),
    ]);
    write_atomic_lf(
        &run_dir.join("meta.json"),
        &(meta_obj.to_json_pretty() + "\n"),
    )
}

fn read_run_status(run_dir: &Path) -> String {
    let prog = run_dir.join("progress.md");
    let Ok(raw) = fs::read_to_string(prog) else {
        return "unknown".to_string();
    };
    for line in raw.lines() {
        if let Some(after_dash) = line.strip_prefix('-') {
            let trimmed = after_dash.trim_start_matches([' ', '\t']);
            if let Some(after_key) = trimmed.strip_prefix("run_status:") {
                let val = after_key.trim();
                if !val.is_empty() {
                    return val.to_string();
                }
            }
        }
    }
    "unknown".to_string()
}

fn list_non_link_dir_names_desc(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if is_reparse_or_symlink(&p) {
            continue;
        }
        if let Ok(meta) = fs::symlink_metadata(&p) {
            if meta.is_dir() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    names.push(name.to_string());
                }
            }
        }
    }
    sort_ordinal(names, true)
}

/// Creates a new run directory under `.b3/<namespace>/runs/<id>` (or
/// `~/.b3/state/<repo-key>/<namespace>/runs/<id>` when `[state].location == "home"`)
/// and updates the worktree's `CURRENT` pointer.
pub fn new_run(
    repo_root_raw: &str,
    slug: &str,
    timestamp: &str,
    namespace: &str,
) -> Result<String, B3Error> {
    if slug.trim().is_empty() {
        return Err(fail("NEW_RUN_FAIL: missing --slug", 1));
    }
    let clean_slug = sanitized_slug(slug);
    if clean_slug.is_empty() {
        return Err(fail("NEW_RUN_FAIL: slug has no alphanumeric characters", 1));
    }

    let ts = if timestamp.is_empty() {
        current_local_timestamp()?
    } else {
        timestamp.trim().to_string()
    };
    if !valid_timestamp(&ts) {
        return Err(fail(
            format!("NEW_RUN_FAIL: invalid timestamp '{ts}' (expected YYYYMMDD-HHMM)"),
            1,
        ));
    }

    let root = normalize_repo_root(repo_root_raw)?;
    let wt_root = canonical_repo_root(&root);
    let layout = RunLayout::resolve(&wt_root, namespace, "NEW_RUN_FAIL")?;
    let base_id = format!("{ts}-{clean_slug}");

    let is_git_repo = if let Some(ref sr) = layout.state_root {
        ensure_repo_json(&wt_root, sr)?;
        resolve_repo_name_and_common_key(&wt_root)?.1.is_some()
    } else {
        false
    };

    fs::create_dir_all(&layout.runs_dir).map_err(|e| {
        fail(
            format!("NEW_RUN_FAIL: failed to create runs directory: {e}"),
            1,
        )
    })?;
    if let Some(ref cdir) = layout.current_dir {
        fs::create_dir_all(cdir).map_err(|e| {
            fail(
                format!("NEW_RUN_FAIL: failed to create current directory: {e}"),
                1,
            )
        })?;
    }

    let (branch, base_sha) = if layout.state_root.is_some() {
        read_git_head_identity(&wt_root, is_git_repo, "NEW_RUN_FAIL")?.into_metadata_fields()
    } else {
        (None, None)
    };

    let _lock = if layout.state_root.is_some() {
        Some(StateLockGuard::acquire(&layout.ns_dir, "NEW_RUN_FAIL")?)
    } else {
        None
    };

    let (candidate, run_dir) = allocate_run_dir(&layout.runs_dir, &base_id)?;
    if layout.state_root.is_some() {
        write_run_metadata(
            &wt_root,
            &layout.ns_trim,
            &candidate,
            &run_dir,
            branch,
            base_sha,
        )?;
    }
    write_current_pointer(&layout, &wt_root, &candidate)?;
    Ok(candidate)
}

fn validate_adoption_metadata(
    wt_root: &Path,
    target: &Path,
    run_id: &str,
    ns_trim: &str,
) -> Result<(), B3Error> {
    let meta_path = target.join("meta.json");
    let Some(raw) = read_small_nonlink_file(&meta_path) else {
        return Err(fail(
            format!("RESOLVE_FAIL: unreadable or symlinked run meta.json for '{run_id}'"),
            1,
        ));
    };
    let val = parse_json(&raw).map_err(|_| {
        fail(
            format!("RESOLVE_FAIL: malformed meta.json for run '{run_id}'"),
            1,
        )
    })?;
    if val.get("runId").and_then(JsonValue::as_str) != Some(run_id)
        || val.get("namespace").and_then(JsonValue::as_str) != Some(ns_trim)
        || !val
            .get("worktreeRoot")
            .and_then(JsonValue::as_str)
            .map(str::trim)
            .is_some_and(|s| !s.is_empty())
    {
        return Err(fail(
            format!("RESOLVE_FAIL: meta.json identity mismatch for run '{run_id}'"),
            1,
        ));
    }

    let Some(branch_val) = val.get("branch") else {
        return Err(fail(
            format!("RESOLVE_FAIL: incomplete meta.json missing branch for run '{run_id}'"),
            1,
        ));
    };
    let Some(base_val) = val.get("baseSha") else {
        return Err(fail(
            format!("RESOLVE_FAIL: incomplete meta.json missing baseSha for run '{run_id}'"),
            1,
        ));
    };

    let meta_branch = match branch_val {
        JsonValue::Null => None,
        JsonValue::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                return Err(fail(
                    format!("RESOLVE_FAIL: incomplete meta.json empty branch for run '{run_id}'"),
                    1,
                ));
            }
            Some(t)
        }
        _ => {
            return Err(fail(
                format!("RESOLVE_FAIL: malformed meta.json branch for run '{run_id}'"),
                1,
            ));
        }
    };
    let meta_base = match base_val {
        JsonValue::Null => None,
        JsonValue::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                return Err(fail(
                    format!("RESOLVE_FAIL: incomplete meta.json empty baseSha for run '{run_id}'"),
                    1,
                ));
            }
            Some(t)
        }
        _ => {
            return Err(fail(
                format!("RESOLVE_FAIL: malformed meta.json baseSha for run '{run_id}'"),
                1,
            ));
        }
    };

    let is_git_repo = resolve_repo_name_and_common_key(wt_root)?.1.is_some();
    let cur_identity = read_git_head_identity(wt_root, is_git_repo, "RESOLVE_FAIL")?;
    match (cur_identity, meta_branch, meta_base) {
        (GitHeadIdentity::NonGit, None, None) => Ok(()),
        (GitHeadIdentity::NonGit, _, _) => Err(fail(
            format!("RESOLVE_FAIL: run '{run_id}' requires Git repository metadata"),
            1,
        )),
        (GitHeadIdentity::Commit { branch: cur_branch, .. }, Some(mb), Some(ms)) => {
            if mb != "HEAD" && cur_branch != mb {
                return Err(fail(
                    format!(
                        "RESOLVE_FAIL: branch mismatch for run '{run_id}' (expected '{mb}', got '{cur_branch}')"
                    ),
                    1,
                ));
            }
            if !is_hex40(ms)
                || !matches!(
                    merge_base_is_ancestor(wt_root, ms, "HEAD", "RESOLVE_FAIL"),
                    Ok(true)
                )
            {
                return Err(fail(
                    format!("RESOLVE_FAIL: run '{run_id}' baseSha '{ms}' is not an ancestor of HEAD"),
                    1,
                ));
            }
            Ok(())
        }
        (GitHeadIdentity::Unborn { branch: cur_branch }, Some(mb), None) => {
            if mb == "HEAD" || cur_branch != mb {
                return Err(fail(
                    format!(
                        "RESOLVE_FAIL: branch mismatch for unborn run '{run_id}' (expected '{mb}', got '{cur_branch}')"
                    ),
                    1,
                ));
            }
            Ok(())
        }
        (_, mb, ms) => Err(fail(
            format!(
                "RESOLVE_FAIL: incomplete or incompatible Git identity metadata for run '{run_id}' (branch={}, baseSha={})",
                mb.unwrap_or("null"),
                ms.unwrap_or("null")
            ),
            1,
        )),
    }
}

/// Resolves the run directory path (from `CURRENT` or `--run-id`).
/// When `set_current` is true (requires `--run-id`), adopts the run as the current
/// worktree's active run after verifying compatibility and confirming no live peer owns it.
pub fn resolve_run(
    repo_root_raw: &str,
    run_id: &str,
    namespace: &str,
    set_current: bool,
) -> Result<String, B3Error> {
    let root = normalize_repo_root(repo_root_raw)?;
    let wt_root = canonical_repo_root(&root);
    let layout = RunLayout::resolve(&wt_root, namespace, "RESOLVE_FAIL")?;

    if !run_id.is_empty() {
        let trimmed = run_id.trim();
        if !valid_run_id(trimmed) {
            return Err(fail(format!("RESOLVE_FAIL: invalid run id '{run_id}'"), 1));
        }
        let target = layout.runs_dir.join(trimmed);
        if target.is_dir() && !is_reparse_or_symlink(&target) {
            if set_current {
                if layout.state_root.is_some() {
                    validate_adoption_metadata(&wt_root, &target, trimmed, &layout.ns_trim)?;
                }
                if let Some(ref cdir) = layout.current_dir {
                    fs::create_dir_all(cdir).map_err(|e| {
                        fail(
                            format!("RESOLVE_FAIL: failed to create current directory: {e}"),
                            1,
                        )
                    })?;
                }
                let _lock = if layout.state_root.is_some() {
                    Some(StateLockGuard::acquire(&layout.ns_dir, "RESOLVE_FAIL")?)
                } else {
                    None
                };
                if !target.is_dir() || is_reparse_or_symlink(&target) {
                    return Err(fail(format!("RESOLVE_FAIL: run not found '{trimmed}'"), 1));
                }
                if let Some(ref cdir) = layout.current_dir {
                    let own_key = worktree_key(&wt_root);
                    let scan =
                        scan_current_pointers(cdir, &layout.runs_dir, &own_key).map_err(|e| {
                            fail(e.message.replace("PRUNE_FAIL:", "RESOLVE_FAIL:"), e.code)
                        })?;
                    if scan.live_peer_ids.contains(trimmed) {
                        return Err(fail(
                            format!(
                                "RESOLVE_FAIL: run '{trimmed}' is active in another live worktree"
                            ),
                            1,
                        ));
                    }
                    for stale in scan.stale.iter().filter(|s| s.run_id == trimmed) {
                        if !is_worktree_missing(&stale.wt_root) {
                            return Err(fail(
                                format!(
                                    "RESOLVE_FAIL: run '{trimmed}' is active in another live worktree"
                                ),
                                1,
                            ));
                        }
                        if let Err(e) = fs::remove_file(&stale.pointer_path) {
                            if e.kind() != ErrorKind::NotFound {
                                return Err(fail(
                                    format!("RESOLVE_FAIL: failed removing stale pointer: {e}"),
                                    1,
                                ));
                            }
                        }
                    }
                }
                write_current_pointer(&layout, &wt_root, trimmed)?;
            }
            return Ok(layout.format_run_output(trimmed));
        }
        return Err(fail(format!("RESOLVE_FAIL: run not found '{trimmed}'"), 1));
    }

    if set_current {
        return Err(fail(
            "RESOLVE_FAIL: --set-current requires --run-id <id>",
            1,
        ));
    }

    if layout.current_file.is_file() {
        let cur_id = read_current_run_id_file(&layout.current_file)
            .ok_or_else(|| fail("RESOLVE_FAIL: unable to read CURRENT or invalid run id", 1))?;
        if !valid_run_id(&cur_id) {
            return Err(fail(
                format!("RESOLVE_FAIL: CURRENT contains invalid run id '{cur_id}'"),
                1,
            ));
        }
        let target = layout.runs_dir.join(&cur_id);
        if !target.is_dir() || is_reparse_or_symlink(&target) {
            return Err(fail(
                format!("RESOLVE_FAIL: CURRENT points to missing run '{cur_id}'"),
                1,
            ));
        }
        return Ok(layout.format_run_output(&cur_id));
    }

    Err(fail("NO_ACTIVE_RUN", 1))
}

/// Lists available runs for `namespace`, marking the `CURRENT` run with `* `.
pub fn list_runs(repo_root_raw: &str, namespace: &str) -> Result<String, B3Error> {
    let root = normalize_repo_root(repo_root_raw)?;
    let wt_root = canonical_repo_root(&root);
    let layout = RunLayout::resolve(&wt_root, namespace, "LIST_FAIL")?;

    let cur_id = read_current_run_id_file(&layout.current_file);
    let dir_names = if layout.runs_dir.is_dir() {
        list_non_link_dir_names_desc(&layout.runs_dir)
    } else {
        Vec::new()
    };

    if dir_names.is_empty() {
        return Ok("NO_RUNS".to_string());
    }

    let mut lines = Vec::with_capacity(dir_names.len());
    for id in dir_names {
        let st = read_run_status(&layout.runs_dir.join(&id));
        let mark = if cur_id.as_deref() == Some(id.as_str()) {
            "* "
        } else {
            "  "
        };
        lines.push(format!("{mark}{id} [{st}]"));
    }
    Ok(lines.join("\n"))
}

struct StalePointerCandidate {
    pointer_path: PathBuf,
    run_id: String,
    wt_root: String,
}

struct CurrentPointersScan {
    protected: HashSet<String>,
    stale: Vec<StalePointerCandidate>,
    live_peer_ids: HashSet<String>,
}

fn scan_current_pointers(
    current_dir: &Path,
    runs_dir: &Path,
    own_key: &str,
) -> Result<CurrentPointersScan, B3Error> {
    let mut protected = HashSet::new();
    let mut stale = Vec::new();
    let mut live_peer_ids = HashSet::new();
    if !current_dir.exists() {
        return Ok(CurrentPointersScan {
            protected,
            stale,
            live_peer_ids,
        });
    }
    let entries = fs::read_dir(current_dir)
        .map_err(|e| fail(format!("PRUNE_FAIL: cannot read current directory: {e}"), 1))?;
    for entry_res in entries {
        let entry = entry_res.map_err(|e| {
            fail(
                format!("PRUNE_FAIL: error reading current directory entry: {e}"),
                1,
            )
        })?;
        let p = entry.path();
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            return Err(fail("PRUNE_FAIL: invalid filename in current directory", 1));
        };
        if fname.starts_with('.') || fname.contains(".tmp.") {
            continue;
        }
        if is_reparse_or_symlink(&p) || !p.is_file() {
            return Err(fail(
                format!("PRUNE_FAIL: unsafe or non-file current pointer '{fname}'"),
                1,
            ));
        }
        let Some((id, ptr_wt_root)) = read_current_pointer(&p) else {
            return Err(fail(
                format!("PRUNE_FAIL: unreadable or empty current pointer '{fname}'"),
                1,
            ));
        };
        if !valid_run_id(&id) {
            return Err(fail(
                format!("PRUNE_FAIL: corrupt current pointer '{fname}' -> '{id}'"),
                1,
            ));
        }
        if fname == own_key {
            protected.insert(id);
            continue;
        }
        let run_path = runs_dir.join(&id);
        if let Some(wt_root) = ptr_wt_root.or_else(|| read_meta_worktree_root(&run_path)) {
            if is_worktree_missing(&wt_root) {
                stale.push(StalePointerCandidate {
                    pointer_path: p,
                    run_id: id,
                    wt_root,
                });
                continue;
            }
        }
        live_peer_ids.insert(id.clone());
        protected.insert(id);
    }
    Ok(CurrentPointersScan {
        protected,
        stale,
        live_peer_ids,
    })
}

fn current_dir_references_run(current_dir: &Path, run_id: &str) -> Result<bool, B3Error> {
    if !current_dir.exists() {
        return Ok(false);
    }
    let entries = fs::read_dir(current_dir).map_err(|e| {
        fail(
            format!("PRUNE_FAIL: cannot verify current directory: {e}"),
            1,
        )
    })?;
    for entry_res in entries {
        let entry = entry_res.map_err(|e| {
            fail(
                format!("PRUNE_FAIL: error verifying current directory entry: {e}"),
                1,
            )
        })?;
        let p = entry.path();
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if fname.starts_with('.') || fname.contains(".tmp.") || is_reparse_or_symlink(&p) {
            continue;
        }
        if read_current_run_id_file(&p).as_deref() == Some(run_id) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Removes completed (`PASS`) runs older than `keep`, never deleting `CURRENT`
/// (from any active worktree) or runs with any non-`PASS` status.
pub fn prune(repo_root_raw: &str, keep: i32, namespace: &str) -> Result<String, B3Error> {
    if keep < 0 {
        return Err(fail("PRUNE_FAIL: --keep must be >= 0", 1));
    }
    let keep_usize = keep as usize;
    let root = normalize_repo_root(repo_root_raw)?;
    let wt_root = canonical_repo_root(&root);
    let layout = RunLayout::resolve(&wt_root, namespace, "PRUNE_FAIL")?;

    let _lock = if layout.state_root.is_some() && layout.ns_dir.is_dir() {
        Some(StateLockGuard::acquire(&layout.ns_dir, "PRUNE_FAIL")?)
    } else {
        None
    };

    let mut protected_current_ids = HashSet::new();
    if let Some(ref current_dir) = layout.current_dir {
        let own_key = worktree_key(&wt_root);
        let scan = scan_current_pointers(current_dir, &layout.runs_dir, &own_key)?;
        let mut protected = scan.protected;
        let stale_candidates = scan.stale;
        // Revalidate each stale candidate immediately before removing to protect newly created runs.
        for StalePointerCandidate {
            pointer_path: sp,
            run_id: expected_id,
            wt_root,
        } in stale_candidates
        {
            if let Some(live_id) = read_current_run_id_file(&sp) {
                if live_id != expected_id || !is_worktree_missing(&wt_root) {
                    if valid_run_id(&live_id) {
                        protected.insert(live_id);
                    }
                    continue;
                }
                if let Err(e) = fs::remove_file(&sp) {
                    if e.kind() != ErrorKind::NotFound {
                        return Err(fail(
                            format!("PRUNE_FAIL: failed removing stale pointer: {e}"),
                            1,
                        ));
                    }
                }
            }
        }
        protected_current_ids = protected;
    } else if let Some(cid) = read_current_run_id_file(&layout.current_file) {
        if !valid_run_id(&cid) {
            return Err(fail(
                format!("PRUNE_FAIL: corrupt CURRENT file -> '{cid}'"),
                1,
            ));
        }
        protected_current_ids.insert(cid);
    }

    if !layout.runs_dir.is_dir() {
        return Ok("PRUNE_OK: 0 removed".to_string());
    }

    let dir_names = list_non_link_dir_names_desc(&layout.runs_dir);
    let mut pass_count = 0usize;
    let mut pruned = Vec::new();

    for id in dir_names {
        let full_dir = layout.runs_dir.join(&id);
        let st = read_run_status(&full_dir);
        let is_current = protected_current_ids.contains(&id);
        if st == "PASS" {
            pass_count += 1;
            if pass_count > keep_usize && !is_current {
                if let Some(ref current_dir) = layout.current_dir {
                    if current_dir_references_run(current_dir, &id)? {
                        continue;
                    }
                }
                remove_dir_tree_safely(&full_dir)?;
                pruned.push(id);
            }
        }
    }

    if pruned.is_empty() {
        Ok("PRUNE_OK: 0 removed".to_string())
    } else {
        let mut lines: Vec<String> = pruned.iter().map(|p| format!("pruned: {p}")).collect();
        lines.push(format!("PRUNE_OK: {} removed", pruned.len()));
        Ok(lines.join("\n"))
    }
}
