use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::error::{fail, B3Error};
use crate::fs::{
    expand_windows_long_existing_prefix, find_reparse_in_path_hierarchy, get_repo_relative_path,
    has_control_chars, has_reparse_in_path_steps, is_hex64_lower, is_reparse_or_symlink,
    is_reparse_or_symlink_meta, is_unc_or_network_path, is_valid_task_id, norm_cmp_path,
    normalize_path_value, normalize_repo_root, paths_equal_fs, read_small_nonlink_file,
    remove_dir_tree_safely, resolve_safe_repo_write_path, resolve_unresolved_path,
    sha256_bytes_hex, sort_ordinal, split_csv_list, split_path_csv_checked,
    strip_unsafe_control_chars, strip_windows_verbatim_prefix, test_checkpoint_path,
    test_contained_repo_path, test_secret_path, test_wave_path_overlap, test_worktree_root_overlap,
    write_atomic_lf, WaveOverlap,
};
use crate::git::{
    find_git_top_level_pure_fs, is_hex40, merge_base_is_ancestor,
    resolve_verified_git_common_dir_pure_fs, run_git, test_repo_case_insensitive,
    try_rev_parse_commit,
};
use crate::guard::cache::inspect_context_cache_with_maps;
use crate::guard::evidence::{inspect_manifest_with_hash_cache, ManifestInspection};
use crate::guard::freshness::check_freshness_with_snapshot;
use crate::guard::ledger::{inspect_review_ledger_readonly, LedgerInspection};
use crate::guard::plan::{
    compute_graph, compute_invalidation, compute_task_contract_fp, parse_plan_markdown,
    validate_plan, CanonicalPlan, GraphComputation, InvalidationReport, PlanCheckOptions, PlanKind,
    PlanTask,
};
use crate::guard::verify::{
    collect_tree_fingerprint_maps, format_utc_iso8601_now, read_compact_log_excerpt,
    test_verify_receipt_with_maps,
};
use crate::guard::worktree::{
    format_worktree_health_report, inspect_worktrees_health, resolve_safe_worktree_identity,
    run_health_standalone, KnownWorktreeHint, WorktreeHealthReport,
};
use crate::json::JsonValue;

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
            || segs[3].eq_ignore_ascii_case("dispatches")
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
fn resolve_base_state_dir() -> Result<PathBuf, B3Error> {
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
    let wt_norm = norm_cmp_path(wt_root);
    let mut out = Vec::new();

    if let Ok(dispatches) = load_dispatch_records(run_dir) {
        for rec in dispatches {
            if rec.state == "active" && !rec.worker_root.is_empty() {
                let wr_path = Path::new(&rec.worker_root);
                if wr_path.is_absolute()
                    && !has_reparse_in_path_steps(wr_path, wr_path)
                    && norm_cmp_path(wr_path) == wt_norm
                    && !out
                        .iter()
                        .any(|x: &String| x.eq_ignore_ascii_case(&rec.task_id))
                {
                    out.push(rec.task_id);
                }
            }
        }
    }

    let prog = run_dir.join("progress.md");
    let Ok(meta) = fs::symlink_metadata(&prog) else {
        return out;
    };
    if is_reparse_or_symlink_meta(&meta) || !meta.is_file() || meta.len() > 524_288 {
        return out;
    }
    let Ok(raw) = fs::read_to_string(&prog) else {
        return out;
    };
    let mut cols: Option<(usize, usize, usize)> = None;
    for line in raw.lines() {
        let t = line.trim();
        if !t.starts_with('|') {
            cols = None;
            continue;
        }
        let inner = t
            .strip_prefix('|')
            .unwrap_or(t)
            .strip_suffix('|')
            .unwrap_or(t.strip_prefix('|').unwrap_or(t));
        let cells: Vec<&str> = inner.split('|').map(str::trim).collect();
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
            && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(id))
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

const MAX_CHECKPOINT_BYTES: u64 = 2 * 1024 * 1024;
const VALID_DISPATCH_MODES: &[&str] = &[
    "SHARED_READ_ONLY",
    "SHARED_DISJOINT_WRITES",
    "ISOLATED_WRITES",
    "SEQUENTIAL",
];

/// Options for `b3 guard run-dispatch`.
#[derive(Debug, Clone, Default)]
pub struct RunDispatchOptions<'a> {
    pub repo_root: &'a str,
    pub namespace: &'a str,
    pub run_id: &'a str,
    pub action: &'a str,
    pub task_id: &'a str,
    pub agent_id: &'a str,
    pub plan_version: &'a str,
    pub fingerprint: &'a str,
    pub mode: &'a str,
    pub worker_root: &'a str,
    pub base_sha: &'a str,
    pub write_paths: &'a str,
    pub read_paths: &'a str,
    pub stage: &'a str,
    pub host_confirmed: bool,
    pub outcome: &'a str,
}

/// Options for `b3 guard run-check`.
#[derive(Debug, Clone, Default)]
pub struct RunCheckOptions<'a> {
    pub repo_root: &'a str,
    pub namespace: &'a str,
    pub run_id: &'a str,
    pub baseline_plan_path: &'a str,
    pub baseline_evidence_index_path: &'a str,
    pub changed_tasks_csv: &'a str,
    pub changed_reqs_csv: &'a str,
    pub changed_contracts_csv: &'a str,
    pub changed_sources_csv: &'a str,
    pub changed_claims_csv: &'a str,
    pub changed_paths_csv: &'a str,
    pub host_workers: &'a str,
    pub accept_result: &'a str,
    pub packet: &'a str,
    pub include_worktrees: bool,
    pub include_logs: bool,
    pub ignore_dirty_paths: &'a str,
    pub format: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DispatchRecord {
    file_path: PathBuf,
    state: String,
    task_id: String,
    agent_id: String,
    dispatch_plan_version: String,
    dispatch_fingerprint: String,
    mode: String,
    worker_root: String,
    base_sha: String,
    write_paths: Vec<String>,
    read_paths: Vec<String>,
    stage: String,
    recorded_at_utc: String,
    exit_outcome: String,
    exited_at_utc: String,
}

fn read_nonlink_file_checked(
    path: &Path,
    label: &str,
    err_prefix: &str,
) -> Result<String, B3Error> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| fail(format!("{err_prefix}: cannot inspect {label}: {e}"), 1))?;
    if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
        return Err(fail(
            format!("{err_prefix}: {label} is not a safe regular file"),
            1,
        ));
    }
    if meta.len() > MAX_CHECKPOINT_BYTES {
        return Err(fail(
            format!("{err_prefix}: {label} exceeds max size limit"),
            1,
        ));
    }
    if has_reparse_in_path_steps(path, path) {
        return Err(fail(
            format!("{err_prefix}: {label} has symlink/reparse ancestor"),
            1,
        ));
    }
    fs::read_to_string(path)
        .map_err(|e| fail(format!("{err_prefix}: failed reading {label}: {e}"), 1))
}

fn dispatch_filename(task_id: &str, agent_id: &str) -> String {
    let tag_input = format!("{task_id}\0{agent_id}");
    let h8 = &sha256_bytes_hex(tag_input.as_bytes())[..8];
    let t_clean = sanitized_slug(task_id);
    let a_clean = sanitized_slug(agent_id);
    let t_part = if t_clean.is_empty() { "task" } else { &t_clean };
    let a_part = if a_clean.is_empty() {
        "agent"
    } else {
        &a_clean
    };
    format!("{t_part}__{a_part}__{h8}.dispatch")
}

fn parse_dispatch_file(path: &Path) -> Result<DispatchRecord, B3Error> {
    let raw = read_nonlink_file_checked(path, "dispatch record", "DISPATCH_CORRUPT")?;
    let mut kv: HashMap<&str, &str> = HashMap::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let Some((k, v)) = t.split_once('=') else {
            return Err(fail(
                format!("DISPATCH_CORRUPT: malformed line in {}", path.display()),
                1,
            ));
        };
        if kv.insert(k.trim(), v.trim()).is_some() {
            return Err(fail(
                format!(
                    "DISPATCH_CORRUPT: duplicate key '{k}' in {}",
                    path.display()
                ),
                1,
            ));
        }
    }
    if kv.get("schema").copied() != Some("b3-dispatch-v1") {
        return Err(fail(
            format!("DISPATCH_CORRUPT: invalid schema in {}", path.display()),
            1,
        ));
    }
    let state = kv.get("state").copied().unwrap_or("").to_string();
    let task_id = kv.get("task_id").copied().unwrap_or("").to_string();
    let agent_id = kv.get("agent_id").copied().unwrap_or("").to_string();
    let dispatch_plan_version = kv
        .get("dispatch_plan_version")
        .copied()
        .unwrap_or("")
        .to_string();
    let dispatch_fingerprint = kv
        .get("dispatch_fingerprint")
        .copied()
        .unwrap_or("")
        .to_string();
    let mode = kv.get("mode").copied().unwrap_or("").to_string();
    let worker_root = kv.get("worker_root").copied().unwrap_or("").to_string();
    let base_sha = kv.get("base_sha").copied().unwrap_or("").to_string();
    let writes_raw = kv.get("write_paths").copied().unwrap_or("none");
    let reads_raw = kv.get("read_paths").copied().unwrap_or("none");
    let stage = kv.get("stage").copied().unwrap_or("").to_string();
    let recorded_at_utc = kv.get("recorded_at_utc").copied().unwrap_or("").to_string();
    let exit_outcome = kv.get("exit_outcome").copied().unwrap_or("").to_string();
    let exited_at_utc = kv.get("exited_at_utc").copied().unwrap_or("").to_string();

    if !matches!(state.as_str(), "active" | "exited")
        || !is_valid_task_id(&task_id)
        || !is_valid_task_id(&agent_id)
        || dispatch_plan_version.is_empty()
        || !is_hex64_lower(&dispatch_fingerprint)
        || !VALID_DISPATCH_MODES.contains(&mode.as_str())
        || worker_root.is_empty()
        || has_control_chars(&worker_root)
        || is_unc_or_network_path(&worker_root, Path::new(&worker_root))
    {
        return Err(fail(
            format!(
                "DISPATCH_CORRUPT: missing or invalid required fields in {}",
                path.display()
            ),
            1,
        ));
    }
    let write_paths = if writes_raw == "none" || writes_raw.is_empty() {
        Vec::new()
    } else {
        split_csv_list(writes_raw)
            .into_iter()
            .map(|p| normalize_path_value(&p))
            .filter(|p| !p.is_empty())
            .collect()
    };
    let read_paths = if reads_raw == "none" || reads_raw.is_empty() {
        Vec::new()
    } else {
        split_csv_list(reads_raw)
            .into_iter()
            .map(|p| normalize_path_value(&p))
            .filter(|p| !p.is_empty())
            .collect()
    };
    Ok(DispatchRecord {
        file_path: path.to_path_buf(),
        state,
        task_id,
        agent_id,
        dispatch_plan_version,
        dispatch_fingerprint,
        mode,
        worker_root,
        base_sha,
        write_paths,
        read_paths,
        stage,
        recorded_at_utc,
        exit_outcome,
        exited_at_utc,
    })
}

fn serialize_dispatch_record(rec: &DispatchRecord) -> String {
    let w = if rec.write_paths.is_empty() {
        "none".to_string()
    } else {
        rec.write_paths.join(",")
    };
    let r = if rec.read_paths.is_empty() {
        "none".to_string()
    } else {
        rec.read_paths.join(",")
    };
    let st = if rec.stage.is_empty() {
        "none"
    } else {
        rec.stage.as_str()
    };
    let eo = if rec.exit_outcome.is_empty() {
        "none"
    } else {
        rec.exit_outcome.as_str()
    };
    let ex_ts = if rec.exited_at_utc.is_empty() {
        "none"
    } else {
        rec.exited_at_utc.as_str()
    };
    let base = if rec.base_sha.is_empty() {
        "none"
    } else {
        rec.base_sha.as_str()
    };
    [
        "schema=b3-dispatch-v1".to_string(),
        format!("state={}", rec.state),
        format!("task_id={}", rec.task_id),
        format!("agent_id={}", rec.agent_id),
        format!("dispatch_plan_version={}", rec.dispatch_plan_version),
        format!("dispatch_fingerprint={}", rec.dispatch_fingerprint),
        format!("mode={}", rec.mode),
        format!("worker_root={}", rec.worker_root),
        format!("base_sha={base}"),
        format!("write_paths={w}"),
        format!("read_paths={r}"),
        format!("stage={st}"),
        format!("recorded_at_utc={}", rec.recorded_at_utc),
        format!("exit_outcome={eo}"),
        format!("exited_at_utc={ex_ts}"),
    ]
    .join("\n")
        + "\n"
}

