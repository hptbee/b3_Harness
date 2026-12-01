use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::error::{fail, B3Error};
use crate::fs::{
    expand_windows_long_existing_prefix, find_reparse_in_path_hierarchy, get_repo_relative_path,
    has_control_chars, has_reparse_in_path_steps, is_reparse_or_symlink,
    is_reparse_or_symlink_meta, is_unc_or_network_path, norm_cmp_path, normalize_repo_root,
    read_small_nonlink_file, remove_dir_tree_safely, resolve_safe_repo_write_path,
    resolve_unresolved_path, sha256_bytes_hex, sort_ordinal, strip_windows_verbatim_prefix,
    test_contained_repo_path, test_secret_path, write_atomic_lf,
};
use crate::git::{find_git_top_level_pure_fs, resolve_verified_git_common_dir_pure_fs};

static LOCK_SEQ: AtomicU64 = AtomicU64::new(0);

/// Purpose separating cryptographic proof paths, run-owned artifacts, and evidence inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactPurpose {
    /// Cryptographic verification receipt (`*.verify` or `*.receipt`) in an evidence location.
    VerifyReceipt,
    /// Verification command log (`*.log`) inside `<state_root>/<ns>/runs/<id>/`.
    VerifyLog,
    /// Review ledger (`*.md`) in an evidence location.
    ReviewLedger,
    /// Evidence manifest (`*.manifest`) in an evidence location.
    EvidenceManifest,
    /// Context cache file (`*.ctx` or `context-cache*.txt`) inside `<state_root>/<ns>/runs/<id>/`.
    ContextCache,
    /// Existing run-owned artifact read reference (e.g., `summary_ref`) inside `<state_root>/<ns>/runs/<id>/`.
    RunArtifact,
    /// Generic canonical proof path (`*.verify`, `review-ledger*.md`, `ledger.md`, `*.manifest`).
    Proof,
    /// Input files hashed by `evidence-check`: inside `<state_root>/<ns>/runs/<id>/` or a safe contained product repo file.
    EvidenceSource,
}

/// Write-ownership policy for native run artifact writers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunWriteAccess<'a> {
    /// Only the owning worktree (or an unclaimed/adopted run with no live peer owner) may write.
    OwnerOnly,
    /// Also allows a linked worker worktree without its own active run to write verification outputs
    /// scoped to an `in_progress` task assigned to its `worker_root` in `progress.md`.
    VerifyArtifact { task_id: Option<&'a str> },
}

/// Ownership classification of a relative path inside a repository's shared state directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatePathClass {
    /// Managed exclusively by native `b3` commands (`current/*`, `.state.lock`, root files).
    NativeOwned,
    /// Verification or evidence manifest path (`<ns>/runs/<run_id>/evidence/...`, `*.verify`, `review-ledger*.md`, `sources.manifest`).
    Evidence,
    /// Worktree-owned agent artifact inside `<ns>/runs/<run_id>/...` (excluding protected proof/native files).
    AgentRunFile { namespace: String, run_id: String },
}

fn is_ship_namespace_icase(seg: &str) -> bool {
    seg.eq_ignore_ascii_case("ship") || seg.eq_ignore_ascii_case("research-ship")
}

fn is_protected_run_proof_file(leaf: &str) -> bool {
    let lower = leaf.to_ascii_lowercase();
    lower.ends_with(".verify")
        || (lower.starts_with("review-ledger") && lower.ends_with(".md"))
        || lower == "sources.manifest"
}

/// Returns `true` when an in-repo relative path targets protected product-local `.b3/`
/// configuration or governance files (`policy.toml`, `config.toml`, `home`).
pub(crate) fn is_protected_dot_b3_config_rel(rel_slash: &str) -> bool {
    let mut segs = rel_slash.split('/').filter(|s| !s.is_empty());
    let (Some(first), Some(second)) = (segs.next(), segs.next()) else {
        return false;
    };
    if !first.eq_ignore_ascii_case(".b3") {
        return false;
    }
    if second.eq_ignore_ascii_case("home") {
        return true;
    }
    segs.next().is_none()
        && (second.eq_ignore_ascii_case("policy.toml")
            || second.eq_ignore_ascii_case("config.toml"))
}

