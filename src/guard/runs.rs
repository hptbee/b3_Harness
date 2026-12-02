use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::error::{fail, B3Error};
use crate::fs::{
    expand_windows_long_existing_prefix, find_reparse_in_path_hierarchy, format_utc_iso8601_now,
    get_repo_relative_path, has_control_chars, has_reparse_in_path_steps, is_hex64_lower,
    is_protected_wave_path, is_reparse_or_symlink, is_reparse_or_symlink_meta,
    is_unc_or_network_path, is_valid_task_id, normalize_path_value, normalize_repo_root,
    path_matches_prefix, paths_equal_fs, read_small_nonlink_file, remove_dir_tree_safely,
    resolve_safe_repo_write_path, resolve_unresolved_path, sha256_bytes_hex, sort_ordinal,
    split_csv_list, split_path_csv_checked, strip_unsafe_control_chars,
    strip_windows_verbatim_prefix, test_checkpoint_path, test_contained_repo_path,
    test_secret_path, test_wave_path_contained, test_wave_path_overlap, test_worktree_root_overlap,
    write_atomic_lf, WaveOverlap,
};
use crate::git::{
    find_git_top_level_pure_fs, is_hex40, resolve_verified_git_common_dir_pure_fs, run_git,
    test_repo_case_insensitive, try_rev_parse_commit,
};
use crate::guard::cache::inspect_context_cache_with_maps;
use crate::guard::evidence::{inspect_manifest_with_hash_cache, ManifestInspection};
use crate::guard::freshness::{cached_is_ancestor, check_freshness_with_snapshot};
use crate::guard::ledger::{inspect_review_ledger_readonly, LedgerInspection};
use crate::guard::plan::{
    compute_graph, compute_invalidation, compute_task_contract_fp, is_safe_plan_rel_path,
    is_unresolved_marker, parse_plan_markdown, validate_plan, CanonicalPlan, InvalidationReport,
    PlanCheckOptions, PlanKind, PlanTask,
};
use crate::guard::push_unique_str;
use crate::guard::verify::{
    collect_tree_fingerprint_maps, read_compact_log_excerpt, test_verify_receipt_with_maps,
    TreeFingerprintMaps,
};
use crate::guard::worktree::{
    format_worktree_health_report, inspect_worktrees_health, resolve_safe_worktree_identity,
    run_health_standalone, KnownWorktreeHint, WorktreeHealthReport, WorktreeIdentity,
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

fn display_clean(path: &Path) -> String {
    strip_windows_verbatim_prefix(&path.to_string_lossy())
}

fn canonical_display_path(path: &Path) -> String {
    let resolved =
        fs::canonicalize(path).unwrap_or_else(|_| expand_windows_long_existing_prefix(path));
    display_clean(&resolved)
}

fn canonical_norm_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    canonical_display_path(Path::new(trimmed))
}