fn load_dispatch_records(run_dir: &Path) -> Result<Vec<DispatchRecord>, B3Error> {
    let disp_dir = run_dir.join("dispatches");
    match fs::symlink_metadata(&disp_dir) {
        Ok(meta) => {
            if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() {
                return Err(fail(
                    "DISPATCH_CORRUPT: dispatches directory is unsafe or not a directory",
                    1,
                ));
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(fail(
                format!("DISPATCH_CORRUPT: cannot inspect dispatches directory: {e}"),
                1,
            ));
        }
    }
    let mut paths = Vec::new();
    let entries = fs::read_dir(&disp_dir).map_err(|e| {
        fail(
            format!("DISPATCH_CORRUPT: failed listing dispatches: {e}"),
            1,
        )
    })?;
    for ent in entries {
        let ent = ent.map_err(|e| {
            fail(
                format!("DISPATCH_CORRUPT: error reading dispatches: {e}"),
                1,
            )
        })?;
        let p = ent.path();
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if fname.starts_with('.') || fname.contains(".tmp.") {
            continue;
        }
        if is_reparse_or_symlink(&p) {
            return Err(fail(
                format!("DISPATCH_CORRUPT: symlinked dispatch record '{fname}'"),
                1,
            ));
        }
        if fname.ends_with(".dispatch") {
            paths.push(p);
        }
    }
    paths.sort();
    let mut recs = Vec::with_capacity(paths.len());
    for p in paths {
        recs.push(parse_dispatch_file(&p)?);
    }
    Ok(recs)
}

fn validate_dispatch_paths_csv(
    raw: &str,
    err_prefix: &str,
    allow_empty: bool,
) -> Result<Vec<String>, B3Error> {
    let t = raw.trim();
    if t.is_empty() || t == "none" || t == "[]" {
        return if allow_empty {
            Ok(Vec::new())
        } else {
            Err(fail(format!("{err_prefix}: missing paths"), 1))
        };
    }
    let parsed = split_path_csv_checked(raw, err_prefix, true, None)?;
    for p in &parsed {
        if is_protected_dot_b3_config_rel(p)
            || test_checkpoint_path(p)
            || test_secret_path(p)
            || p.split('/').any(|seg| seg.eq_ignore_ascii_case(".git"))
        {
            return Err(fail(
                format!("{err_prefix}: protected path '{p}' not allowed in dispatch scope"),
                1,
            ));
        }
    }
    Ok(parsed)
}

fn any_path_list_overlaps(a: &[String], b: &[String], case_insensitive: bool) -> Option<String> {
    for pa in a {
        for pb in b {
            if test_wave_path_overlap(pa, pb, case_insensitive) != WaveOverlap::None {
                return Some(if pa == pb {
                    pa.clone()
                } else {
                    format!("{pa}<->{pb}")
                });
            }
        }
    }
    None
}

/// Persists or closes an immutable `b3-dispatch-v1` worker dispatch record in `{RUN_DIR}/dispatches/`.
pub fn run_dispatch(opts: &RunDispatchOptions<'_>) -> Result<(String, i32), B3Error> {
    let act = opts.action.trim();
    if !matches!(act, "record" | "exit") {
        return Err(fail(
            format!("DISPATCH_FAIL: invalid --action '{act}' (expected record|exit)"),
            1,
        ));
    }
    let tid = opts.task_id.trim();
    let aid = opts.agent_id.trim();
    if !is_valid_task_id(tid) {
        return Err(fail("DISPATCH_FAIL: missing or invalid --task-id", 1));
    }
    if !is_valid_task_id(aid) {
        return Err(fail("DISPATCH_FAIL: missing or invalid --agent-id", 1));
    }

    let root = normalize_repo_root(opts.repo_root)?;
    let wt_root = checked_wt_root(&root)?;
    let layout = RunLayout::resolve_wt(&wt_root, opts.namespace, "DISPATCH_FAIL")?;
    let target_run_id = if !opts.run_id.trim().is_empty() {
        let rid = opts.run_id.trim();
        if !valid_run_id(rid) {
            return Err(fail(format!("DISPATCH_FAIL: invalid --run-id '{rid}'"), 1));
        }
        rid.to_string()
    } else {
        read_current_run_id_file(&layout.current_file).ok_or_else(|| fail("NO_ACTIVE_RUN", 1))?
    };

    let run_dir = layout.runs_dir.join(&target_run_id);
    if !run_dir.is_dir() || is_reparse_or_symlink(&run_dir) {
        return Err(fail(
            format!("STATE_RUN_MISSING: run directory does not exist for '{target_run_id}'"),
            1,
        ));
    }

    let _lock = StateLockGuard::acquire(&layout.ns_dir, "DISPATCH_FAIL")?;
    let disp_dir = run_dir.join("dispatches");
    let fname = dispatch_filename(tid, aid);
    let disp_path = disp_dir.join(&fname);
    check_run_write_target(&wt_root, &disp_path, RunWriteAccess::OwnerOnly)?;

    if act == "exit" {
        if !opts.host_confirmed {
            return Err(fail(
                "DISPATCH_EXIT_UNCONFIRMED: --host-confirmed is required before releasing dispatch ownership",
                1,
            ));
        }
        let outcome = if opts.outcome.trim().is_empty() {
            "completed"
        } else {
            opts.outcome.trim()
        };
        if !matches!(outcome, "completed" | "failed" | "cancelled" | "rejected") {
            return Err(fail(
                format!("DISPATCH_FAIL: invalid --outcome '{outcome}'"),
                1,
            ));
        }
        if !disp_path.is_file() {
            return Err(fail(
                format!("DISPATCH_NOT_FOUND: no dispatch record for ({tid}, {aid})"),
                1,
            ));
        }
        let mut rec = parse_dispatch_file(&disp_path)?;
        if rec.state != "active" {
            return Err(fail(
                format!(
                    "DISPATCH_ALREADY_EXITED: ({tid}, {aid}) already exited ({})",
                    rec.exit_outcome
                ),
                2,
            ));
        }
        rec.state = "exited".to_string();
        rec.exit_outcome = outcome.to_string();
        rec.exited_at_utc = format_utc_iso8601_now();
        let body = serialize_dispatch_record(&rec);
        write_atomic_lf(&disp_path, &body)?;
        return Ok((
            format!("DISPATCH_EXITED: task={tid} agent={aid} outcome={outcome}"),
            0,
        ));
    }

    // action == "record"
    let pv = opts.plan_version.trim();
    if pv.is_empty() || has_control_chars(pv) {
        return Err(fail("DISPATCH_FAIL: missing or invalid --plan-version", 1));
    }
    let fp = opts.fingerprint.trim();
    if !is_hex64_lower(fp) {
        return Err(fail(
            "DISPATCH_FAIL: --fingerprint must be 64-hex lowercase SHA-256",
            1,
        ));
    }
    let mode = opts.mode.trim();
    if !VALID_DISPATCH_MODES.contains(&mode) {
        return Err(fail(format!("DISPATCH_FAIL: invalid --mode '{mode}'"), 1));
    }
    let wr_raw = opts.worker_root.trim();
    if wr_raw.is_empty()
        || has_control_chars(wr_raw)
        || is_unc_or_network_path(wr_raw, Path::new(wr_raw))
    {
        return Err(fail("DISPATCH_FAIL: missing or unsafe --worker-root", 1));
    }
    let wr_id =
        resolve_safe_worktree_identity(wr_raw, "missing_worker_root", "worker_root_not_git", true)?;
    let (_, parent_common_norm) = resolve_repo_name_and_common_key_for_wt(&wt_root)?;
    let wr_common = resolve_repo_name_and_common_key_for_wt(Path::new(&wr_id.top_norm))?.1;
    if wr_common != parent_common_norm {
        return Err(fail(
            "DISPATCH_FAIL: --worker-root belongs to a different git repository",
            1,
        ));
    }
    let base_sha = if opts.base_sha.trim().is_empty() {
        wr_id.head.clone()
    } else {
        try_rev_parse_commit(Path::new(&wr_id.top_norm), opts.base_sha.trim())?
            .ok_or_else(|| fail("DISPATCH_FAIL: invalid --base-sha commit", 1))?
    };

    let writes = if mode == "SHARED_READ_ONLY" {
        let w = validate_dispatch_paths_csv(opts.write_paths, "DISPATCH_FAIL", true)?;
        if !w.is_empty() {
            return Err(fail(
                "DISPATCH_FAIL: SHARED_READ_ONLY cannot declare --write-paths",
                1,
            ));
        }
        w
    } else {
        validate_dispatch_paths_csv(opts.write_paths, "DISPATCH_FAIL", false)?
    };
    let reads = validate_dispatch_paths_csv(opts.read_paths, "DISPATCH_FAIL", true)?;
    let stage = opts.stage.trim().to_string();
    if !stage.is_empty() && has_control_chars(&stage) {
        return Err(fail("DISPATCH_FAIL: invalid --stage", 1));
    }

    if disp_path.exists() {
        let prev = parse_dispatch_file(&disp_path)?;
        if prev.state == "active" {
            return Err(fail(
                format!("DISPATCH_IMMUTABLE: active dispatch already exists for ({tid}, {aid})"),
                2,
            ));
        }
        return Err(fail(
            format!("DISPATCH_IMMUTABLE: exited dispatch identity ({tid}, {aid}) cannot be reused"),
            2,
        ));
    }

    let case_insensitive = test_repo_case_insensitive(&wt_root);
    let existing = load_dispatch_records(&run_dir)?;
    for active in existing.iter().filter(|r| r.state == "active") {
        if active.task_id == tid {
            return Err(fail(
                format!(
                    "DISPATCH_TASK_ALREADY_ACTIVE: task '{tid}' already has active writer '{}'",
                    active.agent_id
                ),
                2,
            ));
        }
        let same_wr = paths_equal_fs(&active.worker_root, &wr_id.top_norm, case_insensitive);
        if (mode == "ISOLATED_WRITES" || active.mode == "ISOLATED_WRITES")
            && (test_worktree_root_overlap(&wr_id.top_norm, &active.worker_root, case_insensitive)
                || same_wr)
        {
            return Err(fail(
                format!(
                    "DISPATCH_CONFLICT: isolated worker_root '{}' overlaps active dispatch ({}/{})",
                    wr_id.top_norm, active.task_id, active.agent_id
                ),
                2,
            ));
        }
        if same_wr {
            if let Some(hit) =
                any_path_list_overlaps(&writes, &active.write_paths, case_insensitive)
            {
                return Err(fail(
                    format!(
                        "DISPATCH_CONFLICT: write-write overlap '{hit}' with active dispatch ({}/{})",
                        active.task_id, active.agent_id
                    ),
                    2,
                ));
            }
            if let Some(hit) = any_path_list_overlaps(&writes, &active.read_paths, case_insensitive)
            {
                return Err(fail(
                    format!(
                        "DISPATCH_CONFLICT: write-read overlap '{hit}' with active dispatch ({}/{})",
                        active.task_id, active.agent_id
                    ),
                    2,
                ));
            }
            if let Some(hit) = any_path_list_overlaps(&reads, &active.write_paths, case_insensitive)
            {
                return Err(fail(
                    format!(
                        "DISPATCH_CONFLICT: read-write overlap '{hit}' with active writer ({}/{})",
                        active.task_id, active.agent_id
                    ),
                    2,
                ));
            }
        }
    }

    fs::create_dir_all(&disp_dir).map_err(|e| {
        fail(
            format!("DISPATCH_FAIL: failed creating dispatches directory: {e}"),
            1,
        )
    })?;
    let rec = DispatchRecord {
        file_path: disp_path.clone(),
        state: "active".to_string(),
        task_id: tid.to_string(),
        agent_id: aid.to_string(),
        dispatch_plan_version: pv.to_string(),
        dispatch_fingerprint: fp.to_string(),
        mode: mode.to_string(),
        worker_root: wr_id.top_norm.clone(),
        base_sha: base_sha.clone(),
        write_paths: writes,
        read_paths: reads,
        stage,
        recorded_at_utc: format_utc_iso8601_now(),
        exit_outcome: String::new(),
        exited_at_utc: String::new(),
    };
    let body = serialize_dispatch_record(&rec);
    write_atomic_lf(&disp_path, &body)?;
    Ok((
        format!("DISPATCH_RECORDED: task={tid} agent={aid} mode={mode} version={pv} fp={fp}"),
        0,
    ))
}

#[derive(Debug, Clone, Default)]
struct ParsedProgressRow {
    id: String,
    status: String,
    phase: String,
    mode: String,
    worker_root: String,
    base_sha: String,
    scope: Vec<String>,
    commit_shas: Vec<String>,
    verification: String,
    review: String,
    integration: String,
    readiness: String,
    plan_version: String,
    spec_fingerprint: String,
    evidence_refs: Vec<String>,
    impl_agent: String,
    dispatch_plan_version: String,
    dispatch_fingerprint: String,
    watched_paths: Vec<String>,
    read_only_deps: Vec<String>,
    approach_at_sha: String,
}

#[derive(Debug, Clone, Default)]
struct ParsedActiveTableRow {
    work_id: String,
    phase: String,
    subagent_id: String,
    dispatch_plan_version: String,
    dispatch_fingerprint: String,
    read_paths: Vec<String>,
    write_paths: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct ParsedProgress {
    is_research: bool,
    run_id: String,
    mode: String,
    b3_home: String,
    product_root: String,
    repo_common_dir: String,
    branch: String,
    plan_id: String,
    plan_version: String,
    run_base_sha: String,
    baseline_status: String,
    initial_dirty_paths: Vec<String>,
    pr_number: String,
    merge_status: String,
    last_wave: String,
    run_status: String,
    rows: Vec<ParsedProgressRow>,
    active_table_rows: Vec<ParsedActiveTableRow>,
    blockers: Vec<String>,
    malformed_reasons: Vec<String>,
}

fn clean_opt_cell(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() || t == "none" || t == "[]" {
        String::new()
    } else {
        t.to_string()
    }
}

fn parse_progress_markdown(raw: &str, expected_research: bool) -> ParsedProgress {
    let mut out = ParsedProgress {
        is_research: expected_research,
        ..Default::default()
    };
    let mut section = String::new();
    let mut cur_approach_id = String::new();
    let mut table_cols: Vec<String> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    for raw_line in raw.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("# Research Ship Progress") {
            out.is_research = true;
            continue;
        }
        if let Some(h2) = trimmed.strip_prefix("## ") {
            section = h2.trim().to_ascii_lowercase();
            table_cols.clear();
            cur_approach_id.clear();
            continue;
        }
        if let Some(h3) = trimmed.strip_prefix("### ") {
            if section == "approach" {
                cur_approach_id = h3.trim().to_string();
                if !cur_approach_id.is_empty() && !out.rows.iter().any(|r| r.id == cur_approach_id)
                {
                    out.rows.push(ParsedProgressRow {
                        id: cur_approach_id.clone(),
                        ..Default::default()
                    });
                }
            }
            continue;
        }

        if section.is_empty() {
            if let Some(rest) = trimmed.strip_prefix("- ") {
                if let Some((k, v)) = rest.split_once(':') {
                    let key = k.trim();
                    let val = v.trim();
                    match key {
                        "run_id" => out.run_id = val.to_string(),
                        "mode" => out.mode = val.to_string(),
                        "b3_home" => out.b3_home = val.to_string(),
                        "product_root" => out.product_root = val.to_string(),
                        "repo_common_dir" => out.repo_common_dir = val.to_string(),
                        "branch" => out.branch = val.to_string(),
                        "plan_id" => out.plan_id = val.to_string(),
                        "plan_version" => out.plan_version = val.to_string(),
                        "run_base_sha" => out.run_base_sha = val.to_string(),
                        "baseline_status" => out.baseline_status = val.to_string(),
                        "initial_dirty_paths" => {
                            out.initial_dirty_paths = split_csv_list(val)
                                .into_iter()
                                .map(|p| normalize_path_value(&p))
                                .filter(|p| !p.is_empty())
                                .collect();
                        }
                        "pr_number" => out.pr_number = val.to_string(),
                        "merge_status" => out.merge_status = val.to_string(),
                        "last_wave" => out.last_wave = val.to_string(),
                        "run_status" => out.run_status = val.to_string(),
                        _ => {}
                    }
                }
            }
            continue;
        }

        if section == "blockers" && trimmed.starts_with("- ") {
            let b = trimmed.trim_start_matches("- ").trim();
            if !b.is_empty() && !b.eq_ignore_ascii_case("none") {
                out.blockers.push(b.to_string());
            }
            continue;
        }

        if section == "approach" && !cur_approach_id.is_empty() {
            if let Some(rest) = trimmed.strip_prefix("- ") {
                if let Some((k, v)) = rest.split_once(':') {
                    if let Some(row) = out.rows.iter_mut().find(|r| r.id == cur_approach_id) {
                        let key = k.trim();
                        let val = clean_opt_cell(v);
                        match key {
                            "readiness" if !val.is_empty() => row.readiness = val,
                            "plan_version" if !val.is_empty() => row.plan_version = val,
                            "approach_at_sha" if !val.is_empty() => row.approach_at_sha = val,
                            "task_spec_fingerprint" if !val.is_empty() => {
                                row.spec_fingerprint = val
                            }
                            "watched_paths" => {
                                row.watched_paths = split_csv_list(&val)
                                    .into_iter()
                                    .map(|p| normalize_path_value(&p))
                                    .filter(|p| !p.is_empty())
                                    .collect();
                            }
                            "read_only_deps" => {
                                row.read_only_deps = split_csv_list(&val)
                                    .into_iter()
                                    .map(|p| normalize_path_value(&p))
                                    .filter(|p| !p.is_empty())
                                    .collect();
                            }
                            _ => {}
                        }
                    }
                }
            }
            continue;
        }

        if trimmed.starts_with('|')
            && matches!(section.as_str(), "tasks" | "units" | "active dispatch")
        {
            let inner = trimmed
                .strip_prefix('|')
                .unwrap_or(trimmed)
                .strip_suffix('|')
                .unwrap_or(trimmed.strip_prefix('|').unwrap_or(trimmed));
            let cells: Vec<&str> = inner.split('|').map(str::trim).collect();
            if cells
                .iter()
                .all(|c| !c.is_empty() && c.bytes().all(|b| b == b'-' || b == b':'))
            {
                continue;
            }
            if table_cols.is_empty() {
                table_cols = cells.iter().map(|c| c.to_ascii_lowercase()).collect();
                continue;
            }
            if cells.len() != table_cols.len() {
                out.malformed_reasons.push(format!(
                    "malformed_table_row_columns(section={section},expected={},got={})",
                    table_cols.len(),
                    cells.len()
                ));
                continue;
            }
            let col = |name: &str| -> String {
                table_cols
                    .iter()
                    .position(|c| c == name)
                    .and_then(|idx| cells.get(idx))
                    .map(|s| clean_opt_cell(s))
                    .unwrap_or_default()
            };
            if section == "active dispatch" {
                let wid = col("work_id");
                if wid.is_empty() {
                    out.malformed_reasons
                        .push("malformed_active_dispatch_empty_work_id".to_string());
                    continue;
                }
                out.active_table_rows.push(ParsedActiveTableRow {
                    work_id: wid,
                    phase: col("phase"),
                    subagent_id: col("subagent_id"),
                    dispatch_plan_version: col("dispatch_plan_version"),
                    dispatch_fingerprint: col("dispatch_fingerprint"),
                    read_paths: split_csv_list(&col("read_paths"))
                        .into_iter()
                        .map(|p| normalize_path_value(&p))
                        .filter(|p| !p.is_empty())
                        .collect(),
                    write_paths: split_csv_list(&col("write_paths"))
                        .into_iter()
                        .map(|p| normalize_path_value(&p))
                        .filter(|p| !p.is_empty())
                        .collect(),
                });
                continue;
            }
            let id = col("id");
            if id.is_empty() || !is_valid_task_id(&id) {
                out.malformed_reasons
                    .push(format!("malformed_task_id('{id}')"));
                continue;
            }
            if !seen_ids.insert(id.clone()) {
                out.malformed_reasons
                    .push(format!("duplicate_progress_row({id})"));
                continue;
            }
            let commits_raw = if !col("commit_shas").is_empty() {
                col("commit_shas")
            } else {
                col("commit")
            };
            let scope_raw = col("scope");
            let ev_raw = col("evidence_refs");
            let spec_fp = if !col("unit_spec_fingerprint").is_empty() {
                col("unit_spec_fingerprint")
            } else {
                col("task_spec_fingerprint")
            };
            let mode_raw = if !col("exec_mode").is_empty() {
                col("exec_mode")
            } else {
                col("mode")
            };
            let base_raw = if !col("base_sha").is_empty() {
                col("base_sha")
            } else {
                col("task_base")
            };
            out.rows.push(ParsedProgressRow {
                id,
                status: col("status").to_ascii_lowercase(),
                phase: col("phase"),
                mode: mode_raw,
                worker_root: col("worker_root"),
                base_sha: base_raw,
                scope: split_csv_list(&scope_raw)
                    .into_iter()
                    .map(|p| normalize_path_value(&p))
                    .filter(|p| !p.is_empty())
                    .collect(),
                commit_shas: split_csv_list(&commits_raw),
                verification: col("verification"),
                review: col("review"),
                integration: col("integration").to_ascii_lowercase(),
                readiness: col("readiness").to_ascii_lowercase(),
                plan_version: String::new(),
                spec_fingerprint: spec_fp,
                evidence_refs: split_csv_list(&ev_raw),
                impl_agent: col("impl_agent"),
                dispatch_plan_version: col("dispatch_plan_version"),
                dispatch_fingerprint: col("dispatch_fingerprint"),
                watched_paths: Vec::new(),
                read_only_deps: Vec::new(),
                approach_at_sha: String::new(),
            });
        }
    }
    out
}

fn apply_approach_file_to_row(row: &mut ParsedProgressRow, raw: &str) {
    for line in raw.lines() {
        let t = line.trim();
        let Some(rest) = t.strip_prefix("- ") else {
            continue;
        };
        let Some((k, v)) = rest.split_once(':') else {
            continue;
        };
        let val = clean_opt_cell(v);
        if val.is_empty() {
            continue;
        }
        match k.trim() {
            "readiness" => row.readiness = val.to_ascii_lowercase(),
            "plan_version" => row.plan_version = val,
            "approach_at_sha" => row.approach_at_sha = val,
            "task_spec_fingerprint" => row.spec_fingerprint = val,
            "watched_paths" => {
                row.watched_paths = split_csv_list(&val)
                    .into_iter()
                    .map(|p| normalize_path_value(&p))
                    .filter(|p| !p.is_empty())
                    .collect();
            }
            "read_only_deps" => {
                row.read_only_deps = split_csv_list(&val)
                    .into_iter()
                    .map(|p| normalize_path_value(&p))
                    .filter(|p| !p.is_empty())
                    .collect();
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    rel: String,
    exists: bool,
    len: u64,
    mtime_nanos: u128,
}

fn stat_file_stamp(rel: String, path: &Path) -> Result<FileStamp, B3Error> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if is_reparse_or_symlink_meta(&meta) {
                return Err(fail(
                    format!("STATE_UNSAFE: symlink or reparse artifact '{rel}'"),
                    2,
                ));
            }
            let nanos = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            Ok(FileStamp {
                rel,
                exists: true,
                len: meta.len(),
                mtime_nanos: nanos,
            })
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(FileStamp {
            rel,
            exists: false,
            len: 0,
            mtime_nanos: 0,
        }),
        Err(e) => Err(fail(
            format!("RUN_CHECK_FAIL: failed stating '{rel}': {e}"),
            1,
        )),
    }
}

fn collect_dir_stamps(base: &Path, prefix: &str, out: &mut Vec<FileStamp>) -> Result<(), B3Error> {
    match fs::symlink_metadata(base) {
        Ok(meta) => {
            if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() {
                return Err(fail(
                    format!("STATE_UNSAFE: unsafe state directory '{prefix}'"),
                    2,
                ));
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(fail(
                format!("RUN_CHECK_FAIL: cannot read state dir '{prefix}': {e}"),
                1,
            ));
        }
    }
    let mut entries = Vec::new();
    for ent in fs::read_dir(base).map_err(|e| fail(format!("RUN_CHECK_FAIL: {e}"), 1))? {
        let ent = ent.map_err(|e| fail(format!("RUN_CHECK_FAIL: {e}"), 1))?;
        entries.push(ent.path());
    }
    entries.sort();
    for p in entries {
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') || name.contains(".tmp.") {
            continue;
        }
        out.push(stat_file_stamp(format!("{prefix}/{name}"), &p)?);
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RunSnapshotStamp {
    live_head: String,
    stamps: Vec<FileStamp>,
}

fn capture_run_snapshot_stamp(
    wt_root: &Path,
    run_dir: &Path,
    plan_file: &Path,
    ev_index_file: &Path,
) -> Result<RunSnapshotStamp, B3Error> {
    let live_head = try_rev_parse_commit(wt_root, "HEAD")?
        .ok_or_else(|| fail("RUN_CHECK_FAIL: unborn or invalid HEAD", 1))?;
    let mut stamps = vec![
        stat_file_stamp("progress.md".to_string(), &run_dir.join("progress.md"))?,
        stat_file_stamp("plan".to_string(), plan_file)?,
        stat_file_stamp("evidence-index.md".to_string(), ev_index_file)?,
        stat_file_stamp("findings.md".to_string(), &run_dir.join("findings.md"))?,
        stat_file_stamp(
            "review-loop/ledger.md".to_string(),
            &run_dir.join("review-loop").join("ledger.md"),
        )?,
    ];
    collect_dir_stamps(&run_dir.join("dispatches"), "dispatches", &mut stamps)?;
    collect_dir_stamps(&run_dir.join("evidence"), "evidence", &mut stamps)?;
    collect_dir_stamps(&run_dir.join("approach"), "approach", &mut stamps)?;
    Ok(RunSnapshotStamp { live_head, stamps })
}

fn collect_historical_artifacts(run_dir: &Path, dispatches: &[DispatchRecord]) -> Vec<String> {
    let mut out = Vec::new();
    for sub in ["history", "archive"] {
        let dir = run_dir.join(sub);
        if dir.is_dir() && !is_reparse_or_symlink(&dir) {
            if let Ok(rd) = fs::read_dir(&dir) {
                for ent in rd.flatten() {
                    if let Some(name) = ent.file_name().to_str() {
                        out.push(format!("{sub}/{name}"));
                    }
                }
            }
        }
    }
    for d in dispatches {
        if d.state == "exited" {
            if let Some(leaf) = d.file_path.file_name().and_then(|n| n.to_str()) {
                out.push(format!("dispatches/{leaf}:exited({})", d.exit_outcome));
            }
        }
    }
    sort_ordinal(out, false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HostWorkerState {
    Running,
    Exited,
    Unavailable,
}

impl HostWorkerState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Running => "HOST_RUNNING",
            Self::Exited => "HOST_EXITED",
            Self::Unavailable => "HOST_STATUS_UNAVAILABLE",
        }
    }
}

fn parse_host_workers(raw: &str) -> Result<HashMap<String, HostWorkerState>, B3Error> {
    let mut map = HashMap::new();
    let t = raw.trim();
    if t.is_empty() || t == "none" {
        return Ok(map);
    }
    for item in split_csv_list(t) {
        let Some((k, v)) = item.split_once('=') else {
            return Err(fail(
                format!(
                    "RUN_CHECK_FAIL: invalid --host-workers entry '{item}' (expected id=state)"
                ),
                1,
            ));
        };
        let key = k.trim();
        let st = match v.trim().to_ascii_lowercase().as_str() {
            "running" | "active" => HostWorkerState::Running,
            "exited" | "done" | "stopped" | "completed" => HostWorkerState::Exited,
            "unknown" | "unavailable" | "missing" => HostWorkerState::Unavailable,
            other => {
                return Err(fail(
                    format!("RUN_CHECK_FAIL: invalid host worker status '{other}' for '{key}'"),
                    1,
                ));
            }
        };
        if key.is_empty() {
            return Err(fail("RUN_CHECK_FAIL: empty worker id in --host-workers", 1));
        }
        map.insert(key.to_string(), st);
    }
    Ok(map)
}

fn lookup_host_state(
    host_map: &HashMap<String, HostWorkerState>,
    task_id: &str,
    agent_id: &str,
) -> HostWorkerState {
    let scoped = format!("{task_id}:{agent_id}");
    host_map
        .get(&scoped)
        .or_else(|| host_map.get(agent_id))
        .copied()
        .unwrap_or(HostWorkerState::Unavailable)
}

#[derive(Debug, Clone, Default)]
struct AcceptResultSpec {
    task_id: String,
    agent_id: String,
    version: String,
    fp: String,
    stage: String,
    worker_root: String,
    mode: String,
}

fn parse_accept_result_spec(raw: &str) -> Result<AcceptResultSpec, B3Error> {
    let mut spec = AcceptResultSpec::default();
    for item in split_csv_list(raw) {
        let Some((k, v)) = item.split_once('=') else {
            return Err(fail(
                format!("RUN_CHECK_FAIL: invalid --accept-result entry '{item}'"),
                1,
            ));
        };
        let val = v.trim().to_string();
        match k.trim() {
            "task" | "task_id" | "unit" => spec.task_id = val,
            "agent" | "agent_id" | "impl_agent" | "subagent_id" => spec.agent_id = val,
            "version" | "dispatch_plan_version" => spec.version = val,
            "fp" | "fingerprint" | "dispatch_fingerprint" => spec.fp = val,
            "stage" | "phase" => spec.stage = val,
            "worker_root" => spec.worker_root = val,
            "mode" | "exec_mode" => spec.mode = val,
            other => {
                return Err(fail(
                    format!("RUN_CHECK_FAIL: unknown --accept-result key '{other}'"),
                    1,
                ));
            }
        }
    }
    if spec.task_id.is_empty()
        || spec.agent_id.is_empty()
        || spec.version.is_empty()
        || spec.fp.is_empty()
    {
        return Err(fail(
            "RUN_CHECK_FAIL: --accept-result requires task, agent, version, and fp",
            1,
        ));
    }
    Ok(spec)
}

fn cached_ancestry(
    root: &Path,
    anc: &str,
    desc: &str,
    cache: &mut HashMap<(String, String), bool>,
) -> bool {
    if anc.is_empty() || desc.is_empty() || !is_hex40(anc) || !is_hex40(desc) {
        return false;
    }
    if anc == desc {
        return true;
    }
    let key = (anc.to_string(), desc.to_string());
    if let Some(&res) = cache.get(&key) {
        return res;
    }
    let res = merge_base_is_ancestor(root, anc, desc, "RUN_CHECK_FAIL").unwrap_or(false);
    cache.insert(key, res);
    res
}

fn read_checked_baseline_file(
    wt_root: &Path,
    state_root: &Path,
    raw_path: &str,
    label: &str,
) -> Result<String, B3Error> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty()
        || has_control_chars(trimmed)
        || is_unc_or_network_path(trimmed, Path::new(trimmed))
    {
        return Err(fail(format!("RUN_CHECK_FAIL: invalid {label} path"), 1));
    }
    let is_abs_or_colon = Path::new(trimmed).is_absolute() || trimmed.contains(':');
    let full = if is_abs_or_colon {
        resolve_safe_repo_write_path(state_root, trimmed)
            .map(|(f, _)| f)
            .or_else(|| resolve_safe_repo_write_path(wt_root, trimmed).map(|(f, _)| f))
            .ok_or_else(|| {
                fail(
                    format!("RUN_CHECK_FAIL: {label} escapes repo/state root"),
                    1,
                )
            })?
    } else {
        test_contained_repo_path(wt_root, trimmed)
            .map(|(f, _)| expand_windows_long_existing_prefix(&f))
            .ok_or_else(|| {
                fail(
                    format!("RUN_CHECK_FAIL: {label} escapes repository root"),
                    1,
                )
            })?
    };
    read_nonlink_file_checked(&full, label, "RUN_CHECK_FAIL")
}

fn sanitize_line_val(raw: &str) -> String {
    strip_unsafe_control_chars(raw)
        .replace(['\r', '\n'], " ")
        .trim()
        .to_string()
}

fn find_task_receipt_candidate(
    run_dir: &Path,
    row: Option<&ParsedProgressRow>,
    tid: &str,
) -> Option<PathBuf> {
    if let Some(r) = row {
        for cand in std::iter::once(r.verification.as_str())
            .chain(r.evidence_refs.iter().map(String::as_str))
        {
            let t = cand.trim();
            if (t.ends_with(".verify") || t.ends_with(".receipt"))
                && !has_control_chars(t)
                && !is_unc_or_network_path(t, Path::new(t))
            {
                if let Some((full, _)) = resolve_safe_repo_write_path(run_dir, t) {
                    if full.is_file() && !is_reparse_or_symlink(&full) {
                        return Some(full);
                    }
                }
            }
        }
    }
    let ev_dir = run_dir.join("evidence");
    let direct = ev_dir.join(format!("{tid}.verify"));
    if direct.is_file() && !is_reparse_or_symlink(&direct) {
        return Some(direct);
    }
    if ev_dir.is_dir() && !is_reparse_or_symlink(&ev_dir) {
        if let Ok(rd) = fs::read_dir(&ev_dir) {
            let mut matches = Vec::new();
            for ent in rd.flatten() {
                let p = ent.path();
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    if (name.ends_with(".verify") || name.ends_with(".receipt"))
                        && artifact_leaf_matches_task_id(name, tid)
                        && !is_reparse_or_symlink(&p)
                    {
                        matches.push(p);
                    }
                }
            }
            matches.sort();
            if let Some(first) = matches.into_iter().next() {
                return Some(first);
            }
        }
    }
    None
}

fn is_claim_blocked(status: &str, class: &str) -> bool {
    let s = status.trim().to_ascii_uppercase();
    let c = class.trim().to_ascii_lowercase();
    matches!(
        s.as_str(),
        "WITHHELD" | "DISPUTED" | "UNRESOLVED" | "CONFLICTING" | "BLOCKED"
    ) || matches!(c.as_str(), "unverified" | "conflicting")
}

fn resolve_research_source_manifest(
    plan: &CanonicalPlan,
    run_dir: &Path,
    sid: &str,
) -> Option<String> {
    let src = plan.sources.iter().find(|s| s.source_id == sid)?;
    let mr = src.manifest_ref.trim();
    if mr.is_empty()
        || mr.eq_ignore_ascii_case("none")
        || mr.eq_ignore_ascii_case("tbd")
        || has_control_chars(mr)
        || is_unc_or_network_path(mr, Path::new(mr))
    {
        return None;
    }
    let (full, _) = if Path::new(mr).is_absolute() {
        resolve_safe_repo_write_path(run_dir, mr)?
    } else {
        let joined = run_dir.join(mr);
        let j_str = strip_windows_verbatim_prefix(&joined.to_string_lossy());
        resolve_safe_repo_write_path(run_dir, &j_str)?
    };
    Some(strip_windows_verbatim_prefix(&full.to_string_lossy()))
}

/// Validates worktree health with run-context hints when a run exists or is requested,
/// falling back to standalone health checks when no active run exists (`--run-id` omitted).
pub fn check_worktree_health(
    repo_root_raw: &str,
    namespace: &str,
    run_id: &str,
    format: &str,
) -> Result<(String, i32), B3Error> {
    let fmt = format.trim();
    if !fmt.is_empty() && !fmt.eq_ignore_ascii_case("compact") && !fmt.eq_ignore_ascii_case("json")
    {
        return Err(fail(
            format!("WORKTREE_FAIL: invalid --format '{format}' (expected compact|json)"),
            1,
        ));
    }
    let root = normalize_repo_root(repo_root_raw)?;
    let wt_root = checked_wt_root(&root)?;
    let layout = RunLayout::resolve_wt(&wt_root, namespace, "WORKTREE_FAIL")?;
    let target_run_id = if !run_id.trim().is_empty() {
        let rid = run_id.trim();
        if !valid_run_id(rid) {
            return Err(fail(format!("RESOLVE_FAIL: invalid run id '{rid}'"), 1));
        }
        rid.to_string()
    } else {
        match read_current_run_id_file(&layout.current_file) {
            Some(id) if valid_run_id(&id) => id,
            _ => return run_health_standalone(repo_root_raw, fmt),
        }
    };
    let run_dir = layout.runs_dir.join(&target_run_id);
    if !run_dir.is_dir() || is_reparse_or_symlink(&run_dir) {
        return Err(fail(
            format!("RESOLVE_FAIL: run not found '{target_run_id}'"),
            1,
        ));
    }
    let hints = build_worktree_hints_for_run(&layout, &run_dir, &target_run_id, None, None, &[])?;
    let report = inspect_worktrees_health(repo_root_raw, &hints.0, &hints.1)?;
    Ok(format_worktree_health_report(&report, fmt))
}

fn build_worktree_hints_for_run(
    layout: &RunLayout,
    run_dir: &Path,
    target_run_id: &str,
    progress_opt: Option<&ParsedProgress>,
    dispatches_opt: Option<&[DispatchRecord]>,
    unintegrated_tasks: &[String],
) -> Result<(Vec<KnownWorktreeHint>, Vec<String>), B3Error> {
    let mut hints_map: BTreeMap<String, KnownWorktreeHint> = BTreeMap::new();
    let owned_progress;
    let progress = match progress_opt {
        Some(p) => p,
        None => {
            let p_path = run_dir.join("progress.md");
            owned_progress = if p_path.is_file() {
                let raw = read_nonlink_file_checked(&p_path, "progress.md", "WORKTREE_FAIL")?;
                parse_progress_markdown(&raw, layout.ns_dir.ends_with("research-ship"))
            } else {
                ParsedProgress::default()
            };
            &owned_progress
        }
    };
    let owned_dispatches;
    let dispatches = match dispatches_opt {
        Some(d) => d,
        None => {
            owned_dispatches = load_dispatch_records(run_dir)?;
            &owned_dispatches
        }
    };

    if layout.current_dir.is_dir() && !is_reparse_or_symlink(&layout.current_dir) {
        if let Ok(rd) = fs::read_dir(&layout.current_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if let Some((rid, Some(ptr_wt))) = read_current_pointer(&p) {
                    if rid == target_run_id {
                        let key = normalize_key_case(&ptr_wt);
                        let entry = hints_map.entry(key).or_insert_with(|| KnownWorktreeHint {
                            root: ptr_wt,
                            tasks_all_integrated: true,
                            ..Default::default()
                        });
                        entry.has_active_pointer = true;
                        if !entry.reasons.iter().any(|r| r == "active_current_pointer") {
                            entry.reasons.push("active_current_pointer".to_string());
                        }
                    }
                }
            }
        }
    }

    for rec in dispatches.iter().filter(|r| r.state == "active") {
        let key = normalize_key_case(&rec.worker_root);
        let entry = hints_map.entry(key).or_insert_with(|| KnownWorktreeHint {
            root: rec.worker_root.clone(),
            tasks_all_integrated: true,
            ..Default::default()
        });
        entry.has_active_dispatch = true;
        if !entry.owner_tasks.contains(&rec.task_id) {
            entry.owner_tasks.push(rec.task_id.clone());
        }
        entry
            .reasons
            .push(format!("active_dispatch({})", rec.agent_id));
    }

    for row in &progress.rows {
        let wr_trim = row.worker_root.trim();
        if wr_trim.is_empty()
            || has_control_chars(wr_trim)
            || is_unc_or_network_path(wr_trim, Path::new(wr_trim))
        {
            continue;
        }
        let wr_path = Path::new(wr_trim);
        if !wr_path.is_absolute() || has_reparse_in_path_steps(wr_path, wr_path) {
            continue;
        }
        let key = normalize_key_case(wr_trim);
        let entry = hints_map.entry(key).or_insert_with(|| KnownWorktreeHint {
            root: wr_trim.to_string(),
            tasks_all_integrated: true,
            ..Default::default()
        });
        if !entry.owner_tasks.contains(&row.id) {
            entry.owner_tasks.push(row.id.clone());
        }
        if row.status == "in_progress" {
            entry.has_active_dispatch = true;
        }
        if (row.integration != "integrated" && row.status != "pending")
            || unintegrated_tasks.contains(&row.id)
        {
            entry.tasks_all_integrated = false;
            let msg = format!("unintegrated_task({})", row.id);
            if !entry.reasons.contains(&msg) {
                entry.reasons.push(msg);
            }
        }
    }

    Ok((
        hints_map.into_values().collect(),
        progress.initial_dirty_paths.clone(),
    ))
}