/// Classifies a normalized forward-slash path relative to `<state_root>`.
pub fn classify_state_rel_path(rel_slash: &str) -> StatePathClass {
    let segs: Vec<&str> = rel_slash.split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() >= 4
        && is_ship_namespace_icase(segs[0])
        && segs[1].eq_ignore_ascii_case("runs")
        && valid_run_id(segs[2])
    {
        let leaf = *segs.last().unwrap_or(&"");
        if segs[3].eq_ignore_ascii_case("evidence")
            || (segs.len() == 4 && is_protected_run_proof_file(segs[3]))
            || (segs[3].eq_ignore_ascii_case("review-loop")
                && segs.len() >= 5
                && (leaf.eq_ignore_ascii_case("ledger.md") || is_protected_run_proof_file(leaf)))
        {
            return StatePathClass::Evidence;
        }
        return StatePathClass::AgentRunFile {
            namespace: segs[0].to_ascii_lowercase(),
            run_id: segs[2].to_string(),
        };
    }
    StatePathClass::NativeOwned
}

fn canonical_display_path(path: &Path) -> String {
    let resolved =
        fs::canonicalize(path).unwrap_or_else(|_| expand_windows_long_existing_prefix(path));
    strip_windows_verbatim_prefix(&resolved.to_string_lossy())
}

fn normalize_key_case(disp: &str) -> String {
    if cfg!(windows) {
        disp.to_ascii_lowercase()
    } else {
        disp.to_string()
    }
}

fn clean_repo_name(raw_name: &str) -> String {
    let clean = sanitized_slug(raw_name);
    if clean.is_empty() {
        "repo".to_string()
    } else {
        clean
    }
}

fn canonical_key_string(path: &Path) -> String {
    normalize_key_case(&canonical_display_path(path))
}

pub(crate) fn canonical_repo_root(repo_root: &Path) -> PathBuf {
    find_git_top_level_pure_fs(repo_root).unwrap_or_else(|| repo_root.to_path_buf())
}

fn checked_wt_root(repo_root: &Path) -> Result<PathBuf, B3Error> {
    if has_reparse_in_path_steps(repo_root, repo_root) {
        return Err(fail(
            "STATE_UNSAFE: repo root has symlink/reparse ancestor",
            1,
        ));
    }
    Ok(canonical_repo_root(repo_root))
}

fn resolve_repo_name_and_common_key_for_wt(wt_root: &Path) -> Result<(String, String), B3Error> {
    let dot_git_exists = fs::symlink_metadata(wt_root.join(".git")).is_ok();
    if let Some(common_dir) = resolve_verified_git_common_dir_pure_fs(wt_root) {
        let common_disp = canonical_display_path(&common_dir);
        let common_norm = normalize_key_case(&common_disp);
        let raw_name = if common_dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(".git"))
        {
            common_dir
                .parent()
                .unwrap_or(wt_root)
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
        return Ok((clean_repo_name(raw_name), common_norm));
    }

    if dot_git_exists {
        return Err(fail(
            "STATE_UNSAFE: invalid or unsupported git repository/worktree topology",
            1,
        ));
    }

    let key = canonical_key_string(wt_root);
    let raw_name = wt_root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("repo");
    Ok((clean_repo_name(raw_name), key))
}

fn parse_safe_abs_dir(raw: &str, label: &str) -> Result<PathBuf, B3Error> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || has_control_chars(trimmed)
        || is_unc_or_network_path(trimmed, Path::new(trimmed))
        || !Path::new(trimmed).is_absolute()
    {
        return Err(fail(format!("STATE_CONFIG_INVALID: invalid {label}"), 1));
    }
    Ok(resolve_unresolved_path(Path::new(trimmed), "."))
}