fn is_safe_abs_worker_root(raw: &str) -> bool {
    let t = raw.trim();
    let p = Path::new(t);
    !t.is_empty()
        && p.is_absolute()
        && !p.components().any(|c| matches!(c, Component::ParentDir))
        && !is_control_or_network_path(t)
        && !has_reparse_in_path_steps(p, p)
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

    let full_slash = display_clean(&full);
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

fn split_md_table_cells(trimmed: &str) -> Option<Vec<&str>> {
    if !trimmed.starts_with('|') {
        return None;
    }
    let after_open = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let inner = after_open.strip_suffix('|').unwrap_or(after_open);
    let cells: Vec<&str> = inner.split('|').map(str::trim).collect();
    if cells
        .iter()
        .all(|c| !c.is_empty() && c.bytes().all(|b| b == b'-' || b == b':'))
    {
        return None;
    }
    Some(cells)
}

fn assigned_in_progress_tasks_for_worktree(run_dir: &Path, wt_root: &Path) -> Vec<String> {
    let wt_norm = canonical_norm_path(&wt_root.to_string_lossy());
    let case_ins = test_repo_case_insensitive(wt_root);
    let mut out = Vec::new();
    let mut push_if_matching = |tid: &str, wr_raw: &str| {
        if !is_safe_abs_worker_root(wr_raw)
            || !paths_equal_fs(&canonical_norm_path(wr_raw), &wt_norm, case_ins)
        {
            return;
        }
        if !out.iter().any(|x: &String| x.eq_ignore_ascii_case(tid)) {
            out.push(tid.to_string());
        }
    };

    if let Ok(dispatches) = load_dispatch_records(run_dir) {
        for rec in dispatches.iter().filter(|r| r.state == "active") {
            push_if_matching(&rec.task_id, &rec.worker_root);
        }
    }

    let prog = run_dir.join("progress.md");
    if let Ok(raw) = read_nonlink_file_checked(&prog, "progress.md", "RUN_CHECK_FAIL") {
        let parsed = parse_progress_markdown(&raw, false);
        for row in parsed.rows {
            if row.status == "in_progress" {
                push_if_matching(&row.id, &row.worker_root);
            }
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
    let full_slash = display_clean(full_path);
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
        display_clean(&self.runs_dir.join(run_id))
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
    let Ok(raw) = read_nonlink_file_checked(&prog, "progress.md", "RUN_CHECK_FAIL") else {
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

pub(crate) const MAX_CHECKPOINT_BYTES: u64 = 2 * 1024 * 1024;
const VALID_DISPATCH_MODES: &[&str] = &[
    "SHARED_READ_ONLY",
    "SHARED_DISJOINT_WRITES",
    "ISOLATED_WRITES",
    "SEQUENTIAL",
];

fn parse_norm_paths(raw: &str) -> Vec<String> {
    split_csv_list(raw)
        .into_iter()
        .map(|p| normalize_path_value(&p))
        .filter(|p| !p.is_empty())
        .collect()
}

fn or_none(raw: &str) -> &str {
    if raw.is_empty() {
        "none"
    } else {
        raw
    }
}

fn join_or_none(v: &[String]) -> String {
    if v.is_empty() {
        "none".to_string()
    } else {
        sanitize_line_val(&v.join(","))
    }
}

fn json_obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn json_arr(items: &[String]) -> JsonValue {
    JsonValue::Array(items.iter().map(JsonValue::str).collect())
}

struct RunTarget {
    wt_root: PathBuf,
    layout: RunLayout,
    run_id: String,
    run_dir: PathBuf,
}

fn resolve_run_target(
    repo_root_raw: &str,
    namespace: &str,
    run_id: &str,
    err_prefix: &str,
    allow_missing_current: bool,
    missing_dir_msg: &str,
) -> Result<Option<RunTarget>, B3Error> {
    let wt_root = checked_wt_root(&normalize_repo_root(repo_root_raw)?)?;
    let layout = RunLayout::resolve_wt(&wt_root, namespace, err_prefix)?;
    let target_run_id = if !run_id.trim().is_empty() {
        let rid = run_id.trim();
        if !valid_run_id(rid) {
            return Err(fail(format!("{err_prefix}: invalid run id '{rid}'"), 1));
        }
        rid.to_string()
    } else {
        match read_current_run_id_file(&layout.current_file) {
            Some(id) if valid_run_id(&id) => id,
            Some(bad) => {
                return Err(fail(
                    format!("{err_prefix}: current pointer contains invalid run id '{bad}'"),
                    1,
                ));
            }
            None if allow_missing_current => return Ok(None),
            None => return Err(fail("NO_ACTIVE_RUN", 1)),
        }
    };
    let run_dir = layout.runs_dir.join(&target_run_id);
    match fs::symlink_metadata(&run_dir) {
        Ok(m) if m.is_dir() && !is_reparse_or_symlink_meta(&m) => Ok(Some(RunTarget {
            wt_root,
            layout,
            run_id: target_run_id,
            run_dir,
        })),
        _ => Err(fail(format!("{missing_dir_msg} '{target_run_id}'"), 1)),
    }
}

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
    pub resume_packet: bool,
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

fn validate_nonlink_regular_file(
    path: &Path,
    label: &str,
    err_prefix: &str,
) -> Result<fs::Metadata, B3Error> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| fail(format!("{err_prefix}: cannot inspect {label}: {e}"), 1))?;
    if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
        return Err(fail(
            format!("{err_prefix}: {label} is not a safe regular file"),
            1,
        ));
    }
    if has_reparse_in_path_steps(path, path) {
        return Err(fail(
            format!("{err_prefix}: {label} has symlink/reparse ancestor"),
            1,
        ));
    }
    if meta.len() > MAX_CHECKPOINT_BYTES {
        return Err(fail(
            format!("{err_prefix}: {label} exceeds max size limit"),
            1,
        ));
    }
    Ok(meta)
}

pub(crate) fn open_nonlink_file_checked(
    path: &Path,
    label: &str,
    err_prefix: &str,
) -> Result<fs::File, B3Error> {
    let meta = validate_nonlink_regular_file(path, label, err_prefix)?;
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .map_err(|e| fail(format!("{err_prefix}: failed reading {label}: {e}"), 1))?
    };
    #[cfg(not(windows))]
    let file = fs::File::open(path)
        .map_err(|e| fail(format!("{err_prefix}: failed reading {label}: {e}"), 1))?;
    let fmeta = file
        .metadata()
        .map_err(|e| fail(format!("{err_prefix}: cannot inspect {label}: {e}"), 1))?;
    if !fmeta.is_file() || is_reparse_or_symlink_meta(&fmeta) {
        return Err(fail(
            format!("{err_prefix}: {label} is not a safe regular file"),
            1,
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.dev() != fmeta.dev() || meta.ino() != fmeta.ino() {
            return Err(fail(
                format!("{err_prefix}: {label} changed across open"),
                1,
            ));
        }
    }
    #[cfg(windows)]
    {
        let _ = meta;
        if has_reparse_in_path_steps(path, path) {
            return Err(fail(
                format!("{err_prefix}: {label} has symlink/reparse ancestor"),
                1,
            ));
        }
    }
    if fmeta.len() > MAX_CHECKPOINT_BYTES {
        return Err(fail(
            format!("{err_prefix}: {label} exceeds max size limit"),
            1,
        ));
    }
    Ok(file)
}

pub(crate) fn read_nonlink_bytes_checked(
    path: &Path,
    label: &str,
    err_prefix: &str,
) -> Result<Vec<u8>, B3Error> {
    let file = open_nonlink_file_checked(path, label, err_prefix)?;
    let mut buf = Vec::new();
    std::io::Read::read_to_end(
        &mut std::io::Read::take(file, MAX_CHECKPOINT_BYTES + 1),
        &mut buf,
    )
    .map_err(|e| fail(format!("{err_prefix}: failed reading {label}: {e}"), 1))?;
    if buf.len() as u64 > MAX_CHECKPOINT_BYTES {
        return Err(fail(
            format!("{err_prefix}: {label} exceeds max size limit"),
            1,
        ));
    }
    Ok(buf)
}

pub(crate) fn read_nonlink_file_checked(
    path: &Path,
    label: &str,
    err_prefix: &str,
) -> Result<String, B3Error> {
    let buf = read_nonlink_bytes_checked(path, label, err_prefix)?;
    String::from_utf8(buf)
        .map_err(|e| fail(format!("{err_prefix}: invalid UTF-8 in {label}: {e}"), 1))
}

fn read_approach_header_checked(
    path: &Path,
    label: &str,
    err_prefix: &str,
) -> Result<String, B3Error> {
    let file = open_nonlink_file_checked(path, label, err_prefix)?;
    let mut reader = BufReader::new(std::io::Read::take(file, MAX_CHECKPOINT_BYTES + 1));
    let mut header = String::new();
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| fail(format!("{err_prefix}: failed reading {label}: {e}"), 1))?;
        if n == 0 {
            break;
        }
        if line.trim_start().starts_with("## ") {
            break;
        }
        if header.len() + line.len() > MAX_CHECKPOINT_BYTES as usize {
            return Err(fail(
                format!("{err_prefix}: {label} header exceeds max size limit"),
                1,
            ));
        }
        header.push_str(&line);
    }
    Ok(header)
}

fn dispatch_filename(task_id: &str, agent_id: &str) -> String {
    let h8 = &sha256_bytes_hex(format!("{task_id}\0{agent_id}").as_bytes())[..8];
    let t = sanitized_slug(task_id);
    let a = sanitized_slug(agent_id);
    format!(
        "{}__{}__{h8}.dispatch",
        if t.is_empty() { "task" } else { &t },
        if a.is_empty() { "agent" } else { &a }
    )
}

fn parse_dispatch_file(path: &Path) -> Result<DispatchRecord, B3Error> {
    let raw = read_nonlink_file_checked(path, "dispatch record", "DISPATCH_CORRUPT")?;
    let mut kv: HashMap<&str, &str> = HashMap::new();
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (k, v) = line.split_once('=').ok_or_else(|| {
            fail(
                format!("DISPATCH_CORRUPT: malformed line in {}", path.display()),
                1,
            )
        })?;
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
    let val = |k: &str| kv.get(k).copied().unwrap_or("").to_string();
    let opt = |k: &str| clean_opt_cell(kv.get(k).copied().unwrap_or(""));
    let (state, task_id, agent_id) = (val("state"), val("task_id"), val("agent_id"));
    let (pv, fp, mode, wr, stage) = (
        val("dispatch_plan_version"),
        val("dispatch_fingerprint"),
        val("mode"),
        val("worker_root"),
        opt("stage"),
    );
    if !matches!(state.as_str(), "active" | "exited")
        || !is_valid_task_id(&task_id)
        || !is_valid_task_id(&agent_id)
        || pv.is_empty()
        || !is_hex64_lower(&fp)
        || !VALID_DISPATCH_MODES.contains(&mode.as_str())
        || wr.is_empty()
        || has_control_chars(&wr)
        || is_unc_or_network_path(&wr, Path::new(&wr))
        || (!stage.is_empty() && has_control_chars(&stage))
    {
        return Err(fail(
            format!(
                "DISPATCH_CORRUPT: missing or invalid required fields in {}",
                path.display()
            ),
            1,
        ));
    }
    Ok(DispatchRecord {
        file_path: path.to_path_buf(),
        state,
        task_id,
        agent_id,
        dispatch_plan_version: pv,
        dispatch_fingerprint: fp,
        mode,
        worker_root: wr,
        base_sha: opt("base_sha"),
        write_paths: parse_norm_paths(&opt("write_paths")),
        read_paths: parse_norm_paths(&opt("read_paths")),
        stage,
        recorded_at_utc: val("recorded_at_utc"),
        exit_outcome: opt("exit_outcome"),
        exited_at_utc: opt("exited_at_utc"),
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
    format!(
        "schema=b3-dispatch-v1\nstate={}\ntask_id={}\nagent_id={}\ndispatch_plan_version={}\ndispatch_fingerprint={}\nmode={}\nworker_root={}\nbase_sha={}\nwrite_paths={w}\nread_paths={r}\nstage={}\nrecorded_at_utc={}\nexit_outcome={}\nexited_at_utc={}\n",
        rec.state,
        rec.task_id,
        rec.agent_id,
        rec.dispatch_plan_version,
        rec.dispatch_fingerprint,
        rec.mode,
        rec.worker_root,
        or_none(&rec.base_sha),
        or_none(&rec.stage),
        rec.recorded_at_utc,
        or_none(&rec.exit_outcome),
        or_none(&rec.exited_at_utc)
    )
}

fn load_dispatch_records(run_dir: &Path) -> Result<Vec<DispatchRecord>, B3Error> {
    let disp_dir = run_dir.join("dispatches");
    match fs::symlink_metadata(&disp_dir) {
        Ok(m) if !is_reparse_or_symlink_meta(&m) && m.is_dir() => {}
        Ok(_) => {
            return Err(fail(
                "DISPATCH_CORRUPT: dispatches directory is unsafe or not a directory",
                1,
            ));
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
    for ent in fs::read_dir(&disp_dir).map_err(|e| fail(format!("DISPATCH_CORRUPT: {e}"), 1))? {
        let p = ent
            .map_err(|e| fail(format!("DISPATCH_CORRUPT: {e}"), 1))?
            .path();
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if fname.starts_with('.') || fname.contains(".tmp.") || !fname.ends_with(".dispatch") {
            continue;
        }
        if is_reparse_or_symlink(&p) {
            return Err(fail(
                format!("DISPATCH_CORRUPT: symlinked dispatch record '{fname}'"),
                1,
            ));
        }
        paths.push(p);
    }
    paths.sort();
    paths.iter().map(|p| parse_dispatch_file(p)).collect()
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
    let (tid, aid) = (opts.task_id.trim(), opts.agent_id.trim());
    if !is_valid_task_id(tid) || !is_valid_task_id(aid) {
        return Err(fail(
            "DISPATCH_FAIL: missing or invalid --task-id / --agent-id",
            1,
        ));
    }
    let tgt = resolve_run_target(
        opts.repo_root,
        opts.namespace,
        opts.run_id,
        "DISPATCH_FAIL",
        false,
        "STATE_RUN_MISSING: run directory does not exist for",
    )?
    .expect("required run target");
    let (wt_root, layout, run_dir) = (tgt.wt_root, tgt.layout, tgt.run_dir);
    let _lock = StateLockGuard::acquire(&layout.ns_dir, "DISPATCH_FAIL")?;
    let disp_dir = run_dir.join("dispatches");
    let disp_path = disp_dir.join(dispatch_filename(tid, aid));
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
        write_atomic_lf(&disp_path, &serialize_dispatch_record(&rec))?;
        return Ok((
            format!("DISPATCH_EXITED: task={tid} agent={aid} outcome={outcome}"),
            0,
        ));
    }

    let (pv, fp, mode, wr_raw) = (
        opts.plan_version.trim(),
        opts.fingerprint.trim(),
        opts.mode.trim(),
        opts.worker_root.trim(),
    );
    if pv.is_empty() || has_control_chars(pv) {
        return Err(fail("DISPATCH_FAIL: missing or invalid --plan-version", 1));
    }
    if !is_hex64_lower(fp) {
        return Err(fail(
            "DISPATCH_FAIL: --fingerprint must be 64-hex lowercase SHA-256",
            1,
        ));
    }
    if !VALID_DISPATCH_MODES.contains(&mode) {
        return Err(fail(format!("DISPATCH_FAIL: invalid --mode '{mode}'"), 1));
    }
    let (_, parent_common_norm) = resolve_repo_name_and_common_key_for_wt(&wt_root)?;
    let (wr_id, wr_canon) = validate_safe_repo_worker_root(wr_raw, &parent_common_norm, true)
        .map_err(|e| {
            let msg = if e == "WORKER_ROOT_WRONG_REPO" {
                "DISPATCH_FAIL: --worker-root belongs to a different git repository"
            } else {
                "DISPATCH_FAIL: missing or unsafe --worker-root"
            };
            fail(msg, 1)
        })?;
    let base_sha = if opts.base_sha.trim().is_empty() {
        wr_id.head.clone()
    } else {
        try_rev_parse_commit(Path::new(&wr_canon), opts.base_sha.trim())?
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
        let msg = if prev.state == "active" {
            format!("DISPATCH_IMMUTABLE: active dispatch already exists for ({tid}, {aid})")
        } else {
            format!("DISPATCH_IMMUTABLE: exited dispatch identity ({tid}, {aid}) cannot be reused")
        };
        return Err(fail(msg, 2));
    }

    let case_insensitive = test_repo_case_insensitive(&wt_root);
    for active in load_dispatch_records(&run_dir)?
        .into_iter()
        .filter(|r| r.state == "active")
    {
        if active.task_id == tid {
            return Err(fail(
                format!(
                    "DISPATCH_TASK_ALREADY_ACTIVE: task '{tid}' already has active writer '{}'",
                    active.agent_id
                ),
                2,
            ));
        }
        if mode == "SEQUENTIAL" || active.mode == "SEQUENTIAL" {
            return Err(fail(
                format!(
                    "DISPATCH_CONFLICT: sequential exclusivity conflicts with active dispatch ({}/{})",
                    active.task_id, active.agent_id
                ),
                2,
            ));
        }
        let active_wr = canonical_norm_path(&active.worker_root);
        let same_wr = paths_equal_fs(&active_wr, &wr_canon, case_insensitive);
        if (mode == "ISOLATED_WRITES" || active.mode == "ISOLATED_WRITES")
            && (same_wr || test_worktree_root_overlap(&wr_canon, &active_wr, case_insensitive))
        {
            return Err(fail(
                format!(
                    "DISPATCH_CONFLICT: isolated worker_root '{wr_canon}' overlaps active dispatch ({}/{})",
                    active.task_id, active.agent_id
                ),
                2,
            ));
        }
        if same_wr {
            for (kind, a, b) in [
                ("write-write", &writes, &active.write_paths),
                ("write-read", &writes, &active.read_paths),
                ("read-write", &reads, &active.write_paths),
            ] {
                if let Some(hit) = any_path_list_overlaps(a, b, case_insensitive) {
                    return Err(fail(
                        format!(
                            "DISPATCH_CONFLICT: {kind} overlap '{hit}' with active dispatch ({}/{})",
                            active.task_id, active.agent_id
                        ),
                        2,
                    ));
                }
            }
        }
    }

    fs::create_dir_all(&disp_dir)
        .map_err(|e| fail(format!("DISPATCH_FAIL: create dir failed: {e}"), 1))?;
    let rec = DispatchRecord {
        file_path: disp_path.clone(),
        state: "active".to_string(),
        task_id: tid.to_string(),
        agent_id: aid.to_string(),
        dispatch_plan_version: pv.to_string(),
        dispatch_fingerprint: fp.to_string(),
        mode: mode.to_string(),
        worker_root: wr_canon,
        base_sha,
        write_paths: writes,
        read_paths: reads,
        stage,
        recorded_at_utc: format_utc_iso8601_now(),
        exit_outcome: String::new(),
        exited_at_utc: String::new(),
    };
    write_atomic_lf(&disp_path, &serialize_dispatch_record(&rec))?;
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

fn apply_approach_bullet(row: &mut ParsedProgressRow, key: &str, raw_val: &str) {
    let val = clean_opt_cell(raw_val);
    match key.trim() {
        "readiness" if !val.is_empty() => row.readiness = val.to_ascii_lowercase(),
        "plan_version" if !val.is_empty() => row.plan_version = val,
        "approach_at_sha" if !val.is_empty() => row.approach_at_sha = val,
        "task_spec_fingerprint" if !val.is_empty() => row.spec_fingerprint = val,
        "watched_paths" => row.watched_paths = parse_norm_paths(&val),
        "read_only_deps" => row.read_only_deps = parse_norm_paths(&val),
        _ => {}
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
            if let Some((k, v)) = trimmed.strip_prefix("- ").and_then(|r| r.split_once(':')) {
                let val = v.trim();
                match k.trim() {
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
                    "initial_dirty_paths" => out.initial_dirty_paths = parse_norm_paths(val),
                    "pr_number" => out.pr_number = val.to_string(),
                    "merge_status" => out.merge_status = val.to_string(),
                    "last_wave" => out.last_wave = val.to_string(),
                    "run_status" => out.run_status = val.to_string(),
                    _ => {}
                }
            }
            continue;
        }

        if section == "blockers" {
            if let Some(rest) = trimmed.strip_prefix("- ") {
                let b = rest.trim();
                if !b.is_empty() && !b.eq_ignore_ascii_case("none") {
                    out.blockers.push(b.to_string());
                }
            }
            continue;
        }

        if section == "approach" && !cur_approach_id.is_empty() {
            if let Some((k, v)) = trimmed.strip_prefix("- ").and_then(|r| r.split_once(':')) {
                if let Some(row) = out.rows.iter_mut().find(|r| r.id == cur_approach_id) {
                    apply_approach_bullet(row, k, v);
                }
            }
            continue;
        }

        if trimmed.starts_with('|')
            && matches!(section.as_str(), "tasks" | "units" | "active dispatch")
        {
            let Some(cells) = split_md_table_cells(trimmed) else {
                continue;
            };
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
            let first_non_empty = |a: &str, b: &str| {
                let va = col(a);
                if va.is_empty() {
                    col(b)
                } else {
                    va
                }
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
                    read_paths: parse_norm_paths(&col("read_paths")),
                    write_paths: parse_norm_paths(&col("write_paths")),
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
            out.rows.push(ParsedProgressRow {
                id,
                status: col("status").to_ascii_lowercase(),
                phase: col("phase"),
                mode: first_non_empty("exec_mode", "mode"),
                worker_root: col("worker_root"),
                base_sha: first_non_empty("base_sha", "task_base"),
                scope: parse_norm_paths(&col("scope")),
                commit_shas: split_csv_list(&first_non_empty("commit_shas", "commit")),
                verification: col("verification"),
                review: col("review"),
                integration: col("integration").to_ascii_lowercase(),
                readiness: col("readiness").to_ascii_lowercase(),
                plan_version: String::new(),
                spec_fingerprint: first_non_empty("unit_spec_fingerprint", "task_spec_fingerprint"),
                evidence_refs: split_csv_list(&col("evidence_refs")),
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
        if line.trim_start().starts_with("## ") {
            break;
        }
        if let Some((k, v)) = line
            .trim()
            .strip_prefix("- ")
            .and_then(|r| r.split_once(':'))
        {
            apply_approach_bullet(row, k, v);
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
        Ok(m) if is_reparse_or_symlink_meta(&m) => {
            Err(fail(format!("STATE_UNSAFE: symlink artifact '{rel}'"), 2))
        }
        Ok(m) => Ok(FileStamp {
            rel,
            exists: true,
            len: m.len(),
            mtime_nanos: m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos()),
        }),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(FileStamp {
            rel,
            exists: false,
            len: 0,
            mtime_nanos: 0,
        }),
        Err(e) => Err(fail(format!("RUN_CHECK_FAIL: stat '{rel}': {e}"), 1)),
    }
}

fn collect_dir_stamps(base: &Path, prefix: &str, out: &mut Vec<FileStamp>) -> Result<(), B3Error> {
    match fs::symlink_metadata(base) {
        Ok(m) if !is_reparse_or_symlink_meta(&m) && m.is_dir() => {}
        Ok(_) => return Err(fail(format!("STATE_UNSAFE: unsafe dir '{prefix}'"), 2)),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(fail(format!("RUN_CHECK_FAIL: read dir '{prefix}': {e}"), 1)),
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(base)
        .map_err(|e| fail(format!("RUN_CHECK_FAIL: {e}"), 1))?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .collect();
    entries.sort();
    for p in entries {
        if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
            if !name.starts_with('.') && !name.contains(".tmp.") {
                out.push(stat_file_stamp(format!("{prefix}/{name}"), &p)?);
            }
        }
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
        stat_file_stamp("progress.md".into(), &run_dir.join("progress.md"))?,
        stat_file_stamp("plan".into(), plan_file)?,
        stat_file_stamp("evidence-index.md".into(), ev_index_file)?,
        stat_file_stamp("findings.md".into(), &run_dir.join("findings.md"))?,
        stat_file_stamp(
            "review-loop/ledger.md".into(),
            &run_dir.join("review-loop").join("ledger.md"),
        )?,
    ];
    for dir in ["dispatches", "evidence", "approach"] {
        collect_dir_stamps(&run_dir.join(dir), dir, &mut stamps)?;
    }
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
    for d in dispatches.iter().filter(|d| d.state == "exited") {
        if let Some(leaf) = d.file_path.file_name().and_then(|n| n.to_str()) {
            out.push(format!("dispatches/{leaf}:exited({})", d.exit_outcome));
        }
    }
    sort_ordinal(out, false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HostWorkerState {
    Running,
    Exited,
    Failed,
    Unavailable,
}

impl HostWorkerState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Running => "HOST_RUNNING",
            Self::Exited => "HOST_EXITED",
            Self::Failed => "HOST_FAILED",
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
        let (k, v) = item.split_once('=').ok_or_else(|| {
            fail(
                format!("RUN_CHECK_FAIL: invalid --host-workers entry '{item}'"),
                1,
            )
        })?;
        let key = k.trim();
        if key.is_empty() {
            return Err(fail("RUN_CHECK_FAIL: empty worker id in --host-workers", 1));
        }
        let st = match v.trim().to_ascii_lowercase().as_str() {
            "running" | "active" => HostWorkerState::Running,
            "exited" | "done" | "stopped" | "completed" => HostWorkerState::Exited,
            "failed" | "crashed" | "killed" | "cancelled" | "aborted" | "error" => {
                HostWorkerState::Failed
            }
            "unknown" | "unavailable" | "missing" => HostWorkerState::Unavailable,
            other => {
                return Err(fail(
                    format!("RUN_CHECK_FAIL: invalid host worker status '{other}' for '{key}'"),
                    1,
                ));
            }
        };
        map.insert(key.to_string(), st);
    }
    Ok(map)
}

fn lookup_host_state(
    host_map: &HashMap<String, HostWorkerState>,
    task_id: &str,
    agent_id: &str,
) -> HostWorkerState {
    host_map
        .get(&format!("{task_id}:{agent_id}"))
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
        let (k, v) = item.split_once('=').ok_or_else(|| {
            fail(
                format!("RUN_CHECK_FAIL: invalid --accept-result entry '{item}'"),
                1,
            )
        })?;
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

fn sanitize_compact_field(raw: &str) -> String {
    sanitize_line_val(raw).replace(['|', '\t'], " ")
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
        let j_str = display_clean(&run_dir.join(mr));
        resolve_safe_repo_write_path(run_dir, &j_str)?
    };
    Some(display_clean(&full))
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
    let Some(tgt) = resolve_run_target(
        repo_root_raw,
        namespace,
        run_id,
        "WORKTREE_FAIL",
        true,
        "RESOLVE_FAIL: run not found",
    )?
    else {
        return run_health_standalone(repo_root_raw, fmt);
    };
    let hints =
        build_worktree_hints_for_run(&tgt.layout, &tgt.run_dir, &tgt.run_id, None, None, &[])?;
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
    fn hint_entry<'a>(
        map: &'a mut BTreeMap<String, KnownWorktreeHint>,
        root: &str,
    ) -> &'a mut KnownWorktreeHint {
        let root_canon = canonical_norm_path(root);
        let root_owned = if root_canon.is_empty() {
            root.to_string()
        } else {
            root_canon
        };
        map.entry(normalize_key_case(&root_owned))
            .or_insert_with(|| KnownWorktreeHint {
                root: root_owned,
                tasks_all_integrated: true,
                ..Default::default()
            })
    }

    if layout.current_dir.is_dir() && !is_reparse_or_symlink(&layout.current_dir) {
        if let Ok(rd) = fs::read_dir(&layout.current_dir) {
            for ent in rd.flatten() {
                if let Some((rid, Some(ptr_wt))) = read_current_pointer(&ent.path()) {
                    if rid == target_run_id {
                        let entry = hint_entry(&mut hints_map, &ptr_wt);
                        entry.has_active_pointer = true;
                        push_unique_str(&mut entry.reasons, "active_current_pointer".to_string());
                    }
                }
            }
        }
    }

    for rec in dispatches.iter().filter(|r| r.state == "active") {
        let entry = hint_entry(&mut hints_map, &rec.worker_root);
        entry.has_active_dispatch = true;
        push_unique_str(&mut entry.owner_tasks, rec.task_id.clone());
        push_unique_str(
            &mut entry.reasons,
            format!("active_dispatch({})", rec.agent_id),
        );
    }

    for row in &progress.rows {
        let wr_trim = row.worker_root.trim();
        if !is_safe_abs_worker_root(wr_trim) {
            continue;
        }
        let entry = hint_entry(&mut hints_map, wr_trim);
        push_unique_str(&mut entry.owner_tasks, row.id.clone());
        if row.status == "in_progress" {
            entry.has_active_dispatch = true;
        }
        if (row.integration != "integrated" && row.status != "pending")
            || unintegrated_tasks.contains(&row.id)
        {
            entry.tasks_all_integrated = false;
            push_unique_str(&mut entry.reasons, format!("unintegrated_task({})", row.id));
        }
    }

    let safe_dirty: Vec<String> = progress
        .initial_dirty_paths
        .iter()
        .map(|p| normalize_path_value(p))
        .filter(|p| is_safe_dirty_ignore_token(p))
        .collect();
    Ok((hints_map.into_values().collect(), safe_dirty))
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
    from_dispatch_file: bool,
}

impl ReservationSummary {
    fn is_authorized_active(&self) -> bool {
        self.from_dispatch_file
            && matches!(
                self.classification.as_str(),
                "ACTIVE_VALID" | "UNAFFECTED_ACTIVE_ACROSS_BUMP"
            )
    }
}

fn is_absent_source_token(raw: &str) -> bool {
    let t = raw.trim();
    t.is_empty()
        || t.eq_ignore_ascii_case("none")
        || t.eq_ignore_ascii_case("n/a")
        || t.eq_ignore_ascii_case("na")
        || t == "-"
}

fn collect_required_sources(plan: &CanonicalPlan, task: &PlanTask) -> Vec<String> {
    let mut out = Vec::new();
    for s in &task.sources {
        let t = s.trim();
        if !is_absent_source_token(t) {
            push_unique_str(&mut out, t.to_string());
        }
    }
    for cl in &plan.claims {
        if cl.unit == task.id || task.claims.contains(&cl.claim_id) {
            let sid = cl.source_id.trim();
            if !is_absent_source_token(sid) {
                push_unique_str(&mut out, sid.to_string());
            }
        }
    }
    out
}

fn is_safe_dirty_ignore_token(norm: &str) -> bool {
    !norm.is_empty() && norm != "." && is_safe_plan_rel_path(norm)
}

fn claim_ids_for_units(plan: &CanonicalPlan, unit_ids: &HashSet<&str>) -> HashSet<String> {
    let mut out = HashSet::new();
    for t in &plan.tasks {
        if unit_ids.contains(t.id.as_str()) {
            out.extend(t.claims.iter().cloned());
        }
    }
    for c in &plan.claims {
        if unit_ids.contains(c.unit.as_str()) {
            out.insert(c.claim_id.clone());
        }
    }
    out
}

fn build_claim_to_unit_map(plan: &CanonicalPlan) -> HashMap<&str, &str> {
    let mut map = HashMap::new();
    for t in &plan.tasks {
        for cid in &t.claims {
            if !cid.is_empty() {
                map.insert(cid.as_str(), t.id.as_str());
            }
        }
    }
    for c in &plan.claims {
        if !c.unit.is_empty() {
            map.insert(c.claim_id.as_str(), c.unit.as_str());
        }
    }
    map
}

fn collect_direct_prereq_units(
    plan: &CanonicalPlan,
    task: &PlanTask,
    claim_to_unit: &HashMap<&str, &str>,
) -> Vec<String> {
    let mut out = Vec::new();
    for edge in &task.depends_on {
        let u = claim_to_unit
            .get(edge.target_id.as_str())
            .copied()
            .unwrap_or(edge.target_id.as_str());
        if !u.is_empty() && u != task.id {
            push_unique_str(&mut out, u.to_string());
        }
    }
    for cl in &plan.claims {
        if cl.unit == task.id || task.claims.contains(&cl.claim_id) {
            for dep_cid in &cl.depends_on_claims {
                if let Some(&u) = claim_to_unit.get(dep_cid.as_str()) {
                    if !u.is_empty() && u != task.id {
                        push_unique_str(&mut out, u.to_string());
                    }
                }
            }
        }
    }
    out
}

fn collect_packet_task_closure(plan: &CanonicalPlan, root_id: &str) -> HashSet<String> {
    let claim_to_unit = build_claim_to_unit_map(plan);
    let mut visited = HashSet::new();
    let mut stack = vec![root_id.to_string()];
    while let Some(tid) = stack.pop() {
        if !visited.insert(tid.clone()) {
            continue;
        }
        if let Some(task) = plan.tasks.iter().find(|t| t.id == tid) {
            stack.extend(collect_direct_prereq_units(plan, task, &claim_to_unit));
            for oa in &task.order_after {
                stack.push(oa.clone());
            }
        }
    }
    visited
}

fn filter_safe_rel_paths(paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .map(|p| normalize_path_value(p))
        .filter(|p| {
            is_safe_plan_rel_path(p)
                && !test_secret_path(p)
                && !is_protected_dot_b3_config_rel(p)
                && !test_checkpoint_path(p)
        })
        .collect()
}

fn proven_output_status<'a>(proven: &'a [String], task_id: &str) -> Option<&'a str> {
    let prefix = format!("{task_id}=");
    for entry in proven {
        if let Some(rhs) = entry.strip_prefix(&prefix) {
            return Some(rhs.rsplit(':').next().unwrap_or(rhs));
        }
    }
    None
}

fn is_control_or_network_path(raw: &str) -> bool {
    has_control_chars(raw) || is_unc_or_network_path(raw, Path::new(raw))
}

fn is_valid_plan_id(s: &str) -> bool {
    !s.is_empty()
        && !s.eq_ignore_ascii_case("none")
        && !is_unresolved_marker(s)
        && s != "."
        && s != ".."
        && !has_control_chars(s)
        && s.bytes().any(|b| b.is_ascii_alphanumeric())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn validate_safe_repo_worker_root(
    raw: &str,
    parent_common_norm: &str,
    require_head: bool,
) -> Result<(WorktreeIdentity, String), &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || is_control_or_network_path(trimmed) {
        return Err("INVALID_WORKER_ROOT");
    }
    let id = resolve_safe_worktree_identity(
        trimmed,
        "missing_worker_root",
        "worker_root_not_git",
        require_head,
    )
    .map_err(|_| "INVALID_WORKER_ROOT")?;
    let canon = canonical_norm_path(&id.top_norm);
    if resolve_repo_name_and_common_key_for_wt(Path::new(&canon))
        .map_or(true, |(_, c)| c != parent_common_norm)
    {
        return Err("WORKER_ROOT_WRONG_REPO");
    }
    Ok((id, canon))
}

fn join_reservation_paths(reservations: &[ReservationSummary], writes: bool) -> String {
    let parts: Vec<String> = reservations
        .iter()
        .filter_map(|r| {
            if writes {
                let spec = if r.write_paths.is_empty() {
                    "none".to_string()
                } else {
                    r.write_paths.join(",")
                };
                Some(format!("{}={spec}", r.task_id))
            } else if r.read_paths.is_empty() {
                None
            } else {
                Some(format!("{}={}", r.task_id, r.read_paths.join(",")))
            }
        })
        .collect();
    if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join(";")
    }
}

#[derive(Default)]
struct EvidenceSets {
    valid: Vec<String>,
    stale: Vec<String>,
    missing: Vec<String>,
    failed: Vec<String>,
    unproven: Vec<String>,
    log_excerpts: BTreeMap<String, String>,
    manifest_results: BTreeMap<String, ManifestInspection>,
    source_status: BTreeMap<String, String>,
    manifest_counts: (usize, usize, usize),
}

struct DagReconcileOutcome {
    inv: InvalidationReport,
    affected_transitive_deps: Vec<String>,
    eligible_candidates: Vec<String>,
    blocked_tasks: Vec<(String, String)>,
}

struct TaskProofOutcome {
    task_fps: BTreeMap<String, String>,
    changed_task_ids: BTreeSet<String>,
    valid_completed_work: Vec<String>,
    stale_or_unproven_work: Vec<String>,
    proven_verified_outputs: Vec<String>,
    unintegrated_tasks: Vec<String>,
    integration_prereqs: Vec<String>,
    uncommitted_shared_outputs: BTreeMap<String, Vec<String>>,
    next_checks: Vec<String>,
}

impl TaskProofOutcome {
    fn prune_tasks(&mut self, task_ids: &HashSet<&str>) {
        if task_ids.is_empty() {
            return;
        }
        self.valid_completed_work
            .retain(|id| !task_ids.contains(id.as_str()));
        self.proven_verified_outputs.retain(|entry| {
            let tid = entry.split('=').next().unwrap_or("");
            !task_ids.contains(tid)
        });
        self.unintegrated_tasks
            .retain(|id| !task_ids.contains(id.as_str()));
        self.integration_prereqs.retain(|prereq| {
            let tid = if let Some(rest) = prereq.strip_prefix("commit_shared:") {
                rest
            } else if let Some(rest) = prereq.strip_prefix("integrate:") {
                rest.split(':').next().unwrap_or("")
            } else {
                ""
            };
            tid.is_empty() || !task_ids.contains(tid)
        });
        self.uncommitted_shared_outputs
            .retain(|id, _| !task_ids.contains(id.as_str()));
    }
}

struct RunState {
    wt_root: PathBuf,
    run_dir: PathBuf,
    run_id: String,
    live_head: String,
    case_insensitive: bool,
    snapshot_stable: bool,
    ownership_status: String,
    can_adopt: bool,
    plan: CanonicalPlan,
    progress: ParsedProgress,
    reservations: Vec<ReservationSummary>,
    proofs: TaskProofOutcome,
    dag: DagReconcileOutcome,
    ev: EvidenceSets,
    historical_artifacts: Vec<String>,
    identity_blockers: Vec<String>,
    malformed_reasons: Vec<String>,
    open_findings: Vec<String>,
    wt_report: WorktreeHealthReport,
    has_unexpected_primary_dirty: bool,
    accept_decision: Option<Result<(), String>>,
    research_state: &'static str,
    engineering_state: &'static str,
    editorial_authority_state: &'static str,
    release_state: &'static str,
    merge_state: String,
    header_tag: &'static str,
    exit_code: i32,
}

struct RunEvaluator<'a> {
    wt_root: &'a Path,
    wt_id: &'a WorktreeIdentity,
    parent_common_norm: &'a str,
    run_dir: &'a Path,
    target_run_id: &'a str,
    live_head: &'a str,
    ownership_status: &'a str,
    is_research_ns: bool,
    case_insensitive: bool,
    is_packet_mode: bool,
    pkt_id: &'a str,
    plan_raw: &'a str,
    plan: &'a CanonicalPlan,
    progress: &'a ParsedProgress,
    dispatches: &'a [DispatchRecord],
    host_map: &'a HashMap<String, HostWorkerState>,
    combined_ignore: &'a [String],
    wt_maps: &'a TreeFingerprintMaps,
    opts: &'a RunCheckOptions<'a>,
    ancestry_cache: HashMap<(String, String), bool>,
    diff_cache: HashMap<String, Vec<String>>,
    file_hash_cache: HashMap<PathBuf, String>,
    identity_blockers: Vec<String>,
    malformed_reasons: Vec<String>,
    ev: EvidenceSets,
}

impl<'a> RunEvaluator<'a> {
    fn validate_identity(&mut self) {
        let p = self.progress;
        if p.run_id.is_empty() {
            self.malformed_reasons
                .push("missing_progress_run_id".to_string());
        } else if p.run_id != self.target_run_id {
            self.malformed_reasons.push(format!(
                "contradictory_run_id(progress={},dir={})",
                p.run_id, self.target_run_id
            ));
        }

        let prog_pid = p.plan_id.trim();
        let plan_pid = self.plan.plan_id.trim();
        if prog_pid.is_empty()
            || prog_pid.eq_ignore_ascii_case("none")
            || is_unresolved_marker(prog_pid)
        {
            self.identity_blockers.push("missing_plan_id".to_string());
        } else if !is_valid_plan_id(prog_pid) {
            self.malformed_reasons
                .push(format!("invalid_plan_id({prog_pid})"));
        }
        if !plan_pid.is_empty() {
            if !is_valid_plan_id(plan_pid) {
                self.malformed_reasons
                    .push(format!("invalid_plan_id({plan_pid})"));
            } else if is_valid_plan_id(prog_pid) && prog_pid != plan_pid {
                self.identity_blockers.push(format!(
                    "plan_id_mismatch(progress={prog_pid},plan={plan_pid})"
                ));
            }
        }

        let check_req_path =
            |raw: &'a str, field: &str, blockers: &mut Vec<String>| -> Option<&'a str> {
                let t = raw.trim();
                if t.is_empty() {
                    blockers.push(format!("missing_{field}"));
                    None
                } else if !is_safe_abs_worker_root(t) {
                    blockers.push(format!("unsafe_{field}"));
                    None
                } else {
                    Some(t)
                }
            };

        if let Some(common_trim) = check_req_path(
            &p.repo_common_dir,
            "repo_common_dir",
            &mut self.identity_blockers,
        ) {
            let rec_common = canonical_norm_path(common_trim);
            let act_common = canonical_norm_path(&self.wt_id.common_dir);
            if !paths_equal_fs(&rec_common, &act_common, self.case_insensitive) {
                self.identity_blockers.push(format!(
                    "common_dir_mismatch(expected={rec_common},actual={act_common})"
                ));
            }
        }

        if let Some(pr_trim) =
            check_req_path(&p.product_root, "product_root", &mut self.identity_blockers)
        {
            match fs::symlink_metadata(pr_trim) {
                Ok(m) if m.is_dir() && !is_reparse_or_symlink_meta(&m) => {
                    match resolve_repo_name_and_common_key_for_wt(Path::new(pr_trim)) {
                        Ok((_, pr_common)) if pr_common == self.parent_common_norm => {}
                        _ => self
                            .identity_blockers
                            .push("product_root_mismatch".to_string()),
                    }
                }
                Ok(_) => self
                    .identity_blockers
                    .push("unsafe_product_root".to_string()),
                Err(e) if e.kind() == ErrorKind::NotFound => self
                    .identity_blockers
                    .push("product_root_missing".to_string()),
                Err(_) => self
                    .identity_blockers
                    .push("product_root_mismatch".to_string()),
            }
        }

        if let Some(bh_trim) = check_req_path(&p.b3_home, "b3_home", &mut self.identity_blockers) {
            match crate::adapters::common::resolve_b3_home_for_repo(self.wt_root) {
                Ok(resolved_bh) => {
                    let exp_bh = canonical_norm_path(bh_trim);
                    let act_bh = canonical_norm_path(&resolved_bh.to_string_lossy());
                    if !paths_equal_fs(&exp_bh, &act_bh, self.case_insensitive) {
                        self.identity_blockers.push("b3_home_mismatch".to_string());
                    }
                }
                Err(_) => self
                    .identity_blockers
                    .push("b3_home_resolution_failed".to_string()),
            }
        }

        let br_trim = p.branch.trim();
        if br_trim.is_empty() {
            self.identity_blockers.push("missing_branch".to_string());
        } else {
            let no_env: [(&str, &str); 0] = [];
            match run_git(
                self.wt_root,
                &["symbolic-ref", "--short", "-q", "HEAD"],
                &no_env,
                None,
            ) {
                Ok(br) => {
                    let cur_branch = String::from_utf8_lossy(&br.stdout).trim().to_string();
                    let actual = if br.exit_code == 0 && !cur_branch.is_empty() {
                        cur_branch.as_str()
                    } else {
                        "DETACHED_HEAD"
                    };
                    if br_trim != actual {
                        self.identity_blockers.push(format!(
                            "branch_mismatch(expected={br_trim},actual={actual})"
                        ));
                    }
                }
                Err(_) => self
                    .identity_blockers
                    .push("branch_probe_failed".to_string()),
            }
        }

        if let Some(mid) = crate::git::test_git_dir_mid_operation(&self.wt_id.git_dir_path) {
            self.identity_blockers
                .push(format!("git_mid_operation({mid})"));
        }
        if self.is_research_ns != (self.plan.kind == PlanKind::ResearchShip) {
            self.identity_blockers
                .push("namespace_plan_kind_mismatch".to_string());
        }
        if p.run_base_sha.is_empty() || !is_hex40(&p.run_base_sha) {
            self.malformed_reasons
                .push("missing_or_invalid_run_base_sha".to_string());
        } else if !cached_is_ancestor(
            self.wt_root,
            &p.run_base_sha,
            self.live_head,
            &mut self.ancestry_cache,
        )
        .unwrap_or(false)
        {
            self.identity_blockers.push(format!(
                "run_base_not_ancestor_of_head(base={},head={})",
                p.run_base_sha, self.live_head
            ));
        }
        if let Err(e) = validate_plan(self.plan, &p.mode) {
            self.malformed_reasons.push(e.message);
        }
        if !p.plan_version.is_empty() {
            if let (Ok(pv), Ok(cv)) = (
                p.plan_version.trim().parse::<u64>(),
                self.plan.version.trim().parse::<u64>(),
            ) {
                if pv > cv {
                    self.malformed_reasons.push(format!(
                        "contradictory_plan_version(progress={pv},plan={cv})"
                    ));
                } else if pv < cv && self.opts.baseline_plan_path.trim().is_empty() {
                    let has_plan_changes = self
                        .plan_raw
                        .lines()
                        .skip_while(|l| !l.trim().eq_ignore_ascii_case("## Plan changes"))
                        .skip(1)
                        .take_while(|l| !l.trim_start().starts_with("## "))
                        .any(|l| {
                            let t = l.trim();
                            !t.is_empty() && !t.eq_ignore_ascii_case("none")
                        });
                    if !has_plan_changes {
                        self.malformed_reasons
                            .push(format!("MISSING_PLAN_CHANGES(progress={pv},plan={cv})"));
                    }
                }
            }
        }
        let plan_task_ids: HashSet<&str> = self.plan.tasks.iter().map(|t| t.id.as_str()).collect();
        for row in &p.rows {
            if !plan_task_ids.contains(row.id.as_str()) {
                self.malformed_reasons
                    .push(format!("unknown_task_in_progress({})", row.id));
            }
        }
    }

    fn validate_research_sources(&mut self) -> BTreeSet<String> {
        // F01 & F06: Validate ALL required sources across active evaluation scope (full vs packet closure).
        let pkt_closure = if self.is_packet_mode {
            collect_packet_task_closure(self.plan, self.pkt_id)
        } else {
            HashSet::new()
        };
        let mut required_sids: BTreeSet<String> = BTreeSet::new();
        for task in &self.plan.tasks {
            if !self.is_packet_mode || pkt_closure.contains(&task.id) {
                required_sids.extend(collect_required_sources(self.plan, task));
            }
        }
        if !self.is_packet_mode {
            for src in &self.plan.sources {
                if !src.source_id.trim().is_empty() {
                    required_sids.insert(src.source_id.trim().to_string());
                }
            }
        }

        let src_map: BTreeMap<&str, &_> = self
            .plan
            .sources
            .iter()
            .map(|s| (s.source_id.as_str(), s))
            .collect();
        let mut manifest_sources: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut changed_source_ids: BTreeSet<String> =
            split_csv_list(self.opts.changed_sources_csv)
                .into_iter()
                .collect();

        for sid in &required_sids {
            let mut mark_missing = |status: &str, reason: &str| {
                self.ev.manifest_counts.2 += 1;
                changed_source_ids.insert(sid.clone());
                self.ev
                    .source_status
                    .insert(sid.clone(), status.to_string());
                self.ev.missing.push(format!("source:{sid}:{reason}"));
            };
            let Some(src) = src_map.get(sid.as_str()) else {
                mark_missing("MISSING_INDEX", "missing_from_evidence_index");
                continue;
            };
            let lp = src.local_path.trim();
            if is_unresolved_marker(lp) || !is_safe_plan_rel_path(lp) {
                mark_missing("UNRESOLVED_LOCAL_PATH", "unresolved_local_path");
                continue;
            }
            let Some(m_path) = resolve_research_source_manifest(self.plan, self.run_dir, sid)
            else {
                mark_missing("MISSING_MANIFEST", "missing_manifest_ref");
                continue;
            };
            manifest_sources
                .entry(m_path)
                .or_default()
                .push(sid.clone());
        }

        for (m_path, sids) in &manifest_sources {
            let req_files: Vec<String> = sids
                .iter()
                .filter_map(|sid| {
                    src_map
                        .get(sid.as_str())
                        .map(|s| s.local_path.trim().to_string())
                })
                .collect();
            let insp = inspect_manifest_with_hash_cache(
                self.wt_root,
                m_path,
                &req_files,
                &mut self.file_hash_cache,
            );
            match insp.status {
                "FRESH" => {
                    self.ev.manifest_counts.0 += 1;
                    self.ev
                        .valid
                        .push(format!("manifest:{m_path}:{}f", insp.files.len()));
                    for sid in sids {
                        self.ev
                            .source_status
                            .insert(sid.clone(), "FRESH".to_string());
                    }
                }
                "STALE" => {
                    self.ev.manifest_counts.1 += 1;
                    self.ev
                        .stale
                        .push(format!("manifest:{m_path}:{}", insp.detail));
                    let mut mapped = false;
                    for sid in sids {
                        let lp = normalize_path_value(&src_map[sid.as_str()].local_path);
                        if insp.stale_files.iter().any(|f| {
                            paths_equal_fs(&normalize_path_value(f), &lp, self.case_insensitive)
                        }) {
                            changed_source_ids.insert(sid.clone());
                            self.ev
                                .source_status
                                .insert(sid.clone(), "STALE".to_string());
                            mapped = true;
                        } else {
                            self.ev
                                .source_status
                                .entry(sid.clone())
                                .or_insert_with(|| "STALE".to_string());
                        }
                    }
                    if !mapped {
                        changed_source_ids.extend(sids.iter().cloned());
                    }
                }
                other => {
                    self.ev.manifest_counts.2 += 1;
                    self.ev
                        .missing
                        .push(format!("manifest:{m_path}:{}", insp.detail));
                    for sid in sids {
                        changed_source_ids.insert(sid.clone());
                        self.ev.source_status.insert(sid.clone(), other.to_string());
                    }
                }
            }
            self.ev.manifest_results.insert(m_path.clone(), insp);
        }
        changed_source_ids
    }

    fn collect_context_and_ledger_evidence(&mut self) -> (Option<LedgerInspection>, Vec<String>) {
        let mut open_findings = Vec::new();
        if !self.is_packet_mode {
            if let Ok(rd) = fs::read_dir(self.run_dir) {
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
                    let cp_str = display_clean(&cp);
                    let ci = inspect_context_cache_with_maps(
                        self.wt_root,
                        self.live_head,
                        &cp_str,
                        self.combined_ignore,
                        self.wt_maps,
                        &mut self.ancestry_cache,
                    );
                    match ci.status {
                        "FRESH" => self.ev.valid.push(format!(
                            "context:{}:FRESH(anchor={},graph={})",
                            ci.scope_id, ci.anchor_status, ci.graph_index_status
                        )),
                        "STALE" => self.ev.stale.push(format!(
                            "context:{}:STALE({},anchor={},graph={})",
                            ci.scope_id,
                            ci.reasons.join(","),
                            ci.anchor_status,
                            ci.graph_index_status
                        )),
                        _ => self
                            .ev
                            .missing
                            .push(format!("context:{cp_str}:{}", ci.detail)),
                    }
                }
            }
        }

        let findings_path = self.run_dir.join("findings.md");
        match fs::symlink_metadata(&findings_path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => self
                .malformed_reasons
                .push(format!("RUN_CHECK_FAIL: cannot inspect findings.md: {e}")),
            Ok(_) => {
                match read_nonlink_file_checked(&findings_path, "findings.md", "RUN_CHECK_FAIL") {
                    Ok(f_raw) => {
                        for line in f_raw.lines() {
                            let t = line.trim();
                            let lower = t.to_ascii_lowercase();
                            if t.starts_with("- ")
                                && (lower.contains("unresolved") || !lower.contains("resolved"))
                            {
                                open_findings.push(t.trim_start_matches("- ").trim().to_string());
                            }
                        }
                    }
                    Err(e) => self.malformed_reasons.push(e.message),
                }
            }
        }

        let review_dir = self.run_dir.join("review-loop");
        let ledger_path = review_dir.join("ledger.md");
        if self.is_packet_mode {
            return (None, open_findings);
        }
        match fs::symlink_metadata(&review_dir) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (None, open_findings),
            Err(e) => {
                self.malformed_reasons
                    .push(format!("RUN_CHECK_FAIL: cannot inspect review-loop: {e}"));
                return (None, open_findings);
            }
            Ok(m) if is_reparse_or_symlink_meta(&m) || !m.is_dir() => {
                self.malformed_reasons
                    .push("RUN_CHECK_FAIL: review-loop is not a safe directory".to_string());
                return (None, open_findings);
            }
            Ok(_) => {}
        }
        match fs::symlink_metadata(&ledger_path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (None, open_findings),
            Err(e) => {
                self.malformed_reasons.push(format!(
                    "RUN_CHECK_FAIL: cannot inspect review-loop/ledger.md: {e}"
                ));
                return (None, open_findings);
            }
            Ok(_) => {
                if let Err(e) = open_nonlink_file_checked(
                    &ledger_path,
                    "review-loop/ledger.md",
                    "RUN_CHECK_FAIL",
                ) {
                    self.malformed_reasons.push(e.message);
                    return (None, open_findings);
                }
            }
        }
        let lp_str = display_clean(&ledger_path);
        let li = inspect_review_ledger_readonly(
            self.wt_root,
            &lp_str,
            self.combined_ignore,
            Some((self.wt_maps, self.live_head)),
        );
        match li.status {
            "PASS" => self.ev.valid.push(format!(
                "review-ledger:PASS(indep={},cross_unit={},units={})",
                li.review_independence, li.cross_unit_status, li.unit_count
            )),
            "STALE" => self.ev.stale.push(format!("review-ledger:{}", li.detail)),
            "BLOCKED" | "CORRUPT" => self.ev.failed.push(format!("review-ledger:{}", li.detail)),
            _ => self.ev.unproven.push(format!(
                "review-ledger:{}(blocking={})",
                li.detail,
                if li.blocking_units.is_empty() {
                    "none".to_string()
                } else {
                    li.blocking_units.join(",")
                }
            )),
        }
        (Some(li), open_findings)
    }

    fn evaluate_task_proofs(&mut self) -> Result<TaskProofOutcome, B3Error> {
        let mut out = TaskProofOutcome {
            task_fps: BTreeMap::new(),
            changed_task_ids: split_csv_list(self.opts.changed_tasks_csv)
                .into_iter()
                .collect(),
            valid_completed_work: Vec::new(),
            stale_or_unproven_work: Vec::new(),
            proven_verified_outputs: Vec::new(),
            unintegrated_tasks: Vec::new(),
            integration_prereqs: Vec::new(),
            uncommitted_shared_outputs: BTreeMap::new(),
            next_checks: Vec::new(),
        };
        let mut seen_completed_commits: HashMap<String, String> = HashMap::new();

        for task in &self.plan.tasks {
            let fp = compute_task_contract_fp(self.plan, task)?;
            out.task_fps.insert(task.id.clone(), fp.clone());

            let Some(row) = self.progress.rows.iter().find(|r| r.id == task.id) else {
                continue;
            };
            if !row.spec_fingerprint.is_empty() && row.spec_fingerprint != fp {
                out.changed_task_ids.insert(task.id.clone());
                out.stale_or_unproven_work
                    .push(format!("{}:CONTRACT_FINGERPRINT_CHANGED", task.id));
                continue;
            }

            let blocked_claim = self.plan.claims.iter().find(|c| {
                (c.unit == task.id || task.claims.contains(&c.claim_id))
                    && is_claim_blocked(&c.dispute_status, &c.class)
            });
            if let Some(bc) = blocked_claim {
                self.ev.unproven.push(format!(
                    "{}:claim:{}:{}:{}",
                    task.id, bc.claim_id, bc.dispute_status, bc.class
                ));
            }

            let task_base = if row.base_sha.is_empty() {
                self.progress.run_base_sha.as_str()
            } else {
                row.base_sha.as_str()
            };
            let check_fresh =
                |anc_c: &mut HashMap<(String, String), bool>,
                 diff_c: &mut HashMap<String, Vec<String>>| {
                    check_freshness_with_snapshot(
                        self.wt_root,
                        self.live_head,
                        &row.approach_at_sha,
                        task_base,
                        &row.watched_paths,
                        &task.scope,
                        self.combined_ignore,
                        &self.wt_maps.dirty_all,
                        anc_c,
                        diff_c,
                    )
                };

            let is_done_or_ready = row.status == "completed"
                || row.integration == "output_ready"
                || row.integration == "integrated";
            if !is_done_or_ready {
                if !row.approach_at_sha.is_empty() && !row.watched_paths.is_empty() {
                    if let Err(e) = check_fresh(&mut self.ancestry_cache, &mut self.diff_cache) {
                        out.stale_or_unproven_work
                            .push(format!("{}:{}", task.id, e.message));
                        out.changed_task_ids.insert(task.id.clone());
                    }
                }
                continue;
            }

            let mut proof_reasons: Vec<String> = Vec::new();
            let mut isolated_unintegrated = false;

            if blocked_claim.is_some() {
                proof_reasons.push("BLOCKED_RESEARCH_CLAIM".to_string());
            }
            if matches!(
                row.review.to_ascii_lowercase().as_str(),
                "blocked" | "fail" | "request_changes"
            ) {
                proof_reasons.push(format!("REVIEW_{}", row.review.to_ascii_uppercase()));
            }
            if row.integration == "integrated" && row.status != "completed" {
                proof_reasons.push("CONTRADICTORY_INTEGRATED_NOT_COMPLETED".to_string());
            }
            if matches!(row.status.as_str(), "blocked" | "failed" | "pending")
                && matches!(row.integration.as_str(), "output_ready" | "integrated")
            {
                proof_reasons.push(format!(
                    "CONTRADICTORY_{}_WITH_OUTPUT",
                    row.status.to_ascii_uppercase()
                ));
            }
            let phase_up = row.phase.trim().to_ascii_uppercase();
            let valid_research_phase = phase_up.is_empty()
                || (phase_up.len() == 1 && matches!(phase_up.as_bytes()[0], b'A'..=b'K'));
            if self.plan.kind == PlanKind::ResearchShip && !valid_research_phase {
                proof_reasons.push(format!("INVALID_RESEARCH_PHASE({})", row.phase));
            }
            let requires_commit = (self.plan.kind == PlanKind::Ship
                && row.status == "completed"
                && !task.scope.is_empty())
                || (row.mode == "ISOLATED_WRITES"
                    && (row.status == "completed"
                        || row.integration == "output_ready"
                        || row.integration == "integrated"))
                || (self.plan.kind == PlanKind::ResearchShip
                    && row.status == "completed"
                    && matches!(phase_up.as_str(), "G" | "H" | "I" | "J" | "K")
                    && !task.scope.is_empty());
            if requires_commit && row.commit_shas.is_empty() {
                proof_reasons.push("MISSING_COMMIT_SHA".to_string());
            }

            for csha in &row.commit_shas {
                if !is_hex40(csha) {
                    proof_reasons.push(format!("INVALID_COMMIT_SHA({csha})"));
                    continue;
                }
                if row.status == "completed" {
                    if let Some(prev_tid) = seen_completed_commits.get(csha) {
                        if prev_tid != &task.id {
                            proof_reasons.push(format!("DUPLICATE_TASK_COMMIT({csha}:{prev_tid})"));
                        }
                    } else {
                        seen_completed_commits.insert(csha.clone(), task.id.clone());
                    }
                }
                for (base_ref, tag) in [
                    (&self.progress.run_base_sha, "RUN_BASE"),
                    (&row.base_sha, "TASK_BASE"),
                ] {
                    if !base_ref.is_empty()
                        && !cached_is_ancestor(
                            self.wt_root,
                            base_ref,
                            csha,
                            &mut self.ancestry_cache,
                        )
                        .unwrap_or(false)
                    {
                        proof_reasons.push(format!("COMMIT_NOT_DESCENDING_{tag}({csha})"));
                    }
                }
                if !cached_is_ancestor(self.wt_root, csha, self.live_head, &mut self.ancestry_cache)
                    .unwrap_or(false)
                {
                    if row.mode == "ISOLATED_WRITES" {
                        isolated_unintegrated = true;
                        out.unintegrated_tasks.push(task.id.clone());
                        out.integration_prereqs
                            .push(format!("integrate:{}:{csha}", task.id));
                    } else {
                        proof_reasons.push(format!("COMMIT_NOT_ANCESTOR_OF_HEAD({csha})"));
                    }
                }
            }

            if !isolated_unintegrated
                && !row.approach_at_sha.is_empty()
                && !row.watched_paths.is_empty()
            {
                if let Err(e) = check_fresh(&mut self.ancestry_cache, &mut self.diff_cache) {
                    proof_reasons.push(e.message);
                }
            }

            let need_verify_receipt = self.plan.kind == PlanKind::Ship
                || matches!(phase_up.as_str(), "G" | "H" | "I" | "J" | "K" | "");
            if let Some(rcpt_path) = find_task_receipt_candidate(self.run_dir, Some(row), &task.id)
            {
                let rcpt_str = display_clean(&rcpt_path);
                let target_sha = if row.integration == "output_ready" && row.commit_shas.is_empty()
                {
                    ""
                } else {
                    row.commit_shas.last().map(String::as_str).unwrap_or("")
                };
                let rel_csv = task.scope.join(",");
                let (vr, sum_opt) = test_verify_receipt_with_maps(
                    self.wt_root,
                    &rcpt_str,
                    self.combined_ignore,
                    &task.verification,
                    &rel_csv,
                    target_sha,
                    "",
                    target_sha.is_empty(),
                    target_sha.is_empty().then_some(self.wt_maps),
                    Some(self.live_head),
                );
                if vr.code == 0 {
                    let task_ok = sum_opt.as_ref().map_or(true, |s| {
                        s.task_id.eq_ignore_ascii_case(&task.id)
                            || matches!(s.task_id.to_ascii_lowercase().as_str(), "full" | "batch")
                    });
                    if task_ok {
                        self.ev
                            .valid
                            .push(format!("{}:verify:{}", task.id, rcpt_str));
                    } else {
                        let got_id = sum_opt.map(|s| s.task_id).unwrap_or_default();
                        proof_reasons.push(format!("VERIFY_TASK_MISMATCH(got={got_id})"));
                        self.ev
                            .unproven
                            .push(format!("{}:verify:task_mismatch({got_id})", task.id));
                    }
                } else {
                    proof_reasons.push(vr.message.clone());
                    if vr.message.starts_with("VERIFY_FAILED") {
                        if let Some(sum) = sum_opt {
                            self.ev.failed.push(format!(
                                "{}:{}(receipt_task={},status={},exit={},kind={},log={})",
                                task.id,
                                vr.message,
                                sum.task_id,
                                sum.status,
                                sum.exit_code,
                                sum.failure_kind,
                                sum.log_path
                            ));
                            if self.opts.include_logs && !self.opts.resume_packet {
                                if let Some(exc) =
                                    read_compact_log_excerpt(self.wt_root, &sum.log_path, 35)
                                {
                                    self.ev.log_excerpts.insert(task.id.clone(), exc);
                                }
                            }
                        } else {
                            self.ev.failed.push(format!("{}:{}", task.id, vr.message));
                        }
                    } else if vr.message.starts_with("VERIFY_STALE") {
                        self.ev.stale.push(format!("{}:{}", task.id, vr.message));
                    } else {
                        self.ev.unproven.push(format!("{}:{}", task.id, vr.message));
                    }
                }
            } else if need_verify_receipt {
                proof_reasons.push("MISSING_VERIFY_RECEIPT".to_string());
                self.ev.missing.push(format!("{}:verify:missing", task.id));
                out.next_checks.push(format!(
                    "b3 guard verify-run --repo-root {} --task-id {} --verify-cmd \"{}\" --receipt-path {}/evidence/{}.verify",
                    self.wt_root.display(),
                    task.id,
                    task.verification,
                    self.run_dir.display(),
                    task.id
                ));
            }

            // F01: Enforce validated manifest coverage for EVERY required research source (never accept row.evidence_refs).
            if self.plan.kind == PlanKind::ResearchShip {
                let req_sids = collect_required_sources(self.plan, task);
                if req_sids.is_empty() && !need_verify_receipt {
                    proof_reasons.push("MISSING_RESEARCH_SOURCE_EVIDENCE".to_string());
                } else {
                    for sid in &req_sids {
                        match self.ev.source_status.get(sid).map(String::as_str) {
                            Some("FRESH") => {}
                            Some("STALE") => {
                                proof_reasons.push(format!("SOURCE_MANIFEST_STALE({sid})"));
                            }
                            Some(other) => {
                                proof_reasons.push(format!(
                                    "MISSING_RESEARCH_SOURCE_EVIDENCE({sid}:{other})"
                                ));
                            }
                            None => {
                                proof_reasons
                                    .push(format!("MISSING_RESEARCH_SOURCE_EVIDENCE({sid})"));
                            }
                        }
                    }
                }
            }

            if proof_reasons.is_empty() {
                let eff_int = if isolated_unintegrated || row.integration == "output_ready" {
                    "output_ready"
                } else if row.status == "completed" {
                    "integrated"
                } else {
                    "output_ready"
                };
                let out_val = if self.plan.kind == PlanKind::ResearchShip && !phase_up.is_empty() {
                    format!("{phase_up}:{eff_int}")
                } else {
                    eff_int.to_string()
                };
                out.proven_verified_outputs
                    .push(format!("{}={out_val}", task.id));
                if self.plan.kind == PlanKind::ResearchShip {
                    for cl in &self.plan.claims {
                        if (cl.unit == task.id || task.claims.contains(&cl.claim_id))
                            && !is_claim_blocked(&cl.dispute_status, &cl.class)
                        {
                            out.proven_verified_outputs
                                .push(format!("{}={out_val}", cl.claim_id));
                        }
                    }
                }
                if eff_int == "integrated" {
                    out.valid_completed_work.push(task.id.clone());
                } else if row.integration == "output_ready" && !isolated_unintegrated {
                    out.integration_prereqs
                        .push(format!("commit_shared:{}", task.id));
                    if row.commit_shas.is_empty() && row.mode != "ISOLATED_WRITES" {
                        let safe_scope: Vec<String> = task
                            .scope
                            .iter()
                            .map(|p| normalize_path_value(p))
                            .filter(|norm| {
                                !norm.is_empty()
                                    && norm != "."
                                    && !is_protected_wave_path(norm)
                                    && test_wave_path_contained(self.wt_root, norm)
                            })
                            .collect();
                        if !safe_scope.is_empty() {
                            out.uncommitted_shared_outputs
                                .insert(task.id.clone(), safe_scope);
                        }
                    }
                }
            } else {
                out.stale_or_unproven_work
                    .push(format!("{}:{}", task.id, proof_reasons.join("+")));
                if proof_reasons
                    .iter()
                    .any(|r| r.contains("STALE") || r.contains("CHANGED"))
                {
                    out.changed_task_ids.insert(task.id.clone());
                }
            }
        }
        Ok(out)
    }

    fn reconcile_reservations(
        &mut self,
        proofs: &mut TaskProofOutcome,
    ) -> (Vec<ReservationSummary>, BTreeSet<String>) {
        let mut reservations: Vec<ReservationSummary> = Vec::new();
        let mut reserved_ids: BTreeSet<String> = BTreeSet::new();

        for rec in self.dispatches.iter().filter(|r| r.state == "active") {
            if !reserved_ids.insert(rec.task_id.clone()) {
                self.malformed_reasons
                    .push(format!("duplicate_active_dispatch({})", rec.task_id));
                continue;
            }
            let host_state = lookup_host_state(self.host_map, &rec.task_id, &rec.agent_id);
            let cur_fp = proofs
                .task_fps
                .get(&rec.task_id)
                .map(String::as_str)
                .unwrap_or("");
            let fp_matches = !cur_fp.is_empty() && cur_fp == rec.dispatch_fingerprint;
            let cls = match host_state {
                HostWorkerState::Failed => "HOST_FAILED_AWAITING_EXIT",
                HostWorkerState::Exited if fp_matches => "AWAITING_HOST_EXIT_RECORD",
                _ if !fp_matches => "STALE_ACTIVE_WRITER",
                _ if rec.dispatch_plan_version != self.plan.version => {
                    "UNAFFECTED_ACTIVE_ACROSS_BUMP"
                }
                _ => "ACTIVE_VALID",
            };
            reservations.push(ReservationSummary {
                task_id: rec.task_id.clone(),
                agent_id: rec.agent_id.clone(),
                mode: rec.mode.clone(),
                worker_root: canonical_norm_path(&rec.worker_root),
                dispatch_plan_version: rec.dispatch_plan_version.clone(),
                dispatch_fingerprint: rec.dispatch_fingerprint.clone(),
                host_state,
                classification: cls.to_string(),
                write_paths: rec.write_paths.clone(),
                read_paths: rec.read_paths.clone(),
                from_dispatch_file: true,
            });
        }

        let wt_top_canon = canonical_norm_path(&self.wt_id.top_norm);
        let active_dispatch_for = |tid: &str| {
            self.dispatches
                .iter()
                .find(|r| r.state == "active" && r.task_id == tid)
        };

        for row in &self.progress.rows {
            if let Some(rec) = active_dispatch_for(&row.id) {
                if row.status == "in_progress"
                    && ((!row.impl_agent.is_empty() && row.impl_agent != rec.agent_id)
                        || (!row.dispatch_plan_version.is_empty()
                            && row.dispatch_plan_version != rec.dispatch_plan_version)
                        || (!row.dispatch_fingerprint.is_empty()
                            && row.dispatch_fingerprint != rec.dispatch_fingerprint))
                {
                    self.malformed_reasons
                        .push(format!("contradictory_progress_dispatch({})", row.id));
                }
                continue;
            }
            if row.status == "in_progress" && !reserved_ids.contains(&row.id) {
                if !row.impl_agent.is_empty() && !row.dispatch_fingerprint.is_empty() {
                    let host_state = lookup_host_state(self.host_map, &row.id, &row.impl_agent);
                    let cur_fp = proofs
                        .task_fps
                        .get(&row.id)
                        .map(String::as_str)
                        .unwrap_or("");
                    let cls = if !cur_fp.is_empty() && cur_fp == row.dispatch_fingerprint {
                        "PROGRESS_ACTIVE_NO_DISPATCH_FILE"
                    } else {
                        "STALE_PROGRESS_ACTIVE_WRITER"
                    };
                    // F04: Prefer canonical task.scope over untrusted row.scope.
                    let canonical_writes = self
                        .plan
                        .tasks
                        .iter()
                        .find(|t| t.id == row.id)
                        .map(|t| t.scope.clone())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| filter_safe_rel_paths(&row.scope));
                    reserved_ids.insert(row.id.clone());
                    reservations.push(ReservationSummary {
                        task_id: row.id.clone(),
                        agent_id: row.impl_agent.clone(),
                        mode: if row.mode.is_empty() {
                            "SHARED_DISJOINT_WRITES".to_string()
                        } else {
                            row.mode.clone()
                        },
                        worker_root: if row.worker_root.is_empty() {
                            wt_top_canon.clone()
                        } else {
                            canonical_norm_path(&row.worker_root)
                        },
                        dispatch_plan_version: row.dispatch_plan_version.clone(),
                        dispatch_fingerprint: row.dispatch_fingerprint.clone(),
                        host_state,
                        classification: cls.to_string(),
                        write_paths: canonical_writes,
                        read_paths: filter_safe_rel_paths(&row.read_only_deps),
                        from_dispatch_file: false,
                    });
                } else {
                    self.malformed_reasons.push(format!(
                        "contradictory_in_progress_missing_dispatch({})",
                        row.id
                    ));
                }
            }
        }

        for at in &self.progress.active_table_rows {
            if let Some(rec) = active_dispatch_for(&at.work_id) {
                if (!at.subagent_id.is_empty() && at.subagent_id != rec.agent_id)
                    || (!at.phase.is_empty() && !rec.stage.is_empty() && at.phase != rec.stage)
                    || (!at.dispatch_fingerprint.is_empty()
                        && at.dispatch_fingerprint != rec.dispatch_fingerprint)
                {
                    self.malformed_reasons.push(format!(
                        "contradictory_active_dispatch_table({})",
                        at.work_id
                    ));
                }
            } else if !reserved_ids.contains(&at.work_id) && !at.subagent_id.is_empty() {
                reserved_ids.insert(at.work_id.clone());
                reservations.push(ReservationSummary {
                    task_id: at.work_id.clone(),
                    agent_id: at.subagent_id.clone(),
                    mode: "SHARED_DISJOINT_WRITES".to_string(),
                    worker_root: wt_top_canon.clone(),
                    dispatch_plan_version: at.dispatch_plan_version.clone(),
                    dispatch_fingerprint: at.dispatch_fingerprint.clone(),
                    host_state: lookup_host_state(self.host_map, &at.work_id, &at.subagent_id),
                    classification: "ACTIVE_TABLE_RESERVATION".to_string(),
                    write_paths: filter_safe_rel_paths(&at.write_paths),
                    read_paths: filter_safe_rel_paths(&at.read_paths),
                    from_dispatch_file: false,
                });
            }
        }

        let reserved_set: HashSet<&str> = reserved_ids.iter().map(String::as_str).collect();
        let reserved_claims = claim_ids_for_units(self.plan, &reserved_set);
        proofs.prune_tasks(&reserved_set);
        if !reserved_claims.is_empty() {
            proofs.proven_verified_outputs.retain(|entry| {
                let tid = entry.split('=').next().unwrap_or("");
                !reserved_claims.contains(tid)
            });
        }
        (reservations, reserved_ids)
    }

    fn reconcile_dag_and_blockers(
        &self,
        reservations: &[ReservationSummary],
        reserved_ids: &BTreeSet<String>,
        changed_source_ids: BTreeSet<String>,
        proofs: &mut TaskProofOutcome,
    ) -> Result<DagReconcileOutcome, B3Error> {
        let baseline = if !self.opts.baseline_plan_path.trim().is_empty() {
            let state_root = resolve_repo_state_root_for_wt(self.wt_root)?;
            let bp_text = read_checked_baseline_file(
                self.wt_root,
                &state_root,
                self.opts.baseline_plan_path,
                "--baseline-plan",
            )?;
            let be_text = if !self.opts.baseline_evidence_index_path.trim().is_empty() {
                Some(read_checked_baseline_file(
                    self.wt_root,
                    &state_root,
                    self.opts.baseline_evidence_index_path,
                    "--baseline-evidence-index",
                )?)
            } else {
                None
            };
            let bp = parse_plan_markdown(&bp_text, be_text.as_deref());
            validate_plan(&bp, &self.progress.mode)?;
            Some(bp)
        } else {
            None
        };

        let active_tasks_csv: String = reserved_ids.iter().cloned().collect::<Vec<_>>().join(",");
        let changed_tasks_joined: String = proofs
            .changed_task_ids
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join(",");
        let changed_sources_joined: String =
            changed_source_ids.into_iter().collect::<Vec<_>>().join(",");
        let graph_init = compute_graph(
            self.plan,
            &proofs.proven_verified_outputs.join(","),
            &active_tasks_csv,
            &proofs.valid_completed_work.join(","),
        )?;
        let plan_opts = PlanCheckOptions {
            changed_tasks_csv: &changed_tasks_joined,
            changed_reqs_csv: self.opts.changed_reqs_csv,
            changed_contracts_csv: self.opts.changed_contracts_csv,
            changed_sources_csv: &changed_sources_joined,
            changed_claims_csv: self.opts.changed_claims_csv,
            changed_paths_csv: self.opts.changed_paths_csv,
            mode: &self.progress.mode,
            ..Default::default()
        };
        let inv = compute_invalidation(self.plan, &graph_init, baseline.as_ref(), &plan_opts)?;

        // F02: Revoke all directly/transitively invalidated completions & outputs BEFORE final DAG eligibility.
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

        let inv_unit_set: HashSet<&str> = inv_by_id.keys().copied().collect();
        let inv_claims = claim_ids_for_units(self.plan, &inv_unit_set);
        let mut invalidated_reported: Vec<String> = Vec::new();
        for (&inv_tid, &(_, stage)) in &inv_by_id {
            let was_comp = proofs.valid_completed_work.iter().any(|x| x == inv_tid);
            let prefix = format!("{inv_tid}=");
            let was_out = proofs
                .proven_verified_outputs
                .iter()
                .any(|e| e.starts_with(&prefix));
            let colon_prefix = format!("{inv_tid}:");
            if (was_comp || was_out)
                && !proofs
                    .stale_or_unproven_work
                    .iter()
                    .any(|s| s.starts_with(&colon_prefix))
            {
                invalidated_reported.push(format!("{inv_tid}:INVALIDATED({stage})"));
            }
        }
        proofs.prune_tasks(&inv_unit_set);
        proofs.stale_or_unproven_work.extend(invalidated_reported);
        if !inv_claims.is_empty() {
            proofs.proven_verified_outputs.retain(|entry| {
                let key = entry.split('=').next().unwrap_or("");
                !inv_claims.contains(key)
            });
        }

        let graph = compute_graph(
            self.plan,
            &proofs.proven_verified_outputs.join(","),
            "",
            &proofs.valid_completed_work.join(","),
        )?;

        let wt_top_canon = canonical_norm_path(&self.wt_id.top_norm);
        let mut eligible_candidates: Vec<String> = Vec::new();
        let mut blocked_tasks: Vec<(String, String)> = Vec::new();
        for g in &graph.tasks {
            let active_res = reservations.iter().find(|r| r.task_id == g.id);
            let mut has_blocker = active_res.is_some();
            if let Some(res) = active_res {
                blocked_tasks.push((
                    g.id.clone(),
                    format!(
                        "ACTIVE_WRITER_RESERVATION({}:{})",
                        res.agent_id,
                        res.host_state.as_str()
                    ),
                ));
            }
            if active_res.is_none() && proofs.valid_completed_work.contains(&g.id) {
                continue;
            }
            let output_ready_prefix = format!("{}=", g.id);
            let is_proven_output_ready = proofs.proven_verified_outputs.iter().any(|e| {
                e.starts_with(&output_ready_prefix)
                    && (e.ends_with("=output_ready") || e.ends_with(":output_ready"))
            });
            if is_proven_output_ready {
                blocked_tasks.push((g.id.clone(), "AWAITING_INTEGRATION".to_string()));
                has_blocker = true;
            }
            let row_opt = self.progress.rows.iter().find(|r| r.id == g.id);
            if row_opt.is_some_and(|r| r.status == "blocked") {
                blocked_tasks.push((g.id.clone(), "CHECKPOINT_BLOCKED".to_string()));
                has_blocker = true;
            }
            if let Some(task) = self.plan.tasks.iter().find(|t| t.id == g.id) {
                let task_wr_norm = row_opt
                    .map(|r| r.worker_root.trim())
                    .filter(|w| !w.is_empty())
                    .map(canonical_norm_path)
                    .unwrap_or_else(|| wt_top_canon.clone());
                if let Some(res) = reservations.iter().find(|res| {
                    res.task_id != g.id
                        && paths_equal_fs(&res.worker_root, &task_wr_norm, self.case_insensitive)
                        && [
                            (&task.scope, &res.write_paths),
                            (&task.watched_paths, &res.write_paths),
                            (&task.scope, &res.read_paths),
                        ]
                        .iter()
                        .any(|(a, b)| any_path_list_overlaps(a, b, self.case_insensitive).is_some())
                }) {
                    blocked_tasks.push((
                        g.id.clone(),
                        format!(
                            "ACTIVE_WRITER_PATH_OVERLAP({}:{})",
                            res.task_id, res.agent_id
                        ),
                    ));
                    has_blocker = true;
                }
            }
            if self.plan.claims.iter().any(|c| {
                (c.unit == g.id
                    || self
                        .plan
                        .tasks
                        .iter()
                        .any(|t| t.id == g.id && t.claims.contains(&c.claim_id)))
                    && is_claim_blocked(&c.dispute_status, &c.class)
            }) {
                blocked_tasks.push((g.id.clone(), "CLAIM_DISPUTED_OR_WITHHELD".to_string()));
                has_blocker = true;
            }
            if let Some((_, stage)) = inv_by_id.get(g.id.as_str()) {
                blocked_tasks.push((
                    g.id.clone(),
                    format!("INVALIDATED_NEEDS_RESET(stage={stage})"),
                ));
                has_blocker = true;
            }
            if g.status == "eligible" {
                if !has_blocker {
                    eligible_candidates.push(g.id.clone());
                }
            } else if g.status == "blocked" {
                blocked_tasks.push((g.id.clone(), g.reason.clone()));
            }
        }
        Ok(DagReconcileOutcome {
            inv,
            affected_transitive_deps,
            eligible_candidates,
            blocked_tasks,
        })
    }

    fn evaluate_accept_result(
        &self,
        spec: &AcceptResultSpec,
        snapshot_stable: bool,
        dag: &DagReconcileOutcome,
        task_fps: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        if !snapshot_stable {
            return Err("SNAPSHOT_UNSTABLE".to_string());
        }
        if self.ownership_status == "owned_by_live_peer_worktree" {
            return Err("LIVE_PEER_OWNED".to_string());
        }
        if !self.identity_blockers.is_empty() || !self.malformed_reasons.is_empty() {
            return Err("RUN_IDENTITY_OR_CHECKPOINT_INVALID".to_string());
        }
        let Some(task) = self.plan.tasks.iter().find(|t| t.id == spec.task_id) else {
            return Err("UNKNOWN_TASK".to_string());
        };
        let norm_spec_wr = if spec.worker_root.is_empty() {
            String::new()
        } else {
            validate_safe_repo_worker_root(&spec.worker_root, self.parent_common_norm, false)
                .map(|(_, canon)| canon)
                .map_err(str::to_string)?
        };
        let rec = if let Some(r) = self
            .dispatches
            .iter()
            .find(|r| r.task_id == spec.task_id && r.agent_id == spec.agent_id)
        {
            r
        } else if self
            .dispatches
            .iter()
            .any(|r| r.state == "active" && r.task_id == spec.task_id)
        {
            return Err("DISPATCH_IDENTITY_MISMATCH".to_string());
        } else {
            return Err("NO_DISPATCH_RECORD".to_string());
        };
        if rec.state != "active" {
            return Err("DISPATCH_ALREADY_EXITED".to_string());
        }
        if spec.mode.is_empty() {
            return Err("MISSING_MODE".to_string());
        }
        if norm_spec_wr.is_empty() {
            return Err("MISSING_WORKER_ROOT".to_string());
        }
        // F03: Accept valid completed handoffs after host exit while immutable dispatch stays active.
        match lookup_host_state(self.host_map, &rec.task_id, &rec.agent_id) {
            HostWorkerState::Running | HostWorkerState::Exited => {}
            HostWorkerState::Failed => return Err("HOST_WORKER_FAILED".to_string()),
            HostWorkerState::Unavailable => return Err("MISSING_HOST_WORKER_STATUS".to_string()),
        }
        let (_, rec_wr) =
            validate_safe_repo_worker_root(&rec.worker_root, self.parent_common_norm, false)
                .map_err(|e| {
                    if e == "WORKER_ROOT_WRONG_REPO" {
                        "DISPATCH_IDENTITY_MISMATCH".to_string()
                    } else {
                        e.to_string()
                    }
                })?;
        if !paths_equal_fs(&rec_wr, &norm_spec_wr, self.case_insensitive) {
            return Err("DISPATCH_IDENTITY_MISMATCH".to_string());
        }
        let stage_ok = if self.plan.kind == PlanKind::ResearchShip {
            !rec.stage.is_empty() && !spec.stage.is_empty() && rec.stage == spec.stage
        } else {
            rec.stage == spec.stage
        };
        if rec.dispatch_plan_version != spec.version
            || rec.dispatch_fingerprint != spec.fp
            || rec.mode != spec.mode
            || !stage_ok
        {
            return Err("DISPATCH_IDENTITY_MISMATCH".to_string());
        }
        if let Some(row) = self.progress.rows.iter().find(|r| r.id == spec.task_id) {
            if row.status == "failed" {
                return Err("TASK_FAILED".to_string());
            }
            if matches!(
                row.review.trim().to_ascii_lowercase().as_str(),
                "fail" | "blocked" | "request_changes"
            ) {
                return Err("REVIEW_FAILED".to_string());
            }
        }
        if let Some(item) = dag.inv.items.iter().find(|i| i.id == spec.task_id) {
            return Err(format!("TASK_INVALIDATED(stage={})", item.stage));
        }
        if let Some((_, reason)) = dag
            .blocked_tasks
            .iter()
            .find(|(id, r)| id == &spec.task_id && !r.starts_with("ACTIVE_WRITER_RESERVATION("))
        {
            return Err(format!("TASK_BLOCKED({reason})"));
        }
        if task_fps.get(&task.id).map(String::as_str).unwrap_or("") != spec.fp {
            return Err("CONTRACT_FINGERPRINT_MISMATCH".to_string());
        }
        Ok(())
    }
}