#[derive(Debug, Clone)]
struct ReservationSummary {
    task_id: String,
    agent_id: String,
    mode: String,
    worker_root: String,
    dispatch_plan_version: String,
    dispatch_fingerprint: String,
    host_state: HostWorkerState,
    classification: String,
    write_paths: Vec<String>,
    read_paths: Vec<String>,
}

/// Performs canonical read-only run inspection, reconciliation, compact context packet extraction,
/// single-snapshot evidence aggregation, and worktree health reporting.
#[allow(clippy::too_many_arguments)]
pub fn run_check(opts: &RunCheckOptions<'_>) -> Result<(String, i32), B3Error> {
    let fmt = if opts.format.trim().is_empty() {
        "compact"
    } else {
        opts.format.trim()
    };
    if !fmt.eq_ignore_ascii_case("compact") && !fmt.eq_ignore_ascii_case("json") {
        return Err(fail(
            format!("RUN_CHECK_FAIL: invalid --format '{fmt}' (expected compact|json)"),
            1,
        ));
    }

    let host_map = parse_host_workers(opts.host_workers)?;
    let accept_spec = if opts.accept_result.trim().is_empty() {
        None
    } else {
        Some(parse_accept_result_spec(opts.accept_result)?)
    };

    let root = normalize_repo_root(opts.repo_root)?;
    let wt_root = checked_wt_root(&root)?;
    let layout = RunLayout::resolve_wt(&wt_root, opts.namespace, "RUN_CHECK_FAIL")?;
    let case_insensitive = test_repo_case_insensitive(&wt_root);
    let wt_id = resolve_safe_worktree_identity(
        &wt_root.to_string_lossy(),
        "missing_repo_root",
        "not_a_git_repo",
        true,
    )?;

    let target_run_id = if !opts.run_id.trim().is_empty() {
        let rid = opts.run_id.trim();
        if !valid_run_id(rid) {
            return Err(fail(format!("RESOLVE_FAIL: invalid run id '{rid}'"), 1));
        }
        rid.to_string()
    } else {
        read_current_run_id_file(&layout.current_file).ok_or_else(|| fail("NO_ACTIVE_RUN", 1))?
    };

    let run_dir = layout.runs_dir.join(&target_run_id);
    match fs::symlink_metadata(&run_dir) {
        Ok(meta) if meta.is_dir() && !is_reparse_or_symlink_meta(&meta) => {}
        _ => {
            return Err(fail(
                format!("RESOLVE_FAIL: run not found '{target_run_id}'"),
                1,
            ));
        }
    }

    // Ownership inspection (strictly read-only: NEVER mutates current/*).
    let own_key = worktree_key_for_wt(&wt_root);
    let own_cur_id = read_current_run_id_file(&layout.current_file);
    let ptr_scan = scan_current_pointers(&layout.current_dir, &own_key, "RUN_CHECK_FAIL")?;
    let mut ownership_status = "unclaimed".to_string();
    let mut can_adopt = true;
    if own_cur_id.as_deref() == Some(target_run_id.as_str()) {
        ownership_status = "owned_by_current_worktree".to_string();
    } else if ptr_scan.live_peer_ids.contains(&target_run_id) {
        ownership_status = "owned_by_live_peer_worktree".to_string();
        can_adopt = false;
    } else if let Some(stale) = ptr_scan.stale.iter().find(|s| s.run_id == target_run_id) {
        ownership_status = format!("owned_by_missing_peer_worktree({})", stale.wt_root);
    }

    let is_research_ns =
        layout.ns_dir.file_name().and_then(|s| s.to_str()) == Some("research-ship");
    let plan_file = if is_research_ns || run_dir.join("research-plan.md").is_file() {
        run_dir.join("research-plan.md")
    } else {
        run_dir.join("master-plan.md")
    };
    let ev_index_file = run_dir.join("evidence-index.md");
    let prog_file = run_dir.join("progress.md");

    let stamp_before = capture_run_snapshot_stamp(&wt_root, &run_dir, &plan_file, &ev_index_file)?;
    let live_head = stamp_before.live_head.clone();

    let mut malformed_reasons: Vec<String> = Vec::new();
    let progress = if prog_file.is_file() {
        let prog_raw = read_nonlink_file_checked(&prog_file, "progress.md", "RUN_CHECK_FAIL")?;
        let mut p = parse_progress_markdown(&prog_raw, is_research_ns);
        malformed_reasons.append(&mut p.malformed_reasons);
        // Selective lazy approach loading: only in_progress, pending, or explicit --packet target!
        for row in &mut p.rows {
            let need_approach = row.status == "in_progress"
                || row.status == "pending"
                || (!opts.packet.trim().is_empty() && row.id == opts.packet.trim());
            if need_approach {
                let app_path = run_dir.join("approach").join(format!("{}.md", row.id));
                if app_path.is_file() {
                    match read_nonlink_file_checked(
                        &app_path,
                        &format!("approach/{}.md", row.id),
                        "RUN_CHECK_FAIL",
                    ) {
                        Ok(app_raw) => apply_approach_file_to_row(row, &app_raw),
                        Err(e) => malformed_reasons.push(e.message),
                    }
                }
            }
        }
        p
    } else {
        malformed_reasons.push("missing_progress_md".to_string());
        ParsedProgress {
            is_research: is_research_ns,
            ..Default::default()
        }
    };

    // Validate repository / branch / run / run_base_sha identity.
    let mut identity_blockers: Vec<String> = Vec::new();
    if progress.run_id.is_empty() {
        malformed_reasons.push("missing_progress_run_id".to_string());
    } else if progress.run_id != target_run_id {
        malformed_reasons.push(format!(
            "contradictory_run_id(progress={},dir={target_run_id})",
            progress.run_id
        ));
    }
    if !progress.repo_common_dir.is_empty() {
        let recorded_common = normalize_path_value(&progress.repo_common_dir);
        let actual_common = normalize_path_value(&wt_id.common_dir);
        if !paths_equal_fs(&recorded_common, &actual_common, case_insensitive) {
            identity_blockers.push(format!(
                "common_dir_mismatch(expected={recorded_common},actual={actual_common})"
            ));
        }
    }
    if !progress.branch.is_empty() && progress.branch != "HEAD" {
        let no_env: [(&str, &str); 0] = [];
        if let Ok(br) = run_git(
            &wt_root,
            &["symbolic-ref", "--short", "-q", "HEAD"],
            &no_env,
            None,
        ) {
            let cur_branch = String::from_utf8_lossy(&br.stdout).trim().to_string();
            if br.exit_code == 0 && !cur_branch.is_empty() && cur_branch != progress.branch {
                identity_blockers.push(format!(
                    "branch_mismatch(expected={},actual={cur_branch})",
                    progress.branch
                ));
            }
        }
    }

    let mut ancestry_cache: HashMap<(String, String), bool> = HashMap::new();
    if progress.run_base_sha.is_empty() || !is_hex40(&progress.run_base_sha) {
        malformed_reasons.push("missing_or_invalid_run_base_sha".to_string());
        can_adopt = false;
    } else if !cached_ancestry(
        &wt_root,
        &progress.run_base_sha,
        &live_head,
        &mut ancestry_cache,
    ) {
        identity_blockers.push(format!(
            "run_base_not_ancestor_of_head(base={},head={live_head})",
            progress.run_base_sha
        ));
        can_adopt = false;
    }
    if !identity_blockers.is_empty() || !malformed_reasons.is_empty() {
        can_adopt = false;
    }

    // Parse & validate canonical plan.
    if !plan_file.is_file() {
        return Err(fail(
            format!(
                "RUN_CHECK_FAIL: missing plan file at {}",
                plan_file.display()
            ),
            1,
        ));
    }
    let plan_raw = read_nonlink_file_checked(&plan_file, "plan", "RUN_CHECK_FAIL")?;
    let ev_raw = if ev_index_file.is_file() {
        Some(read_nonlink_file_checked(
            &ev_index_file,
            "evidence-index.md",
            "RUN_CHECK_FAIL",
        )?)
    } else {
        None
    };
    let plan = parse_plan_markdown(&plan_raw, ev_raw.as_deref());
    if let Err(e) = validate_plan(&plan, &progress.mode) {
        malformed_reasons.push(e.message);
    }
    if !progress.plan_version.is_empty() {
        if let (Ok(pv), Ok(cv)) = (
            progress.plan_version.trim().parse::<u64>(),
            plan.version.trim().parse::<u64>(),
        ) {
            if pv > cv {
                malformed_reasons.push(format!(
                    "contradictory_plan_version(progress={pv},plan={cv})"
                ));
            } else if pv < cv && opts.baseline_plan_path.trim().is_empty() {
                let has_plan_changes = plan_raw
                    .lines()
                    .skip_while(|l| !l.trim().eq_ignore_ascii_case("## Plan changes"))
                    .skip(1)
                    .take_while(|l| !l.trim_start().starts_with("## "))
                    .any(|l| {
                        let t = l.trim();
                        !t.is_empty() && !t.eq_ignore_ascii_case("none")
                    });
                if !has_plan_changes {
                    malformed_reasons
                        .push(format!("MISSING_PLAN_CHANGES(progress={pv},plan={cv})"));
                }
            }
        }
    }

    let plan_task_ids: HashSet<&str> = plan.tasks.iter().map(|t| t.id.as_str()).collect();
    for row in &progress.rows {
        if !plan_task_ids.contains(row.id.as_str()) {
            malformed_reasons.push(format!("unknown_task_in_progress({})", row.id));
        }
    }

    // Load dispatches & check progress.md active-dispatch contradictions.
    let dispatches = load_dispatch_records(&run_dir)?;
    let historical_artifacts = collect_historical_artifacts(&run_dir, &dispatches);

    // Combined ignore paths from initial_dirty_paths + --ignore-dirty-paths.
    let mut combined_ignore = progress.initial_dirty_paths.clone();
    if !opts.ignore_dirty_paths.trim().is_empty() {
        for p in split_path_csv_checked(opts.ignore_dirty_paths, "RUN_CHECK_FAIL", false, None)? {
            if !combined_ignore.contains(&p) {
                combined_ignore.push(p);
            }
        }
    }

    // Single-snapshot collection of TreeFingerprintMaps (reused by verify receipts, freshness, cache).
    let wt_maps = collect_tree_fingerprint_maps(&wt_root, &[], &combined_ignore, "")?;
    let mut diff_cache: HashMap<String, Vec<String>> = HashMap::new();
    let mut file_hash_cache: HashMap<PathBuf, String> = HashMap::new();

    let mut evidence_valid: Vec<String> = Vec::new();
    let mut evidence_stale: Vec<String> = Vec::new();
    let mut evidence_missing: Vec<String> = Vec::new();
    let mut evidence_failed: Vec<String> = Vec::new();
    let mut evidence_unproven: Vec<String> = Vec::new();
    let mut log_excerpts: BTreeMap<String, String> = BTreeMap::new();

    let pkt_id = opts.packet.trim();
    let is_packet_mode = !pkt_id.is_empty();

    // Validate research source manifests (caching SHA-256 across manifests in one snapshot).
    let pkt_sources: HashSet<String> = if is_packet_mode {
        plan.tasks
            .iter()
            .find(|t| t.id == pkt_id)
            .map(|t| t.sources.iter().cloned().collect())
            .unwrap_or_default()
    } else {
        HashSet::new()
    };
    let mut manifest_results: BTreeMap<String, ManifestInspection> = BTreeMap::new();
    let mut manifest_sources: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for src in &plan.sources {
        if is_packet_mode && !pkt_sources.contains(&src.source_id) {
            continue;
        }
        if let Some(m_path) = resolve_research_source_manifest(&plan, &run_dir, &src.source_id) {
            manifest_sources
                .entry(m_path)
                .or_default()
                .push(src.source_id.clone());
        }
    }
    let mut manifest_stale_cnt = 0usize;
    let mut manifest_missing_cnt = 0usize;
    let mut manifest_valid_cnt = 0usize;
    let mut changed_source_ids: BTreeSet<String> = BTreeSet::new();
    for sid in split_csv_list(opts.changed_sources_csv) {
        changed_source_ids.insert(sid);
    }
    for (m_path, sids) in &manifest_sources {
        let mut req_files = Vec::new();
        for sid in sids {
            if let Some(src) = plan.sources.iter().find(|s| &s.source_id == sid) {
                let lp = src.local_path.trim();
                if !lp.is_empty()
                    && !lp.eq_ignore_ascii_case("none")
                    && !lp.eq_ignore_ascii_case("tbd")
                {
                    req_files.push(lp.to_string());
                }
            }
        }
        let insp =
            inspect_manifest_with_hash_cache(&wt_root, m_path, &req_files, &mut file_hash_cache);
        match insp.status {
            "FRESH" => {
                manifest_valid_cnt += 1;
                evidence_valid.push(format!("manifest:{m_path}:{}f", insp.files.len()));
            }
            "STALE" => {
                manifest_stale_cnt += 1;
                evidence_stale.push(format!("manifest:{m_path}:{}", insp.detail));
                let mut mapped_any = false;
                for sid in sids {
                    if let Some(src) = plan.sources.iter().find(|s| &s.source_id == sid) {
                        let lp = normalize_path_value(&src.local_path);
                        if insp.stale_files.iter().any(|f| {
                            paths_equal_fs(&normalize_path_value(f), &lp, case_insensitive)
                        }) {
                            changed_source_ids.insert(sid.clone());
                            mapped_any = true;
                        }
                    }
                }
                if !mapped_any {
                    for sid in sids {
                        changed_source_ids.insert(sid.clone());
                    }
                }
            }
            _ => {
                manifest_missing_cnt += 1;
                evidence_missing.push(format!("manifest:{m_path}:{}", insp.detail));
                let mut mapped_any = false;
                for sid in sids {
                    if let Some(src) = plan.sources.iter().find(|s| &s.source_id == sid) {
                        let lp = normalize_path_value(&src.local_path);
                        if insp.missing_files.iter().any(|f| {
                            paths_equal_fs(&normalize_path_value(f), &lp, case_insensitive)
                        }) {
                            changed_source_ids.insert(sid.clone());
                            mapped_any = true;
                        }
                    }
                }
                if !mapped_any {
                    for sid in sids {
                        changed_source_ids.insert(sid.clone());
                    }
                }
            }
        }
        manifest_results.insert(m_path.clone(), insp);
    }

    // Validate optional context-cache artifacts (if present in {RUN_DIR}); skip in --packet mode.
    if !is_packet_mode {
        if let Ok(rd) = fs::read_dir(&run_dir) {
            let mut ctx_paths: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                        n.ends_with(".ctx")
                            || (n.starts_with("context-cache") && n.ends_with(".txt"))
                    })
                })
                .collect();
            ctx_paths.sort();
            for cp in ctx_paths {
                let cp_str = strip_windows_verbatim_prefix(&cp.to_string_lossy());
                let ci = inspect_context_cache_with_maps(
                    &wt_root,
                    &live_head,
                    &cp_str,
                    &combined_ignore,
                    &wt_maps,
                    &mut ancestry_cache,
                );
                match ci.status {
                    "FRESH" => evidence_valid.push(format!(
                        "context:{}:FRESH(anchor={},graph={})",
                        ci.scope_id, ci.anchor_status, ci.graph_index_status
                    )),
                    "STALE" => evidence_stale.push(format!(
                        "context:{}:STALE({},anchor={},graph={})",
                        ci.scope_id,
                        ci.reasons.join(","),
                        ci.anchor_status,
                        ci.graph_index_status
                    )),
                    _ => evidence_missing.push(format!("context:{cp_str}:{}", ci.detail)),
                }
            }
        }
    }

    // Validate review ledger if present (read-only); skip in --packet mode and reuse wt_maps.
    let ledger_path = run_dir.join("review-loop").join("ledger.md");
    let ledger_inspection: Option<LedgerInspection> = if !is_packet_mode && ledger_path.is_file() {
        let lp_str = strip_windows_verbatim_prefix(&ledger_path.to_string_lossy());
        let li = inspect_review_ledger_readonly(
            &wt_root,
            &lp_str,
            &combined_ignore,
            Some((&wt_maps, &live_head)),
        );
        match li.status {
            "PASS" => evidence_valid.push(format!(
                "review-ledger:PASS(indep={},cross_unit={},units={})",
                li.review_independence, li.cross_unit_status, li.unit_count
            )),
            "STALE" => evidence_stale.push(format!("review-ledger:{}", li.detail)),
            "BLOCKED" | "CORRUPT" => evidence_failed.push(format!("review-ledger:{}", li.detail)),
            _ => evidence_unproven.push(format!(
                "review-ledger:{}(blocking={})",
                li.detail,
                if li.blocking_units.is_empty() {
                    "none".to_string()
                } else {
                    li.blocking_units.join(",")
                }
            )),
        }
        Some(li)
    } else {
        None
    };

    // Active findings (read-only summary).
    let mut open_findings: Vec<String> = Vec::new();
    let findings_path = run_dir.join("findings.md");
    if findings_path.is_file() {
        if let Ok(f_raw) =
            read_nonlink_file_checked(&findings_path, "findings.md", "RUN_CHECK_FAIL")
        {
            for line in f_raw.lines() {
                let t = line.trim();
                if t.starts_with("- ") && !t.to_ascii_lowercase().contains("resolved") {
                    open_findings.push(t.trim_start_matches("- ").trim().to_string());
                }
            }
        }
    }

    // Check task contracts, completed proof, and verify/freshness reuse.
    let mut task_fps: BTreeMap<String, String> = BTreeMap::new();
    let mut changed_task_ids: BTreeSet<String> =
        split_csv_list(opts.changed_tasks_csv).into_iter().collect();
    let mut valid_completed_work: Vec<String> = Vec::new();
    let mut stale_or_unproven_work: Vec<String> = Vec::new();
    let mut proven_verified_outputs: Vec<String> = Vec::new();
    let mut unintegrated_tasks: Vec<String> = Vec::new();
    let mut integration_prereqs: Vec<String> = Vec::new();
    let mut missing_evidence_items: Vec<String> = Vec::new();
    let mut next_checks: Vec<String> = Vec::new();

    let mut seen_completed_commits: HashMap<String, String> = HashMap::new();
    for task in &plan.tasks {
        let fp = compute_task_contract_fp(&plan, task)?;
        task_fps.insert(task.id.clone(), fp.clone());

        let row_opt = progress.rows.iter().find(|r| r.id == task.id);
        let Some(row) = row_opt else {
            continue;
        };

        if !row.spec_fingerprint.is_empty() && row.spec_fingerprint != fp {
            changed_task_ids.insert(task.id.clone());
            stale_or_unproven_work.push(format!("{}:CONTRACT_FINGERPRINT_CHANGED", task.id));
            continue;
        }

        // Check blocked research claims linked to this unit.
        let unit_claims: Vec<_> = plan
            .claims
            .iter()
            .filter(|c| c.unit == task.id || task.claims.contains(&c.claim_id))
            .collect();
        let blocked_claim = unit_claims
            .iter()
            .find(|c| is_claim_blocked(&c.dispute_status, &c.class));
        if let Some(bc) = blocked_claim {
            evidence_unproven.push(format!(
                "{}:claim:{}:{}:{}",
                task.id, bc.claim_id, bc.dispute_status, bc.class
            ));
        }

        let is_done_or_ready = row.status == "completed"
            || row.integration == "output_ready"
            || row.integration == "integrated";
        if !is_done_or_ready {
            // Also check active freshness if approach_at_sha recorded.
            if !row.approach_at_sha.is_empty() && !row.watched_paths.is_empty() {
                let tb = if row.base_sha.is_empty() {
                    progress.run_base_sha.as_str()
                } else {
                    row.base_sha.as_str()
                };
                if let Err((msg, _)) = check_freshness_with_snapshot(
                    &wt_root,
                    &live_head,
                    &row.approach_at_sha,
                    tb,
                    &row.watched_paths,
                    &task.scope,
                    &combined_ignore,
                    &wt_maps.dirty_all,
                    &mut ancestry_cache,
                    &mut diff_cache,
                ) {
                    stale_or_unproven_work.push(format!("{}:{msg}", task.id));
                    changed_task_ids.insert(task.id.clone());
                }
            }
            continue;
        }

        // Never promote from checkpoint text alone! Verify commit ancestry, receipt, freshness, claims.
        let mut proof_ok = true;
        let mut proof_reasons: Vec<String> = Vec::new();
        let mut isolated_unintegrated = false;

        if blocked_claim.is_some() {
            proof_ok = false;
            proof_reasons.push("BLOCKED_RESEARCH_CLAIM".to_string());
        }
        if row.review.eq_ignore_ascii_case("blocked")
            || row.review.eq_ignore_ascii_case("fail")
            || row.review.eq_ignore_ascii_case("request_changes")
        {
            proof_ok = false;
            proof_reasons.push(format!("REVIEW_{}", row.review.to_ascii_uppercase()));
        }

        if row.integration == "integrated" && row.status != "completed" {
            proof_ok = false;
            proof_reasons.push("CONTRADICTORY_INTEGRATED_NOT_COMPLETED".to_string());
        }
        let requires_commit =
            (plan.kind == PlanKind::Ship && row.status == "completed" && !task.scope.is_empty())
                || (row.mode == "ISOLATED_WRITES"
                    && (row.status == "completed" || row.integration == "integrated"))
                || (plan.kind == PlanKind::ResearchShip
                    && row.status == "completed"
                    && matches!(row.phase.as_str(), "G" | "H" | "I" | "J" | "K")
                    && !task.scope.is_empty());
        if requires_commit && row.commit_shas.is_empty() {
            proof_ok = false;
            proof_reasons.push("MISSING_COMMIT_SHA".to_string());
        }

        // Ancestry checks on recorded commit SHA(s).
        if !row.commit_shas.is_empty() {
            for csha in &row.commit_shas {
                if !is_hex40(csha) {
                    proof_ok = false;
                    proof_reasons.push(format!("INVALID_COMMIT_SHA({csha})"));
                    continue;
                }
                if row.status == "completed" {
                    if let Some(prev_tid) = seen_completed_commits.get(csha) {
                        if prev_tid != &task.id {
                            proof_ok = false;
                            proof_reasons.push(format!("DUPLICATE_TASK_COMMIT({csha}:{prev_tid})"));
                        }
                    } else {
                        seen_completed_commits.insert(csha.clone(), task.id.clone());
                    }
                }
                if !progress.run_base_sha.is_empty()
                    && !cached_ancestry(&wt_root, &progress.run_base_sha, csha, &mut ancestry_cache)
                {
                    proof_ok = false;
                    proof_reasons.push(format!("COMMIT_NOT_DESCENDING_RUN_BASE({csha})"));
                }
                if !row.base_sha.is_empty()
                    && !cached_ancestry(&wt_root, &row.base_sha, csha, &mut ancestry_cache)
                {
                    proof_ok = false;
                    proof_reasons.push(format!("COMMIT_NOT_DESCENDING_TASK_BASE({csha})"));
                }
                if !cached_ancestry(&wt_root, csha, &live_head, &mut ancestry_cache) {
                    if row.mode == "ISOLATED_WRITES" {
                        isolated_unintegrated = true;
                        unintegrated_tasks.push(task.id.clone());
                        integration_prereqs.push(format!("integrate:{}:{csha}", task.id));
                    } else {
                        proof_ok = false;
                        proof_reasons.push(format!("COMMIT_NOT_ANCESTOR_OF_HEAD({csha})"));
                    }
                }
            }
        }

        // Freshness check if approach_at_sha recorded (unless unintegrated isolated worktree).
        if !isolated_unintegrated
            && !row.approach_at_sha.is_empty()
            && !row.watched_paths.is_empty()
        {
            let tb = if row.base_sha.is_empty() {
                progress.run_base_sha.as_str()
            } else {
                row.base_sha.as_str()
            };
            if let Err((msg, _)) = check_freshness_with_snapshot(
                &wt_root,
                &live_head,
                &row.approach_at_sha,
                tb,
                &row.watched_paths,
                &task.scope,
                &combined_ignore,
                &wt_maps.dirty_all,
                &mut ancestry_cache,
                &mut diff_cache,
            ) {
                proof_ok = false;
                proof_reasons.push(msg);
            }
        }

        // Receipt / manifest proof verification.
        let need_verify_receipt = plan.kind == PlanKind::Ship
            || matches!(row.phase.as_str(), "G" | "H" | "I" | "J" | "K" | "");
        if let Some(rcpt_path) = find_task_receipt_candidate(&run_dir, Some(row), &task.id) {
            let rcpt_str = strip_windows_verbatim_prefix(&rcpt_path.to_string_lossy());
            let target_sha = if row.integration == "output_ready" && row.commit_shas.is_empty() {
                ""
            } else {
                row.commit_shas.last().map(String::as_str).unwrap_or("")
            };
            let rel_csv = task.scope.join(",");
            let (vr, sum_opt) = test_verify_receipt_with_maps(
                &wt_root,
                &rcpt_str,
                &combined_ignore,
                &task.verification,
                &rel_csv,
                target_sha,
                "",
                target_sha.is_empty(),
                target_sha.is_empty().then_some(&wt_maps),
                Some(&live_head),
            );
            if vr.code == 0 {
                let task_ok = sum_opt.as_ref().map_or(true, |s| {
                    s.task_id.eq_ignore_ascii_case(&task.id)
                        || matches!(s.task_id.to_ascii_lowercase().as_str(), "full" | "batch")
                });
                if task_ok {
                    evidence_valid.push(format!("{}:verify:{}", task.id, rcpt_str));
                } else {
                    let got_id = sum_opt.map(|s| s.task_id).unwrap_or_default();
                    proof_ok = false;
                    proof_reasons.push(format!("VERIFY_TASK_MISMATCH(got={got_id})"));
                    evidence_unproven.push(format!("{}:verify:task_mismatch({got_id})", task.id));
                }
            } else {
                proof_ok = false;
                proof_reasons.push(vr.message.clone());
                if vr.message.starts_with("VERIFY_FAILED") {
                    if let Some(sum) = sum_opt {
                        evidence_failed.push(format!(
                            "{}:{}(receipt_task={},status={},exit={},kind={},log={})",
                            task.id,
                            vr.message,
                            sum.task_id,
                            sum.status,
                            sum.exit_code,
                            sum.failure_kind,
                            sum.log_path
                        ));
                        if opts.include_logs {
                            if let Some(exc) = read_compact_log_excerpt(&wt_root, &sum.log_path, 35)
                            {
                                log_excerpts.insert(task.id.clone(), exc);
                            }
                        }
                    } else {
                        evidence_failed.push(format!("{}:{}", task.id, vr.message));
                    }
                } else if vr.message.starts_with("VERIFY_STALE") {
                    evidence_stale.push(format!("{}:{}", task.id, vr.message));
                } else {
                    evidence_unproven.push(format!("{}:{}", task.id, vr.message));
                }
            }
        } else if need_verify_receipt {
            proof_ok = false;
            proof_reasons.push("MISSING_VERIFY_RECEIPT".to_string());
            evidence_missing.push(format!("{}:verify:missing", task.id));
            missing_evidence_items.push(format!("{}:verify_receipt", task.id));
            next_checks.push(format!(
                "b3 guard verify-run --repo-root {} --task-id {} --verify-cmd \"{}\" --receipt-path {}/evidence/{}.verify",
                wt_root.display(),
                task.id,
                task.verification,
                run_dir.display(),
                task.id
            ));
        } else if plan.kind == PlanKind::ResearchShip {
            // Research stages C..F require non-empty valid source manifests / evidence_refs.
            let mut has_manifest_proof = false;
            for sid in &task.sources {
                if let Some(mp) = resolve_research_source_manifest(&plan, &run_dir, sid) {
                    if let Some(insp) = manifest_results.get(&mp) {
                        if insp.status == "FRESH" {
                            has_manifest_proof = true;
                        } else {
                            proof_ok = false;
                            proof_reasons.push(format!("SOURCE_MANIFEST_{}({sid})", insp.status));
                        }
                    }
                }
            }
            if !has_manifest_proof && row.evidence_refs.is_empty() {
                proof_ok = false;
                proof_reasons.push("MISSING_RESEARCH_EVIDENCE_REF".to_string());
                evidence_missing.push(format!("{}:evidence_refs:missing", task.id));
                missing_evidence_items.push(format!("{}:evidence_ref", task.id));
            }
        }

        if proof_ok {
            let eff_int = if isolated_unintegrated || row.integration == "output_ready" {
                "output_ready"
            } else if row.status == "completed" {
                "integrated"
            } else {
                "output_ready"
            };
            if plan.kind == PlanKind::ResearchShip && !row.phase.is_empty() {
                proven_verified_outputs.push(format!("{}={}:{eff_int}", task.id, row.phase));
            } else {
                proven_verified_outputs.push(format!("{}={eff_int}", task.id));
            }
            if eff_int == "integrated" {
                valid_completed_work.push(task.id.clone());
            } else if row.integration == "output_ready" && !isolated_unintegrated {
                integration_prereqs.push(format!("commit_shared:{}", task.id));
            }
        } else {
            stale_or_unproven_work.push(format!("{}:{}", task.id, proof_reasons.join("+")));
            if proof_reasons
                .iter()
                .any(|r| r.contains("STALE") || r.contains("CHANGED"))
            {
                changed_task_ids.insert(task.id.clone());
            }
        }
    }

    // Reconcile active dispatches, host worker status, and active writer reservations (WS3).
    let mut active_task_set: BTreeSet<String> = BTreeSet::new();
    let mut active_specs_vec: Vec<String> = Vec::new();
    let mut active_reads_vec: Vec<String> = Vec::new();
    let mut reservations: Vec<ReservationSummary> = Vec::new();

    for rec in dispatches.iter().filter(|r| r.state == "active") {
        let host_state = lookup_host_state(&host_map, &rec.task_id, &rec.agent_id);
        let cur_fp = task_fps.get(&rec.task_id).map(String::as_str).unwrap_or("");
        let fp_matches = !cur_fp.is_empty() && cur_fp == rec.dispatch_fingerprint;
        let cls = if host_state == HostWorkerState::Exited {
            "AWAITING_HOST_EXIT_RECORD".to_string()
        } else if fp_matches && rec.dispatch_plan_version != plan.version {
            "UNAFFECTED_ACTIVE_ACROSS_BUMP".to_string()
        } else if fp_matches {
            "ACTIVE_VALID".to_string()
        } else {
            "STALE_ACTIVE_WRITER".to_string()
        };
        active_task_set.insert(rec.task_id.clone());
        if !rec.write_paths.is_empty() {
            active_specs_vec.push(format!("{}={}", rec.task_id, rec.write_paths.join(",")));
        }
        if !rec.read_paths.is_empty() {
            active_reads_vec.push(format!("{}={}", rec.task_id, rec.read_paths.join(",")));
        }
        reservations.push(ReservationSummary {
            task_id: rec.task_id.clone(),
            agent_id: rec.agent_id.clone(),
            mode: rec.mode.clone(),
            worker_root: rec.worker_root.clone(),
            dispatch_plan_version: rec.dispatch_plan_version.clone(),
            dispatch_fingerprint: rec.dispatch_fingerprint.clone(),
            host_state,
            classification: cls,
            write_paths: rec.write_paths.clone(),
            read_paths: rec.read_paths.clone(),
        });
    }

    // Check progress.md in_progress rows & Research Active dispatch table for contradictions/unrecorded active writers.
    for row in &progress.rows {
        if let Some(rec) = dispatches
            .iter()
            .find(|r| r.state == "active" && r.task_id == row.id)
        {
            if row.status == "in_progress"
                && ((!row.impl_agent.is_empty() && row.impl_agent != rec.agent_id)
                    || (!row.dispatch_plan_version.is_empty()
                        && row.dispatch_plan_version != rec.dispatch_plan_version)
                    || (!row.dispatch_fingerprint.is_empty()
                        && row.dispatch_fingerprint != rec.dispatch_fingerprint))
            {
                malformed_reasons.push(format!("contradictory_progress_dispatch({})", row.id));
            }
            continue;
        }
        if row.status == "in_progress" && !active_task_set.contains(&row.id) {
            if !row.impl_agent.is_empty() && !row.dispatch_fingerprint.is_empty() {
                let host_state = lookup_host_state(&host_map, &row.id, &row.impl_agent);
                let cur_fp = task_fps.get(&row.id).map(String::as_str).unwrap_or("");
                let cls = if !cur_fp.is_empty() && cur_fp == row.dispatch_fingerprint {
                    "PROGRESS_ACTIVE_NO_DISPATCH_FILE".to_string()
                } else {
                    "STALE_PROGRESS_ACTIVE_WRITER".to_string()
                };
                let wr_eff = if row.worker_root.is_empty() {
                    wt_id.top_norm.clone()
                } else {
                    row.worker_root.clone()
                };
                let writes = if !row.scope.is_empty() {
                    row.scope.clone()
                } else {
                    plan.tasks
                        .iter()
                        .find(|t| t.id == row.id)
                        .map(|t| t.scope.clone())
                        .unwrap_or_default()
                };
                active_task_set.insert(row.id.clone());
                if !writes.is_empty() {
                    active_specs_vec.push(format!("{}={}", row.id, writes.join(",")));
                }
                reservations.push(ReservationSummary {
                    task_id: row.id.clone(),
                    agent_id: row.impl_agent.clone(),
                    mode: if row.mode.is_empty() {
                        "SHARED_DISJOINT_WRITES".to_string()
                    } else {
                        row.mode.clone()
                    },
                    worker_root: wr_eff,
                    dispatch_plan_version: row.dispatch_plan_version.clone(),
                    dispatch_fingerprint: row.dispatch_fingerprint.clone(),
                    host_state,
                    classification: cls,
                    write_paths: writes,
                    read_paths: row.read_only_deps.clone(),
                });
            } else {
                malformed_reasons.push(format!(
                    "contradictory_in_progress_missing_dispatch({})",
                    row.id
                ));
            }
        }
    }
    for at in &progress.active_table_rows {
        if let Some(rec) = dispatches
            .iter()
            .find(|r| r.state == "active" && r.task_id == at.work_id)
        {
            if (!at.subagent_id.is_empty() && at.subagent_id != rec.agent_id)
                || (!at.phase.is_empty() && !rec.stage.is_empty() && at.phase != rec.stage)
                || (!at.dispatch_fingerprint.is_empty()
                    && at.dispatch_fingerprint != rec.dispatch_fingerprint)
            {
                malformed_reasons.push(format!(
                    "contradictory_active_dispatch_table({})",
                    at.work_id
                ));
            }
        } else if !active_task_set.contains(&at.work_id) && !at.subagent_id.is_empty() {
            let host_state = lookup_host_state(&host_map, &at.work_id, &at.subagent_id);
            active_task_set.insert(at.work_id.clone());
            if !at.write_paths.is_empty() {
                active_specs_vec.push(format!("{}={}", at.work_id, at.write_paths.join(",")));
            }
            if !at.read_paths.is_empty() {
                active_reads_vec.push(format!("{}={}", at.work_id, at.read_paths.join(",")));
            }
            reservations.push(ReservationSummary {
                task_id: at.work_id.clone(),
                agent_id: at.subagent_id.clone(),
                mode: "SHARED_DISJOINT_WRITES".to_string(),
                worker_root: wt_id.top_norm.clone(),
                dispatch_plan_version: at.dispatch_plan_version.clone(),
                dispatch_fingerprint: at.dispatch_fingerprint.clone(),
                host_state,
                classification: "ACTIVE_TABLE_RESERVATION".to_string(),
                write_paths: at.write_paths.clone(),
                read_paths: at.read_paths.clone(),
            });
        }
    }

    // Reuse plan.rs graph + selective invalidation!
    let verified_outputs_csv = proven_verified_outputs.join(",");
    let active_tasks_csv: String = active_task_set
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .join(",");
    let completed_tasks_csv = valid_completed_work.join(",");

    let baseline = if !opts.baseline_plan_path.trim().is_empty() {
        let state_root = resolve_repo_state_root_for_wt(&wt_root)?;
        let bp_text = read_checked_baseline_file(
            &wt_root,
            &state_root,
            opts.baseline_plan_path,
            "--baseline-plan",
        )?;
        let be_text = if !opts.baseline_evidence_index_path.trim().is_empty() {
            Some(read_checked_baseline_file(
                &wt_root,
                &state_root,
                opts.baseline_evidence_index_path,
                "--baseline-evidence-index",
            )?)
        } else {
            None
        };
        let bp = parse_plan_markdown(&bp_text, be_text.as_deref());
        validate_plan(&bp, &progress.mode)?;
        Some(bp)
    } else {
        None
    };

    let changed_tasks_joined = changed_task_ids
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .join(",");
    let changed_sources_joined = changed_source_ids
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .join(",");
    let graph: GraphComputation = compute_graph(
        &plan,
        &verified_outputs_csv,
        &active_tasks_csv,
        &completed_tasks_csv,
    )?;
    let plan_opts = PlanCheckOptions {
        changed_tasks_csv: &changed_tasks_joined,
        changed_reqs_csv: opts.changed_reqs_csv,
        changed_contracts_csv: opts.changed_contracts_csv,
        changed_sources_csv: &changed_sources_joined,
        changed_claims_csv: opts.changed_claims_csv,
        changed_paths_csv: opts.changed_paths_csv,
        mode: &progress.mode,
        ..Default::default()
    };
    let inv: InvalidationReport =
        compute_invalidation(&plan, &graph, baseline.as_ref(), &plan_opts)?;

    // Separate direct vs transitive invalidations & compute final eligibility + reservations.
    let inv_by_id: BTreeMap<&str, (&str, &str)> = inv
        .items
        .iter()
        .map(|i| (i.id.as_str(), (i.kind, i.stage)))
        .collect();
    let affected_transitive_deps: Vec<String> = inv
        .items
        .iter()
        .filter(|i| i.kind != "direct")
        .map(|i| format!("{}:{}", i.id, i.stage))
        .collect();

    let mut eligible_candidates: Vec<String> = Vec::new();
    let mut blocked_tasks: Vec<(String, String)> = Vec::new();
    let active_reserved_ids: HashSet<&str> =
        reservations.iter().map(|r| r.task_id.as_str()).collect();
    valid_completed_work.retain(|id| !active_reserved_ids.contains(id.as_str()));

    for g in &graph.tasks {
        if let Some(res) = reservations.iter().find(|r| r.task_id == g.id) {
            blocked_tasks.push((
                g.id.clone(),
                format!(
                    "ACTIVE_WRITER_RESERVATION({}:{})",
                    res.agent_id,
                    res.host_state.as_str()
                ),
            ));
            continue;
        }
        if valid_completed_work.contains(&g.id) {
            continue;
        }
        let row_blocked = progress
            .rows
            .iter()
            .find(|r| r.id == g.id)
            .is_some_and(|r| r.status == "blocked");
        if row_blocked {
            blocked_tasks.push((g.id.clone(), "CHECKPOINT_BLOCKED".to_string()));
            continue;
        }
        if let Some(task) = plan.tasks.iter().find(|t| t.id == g.id) {
            let shared_writer_overlap = reservations.iter().find(|res| {
                paths_equal_fs(&res.worker_root, &wt_id.top_norm, case_insensitive)
                    && (any_path_list_overlaps(&task.scope, &res.write_paths, case_insensitive)
                        .is_some()
                        || any_path_list_overlaps(
                            &task.watched_paths,
                            &res.write_paths,
                            case_insensitive,
                        )
                        .is_some()
                        || any_path_list_overlaps(&task.scope, &res.read_paths, case_insensitive)
                            .is_some())
            });
            if let Some(res) = shared_writer_overlap {
                blocked_tasks.push((
                    g.id.clone(),
                    format!(
                        "ACTIVE_WRITER_PATH_OVERLAP({}:{})",
                        res.task_id, res.agent_id
                    ),
                ));
                continue;
            }
        }
        let claim_blocked = plan.claims.iter().any(|c| {
            (c.unit == g.id
                || plan
                    .tasks
                    .iter()
                    .any(|t| t.id == g.id && t.claims.contains(&c.claim_id)))
                && is_claim_blocked(&c.dispute_status, &c.class)
        });
        if claim_blocked {
            blocked_tasks.push((g.id.clone(), "CLAIM_DISPUTED_OR_WITHHELD".to_string()));
            continue;
        }
        if g.status == "eligible" {
            if let Some((_, stage)) = inv_by_id.get(g.id.as_str()) {
                blocked_tasks.push((
                    g.id.clone(),
                    format!("INVALIDATED_NEEDS_RESET(stage={stage})"),
                ));
            } else {
                eligible_candidates.push(g.id.clone());
            }
        } else if g.status == "blocked" {
            blocked_tasks.push((g.id.clone(), g.reason.clone()));
        }
    }

    // Early exit for compact Context Packet mode (--packet <task_id>, WS4):
    // skips full worktree health / ledger / unrelated-ctx scanning (P01).
    if is_packet_mode {
        let Some(task) = plan.tasks.iter().find(|t| t.id == pkt_id) else {
            return Err(fail(
                format!("RUN_CHECK_FAIL: unknown task/unit '{pkt_id}' for --packet"),
                1,
            ));
        };
        let stamp_after =
            capture_run_snapshot_stamp(&wt_root, &run_dir, &plan_file, &ev_index_file)?;
        let snapshot_stable = stamp_before == stamp_after;
        return format_context_packet(
            opts,
            &run_dir,
            &target_run_id,
            &plan,
            &progress,
            task,
            task_fps.get(&task.id).map(String::as_str).unwrap_or(""),
            &graph,
            &reservations,
            &blocked_tasks,
            &manifest_results,
            snapshot_stable,
            fmt,
        );
    }

    // Worker result acceptance check (--accept-result) reusing immutable dispatch + current contracts.
    let accept_decision: Option<Result<(), String>> = accept_spec.as_ref().map(|spec| {
        let Some(task) = plan.tasks.iter().find(|t| t.id == spec.task_id) else {
            return Err("UNKNOWN_TASK".to_string());
        };
        let norm_spec_wr = if spec.worker_root.is_empty() {
            String::new()
        } else {
            if has_control_chars(&spec.worker_root)
                || is_unc_or_network_path(&spec.worker_root, Path::new(&spec.worker_root))
            {
                return Err("INVALID_WORKER_ROOT".to_string());
            }
            match resolve_safe_worktree_identity(
                &spec.worker_root,
                "missing_worker_root",
                "worker_root_not_git",
                false,
            ) {
                Ok(id) => id.top_norm,
                Err(_) => return Err("INVALID_WORKER_ROOT".to_string()),
            }
        };
        if let Some(rec) = dispatches
            .iter()
            .find(|r| r.task_id == spec.task_id && r.agent_id == spec.agent_id)
        {
            if rec.state != "active" {
                return Err("DISPATCH_ALREADY_EXITED".to_string());
            }
            if rec.dispatch_plan_version != spec.version
                || rec.dispatch_fingerprint != spec.fp
                || rec.worker_root.is_empty()
                || (!spec.stage.is_empty() && !rec.stage.is_empty() && rec.stage != spec.stage)
                || (!spec.mode.is_empty() && rec.mode != spec.mode)
                || (!norm_spec_wr.is_empty()
                    && !paths_equal_fs(&rec.worker_root, &norm_spec_wr, case_insensitive))
            {
                return Err("DISPATCH_IDENTITY_MISMATCH".to_string());
            }
        } else if dispatches
            .iter()
            .any(|r| r.state == "active" && r.task_id == spec.task_id)
        {
            return Err("DISPATCH_IDENTITY_MISMATCH".to_string());
        } else {
            return Err("NO_DISPATCH_RECORD".to_string());
        }
        if let Some((_, stage)) = inv_by_id.get(spec.task_id.as_str()) {
            return Err(format!("TASK_INVALIDATED(stage={stage})"));
        }
        let cur_fp = task_fps.get(&task.id).map(String::as_str).unwrap_or("");
        if cur_fp != spec.fp {
            return Err("CONTRACT_FINGERPRINT_MISMATCH".to_string());
        }
        Ok(())
    });

    // Worktree health report (WS6, read-only).
    let wt_hints = build_worktree_hints_for_run(
        &layout,
        &run_dir,
        &target_run_id,
        Some(&progress),
        Some(&dispatches),
        &unintegrated_tasks,
    )?;
    let wt_report: WorktreeHealthReport =
        inspect_worktrees_health(opts.repo_root, &wt_hints.0, &combined_ignore)?;

    // Re-verify optimistic snapshot stability right before classifying final status (WS5).
    let stamp_after = capture_run_snapshot_stamp(&wt_root, &run_dir, &plan_file, &ev_index_file)?;
    let snapshot_stable = stamp_before == stamp_after;
    if !snapshot_stable {
        identity_blockers.push("CONCURRENT_STATE_CHANGE".to_string());
    }

    let needs_attention = !snapshot_stable
        || !identity_blockers.is_empty()
        || !malformed_reasons.is_empty()
        || !stale_or_unproven_work.is_empty()
        || !evidence_stale.is_empty()
        || !evidence_missing.is_empty()
        || !evidence_failed.is_empty()
        || !inv.items.is_empty()
        || wt_report.dirty_or_unintegrated_count > 0
        || wt_report.orphaned_or_missing_count > 0
        || matches!(accept_decision, Some(Err(_)));

    // Governance state separation (never conflate distinct domains).
    let research_state = if plan.kind == PlanKind::Ship {
        "NOT_APPLICABLE"
    } else if plan
        .claims
        .iter()
        .any(|c| is_claim_blocked(&c.dispute_status, &c.class))
    {
        "DISPUTED_OR_WITHHELD"
    } else if manifest_stale_cnt > 0 || manifest_missing_cnt > 0 {
        "STALE_OR_MISSING_EVIDENCE"
    } else if manifest_valid_cnt > 0 {
        "EVIDENCE_VALIDATED"
    } else {
        "UNVERIFIED"
    };
    let engineering_state = if !evidence_failed.is_empty()
        || !identity_blockers.is_empty()
        || !malformed_reasons.is_empty()
    {
        "FAILED_OR_BLOCKED"
    } else if valid_completed_work.len() == plan.tasks.len()
        && !plan.tasks.is_empty()
        && ledger_inspection
            .as_ref()
            .is_some_and(|l| l.status == "PASS")
    {
        "VERIFIED_AND_REVIEWED"
    } else if !valid_completed_work.is_empty() {
        "PARTIAL_VERIFIED"
    } else {
        "IN_PROGRESS_OR_UNVERIFIED"
    };
    let editorial_authority_state = match ledger_inspection.as_ref() {
        Some(l) if l.status == "PASS" && l.review_independence == "SINGLE_AGENT_LIMIT" => {
            "LEDGER_SINGLE_AGENT_LIMIT"
        }
        Some(l) if l.status == "PASS" => "LEDGER_PASS",
        Some(l) => l.status,
        None => "UNREVIEWED",
    };
    let merge_state = if progress.merge_status.is_empty() {
        "NONE"
    } else {
        progress.merge_status.as_str()
    };
    let release_state = if progress.run_status == "PASS"
        && !needs_attention
        && valid_completed_work.len() == plan.tasks.len()
        && !plan.tasks.is_empty()
    {
        "CANDIDATE_READY"
    } else {
        "NOT_READY"
    };
    let exit_code = if needs_attention { 2 } else { 0 };
    let header_tag = if !snapshot_stable {
        "CONCURRENT_STATE_CHANGE"
    } else if !identity_blockers.is_empty() || !malformed_reasons.is_empty() {
        "RUN_BLOCKED"
    } else if needs_attention {
        "RUN_ATTENTION"
    } else {
        "RUN_OK"
    };

    if fmt.eq_ignore_ascii_case("json") {
        let json_obj = |pairs: Vec<(&str, JsonValue)>| -> JsonValue {
            JsonValue::obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
        };
        let json_arr = |items: &[String]| -> JsonValue {
            JsonValue::Array(items.iter().map(JsonValue::str).collect())
        };
        let mut root_fields = vec![
            ("status", JsonValue::str(header_tag)),
            ("run_id", JsonValue::str(&target_run_id)),
            ("namespace", JsonValue::str(plan.kind.as_str())),
            ("plan_version", JsonValue::str(&plan.version)),
            ("live_head", JsonValue::str(&live_head)),
            ("snapshot_stable", JsonValue::Bool(snapshot_stable)),
            ("ownership_status", JsonValue::str(&ownership_status)),
            ("can_adopt", JsonValue::Bool(can_adopt)),
            (
                "governance",
                json_obj(vec![
                    ("research", JsonValue::str(research_state)),
                    ("engineering", JsonValue::str(engineering_state)),
                    (
                        "editorial_authority",
                        JsonValue::str(editorial_authority_state),
                    ),
                    ("release", JsonValue::str(release_state)),
                    ("merge", JsonValue::str(merge_state)),
                    ("runtime", JsonValue::str("NOT_VERIFIED")),
                    ("deployment", JsonValue::str("NOT_VERIFIED")),
                ]),
            ),
            ("valid_completed_work", json_arr(&valid_completed_work)),
            ("stale_or_unproven_work", json_arr(&stale_or_unproven_work)),
            (
                "affected_transitive_deps",
                json_arr(&affected_transitive_deps),
            ),
            ("eligible_candidates", json_arr(&eligible_candidates)),
            (
                "blocked_tasks",
                JsonValue::Array(
                    blocked_tasks
                        .iter()
                        .map(|(id, r)| {
                            json_obj(vec![
                                ("id", JsonValue::str(id)),
                                ("reason", JsonValue::str(r)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "active_reservations",
                JsonValue::Array(
                    reservations
                        .iter()
                        .map(|r| {
                            json_obj(vec![
                                ("task_id", JsonValue::str(&r.task_id)),
                                ("agent_id", JsonValue::str(&r.agent_id)),
                                ("mode", JsonValue::str(&r.mode)),
                                ("worker_root", JsonValue::str(&r.worker_root)),
                                (
                                    "dispatch_plan_version",
                                    JsonValue::str(&r.dispatch_plan_version),
                                ),
                                (
                                    "dispatch_fingerprint",
                                    JsonValue::str(&r.dispatch_fingerprint),
                                ),
                                ("host_status", JsonValue::str(r.host_state.as_str())),
                                ("classification", JsonValue::str(&r.classification)),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "active_specs",
                if active_specs_vec.is_empty() {
                    JsonValue::str("none")
                } else {
                    JsonValue::str(active_specs_vec.join(";"))
                },
            ),
            (
                "active_reads",
                if active_reads_vec.is_empty() {
                    JsonValue::str("none")
                } else {
                    JsonValue::str(active_reads_vec.join(";"))
                },
            ),
            (
                "evidence",
                json_obj(vec![
                    ("valid", json_arr(&evidence_valid)),
                    ("stale", json_arr(&evidence_stale)),
                    ("missing", json_arr(&evidence_missing)),
                    ("failed", json_arr(&evidence_failed)),
                    ("unproven", json_arr(&evidence_unproven)),
                ]),
            ),
            ("historical_artifacts", json_arr(&historical_artifacts)),
            ("integration_prereqs", json_arr(&integration_prereqs)),
            ("next_checks", json_arr(&next_checks)),
            ("identity_blockers", json_arr(&identity_blockers)),
            ("malformed_reasons", json_arr(&malformed_reasons)),
            (
                "worktrees",
                JsonValue::Array(
                    wt_report
                        .entries
                        .iter()
                        .map(|w| {
                            json_obj(vec![
                                ("root", JsonValue::str(&w.root)),
                                ("class", JsonValue::str(w.class.as_str())),
                                ("cleanup_candidate", JsonValue::Bool(w.cleanup_candidate)),
                                ("is_dirty", JsonValue::Bool(w.is_dirty)),
                                (
                                    "integrated_into_parent",
                                    JsonValue::Bool(w.integrated_into_parent),
                                ),
                                ("owners", json_arr(&w.owner_tasks)),
                                ("reasons", json_arr(&w.reasons)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ];
        if let Some(ref dec) = accept_decision {
            let v = match dec {
                Ok(()) => "RESULT_ACCEPT".to_string(),
                Err(r) => format!("RESULT_REJECT:{r}"),
            };
            root_fields.push(("result_acceptance", JsonValue::str(v)));
        }
        if opts.include_logs && !log_excerpts.is_empty() {
            root_fields.push((
                "log_excerpts",
                json_obj(
                    log_excerpts
                        .iter()
                        .map(|(k, v)| (k.as_str(), JsonValue::str(v)))
                        .collect(),
                ),
            ));
        }
        return Ok((json_obj(root_fields).to_json_string(), exit_code));
    }

    // Compact output.
    let join_or_none = |v: &[String]| -> String {
        if v.is_empty() {
            "none".to_string()
        } else {
            sanitize_line_val(&v.join(","))
        }
    };
    let mut lines = Vec::new();
    lines.push(format!(
        "{header_tag}: run={} ns={} plan_v={} head={} ownership={ownership_status} can_adopt={can_adopt} snapshot_stable={snapshot_stable}",
        sanitize_line_val(&target_run_id),
        plan.kind.as_str(),
        sanitize_line_val(&plan.version),
        sanitize_line_val(&live_head),
    ));
    lines.push(format!(
        "states=research:{research_state}|engineering:{engineering_state}|editorial:{editorial_authority_state}|release:{release_state}|merge:{}|runtime:NOT_VERIFIED|deployment:NOT_VERIFIED",
        sanitize_line_val(merge_state),
    ));
    lines.push(format!(
        "valid_completed={}",
        join_or_none(&valid_completed_work)
    ));
    lines.push(format!(
        "stale_or_unproven={}",
        join_or_none(&stale_or_unproven_work)
    ));
    lines.push(format!(
        "affected_transitive={}",
        join_or_none(&affected_transitive_deps)
    ));
    lines.push(format!("eligible={}", join_or_none(&eligible_candidates)));
    lines.push(format!(
        "active_specs={}",
        if active_specs_vec.is_empty() {
            "none".to_string()
        } else {
            sanitize_line_val(&active_specs_vec.join(";"))
        }
    ));
    lines.push(format!(
        "active_reads={}",
        if active_reads_vec.is_empty() {
            "none".to_string()
        } else {
            sanitize_line_val(&active_reads_vec.join(";"))
        }
    ));
    lines.push(format!(
        "integration_prereqs={}",
        join_or_none(&integration_prereqs)
    ));
    lines.push(format!(
        "evidence=valid:{}|stale:{}|missing:{}|failed:{}|unproven:{}|historical:{}",
        evidence_valid.len(),
        evidence_stale.len(),
        evidence_missing.len(),
        evidence_failed.len(),
        evidence_unproven.len(),
        historical_artifacts.len()
    ));
    if !evidence_stale.is_empty() {
        lines.push(format!(
            "evidence_stale={}",
            sanitize_line_val(&evidence_stale.join(";"))
        ));
    }
    if !evidence_missing.is_empty() {
        lines.push(format!(
            "evidence_missing={}",
            sanitize_line_val(&evidence_missing.join(";"))
        ));
    }
    if !evidence_failed.is_empty() {
        lines.push(format!(
            "evidence_failed={}",
            sanitize_line_val(&evidence_failed.join(";"))
        ));
    }
    if !evidence_unproven.is_empty() {
        lines.push(format!(
            "evidence_unproven={}",
            sanitize_line_val(&evidence_unproven.join(";"))
        ));
    }
    if opts.include_logs {
        for (tid, exc) in &log_excerpts {
            lines.push(format!(
                "log_excerpt|{}|{}",
                sanitize_line_val(tid),
                strip_unsafe_control_chars(exc)
                    .replace('\r', "")
                    .replace('\n', "\\n")
            ));
        }
    }
    for (tid, reason) in &blocked_tasks {
        lines.push(format!(
            "blocked|{}|reason={}",
            sanitize_line_val(tid),
            sanitize_line_val(reason)
        ));
    }
    for res in &reservations {
        lines.push(format!(
            "reservation|{}|agent={}|mode={}|v={}|fp={}|host={}|class={}",
            sanitize_line_val(&res.task_id),
            sanitize_line_val(&res.agent_id),
            sanitize_line_val(&res.mode),
            sanitize_line_val(&res.dispatch_plan_version),
            sanitize_line_val(&res.dispatch_fingerprint),
            sanitize_line_val(res.host_state.as_str()),
            sanitize_line_val(&res.classification)
        ));
    }
    if let Some(ref dec) = accept_decision {
        match dec {
            Ok(()) => lines.push("result_acceptance=RESULT_ACCEPT".to_string()),
            Err(r) => lines.push(format!(
                "result_acceptance=RESULT_REJECT:{}",
                sanitize_line_val(r)
            )),
        }
    }
    if !identity_blockers.is_empty() {
        lines.push(format!(
            "identity_blockers={}",
            sanitize_line_val(&identity_blockers.join(";"))
        ));
    }
    if !malformed_reasons.is_empty() {
        lines.push(format!(
            "malformed={}",
            sanitize_line_val(&malformed_reasons.join(";"))
        ));
    }
    if !open_findings.is_empty() {
        lines.push(format!("open_findings={}", open_findings.len()));
    }
    if !next_checks.is_empty() {
        lines.push(format!(
            "next_checks={}",
            sanitize_line_val(&next_checks.join(";"))
        ));
    }
    lines.push(format!(
        "worktree_health=active_owned:{}|completed_integrated:{}|dirty_or_unintegrated:{}|orphaned_or_missing:{}|cleanup_candidates:{}",
        wt_report.active_owned_count,
        wt_report.completed_integrated_count,
        wt_report.dirty_or_unintegrated_count,
        wt_report.orphaned_or_missing_count,
        wt_report.cleanup_candidate_count
    ));
    if opts.include_worktrees {
        let (wt_out, _) = format_worktree_health_report(&wt_report, "compact");
        for l in wt_out.lines().skip(1) {
            lines.push(l.to_string());
        }
    }
    Ok((lines.join("\n"), exit_code))
}

#[allow(clippy::too_many_arguments)]
fn format_context_packet(
    opts: &RunCheckOptions<'_>,
    run_dir: &Path,
    run_id: &str,
    plan: &CanonicalPlan,
    progress: &ParsedProgress,
    task: &PlanTask,
    contract_fp: &str,
    graph: &GraphComputation,
    reservations: &[ReservationSummary],
    blocked_tasks: &[(String, String)],
    manifest_results: &BTreeMap<String, ManifestInspection>,
    snapshot_stable: bool,
    fmt: &str,
) -> Result<(String, i32), B3Error> {
    if !snapshot_stable {
        return Err(fail(
            "CONCURRENT_STATE_CHANGE: run state mutated while building packet",
            2,
        ));
    }
    let row_opt = progress.rows.iter().find(|r| r.id == task.id);
    let active_res = reservations.iter().find(|r| r.task_id == task.id);
    let blocked_reason = blocked_tasks
        .iter()
        .find(|(id, _)| id == &task.id)
        .map(|(_, r)| r.clone());

    let mut owned_paths = task.scope.clone();
    if let Some(r) = row_opt {
        for s in &r.scope {
            if !owned_paths.contains(s) {
                owned_paths.push(s.clone());
            }
        }
    }
    let mut read_only_paths = task.watched_paths.clone();
    for c in &task.consumed_outputs {
        if !read_only_paths.contains(c) {
            read_only_paths.push(c.clone());
        }
    }
    if let Some(r) = row_opt {
        for ro in &r.read_only_deps {
            if !read_only_paths.contains(ro) {
                read_only_paths.push(ro.clone());
            }
        }
    }

    let g_info = graph.tasks.iter().find(|g| g.id == task.id);
    let prereq_outputs: Vec<String> = g_info
        .map(|g| {
            g.prereqs_direct
                .iter()
                .map(|pid| {
                    let prow = progress.rows.iter().find(|r| &r.id == pid);
                    let int = prow
                        .map(|r| r.integration.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("pending");
                    let rcpt = find_task_receipt_candidate(run_dir, prow, pid)
                        .map(|p| strip_windows_verbatim_prefix(&p.to_string_lossy()))
                        .unwrap_or_else(|| "none".to_string());
                    format!("{pid}:{int}:{rcpt}")
                })
                .collect()
        })
        .unwrap_or_default();

    let claim_refs: Vec<String> = plan
        .claims
        .iter()
        .filter(|c| c.unit == task.id || task.claims.contains(&c.claim_id))
        .map(|c| {
            format!(
                "{}:{}:{}:{}",
                c.claim_id, c.source_id, c.source_loc, c.dispute_status
            )
        })
        .collect();
    let mut source_refs: Vec<String> = Vec::new();
    for sid in &task.sources {
        if let Some(mp) = resolve_research_source_manifest(plan, run_dir, sid) {
            let st = manifest_results
                .get(&mp)
                .map(|m| m.status)
                .unwrap_or("UNKNOWN");
            source_refs.push(format!("{sid}:{st}:{mp}"));
        } else {
            source_refs.push(format!("{sid}:UNINDEXED"));
        }
    }

    let plan_ref = strip_windows_verbatim_prefix(
        &run_dir
            .join(if plan.kind == PlanKind::ResearchShip {
                "research-plan.md"
            } else {
                "master-plan.md"
            })
            .to_string_lossy(),
    );
    let prog_ref = strip_windows_verbatim_prefix(&run_dir.join("progress.md").to_string_lossy());
    let app_file = run_dir.join("approach").join(format!("{}.md", task.id));
    let app_ref = if app_file.is_file() {
        strip_windows_verbatim_prefix(&app_file.to_string_lossy())
    } else {
        "inline".to_string()
    };
    let rcpt_ref = find_task_receipt_candidate(run_dir, row_opt, &task.id)
        .map(|p| strip_windows_verbatim_prefix(&p.to_string_lossy()))
        .unwrap_or_else(|| {
            strip_windows_verbatim_prefix(
                &run_dir
                    .join("evidence")
                    .join(format!("{}.verify", task.id))
                    .to_string_lossy(),
            )
        });
    let objective = if !task.question.is_empty() {
        task.question.clone()
    } else if !task.reqs.is_empty() {
        task.reqs.join(",")
    } else {
        task.id.clone()
    };
    let dispatch_desc = match active_res {
        Some(r) => format!(
            "agent={}|mode={}|v={}|fp={}|root={}|host={}",
            r.agent_id,
            r.mode,
            r.dispatch_plan_version,
            r.dispatch_fingerprint,
            r.worker_root,
            r.host_state.as_str()
        ),
        None => "none".to_string(),
    };
    let exit_code = if blocked_reason.is_some() { 2 } else { 0 };
    if fmt.eq_ignore_ascii_case("json") {
        let json_obj = |pairs: Vec<(&str, JsonValue)>| -> JsonValue {
            JsonValue::obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
        };
        let json_arr = |items: &[String]| -> JsonValue {
            JsonValue::Array(items.iter().map(JsonValue::str).collect())
        };
        let obj = json_obj(vec![
            (
                "status",
                JsonValue::str(if exit_code == 0 {
                    "PACKET_OK"
                } else {
                    "PACKET_BLOCKED"
                }),
            ),
            ("run_id", JsonValue::str(run_id)),
            ("task_id", JsonValue::str(&task.id)),
            ("plan_version", JsonValue::str(&plan.version)),
            ("contract_fingerprint", JsonValue::str(contract_fp)),
            ("objective", JsonValue::str(&objective)),
            ("acceptance_criteria", json_arr(&task.acceptance_criteria)),
            ("owned_paths", json_arr(&owned_paths)),
            ("read_only_paths", json_arr(&read_only_paths)),
            ("required_dependency_outputs", json_arr(&prereq_outputs)),
            ("claim_refs", json_arr(&claim_refs)),
            ("source_refs", json_arr(&source_refs)),
            ("verification_cmd", JsonValue::str(&task.verification)),
            ("dispatch", JsonValue::str(&dispatch_desc)),
            (
                "constraints",
                JsonValue::str("owned_write_only;no_nested_agents;references_only"),
            ),
            (
                "blocker",
                JsonValue::str(blocked_reason.as_deref().unwrap_or("none")),
            ),
            (
                "artifact_refs",
                json_obj(vec![
                    ("plan", JsonValue::str(&plan_ref)),
                    ("progress", JsonValue::str(&prog_ref)),
                    ("approach", JsonValue::str(&app_ref)),
                    ("verify_receipt", JsonValue::str(&rcpt_ref)),
                ]),
            ),
            (
                "ignore_dirty_paths",
                JsonValue::str(opts.ignore_dirty_paths),
            ),
        ]);
        return Ok((obj.to_json_string(), exit_code));
    }

    let join_or_none = |v: &[String]| -> String {
        if v.is_empty() {
            "none".to_string()
        } else {
            sanitize_line_val(&v.join(","))
        }
    };
    let lines = [
        format!(
            "PACKET_{}: run={} task={} plan_v={} fp={}",
            if exit_code == 0 { "OK" } else { "BLOCKED" },
            sanitize_line_val(run_id),
            sanitize_line_val(&task.id),
            sanitize_line_val(&plan.version),
            sanitize_line_val(contract_fp)
        ),
        format!("objective={}", sanitize_line_val(&objective)),
        format!(
            "acs={}",
            sanitize_line_val(&task.acceptance_criteria.join(" ; "))
        ),
        format!("owned_paths={}", join_or_none(&owned_paths)),
        format!("read_only_paths={}", join_or_none(&read_only_paths)),
        format!("prereq_outputs={}", join_or_none(&prereq_outputs)),
        format!(
            "source_refs={}",
            sanitize_line_val(&join_or_none(&source_refs))
        ),
        format!(
            "claim_refs={}",
            sanitize_line_val(&join_or_none(&claim_refs))
        ),
        format!("verify_cmd={}", sanitize_line_val(&task.verification)),
        format!("dispatch={}", sanitize_line_val(&dispatch_desc)),
        "constraints=owned_write_only;no_nested_agents;references_only".to_string(),
        format!(
            "blocker={}",
            sanitize_line_val(blocked_reason.as_deref().unwrap_or("none"))
        ),
        format!(
            "refs=plan:{}|progress:{}|approach:{}|receipt:{}",
            sanitize_line_val(&plan_ref),
            sanitize_line_val(&prog_ref),
            sanitize_line_val(&app_ref),
            sanitize_line_val(&rcpt_ref)
        ),
    ];
    Ok((lines.join("\n"), exit_code))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::next_tmp_suffix;

    #[test]
    fn parse_progress_preserves_trailing_empty_columns() {
        let md = "\
# Progress
- run_id: 20261201-2240-test
- plan_version: 1
- run_base_sha: 0123456789abcdef0123456789abcdef01234567
- run_status: running
## Tasks
| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
|T001|in_progress|SHARED_DISJOINT_WRITES|/tmp/wt|0123456789abcdef0123456789abcdef01234567|src/a.rs|||pending|pending|a1|1||
|T002|pending||||||||||||
";
        let parsed = parse_progress_markdown(md, false);
        assert!(
            parsed.malformed_reasons.is_empty(),
            "unexpected malformed reasons: {:?}",
            parsed.malformed_reasons
        );
        assert_eq!(parsed.rows.len(), 2);
        assert_eq!(parsed.rows[0].id, "T001");
        assert_eq!(parsed.rows[0].impl_agent, "a1");
        assert_eq!(parsed.rows[1].id, "T002");
        assert_eq!(parsed.rows[1].status, "pending");
    }

    #[test]
    fn snapshot_stamp_detects_concurrent_checkpoint_modification() {
        let tmp = std::env::temp_dir().join(format!(
            "b3-runs-stamp-{}-{}",
            std::process::id(),
            next_tmp_suffix()
        ));
        let run_dir = tmp.join("run");
        fs::create_dir_all(&run_dir).unwrap();
        let no_env: [(&str, &str); 0] = [];
        let _ = run_git(&tmp, &["init"], &no_env, None).unwrap();
        let _ = run_git(
            &tmp,
            &["config", "user.email", "t@example.com"],
            &no_env,
            None,
        )
        .unwrap();
        let _ = run_git(&tmp, &["config", "user.name", "t"], &no_env, None).unwrap();
        fs::write(tmp.join("a.txt"), "hello\n").unwrap();
        let _ = run_git(&tmp, &["add", "a.txt"], &no_env, None).unwrap();
        let _ = run_git(&tmp, &["commit", "-m", "init"], &no_env, None).unwrap();

        let prog = run_dir.join("progress.md");
        let plan = run_dir.join("master-plan.md");
        let ev = run_dir.join("evidence-index.md");
        fs::write(&prog, "# Progress\n- run_id: r1\n").unwrap();
        fs::write(&plan, "# Plan\n- version: 1\n").unwrap();

        let s1 = capture_run_snapshot_stamp(&tmp, &run_dir, &plan, &ev).unwrap();
        fs::write(&prog, "# Progress\n- run_id: r1\n- run_status: changed\n").unwrap();
        let s2 = capture_run_snapshot_stamp(&tmp, &run_dir, &plan, &ev).unwrap();
        assert_ne!(s1, s2, "stamp must detect checkpoint mutation");

        let _ = remove_dir_tree_safely(&tmp);
    }
}