/// Resolves the single canonical base state directory (`B3_STATE_DIR` override or `~/.b3/state`).
pub(crate) fn resolve_base_state_dir() -> Result<PathBuf, B3Error> {
    let candidate = match std::env::var("B3_STATE_DIR") {
        Ok(raw) => parse_safe_abs_dir(&raw, "B3_STATE_DIR")?,
        Err(std::env::VarError::NotPresent) => {
            let mut resolved_home = None;
            for key in ["USERPROFILE", "HOME"] {
                match std::env::var(key) {
                    Ok(raw) if !raw.trim().is_empty() => {
                        resolved_home = Some(parse_safe_abs_dir(&raw, key)?);
                        break;
                    }
                    Ok(_) | Err(std::env::VarError::NotPresent) => continue,
                    Err(_) => {
                        return Err(fail(format!("STATE_CONFIG_INVALID: non-UTF-8 {key}"), 1));
                    }
                }
            }
            let home_dir = resolved_home.ok_or_else(|| {
                fail(
                    "STATE_CONFIG_INVALID: unset HOME/USERPROFILE for ~/.b3/state",
                    1,
                )
            })?;
            home_dir.join(".b3").join("state")
        }
        Err(_) => return Err(fail("STATE_CONFIG_INVALID: non-UTF-8 B3_STATE_DIR", 1)),
    };
    if has_reparse_in_path_steps(&candidate, &candidate) {
        return Err(fail(
            format!(
                "STATE_UNSAFE: base state directory has symlink/reparse point: {}",
                candidate.display()
            ),
            1,
        ));
    }
    Ok(expand_windows_long_existing_prefix(&candidate))
}

fn state_root_from_base_for_wt(
    wt_root: &Path,
    base_state_dir: PathBuf,
) -> Result<PathBuf, B3Error> {
    let (repo_name, key_input) = resolve_repo_name_and_common_key_for_wt(wt_root)?;
    let digest = sha256_bytes_hex(key_input.as_bytes());
    let repo_key = format!("{repo_name}-{}", &digest[..16]);
    let state_root = base_state_dir.join(&repo_key);
    match fs::symlink_metadata(&state_root) {
        Ok(meta) => {
            if !meta.is_dir() || is_reparse_or_symlink_meta(&meta) {
                return Err(fail(
                    format!(
                        "STATE_UNSAFE: invalid or symlinked repo state directory: {}",
                        state_root.display()
                    ),
                    1,
                ));
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            return Err(fail(
                format!(
                    "STATE_UNSAFE: cannot inspect repo state directory ({}): {e}",
                    state_root.display()
                ),
                1,
            ));
        }
    }
    Ok(state_root)
}

fn resolve_repo_state_root_for_wt(wt_root: &Path) -> Result<PathBuf, B3Error> {
    let base_state_dir = resolve_base_state_dir()?;
    state_root_from_base_for_wt(wt_root, base_state_dir)
}

/// Resolves the canonical per-repo state directory under `~/.b3/state/<repo-key>` (or
/// `B3_STATE_DIR`) using pure-FS verified Git identity (0 Git subprocesses).
pub fn resolve_repo_state_root(repo_root: &Path) -> Result<PathBuf, B3Error> {
    let wt_root = checked_wt_root(repo_root)?;
    resolve_repo_state_root_for_wt(&wt_root)
}

/// Resolves and validates an artifact path against the canonical state root (and product repo
/// root for `ArtifactPurpose::EvidenceSource`) through one security contract.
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

    let wt_root = checked_wt_root(repo_root).ok()?;
    let wt_eff = expand_windows_long_existing_prefix(&wt_root);
    let state_root = resolve_repo_state_root_for_wt(&wt_root).ok()?;

    let is_abs_or_colon = Path::new(trimmed).is_absolute() || trimmed.contains(':');
    let full = if is_abs_or_colon {
        resolve_safe_repo_write_path(&state_root, trimmed)
            .map(|(f, _)| f)
            .or_else(|| {
                (purpose == ArtifactPurpose::EvidenceSource)
                    .then(|| resolve_safe_repo_write_path(&wt_eff, trimmed).map(|(f, _)| f))
                    .flatten()
            })?
    } else {
        test_contained_repo_path(&wt_eff, trimmed)
            .map(|(f, _)| expand_windows_long_existing_prefix(&f))?
    };

    let full_slash = strip_windows_verbatim_prefix(&full.to_string_lossy());
    if let Some((_, sr_rel)) = resolve_safe_repo_write_path(&state_root, &full_slash) {
        if test_secret_path(&sr_rel) {
            return None;
        }
        let leaf_lower = full
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let allowed = match (classify_state_rel_path(&sr_rel), purpose) {
            (StatePathClass::NativeOwned, _) => false,
            (StatePathClass::Evidence, ArtifactPurpose::VerifyReceipt) => {
                leaf_lower.ends_with(".verify") || leaf_lower.ends_with(".receipt")
            }
            (StatePathClass::Evidence, ArtifactPurpose::ReviewLedger) => {
                leaf_lower.ends_with(".md")
            }
            (StatePathClass::Evidence, ArtifactPurpose::EvidenceManifest) => {
                leaf_lower.ends_with(".manifest")
            }
            (StatePathClass::Evidence, ArtifactPurpose::Proof) => true,
            (
                StatePathClass::AgentRunFile { .. } | StatePathClass::Evidence,
                ArtifactPurpose::VerifyLog,
            ) => leaf_lower.ends_with(".log"),
            (
                StatePathClass::AgentRunFile { .. } | StatePathClass::Evidence,
                ArtifactPurpose::ContextCache,
            ) => {
                leaf_lower.ends_with(".ctx")
                    || (leaf_lower.starts_with("context-cache") && leaf_lower.ends_with(".txt"))
            }
            (
                StatePathClass::AgentRunFile { .. } | StatePathClass::Evidence,
                ArtifactPurpose::RunArtifact | ArtifactPurpose::EvidenceSource,
            ) => true,
            (StatePathClass::AgentRunFile { .. }, _) => false,
        };
        if !allowed {
            return None;
        }
        return Some((full, full_slash));
    }

    if purpose != ArtifactPurpose::EvidenceSource {
        return None;
    }

    if let Some(base_state_dir) = state_root.parent() {
        if resolve_safe_repo_write_path(base_state_dir, &full_slash).is_some() {
            return None;
        }
    }

    let repo_rel = get_repo_relative_path(&wt_eff, &full);
    if repo_rel.is_empty()
        || Path::new(&repo_rel).is_absolute()
        || test_secret_path(&repo_rel)
        || is_protected_dot_b3_config_rel(&repo_rel)
    {
        return None;
    }
    Some((full, repo_rel))
}