/// Performs canonical read-only run inspection, reconciliation, compact context packet extraction,
/// single-snapshot evidence aggregation, and worktree health reporting.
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
    let pkt_id = opts.packet.trim();
    let is_packet_mode = !pkt_id.is_empty();
    if opts.resume_packet && (is_packet_mode || !opts.accept_result.trim().is_empty()) {
        return Err(fail(
            "RUN_CHECK_FAIL: --resume-packet cannot be combined with --packet or --accept-result",
            1,
        ));
    }
    if is_packet_mode && !opts.accept_result.trim().is_empty() {
        return Err(fail(
            "RUN_CHECK_FAIL: --packet cannot be combined with --accept-result",
            1,
        ));
    }

    let host_map = parse_host_workers(opts.host_workers)?;
    let accept_spec = if opts.accept_result.trim().is_empty() {
        None
    } else {
        Some(parse_accept_result_spec(opts.accept_result)?)
    };

    // Stage 1: Read target, ownership, snapshot stamp, checkpoints, plan, dispatches, and tree maps.
    let tgt = resolve_run_target(
        opts.repo_root,
        opts.namespace,
        opts.run_id,
        "RUN_CHECK_FAIL",
        false,
        "RESOLVE_FAIL: run not found",
    )?
    .expect("required run target");
    let (wt_root, layout, target_run_id, run_dir) =
        (tgt.wt_root, tgt.layout, tgt.run_id, tgt.run_dir);
    let case_insensitive = test_repo_case_insensitive(&wt_root);
    let wt_id = resolve_safe_worktree_identity(
        &wt_root.to_string_lossy(),
        "missing_repo_root",
        "not_a_git_repo",
        true,
    )?;
    let (_, parent_common_norm) = resolve_repo_name_and_common_key_for_wt(&wt_root)?;

    let own_key = worktree_key_for_wt(&wt_root);
    let own_cur_id = read_current_run_id_file(&layout.current_file);
    let ptr_scan = scan_current_pointers(&layout.current_dir, &own_key, "RUN_CHECK_FAIL")?;
    let mut identity_blockers: Vec<String> = Vec::new();
    let ownership_status = if own_cur_id.as_deref() == Some(target_run_id.as_str()) {
        "owned_by_current_worktree".to_string()
    } else if ptr_scan.live_peer_ids.contains(&target_run_id) {
        identity_blockers.push("owned_by_live_peer_worktree".to_string());
        "owned_by_live_peer_worktree".to_string()
    } else if let Some(stale) = ptr_scan.stale.iter().find(|s| s.run_id == target_run_id) {
        format!("owned_by_missing_peer_worktree({})", stale.wt_root)
    } else {
        "unclaimed".to_string()
    };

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
        for row in &mut p.rows {
            let app_path = run_dir.join("approach").join(format!("{}.md", row.id));
            if app_path.is_file() {
                let res = if opts.resume_packet && row.status == "completed" {
                    read_approach_header_checked(
                        &app_path,
                        &format!("approach/{}.md", row.id),
                        "RUN_CHECK_FAIL",
                    )
                } else {
                    read_nonlink_file_checked(
                        &app_path,
                        &format!("approach/{}.md", row.id),
                        "RUN_CHECK_FAIL",
                    )
                };
                match res {
                    Ok(raw) => apply_approach_file_to_row(row, &raw),
                    Err(e) => malformed_reasons.push(e.message),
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
    if is_packet_mode && !plan.tasks.iter().any(|t| t.id == pkt_id) {
        return Err(fail(
            format!("RUN_CHECK_FAIL: unknown task/unit '{pkt_id}' for --packet"),
            1,
        ));
    }

    let dispatches = load_dispatch_records(&run_dir)?;
    let historical_artifacts = collect_historical_artifacts(&run_dir, &dispatches);

    let mut combined_ignore: Vec<String> = Vec::new();
    for p in &progress.initial_dirty_paths {
        let norm = normalize_path_value(p);
        if !is_safe_dirty_ignore_token(&norm) {
            malformed_reasons.push(format!("unsafe_initial_dirty_path({p})"));
        } else {
            push_unique_str(&mut combined_ignore, norm);
        }
    }
    if !opts.ignore_dirty_paths.trim().is_empty() {
        for p in split_path_csv_checked(opts.ignore_dirty_paths, "RUN_CHECK_FAIL", false, None)? {
            let norm = normalize_path_value(&p);
            if !is_safe_dirty_ignore_token(&norm) {
                return Err(fail(
                    format!("RUN_CHECK_FAIL: --ignore-dirty-paths cannot contain '{p}'"),
                    1,
                ));
            }
            push_unique_str(&mut combined_ignore, norm);
        }
    }
    let wt_maps = collect_tree_fingerprint_maps(&wt_root, &[], &combined_ignore, "")?;

    let mut eval = RunEvaluator {
        wt_root: &wt_root,
        wt_id: &wt_id,
        parent_common_norm: &parent_common_norm,
        run_dir: &run_dir,
        target_run_id: &target_run_id,
        live_head: &live_head,
        ownership_status: &ownership_status,
        is_research_ns,
        case_insensitive,
        is_packet_mode,
        pkt_id,
        plan_raw: &plan_raw,
        plan: &plan,
        progress: &progress,
        dispatches: &dispatches,
        host_map: &host_map,
        combined_ignore: &combined_ignore,
        wt_maps: &wt_maps,
        opts,
        ancestry_cache: HashMap::new(),
        diff_cache: HashMap::new(),
        file_hash_cache: HashMap::new(),
        identity_blockers,
        malformed_reasons,
        ev: EvidenceSets::default(),
    };

    // Stage 2: Validate resume identity, research manifests, context/ledger evidence, and task proofs.
    eval.validate_identity();
    let changed_source_ids = eval.validate_research_sources();
    let (ledger_inspection, open_findings) = eval.collect_context_and_ledger_evidence();
    let mut proofs = eval.evaluate_task_proofs()?;

    // Stage 3: Reconcile reservations, transitive invalidation, worktree health, snapshot stability, and `--accept-result`.
    let (reservations, reserved_ids) = eval.reconcile_reservations(&mut proofs);
    let dag = eval.reconcile_dag_and_blockers(
        &reservations,
        &reserved_ids,
        changed_source_ids,
        &mut proofs,
    )?;

    let wt_report = if is_packet_mode {
        WorktreeHealthReport::default()
    } else {
        let wt_hints = build_worktree_hints_for_run(
            &layout,
            &run_dir,
            &target_run_id,
            Some(&progress),
            Some(&dispatches),
            &proofs.unintegrated_tasks,
        )?;
        inspect_worktrees_health(opts.repo_root, &wt_hints.0, &combined_ignore)?
    };

    let stamp_after = capture_run_snapshot_stamp(&wt_root, &run_dir, &plan_file, &ev_index_file)?;
    let snapshot_stable = stamp_before == stamp_after;
    if !snapshot_stable {
        eval.identity_blockers
            .push("CONCURRENT_STATE_CHANGE".to_string());
    }

    let can_adopt = ownership_status != "owned_by_live_peer_worktree"
        && snapshot_stable
        && eval.identity_blockers.is_empty()
        && eval.malformed_reasons.is_empty();

    let accept_decision = accept_spec
        .as_ref()
        .map(|spec| eval.evaluate_accept_result(spec, snapshot_stable, &dag, &proofs.task_fps));

    let ev = eval.ev;
    let identity_blockers = eval.identity_blockers;
    let malformed_reasons = eval.malformed_reasons;

    let wt_top_canon = canonical_norm_path(&wt_id.top_norm);
    let has_unexpected_primary_dirty = if is_packet_mode {
        false
    } else {
        let mut expected_prefixes: Vec<&str> = Vec::new();
        for res in &reservations {
            if paths_equal_fs(&res.worker_root, &wt_top_canon, case_insensitive) {
                expected_prefixes.extend(res.write_paths.iter().map(String::as_str));
            }
        }
        for paths in proofs.uncommitted_shared_outputs.values() {
            expected_prefixes.extend(paths.iter().map(String::as_str));
        }
        wt_maps.dirty_all.iter().any(|dp| {
            is_protected_wave_path(dp)
                || !expected_prefixes
                    .iter()
                    .any(|pfx| pfx != &"." && path_matches_prefix(dp, pfx, case_insensitive))
        })
    };

    let needs_attention = !snapshot_stable
        || !identity_blockers.is_empty()
        || !malformed_reasons.is_empty()
        || !progress.blockers.is_empty()
        || !proofs.stale_or_unproven_work.is_empty()
        || !ev.stale.is_empty()
        || !ev.missing.is_empty()
        || !ev.failed.is_empty()
        || !dag.inv.items.is_empty()
        || wt_report.dirty_or_unintegrated_count > 0
        || wt_report.orphaned_or_missing_count > 0
        || matches!(accept_decision, Some(Err(_)));

    let research_state = if plan.kind == PlanKind::Ship {
        "NOT_APPLICABLE"
    } else if plan
        .claims
        .iter()
        .any(|c| is_claim_blocked(&c.dispute_status, &c.class))
    {
        "DISPUTED_OR_WITHHELD"
    } else if ev.manifest_counts.1 > 0 || ev.manifest_counts.2 > 0 {
        "STALE_OR_MISSING_EVIDENCE"
    } else if ev.manifest_counts.0 > 0 {
        "EVIDENCE_VALIDATED"
    } else {
        "UNVERIFIED"
    };
    let engineering_state = if !ev.failed.is_empty()
        || !identity_blockers.is_empty()
        || !malformed_reasons.is_empty()
    {
        "FAILED_OR_BLOCKED"
    } else if proofs.valid_completed_work.len() == plan.tasks.len()
        && !plan.tasks.is_empty()
        && ledger_inspection
            .as_ref()
            .is_some_and(|l| l.status == "PASS")
    {
        "VERIFIED_AND_REVIEWED"
    } else if !proofs.valid_completed_work.is_empty() {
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
        "NONE".to_string()
    } else {
        progress.merge_status.clone()
    };
    let release_state = if progress.run_status == "PASS"
        && !needs_attention
        && proofs.valid_completed_work.len() == plan.tasks.len()
        && !plan.tasks.is_empty()
    {
        "CANDIDATE_READY"
    } else {
        "NOT_READY"
    };
    let header_tag = if !snapshot_stable {
        "CONCURRENT_STATE_CHANGE"
    } else if !identity_blockers.is_empty() || !malformed_reasons.is_empty() {
        "RUN_BLOCKED"
    } else if needs_attention {
        "RUN_ATTENTION"
    } else {
        "RUN_OK"
    };

    let state = RunState {
        wt_root,
        run_dir,
        run_id: target_run_id,
        live_head,
        case_insensitive,
        snapshot_stable,
        ownership_status,
        can_adopt,
        plan,
        progress,
        reservations,
        proofs,
        dag,
        ev,
        historical_artifacts,
        identity_blockers,
        malformed_reasons,
        open_findings,
        wt_report,
        has_unexpected_primary_dirty,
        accept_decision,
        research_state,
        engineering_state,
        editorial_authority_state,
        release_state,
        merge_state,
        header_tag,
        exit_code: if needs_attention { 2 } else { 0 },
    };

    // Stage 4: Report (task-scoped Context Packet, bounded Resume Packet, or full reconciliation summary).
    if is_packet_mode {
        Ok(render_context_packet(&state, pkt_id, opts, fmt))
    } else if opts.resume_packet {
        let resolved_cfg = crate::config::resolve_config(Some(&state.wt_root), None, &[]).config;
        let max_concurrency =
            if resolved_cfg.parallel.execution_mode == crate::config::ExecutionMode::Sequential {
                1usize
            } else {
                super::wave::resolve_concurrency_with_config(0, &resolved_cfg, "RUN_FAIL")?.max(1)
                    as usize
            };
        Ok(render_resume_packet(
            &state,
            opts,
            fmt,
            &resolved_cfg.context,
            max_concurrency,
        ))
    } else {
        Ok(render_run_report(&state, opts, fmt))
    }
}

fn render_run_report(st: &RunState, opts: &RunCheckOptions<'_>, fmt: &str) -> (String, i32) {
    let active_specs = join_reservation_paths(&st.reservations, true);
    let active_reads = join_reservation_paths(&st.reservations, false);
    if fmt.eq_ignore_ascii_case("json") {
        let s = |v: &str| JsonValue::str(v);
        let b = JsonValue::Bool;
        let mut root_fields = vec![
            ("status", s(st.header_tag)),
            ("run_id", s(&st.run_id)),
            ("namespace", s(st.plan.kind.as_str())),
            ("plan_version", s(&st.plan.version)),
            ("live_head", s(&st.live_head)),
            ("snapshot_stable", b(st.snapshot_stable)),
            ("ownership_status", s(&st.ownership_status)),
            ("can_adopt", b(st.can_adopt)),
            (
                "governance",
                json_obj(vec![
                    ("research", s(st.research_state)),
                    ("engineering", s(st.engineering_state)),
                    ("editorial_authority", s(st.editorial_authority_state)),
                    ("release", s(st.release_state)),
                    ("merge", s(&st.merge_state)),
                    ("runtime", s("NOT_VERIFIED")),
                    ("deployment", s("NOT_VERIFIED")),
                ]),
            ),
            (
                "valid_completed_work",
                json_arr(&st.proofs.valid_completed_work),
            ),
            (
                "stale_or_unproven_work",
                json_arr(&st.proofs.stale_or_unproven_work),
            ),
            (
                "affected_transitive_deps",
                json_arr(&st.dag.affected_transitive_deps),
            ),
            ("eligible_candidates", json_arr(&st.dag.eligible_candidates)),
            (
                "blocked_tasks",
                JsonValue::Array(
                    st.dag
                        .blocked_tasks
                        .iter()
                        .map(|(id, r)| json_obj(vec![("id", s(id)), ("reason", s(r))]))
                        .collect(),
                ),
            ),
            (
                "active_reservations",
                JsonValue::Array(
                    st.reservations
                        .iter()
                        .map(|r| {
                            json_obj(vec![
                                ("task_id", s(&r.task_id)),
                                ("agent_id", s(&r.agent_id)),
                                ("mode", s(&r.mode)),
                                ("worker_root", s(&r.worker_root)),
                                ("dispatch_plan_version", s(&r.dispatch_plan_version)),
                                ("dispatch_fingerprint", s(&r.dispatch_fingerprint)),
                                ("host_status", s(r.host_state.as_str())),
                                ("classification", s(&r.classification)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("active_specs", JsonValue::String(active_specs)),
            ("active_reads", JsonValue::String(active_reads)),
            (
                "evidence",
                json_obj(vec![
                    ("valid", json_arr(&st.ev.valid)),
                    ("stale", json_arr(&st.ev.stale)),
                    ("missing", json_arr(&st.ev.missing)),
                    ("failed", json_arr(&st.ev.failed)),
                    ("unproven", json_arr(&st.ev.unproven)),
                ]),
            ),
            ("historical_artifacts", json_arr(&st.historical_artifacts)),
            (
                "integration_prereqs",
                json_arr(&st.proofs.integration_prereqs),
            ),
            ("next_checks", json_arr(&st.proofs.next_checks)),
            ("identity_blockers", json_arr(&st.identity_blockers)),
            ("malformed_reasons", json_arr(&st.malformed_reasons)),
            ("progress_blockers", json_arr(&st.progress.blockers)),
            (
                "worktrees",
                JsonValue::Array(
                    st.wt_report
                        .entries
                        .iter()
                        .map(|w| {
                            json_obj(vec![
                                ("root", s(&w.root)),
                                ("class", s(w.class.as_str())),
                                ("cleanup_candidate", b(w.cleanup_candidate)),
                                ("is_dirty", b(w.is_dirty)),
                                ("integrated_into_parent", b(w.integrated_into_parent)),
                                ("owners", json_arr(&w.owner_tasks)),
                                ("reasons", json_arr(&w.reasons)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ];
        if let Some(ref dec) = st.accept_decision {
            let v = match dec {
                Ok(()) => "RESULT_ACCEPT".to_string(),
                Err(r) => format!("RESULT_REJECT:{r}"),
            };
            root_fields.push(("result_acceptance", JsonValue::String(v)));
        }
        if opts.include_logs && !st.ev.log_excerpts.is_empty() {
            root_fields.push((
                "log_excerpts",
                json_obj(
                    st.ev
                        .log_excerpts
                        .iter()
                        .map(|(k, v)| (k.as_str(), s(v)))
                        .collect(),
                ),
            ));
        }
        return (json_obj(root_fields).to_json_string(), st.exit_code);
    }

    let mut lines = vec![
        format!(
            "{}: run={} ns={} plan_v={} head={} ownership={} can_adopt={} snapshot_stable={}",
            st.header_tag,
            sanitize_line_val(&st.run_id),
            st.plan.kind.as_str(),
            sanitize_line_val(&st.plan.version),
            sanitize_line_val(&st.live_head),
            sanitize_line_val(&st.ownership_status),
            st.can_adopt,
            st.snapshot_stable
        ),
        format!(
            "states=research:{}|engineering:{}|editorial:{}|release:{}|merge:{}|runtime:NOT_VERIFIED|deployment:NOT_VERIFIED",
            st.research_state,
            st.engineering_state,
            st.editorial_authority_state,
            st.release_state,
            sanitize_line_val(&st.merge_state)
        ),
        format!("valid_completed={}", join_or_none(&st.proofs.valid_completed_work)),
        format!(
            "stale_or_unproven={}",
            join_or_none(&st.proofs.stale_or_unproven_work)
        ),
        format!(
            "affected_transitive={}",
            join_or_none(&st.dag.affected_transitive_deps)
        ),
        format!("eligible={}", join_or_none(&st.dag.eligible_candidates)),
        format!("active_specs={}", sanitize_line_val(&active_specs)),
        format!("active_reads={}", sanitize_line_val(&active_reads)),
        format!(
            "integration_prereqs={}",
            join_or_none(&st.proofs.integration_prereqs)
        ),
        format!(
            "evidence=valid:{}|stale:{}|missing:{}|failed:{}|unproven:{}|historical:{}",
            st.ev.valid.len(),
            st.ev.stale.len(),
            st.ev.missing.len(),
            st.ev.failed.len(),
            st.ev.unproven.len(),
            st.historical_artifacts.len()
        ),
    ];
    for (tag, vals) in [
        ("evidence_stale", &st.ev.stale),
        ("evidence_missing", &st.ev.missing),
        ("evidence_failed", &st.ev.failed),
        ("evidence_unproven", &st.ev.unproven),
    ] {
        if !vals.is_empty() {
            lines.push(format!("{tag}={}", sanitize_line_val(&vals.join(";"))));
        }
    }
    if opts.include_logs {
        for (tid, exc) in &st.ev.log_excerpts {
            lines.push(format!(
                "log_excerpt|{}|{}",
                sanitize_line_val(tid),
                strip_unsafe_control_chars(exc)
                    .replace('\r', "")
                    .replace('\n', "\\n")
            ));
        }
    }
    for (tid, reason) in &st.dag.blocked_tasks {
        lines.push(format!(
            "blocked|{}|reason={}",
            sanitize_line_val(tid),
            sanitize_line_val(reason)
        ));
    }
    for res in &st.reservations {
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
    if let Some(ref dec) = st.accept_decision {
        lines.push(match dec {
            Ok(()) => "result_acceptance=RESULT_ACCEPT".to_string(),
            Err(r) => format!("result_acceptance=RESULT_REJECT:{}", sanitize_line_val(r)),
        });
    }
    for (tag, vals) in [
        ("identity_blockers", &st.identity_blockers),
        ("malformed", &st.malformed_reasons),
        ("progress_blockers", &st.progress.blockers),
        ("next_checks", &st.proofs.next_checks),
    ] {
        if !vals.is_empty() {
            lines.push(format!("{tag}={}", sanitize_line_val(&vals.join(";"))));
        }
    }
    if !st.open_findings.is_empty() {
        lines.push(format!("open_findings={}", st.open_findings.len()));
    }
    lines.push(format!(
        "worktree_health=active_owned:{}|completed_integrated:{}|dirty_or_unintegrated:{}|orphaned_or_missing:{}|cleanup_candidates:{}",
        st.wt_report.active_owned_count,
        st.wt_report.completed_integrated_count,
        st.wt_report.dirty_or_unintegrated_count,
        st.wt_report.orphaned_or_missing_count,
        st.wt_report.cleanup_candidate_count
    ));
    if opts.include_worktrees {
        let (wt_out, _) = format_worktree_health_report(&st.wt_report, "compact");
        lines.extend(wt_out.lines().skip(1).map(str::to_string));
    }
    (lines.join("\n"), st.exit_code)
}

fn is_scoped_ref_token(s: &str) -> bool {
    s.contains(':')
}

fn canonical_read_only_entry(raw: &str) -> String {
    let t = raw.trim();
    if is_scoped_ref_token(t) {
        t.to_string()
    } else {
        normalize_path_value(t)
    }
}

fn push_unique_read_only(out: &mut Vec<String>, candidate: &str, case_insensitive: bool) {
    let canon = canonical_read_only_entry(candidate);
    if canon.is_empty() {
        return;
    }
    let is_dup = out.iter().any(|existing| {
        if is_scoped_ref_token(existing) || is_scoped_ref_token(&canon) {
            existing == &canon
        } else {
            paths_equal_fs(existing, &canon, case_insensitive)
        }
    });
    if !is_dup {
        out.push(canon);
    }
}

#[derive(Clone, Copy)]
struct PacketBudgetMeta<'a> {
    mode: &'a str,
    bytes: usize,
    max_bytes: usize,
    status: &'a str,
    omitted_optional: usize,
    action_hint: &'a str,
}

impl<'a> PacketBudgetMeta<'a> {
    fn to_json(self) -> JsonValue {
        let s = JsonValue::str;
        json_obj(vec![
            ("mode", s(self.mode)),
            ("bytes", JsonValue::num_u64(self.bytes as u64)),
            ("max_bytes", JsonValue::num_u64(self.max_bytes as u64)),
            ("status", s(self.status)),
            (
                "omitted_optional",
                JsonValue::num_u64(self.omitted_optional as u64),
            ),
            ("action_hint", s(self.action_hint)),
            ("runtime_tokens", s("UNKNOWN")),
        ])
    }

    fn to_compact_line(self) -> String {
        format!(
            "packet_budget=mode:{}|bytes:{}|max:{}|status:{}|omitted_optional:{}|telemetry:UNKNOWN",
            self.mode, self.bytes, self.max_bytes, self.status, self.omitted_optional
        )
    }
}

fn build_trimmed_list(items: &[String], omitted: usize) -> Vec<String> {
    if omitted == 0 {
        return items.to_vec();
    }
    let keep = items.len().saturating_sub(omitted);
    let mut out = items[..keep].to_vec();
    out.push(format!("(+{omitted} omitted; see refs)"));
    out
}

fn render_packet_with_measured_bytes<F>(render: F) -> (String, usize)
where
    F: Fn(usize) -> String,
{
    let mut bytes = 1000usize;
    for _ in 0..3 {
        let out = render(bytes);
        let actual = out.len();
        if actual == bytes {
            return (out, actual);
        }
        bytes = actual;
    }
    let out = render(bytes);
    let actual = out.len();
    (out, actual)
}

fn render_adaptive_packet<const N: usize, F>(
    ctx_cfg: &crate::config::ContextConfig,
    lengths: [usize; N],
    exit_code: i32,
    render_variant: F,
) -> (String, i32)
where
    F: Fn([usize; N], &str, &str, usize, &str) -> (String, usize),
{
    if ctx_cfg.mode == crate::config::ContextMode::Native {
        let (out, _) = render_variant([0; N], "native", "native_unbounded", 0, "none");
        return (out, exit_code);
    }

    let (untrimmed, untrimmed_bytes) =
        render_variant([0; N], "adaptive", "within_budget", 0, "none");
    if untrimmed_bytes <= ctx_cfg.packet_max_bytes {
        return (untrimmed, exit_code);
    }

    let mut omitted = [0usize; N];
    for idx in 0..N {
        let len = lengths[idx];
        if len == 0 {
            continue;
        }
        let mut full_try = omitted;
        full_try[idx] = len;
        let total_full: usize = full_try.iter().sum();
        let (full_out, full_bytes) =
            render_variant(full_try, "adaptive", "trimmed_optional", total_full, "none");
        if full_bytes > ctx_cfg.packet_max_bytes {
            omitted[idx] = len;
            continue;
        }
        let mut lo = 1usize;
        let mut hi = len;
        let mut best_out = full_out;
        while lo <= hi {
            let mid = lo + (hi - lo) / 2;
            let mut probe = omitted;
            probe[idx] = mid;
            let total_probe: usize = probe.iter().sum();
            let (out, bytes) =
                render_variant(probe, "adaptive", "trimmed_optional", total_probe, "none");
            if bytes <= ctx_cfg.packet_max_bytes {
                best_out = out;
                if mid == 1 {
                    break;
                }
                hi = mid - 1;
            } else {
                lo = mid + 1;
            }
        }
        return (best_out, exit_code);
    }

    let total_omitted: usize = omitted.iter().sum();
    let (expanded, _) = render_variant(
        omitted,
        "adaptive",
        "expanded_required",
        total_omitted,
        "expand_or_decompose",
    );
    (expanded, exit_code)
}

fn render_context_packet(
    st: &RunState,
    pkt_id: &str,
    opts: &RunCheckOptions<'_>,
    fmt: &str,
) -> (String, i32) {
    let ctx_cfg = crate::config::resolve_config(Some(&st.wt_root), None, &[])
        .config
        .context;
    let task = st
        .plan
        .tasks
        .iter()
        .find(|t| t.id == pkt_id)
        .expect("verified pkt_id");
    let contract_fp = st
        .proofs
        .task_fps
        .get(&task.id)
        .map(String::as_str)
        .unwrap_or("");
    let row_opt = st.progress.rows.iter().find(|r| r.id == task.id);
    let active_res = st
        .reservations
        .iter()
        .find(|r| r.task_id == task.id && r.from_dispatch_file);
    let own_authorized_dispatch = active_res.is_some_and(ReservationSummary::is_authorized_active);

    // F06 + F08: Inherit all applicable blockers; allow own authorized active dispatch without masking peers/stale dispatches.
    let mut blocker_parts: Vec<String> = Vec::new();
    if !st.snapshot_stable {
        blocker_parts.push("CONCURRENT_STATE_CHANGE".to_string());
    }
    for b in &st.identity_blockers {
        if b != "CONCURRENT_STATE_CHANGE" {
            push_unique_str(&mut blocker_parts, b.clone());
        }
    }
    for m in &st.malformed_reasons {
        push_unique_str(&mut blocker_parts, m.clone());
    }
    for (id, task_blk) in &st.dag.blocked_tasks {
        if id == &task.id
            && !(own_authorized_dispatch && task_blk.starts_with("ACTIVE_WRITER_RESERVATION("))
        {
            push_unique_str(&mut blocker_parts, task_blk.clone());
        }
    }
    let blocked_reason = (!blocker_parts.is_empty()).then(|| blocker_parts.join(";"));

    // F04: Canonical task scope strictly from plan (never expand with stale row.scope);
    // surface active immutable dispatch write/read scope separately.
    let owned_paths = task.scope.clone();
    let case_ins = st.case_insensitive;
    let in_owned = |p: &str| {
        let norm_p = canonical_read_only_entry(p);
        if is_scoped_ref_token(&norm_p) {
            false
        } else {
            owned_paths
                .iter()
                .any(|o| paths_equal_fs(&normalize_path_value(o), &norm_p, case_ins))
        }
    };
    let mut read_only_paths: Vec<String> = Vec::new();
    for p in task
        .watched_paths
        .iter()
        .chain(task.consumed_outputs.iter())
        .map(String::as_str)
        .filter(|p| !in_owned(p))
    {
        push_unique_read_only(&mut read_only_paths, p, case_ins);
    }
    if let Some(r) = row_opt {
        for ro in filter_safe_rel_paths(&r.read_only_deps) {
            if !in_owned(&ro) {
                push_unique_read_only(&mut read_only_paths, &ro, case_ins);
            }
        }
    }

    let claim_to_unit = build_claim_to_unit_map(&st.plan);
    let mut prereq_outputs: Vec<String> = Vec::new();
    for pid in collect_direct_prereq_units(&st.plan, task, &claim_to_unit) {
        let eff_int =
            proven_output_status(&st.proofs.proven_verified_outputs, &pid).unwrap_or("pending");
        let prow = st.progress.rows.iter().find(|r| r.id == pid);
        let rcpt = if eff_int == "pending" {
            "none".to_string()
        } else {
            find_task_receipt_candidate(&st.run_dir, prow, &pid)
                .map(|p| display_clean(&p))
                .unwrap_or_else(|| "none".to_string())
        };
        push_unique_str(&mut prereq_outputs, format!("{pid}:{eff_int}:{rcpt}"));
    }

    let mut claim_refs: Vec<String> = Vec::new();
    for c in st
        .plan
        .claims
        .iter()
        .filter(|c| c.unit == task.id || task.claims.contains(&c.claim_id))
    {
        push_unique_str(
            &mut claim_refs,
            format!(
                "{}:{}:{}:{}",
                c.claim_id.trim(),
                c.source_id.trim(),
                c.source_loc.trim(),
                c.dispute_status.trim()
            ),
        );
    }

    let mut source_refs: Vec<String> = Vec::new();
    for sid in collect_required_sources(&st.plan, task) {
        let entry = if let Some(mp) = resolve_research_source_manifest(&st.plan, &st.run_dir, &sid)
        {
            let st_label = st
                .ev
                .manifest_results
                .get(&mp)
                .map(|m| m.status)
                .unwrap_or_else(|| {
                    st.ev
                        .source_status
                        .get(&sid)
                        .map(String::as_str)
                        .unwrap_or("UNKNOWN")
                });
            format!("{sid}:{st_label}:{mp}")
        } else {
            let st_label = st
                .ev
                .source_status
                .get(&sid)
                .map(String::as_str)
                .unwrap_or("UNINDEXED");
            format!("{sid}:{st_label}")
        };
        push_unique_str(&mut source_refs, entry);
    }

    let plan_ref = display_clean(&st.run_dir.join(if st.plan.kind == PlanKind::ResearchShip {
        "research-plan.md"
    } else {
        "master-plan.md"
    }));
    let prog_ref = display_clean(&st.run_dir.join("progress.md"));
    let app_file = st.run_dir.join("approach").join(format!("{}.md", task.id));
    let app_ref = if app_file.is_file() {
        display_clean(&app_file)
    } else {
        "inline".to_string()
    };
    let rcpt_ref = find_task_receipt_candidate(&st.run_dir, row_opt, &task.id)
        .map(|p| display_clean(&p))
        .unwrap_or_else(|| {
            display_clean(
                &st.run_dir
                    .join("evidence")
                    .join(format!("{}.verify", task.id)),
            )
        });
    let objective = if !task.question.is_empty() {
        task.question.clone()
    } else if !task.reqs.is_empty() {
        task.reqs.join(",")
    } else {
        task.id.clone()
    };
    let (dispatch_desc, compact_dispatch_desc, active_write_paths, active_read_paths) =
        match active_res {
            Some(r) => (
                format!(
                    "agent={}|mode={}|v={}|fp={}|root={}|host={}",
                    r.agent_id,
                    r.mode,
                    r.dispatch_plan_version,
                    r.dispatch_fingerprint,
                    r.worker_root,
                    r.host_state.as_str()
                ),
                format!(
                    "agent={}|mode={}|v={}|fp={}|root={}|host={}",
                    sanitize_compact_field(&r.agent_id),
                    sanitize_compact_field(&r.mode),
                    sanitize_compact_field(&r.dispatch_plan_version),
                    sanitize_compact_field(&r.dispatch_fingerprint),
                    sanitize_compact_field(&r.worker_root),
                    sanitize_compact_field(r.host_state.as_str())
                ),
                r.write_paths.clone(),
                r.read_paths.clone(),
            ),
            None => (
                "none".to_string(),
                "none".to_string(),
                Vec::new(),
                Vec::new(),
            ),
        };
    let exit_code = if blocked_reason.is_some() { 2 } else { 0 };
    let is_json = fmt.eq_ignore_ascii_case("json");

    let render_variant = |mode: &str, status: &str, action_hint: &str| -> (String, usize) {
        render_packet_with_measured_bytes(|measured_bytes| {
            let budget = PacketBudgetMeta {
                mode,
                bytes: measured_bytes,
                max_bytes: ctx_cfg.packet_max_bytes,
                status,
                omitted_optional: 0,
                action_hint,
            };
            if is_json {
                let s = |v: &str| JsonValue::str(v);
                let b = JsonValue::Bool;
                let obj = json_obj(vec![
                    (
                        "status",
                        s(if exit_code == 0 {
                            "PACKET_OK"
                        } else {
                            "PACKET_BLOCKED"
                        }),
                    ),
                    ("run_id", s(&st.run_id)),
                    ("task_id", s(&task.id)),
                    ("plan_version", s(&st.plan.version)),
                    ("contract_fingerprint", s(contract_fp)),
                    ("snapshot_stable", b(st.snapshot_stable)),
                    ("ownership_status", s(&st.ownership_status)),
                    ("can_adopt", b(st.can_adopt)),
                    ("objective", s(&objective)),
                    ("acceptance_criteria", json_arr(&task.acceptance_criteria)),
                    ("owned_paths", json_arr(&owned_paths)),
                    ("read_only_paths", json_arr(&read_only_paths)),
                    ("active_dispatch_write_paths", json_arr(&active_write_paths)),
                    ("active_dispatch_read_paths", json_arr(&active_read_paths)),
                    ("required_dependency_outputs", json_arr(&prereq_outputs)),
                    ("claim_refs", json_arr(&claim_refs)),
                    ("source_refs", json_arr(&source_refs)),
                    ("verification_cmd", s(&task.verification)),
                    ("dispatch", s(&dispatch_desc)),
                    (
                        "constraints",
                        s("owned_write_only;no_nested_agents;references_only"),
                    ),
                    ("blocker", s(blocked_reason.as_deref().unwrap_or("none"))),
                    (
                        "artifact_refs",
                        json_obj(vec![
                            ("plan", s(&plan_ref)),
                            ("progress", s(&prog_ref)),
                            ("approach", s(&app_ref)),
                            ("verify_receipt", s(&rcpt_ref)),
                        ]),
                    ),
                    ("ignore_dirty_paths", s(opts.ignore_dirty_paths)),
                    ("packet_budget", budget.to_json()),
                ]);
                obj.to_json_string()
            } else {
                let mut lines = vec![
                    format!(
                        "PACKET_{}: run={} task={} plan_v={} fp={} snapshot_stable={} can_adopt={}",
                        if exit_code == 0 { "OK" } else { "BLOCKED" },
                        sanitize_line_val(&st.run_id),
                        sanitize_line_val(&task.id),
                        sanitize_line_val(&st.plan.version),
                        sanitize_line_val(contract_fp),
                        st.snapshot_stable,
                        st.can_adopt
                    ),
                    format!("objective={}", sanitize_line_val(&objective)),
                    format!(
                        "acs={}",
                        sanitize_line_val(&task.acceptance_criteria.join(" ; "))
                    ),
                ];
                for (tag, items) in [
                    ("owned_paths", &owned_paths),
                    ("read_only_paths", &read_only_paths),
                    ("active_dispatch_writes", &active_write_paths),
                    ("active_dispatch_reads", &active_read_paths),
                    ("prereq_outputs", &prereq_outputs),
                    ("source_refs", &source_refs),
                    ("claim_refs", &claim_refs),
                ] {
                    lines.push(format!("{tag}={}", join_or_none(items)));
                }
                lines.extend([
                    format!("verify_cmd={}", sanitize_line_val(&task.verification)),
                    format!("dispatch={compact_dispatch_desc}"),
                    "constraints=owned_write_only;no_nested_agents;references_only".to_string(),
                    format!(
                        "blocker={}",
                        sanitize_line_val(blocked_reason.as_deref().unwrap_or("none"))
                    ),
                    format!(
                        "refs=plan:{}|progress:{}|approach:{}|receipt:{}",
                        sanitize_compact_field(&plan_ref),
                        sanitize_compact_field(&prog_ref),
                        sanitize_compact_field(&app_ref),
                        sanitize_compact_field(&rcpt_ref)
                    ),
                    budget.to_compact_line(),
                ]);
                lines.join("\n")
            }
        })
    };

    if ctx_cfg.mode == crate::config::ContextMode::Native {
        let (out, _) = render_variant("native", "native_unbounded", "none");
        return (out, exit_code);
    }
    let (within_out, within_bytes) = render_variant("adaptive", "within_budget", "none");
    if within_bytes <= ctx_cfg.packet_max_bytes {
        (within_out, exit_code)
    } else {
        let (expanded_out, _) =
            render_variant("adaptive", "expanded_required", "expand_or_decompose");
        (expanded_out, exit_code)
    }
}

fn format_registry_compact(reg: &BTreeMap<String, String>) -> String {
    if reg.is_empty() {
        return "none".to_string();
    }
    reg.iter()
        .map(|(k, v)| format!("{}: {}", sanitize_line_val(k), sanitize_line_val(v)))
        .collect::<Vec<_>>()
        .join(" ; ")
}

fn is_unhealthy_reservation(r: &ReservationSummary) -> bool {
    !r.from_dispatch_file
        || matches!(
            r.classification.as_str(),
            "HOST_FAILED_AWAITING_EXIT"
                | "STALE_ACTIVE_WRITER"
                | "STALE_PROGRESS_ACTIVE_WRITER"
                | "PROGRESS_ACTIVE_NO_DISPATCH_FILE"
        )
}

fn has_attention_dag_task(st: &RunState) -> bool {
    st.dag.blocked_tasks.iter().any(|(_, reason)| {
        reason == "CHECKPOINT_BLOCKED"
            || reason == "CLAIM_DISPUTED_OR_WITHHELD"
            || reason.starts_with("INVALIDATED_NEEDS_RESET(")
    })
}

fn has_run_level_worktree_blocker(st: &RunState) -> bool {
    st.wt_report.entries.iter().any(|w| {
        w.mid_operation.is_some()
            || w.reasons.iter().any(|r| {
                matches!(
                    r.as_str(),
                    "unsafe_reparse_root"
                        | "repo_mismatch"
                        | "invalid_git_worktree"
                        | "status_check_failed"
                )
            })
            || (w.class == super::worktree::WorktreeHealthClass::OrphanedOrMissing
                && (w.owner_tasks.is_empty()
                    || w.reasons.iter().any(|r| {
                        r == "active_dispatch"
                            || r == "active_pointer"
                            || r == "prunable"
                            || r.starts_with("prunable(")
                            || r.starts_with("unintegrated")
                    })
                    || !w
                        .owner_tasks
                        .iter()
                        .all(|tid| st.proofs.valid_completed_work.contains(tid))))
    })
}

fn has_non_integration_dirty_wt_attention(st: &RunState) -> bool {
    st.has_unexpected_primary_dirty
        || st.wt_report.entries.iter().any(|w| {
            w.class == super::worktree::WorktreeHealthClass::DirtyOrUnintegrated
                && !w.is_primary
                && (w.mid_operation.is_some()
                    || w.is_dirty
                    || w.owner_tasks.is_empty()
                    || !w
                        .owner_tasks
                        .iter()
                        .all(|tid| st.proofs.unintegrated_tasks.contains(tid)))
        })
}

fn compute_available_slots(st: &RunState, max_concurrency: usize) -> usize {
    if st.reservations.iter().any(|r| r.mode == "SEQUENTIAL") {
        0
    } else {
        max_concurrency.max(1).saturating_sub(st.reservations.len())
    }
}

fn compute_verified_dirty_paths(st: &RunState) -> String {
    let mut paths: Vec<String> = Vec::new();
    for scope_paths in st.proofs.uncommitted_shared_outputs.values() {
        for norm in scope_paths {
            if !norm.is_empty()
                && !paths
                    .iter()
                    .any(|existing| paths_equal_fs(existing, norm, st.case_insensitive))
            {
                paths.push(norm.clone());
            }
        }
    }
    if paths.is_empty() {
        "none".to_string()
    } else {
        paths.join(",")
    }
}

fn is_claim_unproven_entry(entry: &str) -> bool {
    entry
        .split_once(':')
        .is_some_and(|(_, rest)| rest.starts_with("claim:"))
}

fn compute_resume_next_action(st: &RunState, available_slots: usize) -> String {
    // 1. Run-level & unhealthy-dispatch blockers halt new dispatch.
    if !st.snapshot_stable
        || !st.identity_blockers.is_empty()
        || !st.malformed_reasons.is_empty()
        || !st.progress.blockers.is_empty()
        || has_run_level_worktree_blocker(st)
        || st.has_unexpected_primary_dirty
        || st.reservations.iter().any(is_unhealthy_reservation)
    {
        return "resolve_blockers".to_string();
    }
    // 2. Evidence drift/failures must be reconciled before fresh dispatch.
    if !st.ev.stale.is_empty()
        || !st.ev.missing.is_empty()
        || !st.ev.failed.is_empty()
        || st.ev.unproven.iter().any(|e| !is_claim_unproven_entry(e))
    {
        return "reconcile_evidence".to_string();
    }
    // 3. Plan/contract invalidations and unproven task state require reset before dispatch.
    if !st.dag.inv.items.is_empty() || !st.proofs.stale_or_unproven_work.is_empty() {
        return "resolve_blockers".to_string();
    }
    // 4. Continuous scheduling: independent/dependency-ready eligible tasks and healthy active
    //    workers proceed without stalling behind AWAITING_INTEGRATION or isolated task blockers.
    if !st.dag.eligible_candidates.is_empty() && available_slots > 0 {
        return "check_wave_dispatch".to_string();
    }
    if !st.reservations.is_empty() {
        return "wait_or_accept_active_workers".to_string();
    }
    // 5. Residual unproven claims, pending integration, task blockers, findings, or finalization.
    if !st.ev.unproven.is_empty() {
        return "reconcile_evidence".to_string();
    }
    if !st.proofs.integration_prereqs.is_empty()
        || st.wt_report.dirty_or_unintegrated_count > 0
        || has_attention_dag_task(st)
        || st
            .dag
            .blocked_tasks
            .iter()
            .any(|(_, r)| r == "AWAITING_INTEGRATION")
    {
        return "resolve_blockers".to_string();
    }
    if !st.plan.tasks.is_empty() && st.proofs.valid_completed_work.len() == st.plan.tasks.len() {
        if st.release_state == "CANDIDATE_READY" && st.open_findings.is_empty() {
            return "completed".to_string();
        }
        if !st.open_findings.is_empty() {
            return "resolve_blockers".to_string();
        }
        return "finalize".to_string();
    }
    "resolve_blockers".to_string()
}

fn render_resume_packet(
    st: &RunState,
    opts: &RunCheckOptions<'_>,
    fmt: &str,
    ctx_cfg: &crate::config::ContextConfig,
    max_concurrency: usize,
) -> (String, i32) {
    let _ = opts;
    let available_slots = compute_available_slots(st, max_concurrency);
    let next_action = compute_resume_next_action(st, available_slots);
    let has_unhealthy_res = st.reservations.iter().any(is_unhealthy_reservation);
    let active_specs = join_reservation_paths(&st.reservations, true);
    let active_reads = join_reservation_paths(&st.reservations, false);
    let verified_dirty_paths = compute_verified_dirty_paths(st);
    let mut ev_attention: Vec<String> = Vec::with_capacity(
        st.ev.stale.len() + st.ev.missing.len() + st.ev.failed.len() + st.ev.unproven.len(),
    );
    for x in &st.ev.stale {
        ev_attention.push(format!("stale:{x}"));
    }
    for x in &st.ev.missing {
        ev_attention.push(format!("missing:{x}"));
    }
    for x in &st.ev.failed {
        ev_attention.push(format!("failed:{x}"));
    }
    for x in &st.ev.unproven {
        ev_attention.push(format!("unproven:{x}"));
    }
    let (resume_tag, eff_exit) = if !st.snapshot_stable
        || !st.identity_blockers.is_empty()
        || !st.malformed_reasons.is_empty()
        || st.ownership_status == "owned_by_live_peer_worktree"
    {
        ("RESUME_BLOCKED", 2)
    } else if !ev_attention.is_empty()
        || !st.proofs.stale_or_unproven_work.is_empty()
        || !st.dag.inv.items.is_empty()
        || has_unhealthy_res
        || next_action == "resolve_blockers"
        || !st.progress.blockers.is_empty()
        || has_run_level_worktree_blocker(st)
        || has_non_integration_dirty_wt_attention(st)
        || has_attention_dag_task(st)
    {
        ("RESUME_ATTENTION", 2)
    } else {
        ("RESUME_OK", 0)
    };
    let plan_id = if !st.plan.plan_id.trim().is_empty() {
        st.plan.plan_id.trim()
    } else {
        st.progress.plan_id.trim()
    };

    let plan_ref = display_clean(&st.run_dir.join(if st.plan.kind == PlanKind::ResearchShip {
        "research-plan.md"
    } else {
        "master-plan.md"
    }));
    let prog_ref = display_clean(&st.run_dir.join("progress.md"));
    let findings_ref = display_clean(&st.run_dir.join("findings.md"));
    let ev_dir_ref = display_clean(&st.run_dir.join("evidence"));
    let is_json = fmt.eq_ignore_ascii_case("json");

    let render_variant = |omitted: [usize; 3],
                          mode: &str,
                          status: &str,
                          omitted_optional: usize,
                          action_hint: &str|
     -> (String, usize) {
        let finding_sums = build_trimmed_list(&st.open_findings, omitted[0]);
        let ev_att = build_trimmed_list(&ev_attention, omitted[1]);
        let comp_ids = build_trimmed_list(&st.proofs.valid_completed_work, omitted[2]);

        render_packet_with_measured_bytes(|measured_bytes| {
            let budget = PacketBudgetMeta {
                mode,
                bytes: measured_bytes,
                max_bytes: ctx_cfg.packet_max_bytes,
                status,
                omitted_optional,
                action_hint,
            };
            if is_json {
                let s = JsonValue::str;
                let b = JsonValue::Bool;
                let obj = json_obj(vec![
                    ("status", s(resume_tag)),
                    ("run_id", s(&st.run_id)),
                    ("namespace", s(st.plan.kind.as_str())),
                    ("plan_id", s(plan_id)),
                    ("plan_version", s(&st.plan.version)),
                    ("live_head", s(&st.live_head)),
                    ("run_base_sha", s(&st.progress.run_base_sha)),
                    ("ownership_status", s(&st.ownership_status)),
                    ("can_adopt", b(st.can_adopt)),
                    ("snapshot_stable", b(st.snapshot_stable)),
                    (
                        "requirements",
                        json_obj(
                            st.plan
                                .reqs_registry
                                .iter()
                                .map(|(k, v)| (k.as_str(), s(v)))
                                .collect(),
                        ),
                    ),
                    (
                        "invariants",
                        json_obj(
                            st.plan
                                .invariants_registry
                                .iter()
                                .map(|(k, v)| (k.as_str(), s(v)))
                                .collect(),
                        ),
                    ),
                    (
                        "blockers",
                        json_obj(vec![
                            ("identity_blockers", json_arr(&st.identity_blockers)),
                            ("malformed_reasons", json_arr(&st.malformed_reasons)),
                            ("progress_blockers", json_arr(&st.progress.blockers)),
                            (
                                "blocked_tasks",
                                JsonValue::Array(
                                    st.dag
                                        .blocked_tasks
                                        .iter()
                                        .map(|(id, r)| {
                                            json_obj(vec![("id", s(id)), ("reason", s(r))])
                                        })
                                        .collect(),
                                ),
                            ),
                        ]),
                    ),
                    (
                        "active_workers",
                        JsonValue::Array(
                            st.reservations
                                .iter()
                                .map(|r| {
                                    json_obj(vec![
                                        ("task_id", s(&r.task_id)),
                                        ("agent_id", s(&r.agent_id)),
                                        ("mode", s(&r.mode)),
                                        ("worker_root", s(&r.worker_root)),
                                        ("dispatch_plan_version", s(&r.dispatch_plan_version)),
                                        ("dispatch_fingerprint", s(&r.dispatch_fingerprint)),
                                        ("host_status", s(r.host_state.as_str())),
                                        ("classification", s(&r.classification)),
                                        ("write_paths", json_arr(&r.write_paths)),
                                        ("read_paths", json_arr(&r.read_paths)),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                    ("eligible", json_arr(&st.dag.eligible_candidates)),
                    ("active_specs", s(&active_specs)),
                    ("active_reads", s(&active_reads)),
                    ("verified_dirty_paths", s(&verified_dirty_paths)),
                    (
                        "available_slots",
                        JsonValue::num_u64(available_slots as u64),
                    ),
                    ("next_action", s(&next_action)),
                    (
                        "completed",
                        json_obj(vec![
                            (
                                "completed_count",
                                JsonValue::num_u64(st.proofs.valid_completed_work.len() as u64),
                            ),
                            ("completed_ids", json_arr(&comp_ids)),
                        ]),
                    ),
                    (
                        "open_findings",
                        json_obj(vec![
                            ("count", JsonValue::num_u64(st.open_findings.len() as u64)),
                            ("summaries", json_arr(&finding_sums)),
                        ]),
                    ),
                    ("evidence_attention", json_arr(&ev_att)),
                    (
                        "artifact_refs",
                        json_obj(vec![
                            ("plan", s(&plan_ref)),
                            ("progress", s(&prog_ref)),
                            ("findings", s(&findings_ref)),
                            ("evidence_dir", s(&ev_dir_ref)),
                        ]),
                    ),
                    ("packet_budget", budget.to_json()),
                ]);
                obj.to_json_string()
            } else {
                let mut lines = vec![
                    format!(
                        "{}: run={} ns={} plan_id={} plan_v={} head={} run_base_sha={} ownership={} can_adopt={} snapshot_stable={}",
                        resume_tag,
                        sanitize_line_val(&st.run_id),
                        st.plan.kind.as_str(),
                        sanitize_line_val(plan_id),
                        sanitize_line_val(&st.plan.version),
                        sanitize_line_val(&st.live_head),
                        sanitize_line_val(&st.progress.run_base_sha),
                        sanitize_line_val(&st.ownership_status),
                        st.can_adopt,
                        st.snapshot_stable
                    ),
                    format!(
                        "requirements={}",
                        format_registry_compact(&st.plan.reqs_registry)
                    ),
                    format!(
                        "invariants={}",
                        format_registry_compact(&st.plan.invariants_registry)
                    ),
                ];
                if st.identity_blockers.is_empty()
                    && st.malformed_reasons.is_empty()
                    && st.progress.blockers.is_empty()
                    && st.dag.blocked_tasks.is_empty()
                {
                    lines.push("blockers=none".to_string());
                } else {
                    if !st.identity_blockers.is_empty() {
                        lines.push(format!(
                            "identity_blockers={}",
                            sanitize_line_val(&st.identity_blockers.join(";"))
                        ));
                    }
                    if !st.malformed_reasons.is_empty() {
                        lines.push(format!(
                            "malformed_reasons={}",
                            sanitize_line_val(&st.malformed_reasons.join(";"))
                        ));
                    }
                    if !st.progress.blockers.is_empty() {
                        lines.push(format!(
                            "progress_blockers={}",
                            sanitize_line_val(&st.progress.blockers.join(";"))
                        ));
                    }
                    for (tid, reason) in &st.dag.blocked_tasks {
                        lines.push(format!(
                            "blocked|{}|reason={}",
                            sanitize_compact_field(tid),
                            sanitize_compact_field(reason)
                        ));
                    }
                }
                if st.reservations.is_empty() {
                    lines.push("active_workers=none".to_string());
                } else {
                    for res in &st.reservations {
                        lines.push(format!(
                            "active_worker|{}|agent={}|mode={}|root={}|v={}|fp={}|host={}|class={}|writes={}|reads={}",
                            sanitize_compact_field(&res.task_id),
                            sanitize_compact_field(&res.agent_id),
                            sanitize_compact_field(&res.mode),
                            sanitize_compact_field(&res.worker_root),
                            sanitize_compact_field(&res.dispatch_plan_version),
                            sanitize_compact_field(&res.dispatch_fingerprint),
                            sanitize_compact_field(res.host_state.as_str()),
                            sanitize_compact_field(&res.classification),
                            sanitize_compact_field(&join_or_none(&res.write_paths)),
                            sanitize_compact_field(&join_or_none(&res.read_paths))
                        ));
                    }
                }
                lines.extend([
                    format!("eligible={}", join_or_none(&st.dag.eligible_candidates)),
                    format!("active_specs={}", sanitize_line_val(&active_specs)),
                    format!("active_reads={}", sanitize_line_val(&active_reads)),
                    format!(
                        "verified_dirty_paths={}",
                        sanitize_line_val(&verified_dirty_paths)
                    ),
                    format!("available_slots={available_slots}"),
                    format!("next_action={}", sanitize_line_val(&next_action)),
                    format!(
                        "completed=count:{}|ids:{}",
                        st.proofs.valid_completed_work.len(),
                        join_or_none(&comp_ids)
                    ),
                    format!(
                        "open_findings=count:{}|summaries:{}",
                        st.open_findings.len(),
                        if finding_sums.is_empty() {
                            "none".to_string()
                        } else {
                            sanitize_compact_field(&finding_sums.join(" ; "))
                        }
                    ),
                    format!(
                        "evidence_attention={}",
                        if ev_att.is_empty() {
                            "none".to_string()
                        } else {
                            sanitize_line_val(&ev_att.join(" ; "))
                        }
                    ),
                    format!(
                        "refs=plan:{}|progress:{}|findings:{}|evidence_dir:{}",
                        sanitize_compact_field(&plan_ref),
                        sanitize_compact_field(&prog_ref),
                        sanitize_compact_field(&findings_ref),
                        sanitize_compact_field(&ev_dir_ref)
                    ),
                    budget.to_compact_line(),
                ]);
                lines.join("\n")
            }
        })
    };

    // Priority order: open_findings summaries -> evidence_attention -> completed_ids.
    render_adaptive_packet(
        ctx_cfg,
        [
            st.open_findings.len(),
            ev_attention.len(),
            st.proofs.valid_completed_work.len(),
        ],
        eff_exit,
        render_variant,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::test_support::{git_ok, init_test_repo};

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
        let (tmp, _state) = init_test_repo("runs-stamp");
        let run_dir = tmp.join("run");
        fs::create_dir_all(&run_dir).unwrap();
        fs::write(tmp.join("a.txt"), "hello\n").unwrap();
        git_ok(&tmp, &["add", "a.txt"]);
        git_ok(&tmp, &["commit", "-m", "init"]);

        let prog = run_dir.join("progress.md");
        let plan = run_dir.join("master-plan.md");
        let ev = run_dir.join("evidence-index.md");
        fs::write(&prog, "# Progress\n- run_id: r1\n").unwrap();
        fs::write(&plan, "# Plan\n- version: 1\n").unwrap();

        let s1 = capture_run_snapshot_stamp(&tmp, &run_dir, &plan, &ev).unwrap();
        fs::write(&prog, "# Progress\n- run_id: r1\n- run_status: changed\n").unwrap();
        let s2 = capture_run_snapshot_stamp(&tmp, &run_dir, &plan, &ev).unwrap();
        assert_ne!(s1, s2, "stamp must detect checkpoint mutation");
    }

    #[test]
    fn packet_helpers_dedup_trim_and_measure_fixed_point() {
        let mut ro = Vec::new();
        push_unique_read_only(&mut ro, "./docs/guide.md", true);
        push_unique_read_only(&mut ro, "docs\\guide.md", true);
        push_unique_read_only(&mut ro, "Docs/guide.md", true);
        push_unique_read_only(&mut ro, "T001:api_v1", true);
        push_unique_read_only(&mut ro, "T002:api_v1", true);
        push_unique_read_only(&mut ro, "T001:api_v1", true);
        assert_eq!(ro, vec!["docs/guide.md", "T001:api_v1", "T002:api_v1"]);

        let items = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(build_trimmed_list(&items, 0), items);
        assert_eq!(
            build_trimmed_list(&items, 2),
            vec!["a".to_string(), "(+2 omitted; see refs)".to_string()]
        );
        assert_eq!(
            build_trimmed_list(&items, 3),
            vec!["(+3 omitted; see refs)".to_string()]
        );

        let pad = "x".repeat(990);
        let (out, len) = render_packet_with_measured_bytes(|b| format!("{pad}|bytes:{b}"));
        assert_eq!(out.len(), len);
        assert_eq!(len, 1001);

        // Binary-search adaptive trimming renders in O(log L), never quadratic O(L^2).
        let big_items: Vec<String> = (0..500).map(|i| format!("ITEM_{i:04}")).collect();
        let cfg = crate::config::ContextConfig {
            mode: crate::config::ContextMode::Adaptive,
            packet_max_bytes: 1024,
        };
        let render_calls = std::cell::Cell::new(0usize);
        let (trimmed, code) =
            render_adaptive_packet(&cfg, [big_items.len()], 0, |om, m, st, oo, _h| {
                render_calls.set(render_calls.get() + 1);
                let sub = build_trimmed_list(&big_items, om[0]);
                render_packet_with_measured_bytes(|b| {
                    format!(
                        "mode={m}|status={st}|oo={oo}|bytes={b}|items={}",
                        sub.join(",")
                    )
                })
            });
        assert_eq!(code, 0);
        assert!(trimmed.len() <= 1024, "trimmed len {}", trimmed.len());
        assert!(
            render_calls.get() <= 20,
            "expected O(log L) <= 20 outer renders, got {}",
            render_calls.get()
        );
    }

    #[test]
    fn read_approach_header_checked_skips_body_sections() {
        let (tmp, _state) = init_test_repo("runs-app-hdr");
        let app = tmp.path.join("T001.md");
        let huge_body = "BODY_SENTINEL ".repeat(500);
        fs::write(
            &app,
            format!(
                "# T001\n- depth: detailed\n- readiness: ready\n- plan_version: 2\n- task_spec_fingerprint: abc123\n- watched_paths: src/a.rs\n## Inspected\n- watched_paths: src/should_not_apply.rs\n{huge_body}\n"
            ),
        )
        .unwrap();
        let hdr = read_approach_header_checked(&app, "approach/T001.md", "RUN_CHECK_FAIL").unwrap();
        assert!(hdr.contains("task_spec_fingerprint: abc123"));
        assert!(!hdr.contains("BODY_SENTINEL"));

        // apply_approach_file_to_row stops at ## heading across all modes (R008 parity).
        let mut row = ParsedProgressRow {
            id: "T001".into(),
            status: "pending".into(),
            phase: "execution".into(),
            mode: String::new(),
            worker_root: String::new(),
            base_sha: String::new(),
            scope: Vec::new(),
            commit_shas: Vec::new(),
            verification: String::new(),
            review: String::new(),
            integration: String::new(),
            readiness: String::new(),
            plan_version: String::new(),
            spec_fingerprint: String::new(),
            evidence_refs: Vec::new(),
            impl_agent: String::new(),
            dispatch_plan_version: String::new(),
            dispatch_fingerprint: String::new(),
            watched_paths: Vec::new(),
            read_only_deps: Vec::new(),
            approach_at_sha: String::new(),
        };
        let full_raw = fs::read_to_string(&app).unwrap();
        apply_approach_file_to_row(&mut row, &full_raw);
        assert_eq!(row.watched_paths, vec!["src/a.rs"]);

        // Both oversized single-line and oversized-body approach files fail validate_nonlink_regular_file identically.
        let big = tmp.path.join("T002.md");
        let giant_line = "X".repeat((MAX_CHECKPOINT_BYTES as usize) + 128);
        fs::write(&big, giant_line).unwrap();
        let err =
            read_approach_header_checked(&big, "approach/T002.md", "RUN_CHECK_FAIL").unwrap_err();
        assert!(
            err.message.contains("exceeds max size limit"),
            "{}",
            err.message
        );
        let big_body = tmp.path.join("T003.md");
        fs::write(
            &big_body,
            format!(
                "# T003\n- readiness: ready\n## Inspected\n{}\n",
                "Y".repeat((MAX_CHECKPOINT_BYTES as usize) + 128)
            ),
        )
        .unwrap();
        let err_body =
            read_approach_header_checked(&big_body, "approach/T003.md", "RUN_CHECK_FAIL")
                .unwrap_err();
        assert!(
            err_body.message.contains("exceeds max size limit"),
            "{}",
            err_body.message
        );
    }

    #[test]
    fn read_run_status_rejects_oversized_progress_fail_closed() {
        let (tmp, _state) = init_test_repo("runs-status-limit");
        let run_dir = tmp.path.join("run");
        fs::create_dir_all(&run_dir).unwrap();
        let big = format!(
            "# Progress\n- run_status: PASS\n{}\n",
            "P".repeat((MAX_CHECKPOINT_BYTES as usize) + 128)
        );
        fs::write(run_dir.join("progress.md"), big).unwrap();
        assert_eq!(read_run_status(&run_dir), "unknown");
    }
}