fn assigned_in_progress_tasks_for_worktree(run_dir: &Path, wt_root: &Path) -> Vec<String> {
    let prog = run_dir.join("progress.md");
    let Ok(meta) = fs::symlink_metadata(&prog) else {
        return Vec::new();
    };
    if is_reparse_or_symlink_meta(&meta) || !meta.is_file() || meta.len() > 524_288 {
        return Vec::new();
    }
    let Ok(raw) = fs::read_to_string(&prog) else {
        return Vec::new();
    };
    let wt_norm = norm_cmp_path(wt_root);
    let mut cols: Option<(usize, usize, usize)> = None;
    let mut out = Vec::new();
    for line in raw.lines() {
        let t = line.trim();
        if !t.starts_with('|') {
            cols = None;
            continue;
        }
        let cells: Vec<&str> = t.trim_matches('|').split('|').map(str::trim).collect();
        if cells
            .iter()
            .all(|c| !c.is_empty() && c.bytes().all(|b| b == b'-' || b == b':'))
        {
            continue;
        }
        if let (Some(id_i), Some(st_i), Some(wr_i)) = (
            cells.iter().position(|c| c.eq_ignore_ascii_case("id")),
            cells.iter().position(|c| c.eq_ignore_ascii_case("status")),
            cells
                .iter()
                .position(|c| c.eq_ignore_ascii_case("worker_root")),
        ) {
            cols = Some((id_i, st_i, wr_i));
            continue;
        }
        let Some((id_i, st_i, wr_i)) = cols else {
            continue;
        };
        let (Some(&id), Some(&status), Some(&wr_raw)) =
            (cells.get(id_i), cells.get(st_i), cells.get(wr_i))
        else {
            continue;
        };
        if id.is_empty()
            || !status.eq_ignore_ascii_case("in_progress")
            || wr_raw.is_empty()
            || has_control_chars(wr_raw)
            || is_unc_or_network_path(wr_raw, Path::new(wr_raw))
        {
            continue;
        }
        let wr_path = Path::new(wr_raw);
        if wr_path.is_absolute()
            && !has_reparse_in_path_steps(wr_path, wr_path)
            && norm_cmp_path(wr_path) == wt_norm
        {
            out.push(id.to_string());
        }
    }
    out
}

fn artifact_leaf_matches_task_id(leaf: &str, task_id: &str) -> bool {
    let leaf_b = leaf.as_bytes();
    let tid_b = task_id.as_bytes();
    !tid_b.is_empty()
        && leaf_b.len() > tid_b.len()
        && leaf_b[..tid_b.len()].eq_ignore_ascii_case(tid_b)
        && matches!(leaf_b[tid_b.len()], b'.' | b'-' | b'_')
}

/// Ensures native writes target an existing run directory and obey ownership policy.
pub(crate) fn check_run_write_target(
    repo_root: &Path,
    full_path: &Path,
    access: RunWriteAccess<'_>,
) -> Result<(), B3Error> {
    let wt_root = checked_wt_root(repo_root)?;
    let state_root = resolve_repo_state_root_for_wt(&wt_root)?;
    let full_slash = strip_windows_verbatim_prefix(&full_path.to_string_lossy());
    let Some((_, sr_rel)) = resolve_safe_repo_write_path(&state_root, &full_slash) else {
        return Ok(());
    };
    let mut segs = sr_rel.split('/').filter(|s| !s.is_empty());
    let (Some(ns), Some(runs_seg), Some(run_id)) = (segs.next(), segs.next(), segs.next()) else {
        return Ok(());
    };
    if !is_ship_namespace_icase(ns)
        || !runs_seg.eq_ignore_ascii_case("runs")
        || !valid_run_id(run_id)
    {
        return Ok(());
    }
    let ns_lower = ns.to_ascii_lowercase();
    let run_dir = state_root.join(ns).join(runs_seg).join(run_id);
    match fs::symlink_metadata(&run_dir) {
        Ok(meta) if meta.is_dir() && !is_reparse_or_symlink_meta(&meta) => {}
        _ => {
            return Err(fail(
                format!("STATE_RUN_MISSING: run directory does not exist for '{run_id}'"),
                1,
            ));
        }
    }
    let own_key = worktree_key_for_wt(&wt_root);
    let ns_dir = state_root.join(&ns_lower);
    let current_dir = ns_dir.join("current");
    let cur_file = current_dir.join(&own_key);
    if is_reparse_or_symlink(&state_root)
        || is_reparse_or_symlink(&ns_dir)
        || is_reparse_or_symlink(&current_dir)
    {
        return Err(fail("STATE_OWNERSHIP: unsafe worktree state directory", 1));
    }
    match fs::symlink_metadata(&cur_file) {
        Ok(meta) => {
            if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
                return Err(fail("STATE_OWNERSHIP: unsafe worktree current pointer", 1));
            }
            let Some(own_id) = read_current_run_id_file(&cur_file).filter(|id| valid_run_id(id))
            else {
                return Err(fail(
                    "STATE_OWNERSHIP: corrupt or unreadable worktree current pointer",
                    1,
                ));
            };
            if own_id != run_id {
                return Err(fail(
                    format!(
                        "STATE_OWNERSHIP: target run '{run_id}' does not match worktree active run '{own_id}'"
                    ),
                    1,
                ));
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            return Err(fail(
                format!("STATE_OWNERSHIP: cannot inspect worktree current pointer: {e}"),
                1,
            ));
        }
    }
    let scan = scan_current_pointers(&current_dir, &own_key, "STATE_OWNERSHIP")?;
    if scan.live_peer_ids.contains(run_id) {
        match access {
            RunWriteAccess::OwnerOnly => {
                return Err(fail(
                    format!("STATE_OWNERSHIP: target run '{run_id}' is active in another worktree"),
                    1,
                ));
            }
            RunWriteAccess::VerifyArtifact { task_id } => {
                let assigned = assigned_in_progress_tasks_for_worktree(&run_dir, &wt_root);
                if assigned.is_empty() {
                    return Err(fail(
                        format!(
                            "STATE_OWNERSHIP: worktree has no in_progress task assigned in run '{run_id}'"
                        ),
                        1,
                    ));
                }
                if let Some(tid) = task_id {
                    if !assigned.iter().any(|a| a.eq_ignore_ascii_case(tid)) {
                        return Err(fail(
                            format!(
                                "STATE_OWNERSHIP: task '{tid}' is not assigned in_progress to this worktree in run '{run_id}'"
                            ),
                            1,
                        ));
                    }
                }
                let leaf = full_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default();
                let leaf_ok = match task_id {
                    Some(tid) => artifact_leaf_matches_task_id(leaf, tid),
                    None => assigned
                        .iter()
                        .any(|tid| artifact_leaf_matches_task_id(leaf, tid)),
                };
                if !leaf_ok {
                    return Err(fail(
                        format!(
                            "STATE_OWNERSHIP: verification artifact '{leaf}' is outside assigned task(s) in run '{run_id}'"
                        ),
                        1,
                    ));
                }
            }
        }
    }
    Ok(())
}

fn worktree_key_for_wt(wt_root: &Path) -> String {
    let norm = canonical_key_string(wt_root);
    sha256_bytes_hex(norm.as_bytes())[..12].to_string()
}

fn worktree_key(repo_root: &Path) -> String {
    worktree_key_for_wt(&canonical_repo_root(repo_root))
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
    ns_dir: PathBuf,
    runs_dir: PathBuf,
    current_dir: PathBuf,
    current_file: PathBuf,
}

impl RunLayout {
    fn resolve_wt(wt_root: &Path, namespace: &str, err_prefix: &str) -> Result<Self, B3Error> {
        let trimmed = if namespace.trim().is_empty() {
            "ship"
        } else {
            namespace.trim()
        };
        if !matches!(trimmed, "ship" | "research-ship") {
            return Err(fail(format!("INVALID_NAMESPACE: {trimmed}"), 1));
        }

        let state_root = resolve_repo_state_root_for_wt(wt_root)?;
        let ns_dir = state_root.join(trimmed);
        let runs_dir = ns_dir.join("runs");
        let current_dir = ns_dir.join("current");
        let current_file = current_dir.join(worktree_key_for_wt(wt_root));
        if find_reparse_in_path_hierarchy(&state_root).is_some()
            || is_reparse_or_symlink(&ns_dir)
            || is_reparse_or_symlink(&runs_dir)
            || is_reparse_or_symlink(&current_dir)
            || is_reparse_or_symlink(&current_file)
        {
            return Err(fail(format!("{err_prefix}: runs directory is a link"), 1));
        }
        Ok(Self {
            ns_dir,
            runs_dir,
            current_dir,
            current_file,
        })
    }

    fn format_run_output(&self, run_id: &str) -> String {
        strip_windows_verbatim_prefix(&self.runs_dir.join(run_id).to_string_lossy())
    }
}

struct StateLockGuard {
    path: PathBuf,
    token: String,
}

impl Drop for StateLockGuard {
    fn drop(&mut self) {
        if let Some(raw) = read_small_nonlink_file(&self.path) {
            if raw.trim() == self.token {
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
        let token = format!("{}-{nanos}-{seq}", std::process::id());
        let lock_body = format!("{token}\n");

        for _ in 0..200 {
            match fs::symlink_metadata(&lock_path) {
                Ok(meta) if is_reparse_or_symlink_meta(&meta) => {
                    return Err(fail(
                        format!("{err_prefix}: state lock is a symlink/reparse point"),
                        1,
                    ));
                }
                Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                    // Windows raises PermissionDenied transiently while an unlinked lock is DELETE_PENDING.
                    std::thread::sleep(Duration::from_millis(25));
                    continue;
                }
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(fail(
                        format!("{err_prefix}: failed to inspect state lock: {e}"),
                        1,
                    ));
                }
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
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::AlreadyExists | ErrorKind::PermissionDenied
                    ) =>
                {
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
                "{err_prefix}: state lock held by another process at {}; wait for the active command to finish or remove it manually after confirming no b3 process is running",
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

fn write_current_pointer(layout: &RunLayout, wt_root: &Path, run_id: &str) -> Result<(), B3Error> {
    let content = format!(
        "{run_id}\nworktree_root={}\n",
        canonical_display_path(wt_root)
    );
    write_atomic_lf(&layout.current_file, &content)
}

fn is_worktree_missing(wt_root: &str) -> bool {
    matches!(fs::symlink_metadata(wt_root), Err(e) if e.kind() == ErrorKind::NotFound)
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
        if let Ok(meta) = fs::symlink_metadata(&p) {
            if !is_reparse_or_symlink_meta(&meta) && meta.is_dir() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    names.push(name.to_string());
                }
            }
        }
    }
    sort_ordinal(names, true)
}

/// Creates a new run directory under `~/.b3/state/<repo-key>/<namespace>/runs/<id>`
/// (or `$B3_STATE_DIR`) and updates the worktree's `current/<wt-key>` pointer.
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
    let wt_root = checked_wt_root(&root)?;
    let layout = RunLayout::resolve_wt(&wt_root, namespace, "NEW_RUN_FAIL")?;
    let base_id = format!("{ts}-{clean_slug}");

    fs::create_dir_all(&layout.ns_dir).map_err(|e| {
        fail(
            format!("NEW_RUN_FAIL: failed to create state namespace directory: {e}"),
            1,
        )
    })?;
    let _lock = StateLockGuard::acquire(&layout.ns_dir, "NEW_RUN_FAIL")?;

    fs::create_dir_all(&layout.runs_dir).map_err(|e| {
        fail(
            format!("NEW_RUN_FAIL: failed to create runs directory: {e}"),
            1,
        )
    })?;
    fs::create_dir_all(&layout.current_dir).map_err(|e| {
        fail(
            format!("NEW_RUN_FAIL: failed to create current directory: {e}"),
            1,
        )
    })?;

    let (candidate, run_dir) = allocate_run_dir(&layout.runs_dir, &base_id)?;
    if let Err(e) = write_current_pointer(&layout, &wt_root, &candidate) {
        let _ = remove_dir_tree_safely(&run_dir);
        return Err(e);
    }
    Ok(candidate)
}

fn adopt_run(
    layout: &RunLayout,
    wt_root: &Path,
    target: &Path,
    run_id: &str,
) -> Result<(), B3Error> {
    let _lock = StateLockGuard::acquire(&layout.ns_dir, "RESOLVE_FAIL")?;
    if !target.is_dir() || is_reparse_or_symlink(target) {
        return Err(fail(format!("RESOLVE_FAIL: run not found '{run_id}'"), 1));
    }
    fs::create_dir_all(&layout.current_dir).map_err(|e| {
        fail(
            format!("RESOLVE_FAIL: failed to create current directory: {e}"),
            1,
        )
    })?;
    let own_key = worktree_key_for_wt(wt_root);
    let scan = scan_current_pointers(&layout.current_dir, &own_key, "RESOLVE_FAIL")?;
    if scan.live_peer_ids.contains(run_id) {
        return Err(fail(
            format!("RESOLVE_FAIL: run '{run_id}' is active in another live worktree"),
            1,
        ));
    }
    for stale in scan.stale.iter().filter(|s| s.run_id == run_id) {
        if !is_worktree_missing(&stale.wt_root) {
            return Err(fail(
                format!("RESOLVE_FAIL: run '{run_id}' is active in another live worktree"),
                1,
            ));
        }
        remove_stale_pointer_file(&stale.pointer_path, "RESOLVE_FAIL")?;
    }
    write_current_pointer(layout, wt_root, run_id)
}

/// Resolves the run directory path (from `current/<wt-key>` or `--run-id`).
/// When `set_current` is true (requires `--run-id`), adopts the run as the current
/// worktree's active run after verifying compatibility and confirming no live peer owns it.
pub fn resolve_run(
    repo_root_raw: &str,
    run_id: &str,
    namespace: &str,
    set_current: bool,
) -> Result<String, B3Error> {
    let root = normalize_repo_root(repo_root_raw)?;
    let wt_root = checked_wt_root(&root)?;
    let layout = RunLayout::resolve_wt(&wt_root, namespace, "RESOLVE_FAIL")?;

    if !run_id.is_empty() {
        let trimmed = run_id.trim();
        if !valid_run_id(trimmed) {
            return Err(fail(format!("RESOLVE_FAIL: invalid run id '{run_id}'"), 1));
        }
        let target = layout.runs_dir.join(trimmed);
        if target.is_dir() && !is_reparse_or_symlink(&target) {
            if set_current {
                adopt_run(&layout, &wt_root, &target, trimmed)?;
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
        let cur_id = read_current_run_id_file(&layout.current_file).ok_or_else(|| {
            fail(
                "RESOLVE_FAIL: unable to read current pointer or invalid run id",
                1,
            )
        })?;
        if !valid_run_id(&cur_id) {
            return Err(fail(
                format!("RESOLVE_FAIL: current pointer contains invalid run id '{cur_id}'"),
                1,
            ));
        }
        let target = layout.runs_dir.join(&cur_id);
        if !target.is_dir() || is_reparse_or_symlink(&target) {
            return Err(fail(
                format!("RESOLVE_FAIL: current pointer points to missing run '{cur_id}'"),
                1,
            ));
        }
        return Ok(layout.format_run_output(&cur_id));
    }

    Err(fail("NO_ACTIVE_RUN", 1))
}

/// Lists available runs for `namespace`, marking the current worktree's active run with `* `.
pub fn list_runs(repo_root_raw: &str, namespace: &str) -> Result<String, B3Error> {
    let root = normalize_repo_root(repo_root_raw)?;
    let wt_root = checked_wt_root(&root)?;
    let layout = RunLayout::resolve_wt(&wt_root, namespace, "LIST_FAIL")?;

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

fn is_ignored_pointer_filename(fname: &str) -> bool {
    fname.starts_with('.') || fname.contains(".tmp.")
}

fn remove_stale_pointer_file(path: &Path, err_prefix: &str) -> Result<(), B3Error> {
    if let Err(e) = fs::remove_file(path) {
        if e.kind() != ErrorKind::NotFound {
            return Err(fail(
                format!("{err_prefix}: failed removing stale pointer: {e}"),
                1,
            ));
        }
    }
    Ok(())
}

fn scan_current_pointers(
    current_dir: &Path,
    own_key: &str,
    err_prefix: &str,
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
    let entries = fs::read_dir(current_dir).map_err(|e| {
        fail(
            format!("{err_prefix}: cannot read current directory: {e}"),
            1,
        )
    })?;
    for entry_res in entries {
        let entry = entry_res.map_err(|e| {
            fail(
                format!("{err_prefix}: error reading current directory entry: {e}"),
                1,
            )
        })?;
        let p = entry.path();
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            return Err(fail(
                format!("{err_prefix}: invalid filename in current directory"),
                1,
            ));
        };
        if is_ignored_pointer_filename(fname) {
            continue;
        }
        if is_reparse_or_symlink(&p) || !p.is_file() {
            return Err(fail(
                format!("{err_prefix}: unsafe or non-file current pointer '{fname}'"),
                1,
            ));
        }
        let Some((id, ptr_wt_root)) = read_current_pointer(&p) else {
            return Err(fail(
                format!("{err_prefix}: unreadable or empty current pointer '{fname}'"),
                1,
            ));
        };
        if !valid_run_id(&id) {
            return Err(fail(
                format!("{err_prefix}: corrupt current pointer '{fname}' -> '{id}'"),
                1,
            ));
        }
        if fname == own_key {
            protected.insert(id);
            continue;
        }
        if let Some(wt_root) = ptr_wt_root {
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
        if is_ignored_pointer_filename(fname) || is_reparse_or_symlink(&p) {
            continue;
        }
        if read_current_run_id_file(&p).as_deref() == Some(run_id) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Removes completed (`PASS`) runs older than `keep`, never deleting active `current/`
/// pointers (from any live worktree) or runs with any non-`PASS` status.
pub fn prune(repo_root_raw: &str, keep: i32, namespace: &str) -> Result<String, B3Error> {
    if keep < 0 {
        return Err(fail("PRUNE_FAIL: --keep must be >= 0", 1));
    }
    let keep_usize = keep as usize;
    let root = normalize_repo_root(repo_root_raw)?;
    let wt_root = checked_wt_root(&root)?;
    let layout = RunLayout::resolve_wt(&wt_root, namespace, "PRUNE_FAIL")?;

    let _lock = if layout.ns_dir.is_dir() {
        Some(StateLockGuard::acquire(&layout.ns_dir, "PRUNE_FAIL")?)
    } else {
        None
    };

    let own_key = worktree_key_for_wt(&wt_root);
    let scan = scan_current_pointers(&layout.current_dir, &own_key, "PRUNE_FAIL")?;
    let mut protected_current_ids = scan.protected;
    // Revalidate each stale candidate immediately before removing to protect newly created runs.
    for StalePointerCandidate {
        pointer_path: sp,
        run_id: expected_id,
        wt_root: stale_wt_root,
    } in scan.stale
    {
        if let Some(live_id) = read_current_run_id_file(&sp) {
            if live_id != expected_id || !is_worktree_missing(&stale_wt_root) {
                if valid_run_id(&live_id) {
                    protected_current_ids.insert(live_id);
                }
                continue;
            }
            remove_stale_pointer_file(&sp, "PRUNE_FAIL")?;
        }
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
                if current_dir_references_run(&layout.current_dir, &id)? {
                    continue;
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
