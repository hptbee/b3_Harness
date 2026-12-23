use std::path::{Path, PathBuf};

use crate::error::{fail, B3Error};
use crate::fs::{
    find_reparse_in_path_hierarchy, is_reparse_or_symlink, normalize_logical_path_exact,
    paths_equal_fs, strip_unsafe_control_chars, test_checkpoint_path, test_path_match,
    test_worktree_root_overlap,
};
use crate::git::{
    git_err_detail, is_hex40, merge_base_is_ancestor, run_git, run_git_paths_z,
    test_git_dir_mid_operation, GitZMode,
};
use crate::guard::push_unique_str;
use crate::json::JsonValue;

pub(crate) struct WorktreeIdentity {
    pub top_norm: String,
    pub common_dir: String,
    pub git_dir: String,
    pub git_dir_path: PathBuf,
    pub head: String,
}

const NO_ENV: [(&str, &str); 0] = [];

fn reparse_err(path: &Path) -> B3Error {
    fail(
        format!("WORKTREE_UNSAFE: unsafe_reparse_root({})", path.display()),
        2,
    )
}

/// Lexically resolves an OS/Git-reported path against `base` WITHOUT trimming trailing
/// whitespace or rewriting Unix backslashes (`#06/L10`).
fn resolve_exact_git_path(base: &Path, raw: &str) -> PathBuf {
    let raw_p = Path::new(raw);
    let joined = if raw_p.is_absolute() {
        raw_p.to_path_buf()
    } else {
        base.join(raw_p)
    };
    let mut out = PathBuf::new();
    for comp in joined.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    crate::fs::expand_windows_long_existing_prefix(&out)
}

fn exact_path_to_norm_str(p: &Path) -> String {
    #[cfg(windows)]
    {
        p.to_string_lossy().replace('\\', "/")
    }
    #[cfg(not(windows))]
    {
        let s = p.to_string_lossy().into_owned();
        #[cfg(target_os = "macos")]
        {
            if s == "/var" || s.starts_with("/var/") || s == "/tmp" || s.starts_with("/tmp/") {
                return format!("/private{s}");
            }
        }
        s
    }
}

pub(crate) fn resolve_safe_worktree_identity(
    raw_path: &str,
    missing_code: &str,
    not_git_code: &str,
    require_head: bool,
) -> Result<WorktreeIdentity, B3Error> {
    let logical = normalize_logical_path_exact(raw_path)?;
    resolve_safe_worktree_identity_exact(
        &logical,
        raw_path,
        missing_code,
        not_git_code,
        require_head,
    )
}

/// Splits comma-separated `--peer-roots` WITHOUT trimming path whitespace so checkouts with
/// leading/trailing spaces remain distinct (`#06`).
fn split_peer_roots_exact(raw: &str) -> Vec<String> {
    if raw.trim().is_empty() {
        return Vec::new();
    }
    let body = raw
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(raw);
    body.split(',')
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .collect()
}

fn resolve_safe_worktree_identity_exact(
    logical: &Path,
    display_raw: &str,
    missing_code: &str,
    not_git_code: &str,
    require_head: bool,
) -> Result<WorktreeIdentity, B3Error> {
    if let Some(hit) = find_reparse_in_path_hierarchy(logical) {
        return Err(reparse_err(&hit));
    }
    if !logical.is_dir() {
        return Err(fail(
            format!("WORKTREE_UNSAFE: {missing_code}({display_raw})"),
            2,
        ));
    }
    if is_reparse_or_symlink(&logical.join(".git")) {
        return Err(reparse_err(&logical.join(".git")));
    }

    let base_args = [
        "rev-parse",
        "--show-toplevel",
        "--git-common-dir",
        "--git-dir",
        "HEAD",
    ];
    let rp_args = if require_head {
        &base_args[..]
    } else {
        &base_args[..4]
    };
    let expected_lines = if require_head { 4 } else { 3 };
    let rp_res = run_git(logical, rp_args, &NO_ENV, None)?;
    let strip_one_eol = |bytes: &[u8]| -> String {
        let s = String::from_utf8_lossy(bytes);
        s.strip_suffix("\r\n")
            .or_else(|| s.strip_suffix('\n'))
            .unwrap_or(&s)
            .to_string()
    };
    let mut rp_lines: Vec<String> = String::from_utf8_lossy(&rp_res.stdout)
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect();
    if rp_res.exit_code == 0 && rp_lines.len() > expected_lines {
        // L10: Worktree path may contain embedded newlines; query each rev-parse item individually.
        let mut indiv = Vec::with_capacity(expected_lines);
        for flag in &rp_args[1..] {
            let r = run_git(logical, &["rev-parse", flag], &NO_ENV, None)?;
            if r.exit_code != 0 {
                indiv.clear();
                break;
            }
            indiv.push(strip_one_eol(&r.stdout));
        }
        if indiv.len() == expected_lines {
            rp_lines = indiv;
        }
    }
    if rp_res.exit_code != 0 || rp_lines.len() < expected_lines {
        if rp_res.exit_code != 0 && require_head && rp_lines.len() >= 3 {
            return Err(fail("WORKTREE_UNSAFE: unborn_or_invalid_head", 2));
        }
        return Err(if not_git_code == "not_a_git_repo" {
            fail("WORKTREE_UNSAFE: not_a_git_repo", 2)
        } else {
            fail(format!("WORKTREE_UNSAFE: {not_git_code}({display_raw})"), 2)
        });
    }
    let head = if require_head {
        if !is_hex40(&rp_lines[3]) {
            return Err(fail("WORKTREE_UNSAFE: unborn_or_invalid_head", 2));
        }
        rp_lines[3].clone()
    } else {
        String::new()
    };

    let top_full = resolve_exact_git_path(logical, &rp_lines[0]);
    if let Some(hit) = find_reparse_in_path_hierarchy(&top_full) {
        return Err(reparse_err(&hit));
    }
    if is_reparse_or_symlink(&top_full.join(".git")) {
        return Err(reparse_err(&top_full.join(".git")));
    }
    let common_full = resolve_exact_git_path(logical, &rp_lines[1]);
    let git_dir_full = resolve_exact_git_path(logical, &rp_lines[2]);

    Ok(WorktreeIdentity {
        top_norm: exact_path_to_norm_str(&top_full),
        common_dir: exact_path_to_norm_str(&common_full),
        git_dir: exact_path_to_norm_str(&git_dir_full),
        git_dir_path: git_dir_full,
        head,
    })
}

/// Validates Git worktree identity, linked-worktree isolation, base SHA,
/// and non-overlapping peer roots.
pub fn run(
    repo_root_raw: &str,
    expected_root: &str,
    expected_base_sha: &str,
    peer_roots: &str,
    require_isolated: bool,
) -> Result<String, B3Error> {
    let repo_id =
        resolve_safe_worktree_identity(repo_root_raw, "missing_repo_root", "not_a_git_repo", true)?;
    let (actual_root_norm, act_common, act_git_dir, head_raw) = (
        repo_id.top_norm,
        repo_id.common_dir,
        repo_id.git_dir,
        repo_id.head,
    );

    if let Some(mid_op) = test_git_dir_mid_operation(&repo_id.git_dir_path) {
        return Err(fail(
            format!("WORKTREE_UNSAFE: git_op_in_progress({mid_op})"),
            2,
        ));
    }

    let case_insensitive = cfg!(windows) || cfg!(target_os = "macos");
    let is_linked = !paths_equal_fs(&act_git_dir, &act_common, case_insensitive);
    let peer_list = split_peer_roots_exact(peer_roots);
    let has_expected_root = !expected_root.trim().is_empty();
    if require_isolated && !has_expected_root {
        return Err(fail(
            "WORKTREE_UNSAFE: missing_expected_root_for_isolation",
            2,
        ));
    }
    let check_isolation = require_isolated || (has_expected_root && !peer_list.is_empty());

    let mut exp_top_norm = String::new();
    let mut common_same = false;
    if has_expected_root {
        let exp_id = resolve_safe_worktree_identity(
            expected_root,
            "expected_root_missing",
            "expected_root_not_git",
            false,
        )?;
        exp_top_norm = exp_id.top_norm;
        common_same = !act_common.is_empty()
            && !exp_id.common_dir.is_empty()
            && paths_equal_fs(&act_common, &exp_id.common_dir, case_insensitive);

        if !paths_equal_fs(&actual_root_norm, &exp_top_norm, case_insensitive) && !common_same {
            return Err(fail(
                format!("WORKTREE_UNSAFE: root_mismatch(expected={exp_top_norm},actual={actual_root_norm})"),
                2,
            ));
        }
        if check_isolation {
            if test_worktree_root_overlap(&actual_root_norm, &exp_top_norm, case_insensitive) {
                return Err(fail(
                    format!("WORKTREE_UNSAFE: parent_root_reused_or_nested(parent={exp_top_norm},worker={actual_root_norm})"),
                    2,
                ));
            }
            if !is_linked || !common_same {
                return Err(fail(
                    format!("WORKTREE_UNSAFE: not_isolated_linked_worktree(parent={exp_top_norm},worker={actual_root_norm})"),
                    2,
                ));
            }
        }
    }

    if !peer_list.is_empty() {
        let mut seen_tops = vec![actual_root_norm.clone()];
        for peer in &peer_list {
            let peer_id =
                resolve_safe_worktree_identity(peer, "missing_peer_root", "peer_not_git", false)?;
            if !paths_equal_fs(&act_common, &peer_id.common_dir, case_insensitive) {
                return Err(fail(
                    format!(
                        "WORKTREE_UNSAFE: peer_repo_mismatch(expected={act_common},actual={})",
                        peer_id.common_dir
                    ),
                    2,
                ));
            }
            if check_isolation
                && has_expected_root
                && test_worktree_root_overlap(&peer_id.top_norm, &exp_top_norm, case_insensitive)
            {
                return Err(fail(
                    format!("WORKTREE_UNSAFE: parent_root_reused_or_nested(parent={exp_top_norm},worker={})", peer_id.top_norm),
                    2,
                ));
            }
            if seen_tops
                .iter()
                .any(|prev| test_worktree_root_overlap(&peer_id.top_norm, prev, case_insensitive))
            {
                return Err(fail(
                    format!(
                        "WORKTREE_UNSAFE: duplicate_or_nested_worktree({})",
                        peer_id.top_norm
                    ),
                    2,
                ));
            }
            seen_tops.push(peer_id.top_norm);
        }
    }

    let exp_base_trim = expected_base_sha.trim();
    if !exp_base_trim.is_empty() && head_raw != exp_base_trim {
        return Err(fail(
            format!("WORKTREE_UNSAFE: base_mismatch(expected={exp_base_trim},actual={head_raw})"),
            2,
        ));
    }

    let is_isolated = has_expected_root
        && common_same
        && is_linked
        && !test_worktree_root_overlap(&actual_root_norm, &exp_top_norm, case_insensitive);

    Ok(format!(
        "WORKTREE_OK: root={actual_root_norm} head={head_raw} common_dir={act_common} linked={is_linked} isolated={is_isolated}"
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum WorktreeHealthClass {
    ActiveOwned,
    CompletedIntegrated,
    DirtyOrUnintegrated,
    #[default]
    OrphanedOrMissing,
}

impl WorktreeHealthClass {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ActiveOwned => "active_owned",
            Self::CompletedIntegrated => "completed_integrated",
            Self::DirtyOrUnintegrated => "dirty_or_unintegrated",
            Self::OrphanedOrMissing => "orphaned_or_missing",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct KnownWorktreeHint {
    pub root: String,
    pub owner_tasks: Vec<String>,
    pub has_active_dispatch: bool,
    pub has_active_pointer: bool,
    pub tasks_all_integrated: bool,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct WorktreeHealthEntry {
    pub root: String,
    pub is_primary: bool,
    pub exists: bool,
    pub is_linked: bool,
    pub head_sha: String,
    pub branch: String,
    pub is_dirty: bool,
    pub dirty_count: usize,
    pub mid_operation: Option<String>,
    pub prunable: bool,
    pub integrated_into_parent: bool,
    pub class: WorktreeHealthClass,
    pub cleanup_candidate: bool,
    pub owner_tasks: Vec<String>,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct WorktreeHealthReport {
    pub parent_root: String,
    pub parent_head: String,
    pub entries: Vec<WorktreeHealthEntry>,
    pub active_owned_count: usize,
    pub completed_integrated_count: usize,
    pub dirty_or_unintegrated_count: usize,
    pub orphaned_or_missing_count: usize,
    pub cleanup_candidate_count: usize,
}

#[derive(Debug, Clone, Default)]
struct PorcelainWorktreeRecord {
    raw_path: String,
    head_sha: String,
    branch: String,
    is_detached: bool,
    is_bare: bool,
    is_locked: bool,
    prunable: bool,
    prunable_reason: Option<String>,
}

fn parse_worktree_list_porcelain(stdout: &[u8]) -> Vec<PorcelainWorktreeRecord> {
    let mut records = Vec::new();
    let mut current: Option<PorcelainWorktreeRecord> = None;
    let flush = |cur: &mut Option<PorcelainWorktreeRecord>,
                 out: &mut Vec<PorcelainWorktreeRecord>| {
        if let Some(rec) = cur.take().filter(|r| !r.raw_path.is_empty()) {
            out.push(rec);
        }
    };
    let is_nul = stdout.contains(&0);
    let text = String::from_utf8_lossy(stdout);
    let entries: Vec<&str> = if is_nul {
        text.split('\0').collect()
    } else {
        text.lines().collect()
    };
    for line in entries {
        if line.is_empty() || (!is_nul && line.trim().is_empty()) {
            flush(&mut current, &mut records);
        } else if let Some(path) = line.strip_prefix("worktree ") {
            flush(&mut current, &mut records);
            current = Some(PorcelainWorktreeRecord {
                raw_path: path.to_string(),
                ..Default::default()
            });
        } else if let Some(rec) = current.as_mut() {
            if let Some(sha) = line.strip_prefix("HEAD ") {
                rec.head_sha = sha.trim().to_string();
            } else if let Some(br) = line.strip_prefix("branch ") {
                let b = br.trim();
                rec.branch = b.strip_prefix("refs/heads/").unwrap_or(b).to_string();
            } else if line == "detached" {
                rec.is_detached = true;
            } else if line == "bare" {
                rec.is_bare = true;
            } else if line == "locked" || line.starts_with("locked ") {
                rec.is_locked = true;
            } else if line == "prunable" {
                rec.prunable = true;
            } else if let Some(reason) = line.strip_prefix("prunable ") {
                rec.prunable = true;
                rec.prunable_reason = Some(reason.trim().to_string()).filter(|r| !r.is_empty());
            }
        }
    }
    flush(&mut current, &mut records);
    records
}

/// Normalizes a worktree root path with the same macOS `/private` and Windows slash rules as
/// `git worktree list` matching so missing registered worktrees compare symmetrically.
pub(crate) fn normalize_worktree_root_for_match(base: &Path, raw: &str) -> String {
    crate::guard::paths::exact_worker_root_path(&exact_path_to_norm_str(&resolve_exact_git_path(
        base, raw,
    )))
}

/// Lists normalized roots of registered linked Git worktrees (excluding the primary worktree).
pub(crate) fn list_registered_linked_worktree_roots(
    repo_wt: &Path,
) -> Result<Vec<String>, B3Error> {
    let wt_list_res = run_git(
        repo_wt,
        &["worktree", "list", "--porcelain", "-z"],
        &NO_ENV,
        None,
    )?;
    if wt_list_res.exit_code != 0 {
        return Err(fail(
            format!(
                "WORKTREE_UNSAFE: git worktree list failed: {}",
                git_err_detail(&wt_list_res)
            ),
            2,
        ));
    }
    Ok(parse_worktree_list_porcelain(&wt_list_res.stdout)
        .into_iter()
        .skip(1)
        .map(|rec| normalize_worktree_root_for_match(repo_wt, &rec.raw_path))
        .filter(|s| !s.is_empty())
        .collect())
}

fn merge_hints(
    parent_path: &Path,
    hints: &[KnownWorktreeHint],
    case_insensitive: bool,
) -> Vec<(KnownWorktreeHint, bool)> {
    let mut merged: Vec<(KnownWorktreeHint, bool)> = Vec::new();
    for hint in hints {
        if hint.root.trim().is_empty() {
            continue;
        }
        let root_norm = exact_path_to_norm_str(&resolve_exact_git_path(parent_path, &hint.root));
        if root_norm.is_empty() {
            continue;
        }
        let idx = merged
            .iter()
            .position(|(m, _)| paths_equal_fs(&m.root, &root_norm, case_insensitive))
            .unwrap_or_else(|| {
                merged.push((
                    KnownWorktreeHint {
                        root: root_norm,
                        tasks_all_integrated: true,
                        ..Default::default()
                    },
                    false,
                ));
                merged.len() - 1
            });
        let target = &mut merged[idx].0;
        hint.owner_tasks
            .iter()
            .for_each(|t| push_unique_str(&mut target.owner_tasks, t.clone()));
        hint.reasons
            .iter()
            .for_each(|r| push_unique_str(&mut target.reasons, r.clone()));
        target.has_active_dispatch |= hint.has_active_dispatch;
        target.has_active_pointer |= hint.has_active_pointer;
        target.tasks_all_integrated &= hint.tasks_all_integrated;
    }
    merged
}

fn classify_and_finalize_entry(
    mut entry: WorktreeHealthEntry,
    has_valid_git: bool,
    unsafe_reparse: bool,
    is_locked: bool,
    head_integrated: bool,
    hint: Option<&KnownWorktreeHint>,
) -> WorktreeHealthEntry {
    let (active_dispatch, active_pointer, tasks_integrated) =
        hint.map_or((false, false, true), |h| {
            h.owner_tasks
                .iter()
                .for_each(|t| push_unique_str(&mut entry.owner_tasks, t.clone()));
            h.reasons
                .iter()
                .for_each(|r| push_unique_str(&mut entry.reasons, r.clone()));
            (
                h.has_active_dispatch,
                h.has_active_pointer,
                h.tasks_all_integrated,
            )
        });

    for (cond, reason) in [
        (unsafe_reparse, "unsafe_reparse_root"),
        (!entry.exists, "missing_directory"),
        (entry.prunable, "prunable"),
        (active_dispatch, "active_dispatch"),
        (active_pointer, "active_pointer"),
        (entry.is_dirty, "dirty"),
    ] {
        if cond {
            push_unique_str(&mut entry.reasons, reason.to_string());
        }
    }
    if let Some(op) = &entry.mid_operation {
        push_unique_str(&mut entry.reasons, format!("mid_operation({op})"));
    }
    if (entry.exists && has_valid_git && !entry.integrated_into_parent)
        || (!entry.head_sha.is_empty() && !head_integrated)
    {
        push_unique_str(&mut entry.reasons, "unintegrated_commits".to_string());
    }
    if !tasks_integrated {
        push_unique_str(&mut entry.reasons, "unintegrated_tasks".to_string());
    }

    let (class, cleanup_candidate) = if !entry.exists || entry.prunable || !has_valid_git {
        (
            WorktreeHealthClass::OrphanedOrMissing,
            (!entry.exists || entry.prunable)
                && !is_locked
                && entry.is_linked
                && !entry.is_primary
                && !unsafe_reparse
                && !active_dispatch
                && !active_pointer
                && tasks_integrated
                && (entry.head_sha.is_empty() || head_integrated),
        )
    } else if active_dispatch || active_pointer {
        (WorktreeHealthClass::ActiveOwned, false)
    } else if entry.is_dirty
        || entry.mid_operation.is_some()
        || !entry.integrated_into_parent
        || !tasks_integrated
    {
        (WorktreeHealthClass::DirtyOrUnintegrated, false)
    } else {
        let candidate = entry.is_linked && !entry.is_primary && !is_locked;
        if candidate {
            push_unique_str(&mut entry.reasons, "cleanup_candidate".to_string());
        }
        (WorktreeHealthClass::CompletedIntegrated, candidate)
    };

    entry.class = class;
    entry.cleanup_candidate = cleanup_candidate;
    entry
}

/// Dirty-path ignore list scoped to an optional owner worktree root (`None` applies to all worktrees).
pub(crate) struct ScopedDirtyIgnore<'a> {
    pub worktree_root: Option<&'a str>,
    pub paths: &'a [String],
}

/// Inspects all registered Git worktrees and any hinted run worktree roots in strict read-only mode.
pub(crate) fn inspect_worktrees_health(
    repo_root_raw: &str,
    hints: &[KnownWorktreeHint],
    ignore_dirty_paths: &[String],
) -> Result<WorktreeHealthReport, B3Error> {
    if ignore_dirty_paths.is_empty() {
        inspect_worktrees_health_scoped(repo_root_raw, hints, &[])
    } else {
        let scoped = [ScopedDirtyIgnore {
            worktree_root: None,
            paths: ignore_dirty_paths,
        }];
        inspect_worktrees_health_scoped(repo_root_raw, hints, &scoped)
    }
}

/// Inspects all registered Git worktrees and any hinted run worktree roots in strict read-only mode,
/// applying each dirty-path ignore list only to its owning worktree root.
pub(crate) fn inspect_worktrees_health_scoped(
    repo_root_raw: &str,
    hints: &[KnownWorktreeHint],
    ignores: &[ScopedDirtyIgnore<'_>],
) -> Result<WorktreeHealthReport, B3Error> {
    let caller_id =
        resolve_safe_worktree_identity(repo_root_raw, "missing_repo_root", "not_a_git_repo", true)?;
    let caller_root = caller_id.top_norm.clone();
    let caller_path = PathBuf::from(&caller_root);
    let case_insensitive = cfg!(windows) || cfg!(target_os = "macos");

    let wt_list_res = run_git(
        &caller_path,
        &["worktree", "list", "--porcelain", "-z"],
        &NO_ENV,
        None,
    )?;
    if wt_list_res.exit_code != 0 {
        return Err(fail(
            format!(
                "WORKTREE_UNSAFE: git worktree list failed: {}",
                git_err_detail(&wt_list_res)
            ),
            2,
        ));
    }

    let records = parse_worktree_list_porcelain(&wt_list_res.stdout);
    let mut merged_hints = merge_hints(&caller_path, hints, case_insensitive);
    let caller_is_primary =
        paths_equal_fs(&caller_id.git_dir, &caller_id.common_dir, case_insensitive);
    let caller_owns_active_run = merged_hints.iter().any(|(h, _)| {
        h.has_active_pointer && paths_equal_fs(&h.root, &caller_root, case_insensitive)
    });
    // F03: When `--repo-root` is a linked worktree that does not actively own a live run,
    // anchor integration checks against the primary worktree (`records[0]`) so an unmerged
    // linked checkout never compares its HEAD against itself and falsely sets `cleanup_candidate`.
    let (parent_root, parent_head) = if caller_is_primary || caller_owns_active_run {
        (caller_root.clone(), caller_id.head.clone())
    } else if let Some(primary_rec) = records.first() {
        let p_path = resolve_exact_git_path(&caller_path, &primary_rec.raw_path);
        let p_norm = exact_path_to_norm_str(&p_path);
        let p_head = if is_hex40(&primary_rec.head_sha) {
            primary_rec.head_sha.clone()
        } else {
            String::new()
        };
        (p_norm, p_head)
    } else {
        (caller_root.clone(), String::new())
    };
    let mut entries = Vec::with_capacity(records.len() + merged_hints.len());

    for (idx, rec) in records.into_iter().enumerate() {
        // #6/L10: Preserve exact Git worktree path (including trailing spaces/tabs/newlines
        // and Unix backslashes) without calling `resolve_unresolved_path` / `raw.trim()`.
        let wt_path = resolve_exact_git_path(&caller_path, &rec.raw_path);
        let wt_root_norm = exact_path_to_norm_str(&wt_path);
        let branch = if !rec.branch.is_empty() {
            rec.branch
        } else if rec.is_detached {
            "detached".into()
        } else if rec.is_bare {
            "bare".into()
        } else {
            String::new()
        };

        let mut reasons = Vec::new();
        if rec.is_locked {
            push_unique_str(&mut reasons, "locked".into());
        }
        if let Some(pr) = &rec.prunable_reason {
            push_unique_str(&mut reasons, format!("prunable({pr})"));
        }

        let (mut is_primary, mut is_linked) = (idx == 0, idx != 0);
        let (
            mut unsafe_reparse,
            mut has_valid_git,
            mut is_dirty,
            mut dirty_count,
            mut mid_operation,
        ) = (false, false, false, 0usize, None);

        let exists = if rec.is_bare {
            if find_reparse_in_path_hierarchy(&wt_path).is_some() {
                unsafe_reparse = true;
                std::fs::symlink_metadata(&wt_path).is_ok()
            } else {
                let dir_ok = wt_path.is_dir();
                if dir_ok {
                    (is_primary, is_linked, has_valid_git) = (true, false, true);
                }
                dir_ok
            }
        } else {
            let id_res = if paths_equal_fs(&wt_root_norm, &caller_root, case_insensitive) {
                Ok(&caller_id)
            } else {
                Err(())
            };
            let resolved_owned;
            let wt_id_res: Result<&WorktreeIdentity, B3Error> = match id_res {
                Ok(pid) => Ok(pid),
                Err(()) => {
                    resolved_owned = resolve_safe_worktree_identity_exact(
                        &wt_path,
                        &wt_root_norm,
                        "missing_worktree",
                        "not_a_git_repo",
                        false,
                    );
                    resolved_owned
                        .as_ref()
                        .map_err(|e| fail(e.message.clone(), e.code))
                }
            };
            match wt_id_res {
                Ok(wt_id) => {
                    if !paths_equal_fs(&wt_id.common_dir, &caller_id.common_dir, case_insensitive) {
                        push_unique_str(&mut reasons, "repo_mismatch".into());
                    } else {
                        is_primary =
                            paths_equal_fs(&wt_id.git_dir, &wt_id.common_dir, case_insensitive);
                        is_linked = !is_primary;
                        mid_operation =
                            test_git_dir_mid_operation(&wt_id.git_dir_path).map(str::to_string);
                        match run_git_paths_z(
                            &wt_path,
                            &[
                                "status",
                                "--porcelain",
                                "--untracked-files=all",
                                "--ignore-submodules=none",
                                "-z",
                            ],
                            GitZMode::Status,
                            "WORKTREE_UNSAFE",
                            &NO_ENV,
                        ) {
                            Ok(dirty_paths) => {
                                dirty_count = dirty_paths
                                    .into_iter()
                                    .filter(|p| {
                                        !test_checkpoint_path(p)
                                            && !ignores.iter().any(|ig| {
                                                !ig.paths.is_empty()
                                                    && ig.worktree_root.map_or(true, |owner| {
                                                        paths_equal_fs(
                                                            &wt_root_norm,
                                                            owner,
                                                            case_insensitive,
                                                        )
                                                    })
                                                    && test_path_match(p, ig.paths)
                                            })
                                    })
                                    .count();
                                is_dirty = dirty_count > 0;
                                has_valid_git = true;
                            }
                            Err(_) => push_unique_str(&mut reasons, "status_check_failed".into()),
                        }
                    }
                    true
                }
                Err(err) if err.message.contains("unsafe_reparse_root") => {
                    unsafe_reparse = true;
                    std::fs::symlink_metadata(&wt_path).is_ok()
                }
                Err(err) if err.message.contains("missing_worktree") => false,
                Err(_) => {
                    push_unique_str(&mut reasons, "invalid_git_worktree".into());
                    wt_path.is_dir()
                }
            }
        };

        let head_sha = if is_hex40(&rec.head_sha) {
            rec.head_sha
        } else {
            String::new()
        };
        let head_integrated = rec.is_bare
            || is_primary
            || (!head_sha.is_empty()
                && !parent_head.is_empty()
                && (head_sha == parent_head
                    || merge_base_is_ancestor(
                        &caller_path,
                        &head_sha,
                        &parent_head,
                        "WORKTREE_UNSAFE",
                    )
                    .unwrap_or(false)));
        let integrated_into_parent = exists && has_valid_git && head_integrated;

        let hint_idx = merged_hints
            .iter()
            .position(|(h, _)| paths_equal_fs(&h.root, &wt_root_norm, case_insensitive));
        if let Some(hi) = hint_idx {
            merged_hints[hi].1 = true;
        }

        entries.push(classify_and_finalize_entry(
            WorktreeHealthEntry {
                root: wt_root_norm,
                is_primary,
                exists,
                is_linked,
                head_sha,
                branch,
                is_dirty,
                dirty_count,
                mid_operation,
                prunable: rec.prunable,
                integrated_into_parent,
                reasons,
                ..Default::default()
            },
            has_valid_git,
            unsafe_reparse,
            rec.is_locked,
            head_integrated,
            hint_idx.map(|hi| &merged_hints[hi].0),
        ));
    }

    let mut orphaned_hints: Vec<KnownWorktreeHint> = merged_hints
        .into_iter()
        .filter_map(|(h, matched)| (!matched).then_some(h))
        .collect();
    orphaned_hints.sort_by(|a, b| a.root.cmp(&b.root));

    for hint in orphaned_hints {
        let wt_path = PathBuf::from(&hint.root);
        let (exists, unsafe_reparse) = if find_reparse_in_path_hierarchy(&wt_path).is_some() {
            (std::fs::symlink_metadata(&wt_path).is_ok(), true)
        } else {
            (wt_path.is_dir(), false)
        };
        let reasons = if exists && !unsafe_reparse {
            vec!["not_registered_worktree".into()]
        } else {
            Vec::new()
        };
        entries.push(classify_and_finalize_entry(
            WorktreeHealthEntry {
                root: hint.root.clone(),
                exists,
                is_linked: true,
                reasons,
                ..Default::default()
            },
            false,
            unsafe_reparse,
            false,
            true,
            Some(&hint),
        ));
    }

    let mut report = WorktreeHealthReport {
        parent_root,
        parent_head,
        ..Default::default()
    };
    for e in &entries {
        match e.class {
            WorktreeHealthClass::ActiveOwned => report.active_owned_count += 1,
            WorktreeHealthClass::CompletedIntegrated => report.completed_integrated_count += 1,
            WorktreeHealthClass::DirtyOrUnintegrated => report.dirty_or_unintegrated_count += 1,
            WorktreeHealthClass::OrphanedOrMissing => report.orphaned_or_missing_count += 1,
        }
        report.cleanup_candidate_count += usize::from(e.cleanup_candidate);
    }
    report.entries = entries;
    Ok(report)
}

fn sanitize_compact_field(val: &str) -> String {
    strip_unsafe_control_chars(val).replace(['|', '\r', '\n'], "_")
}

/// Formats a `WorktreeHealthReport` in `"compact"` or `"json"` mode with exit code `0` (`WORKTREE_HEALTH_OK`)
/// or `2` (`WORKTREE_HEALTH_ATTENTION`).
pub(crate) fn format_worktree_health_report(
    report: &WorktreeHealthReport,
    format: &str,
) -> (String, i32) {
    let needs_attention =
        report.dirty_or_unintegrated_count > 0 || report.orphaned_or_missing_count > 0;
    let (exit_code, status) = if needs_attention {
        (2, "WORKTREE_HEALTH_ATTENTION")
    } else {
        (0, "WORKTREE_HEALTH_OK")
    };

    if format.trim().eq_ignore_ascii_case("json") {
        let entries_json = report
            .entries
            .iter()
            .map(|e| {
                JsonValue::obj(vec![
                    ("root".into(), JsonValue::str(&e.root)),
                    ("is_primary".into(), JsonValue::Bool(e.is_primary)),
                    ("exists".into(), JsonValue::Bool(e.exists)),
                    ("is_linked".into(), JsonValue::Bool(e.is_linked)),
                    ("head_sha".into(), JsonValue::str(&e.head_sha)),
                    ("branch".into(), JsonValue::str(&e.branch)),
                    ("is_dirty".into(), JsonValue::Bool(e.is_dirty)),
                    (
                        "dirty_count".into(),
                        JsonValue::num_u64(e.dirty_count as u64),
                    ),
                    (
                        "mid_operation".into(),
                        e.mid_operation
                            .as_deref()
                            .map_or(JsonValue::Null, JsonValue::str),
                    ),
                    ("prunable".into(), JsonValue::Bool(e.prunable)),
                    (
                        "integrated_into_parent".into(),
                        JsonValue::Bool(e.integrated_into_parent),
                    ),
                    ("class".into(), JsonValue::str(e.class.as_str())),
                    (
                        "cleanup_candidate".into(),
                        JsonValue::Bool(e.cleanup_candidate),
                    ),
                    (
                        "owner_tasks".into(),
                        JsonValue::Array(e.owner_tasks.iter().map(JsonValue::str).collect()),
                    ),
                    (
                        "reasons".into(),
                        JsonValue::Array(e.reasons.iter().map(JsonValue::str).collect()),
                    ),
                ])
            })
            .collect();
        let payload = JsonValue::obj(vec![
            ("status".into(), JsonValue::str(status)),
            ("parent_root".into(), JsonValue::str(&report.parent_root)),
            ("parent_head".into(), JsonValue::str(&report.parent_head)),
            (
                "total".into(),
                JsonValue::num_u64(report.entries.len() as u64),
            ),
            (
                "active_owned_count".into(),
                JsonValue::num_u64(report.active_owned_count as u64),
            ),
            (
                "completed_integrated_count".into(),
                JsonValue::num_u64(report.completed_integrated_count as u64),
            ),
            (
                "dirty_or_unintegrated_count".into(),
                JsonValue::num_u64(report.dirty_or_unintegrated_count as u64),
            ),
            (
                "orphaned_or_missing_count".into(),
                JsonValue::num_u64(report.orphaned_or_missing_count as u64),
            ),
            (
                "cleanup_candidate_count".into(),
                JsonValue::num_u64(report.cleanup_candidate_count as u64),
            ),
            ("entries".into(), JsonValue::Array(entries_json)),
        ]);
        return (payload.to_json_pretty(), exit_code);
    }

    let or_none = |s: &str| {
        if s.is_empty() {
            "none".into()
        } else {
            sanitize_compact_field(s)
        }
    };
    let mut lines = Vec::with_capacity(report.entries.len() + 1);
    lines.push(format!(
        "{status}: parent={} head={} total={} active_owned={} completed_integrated={} dirty_or_unintegrated={} orphaned_or_missing={} cleanup_candidates={}",
        sanitize_compact_field(&report.parent_root), report.parent_head, report.entries.len(),
        report.active_owned_count, report.completed_integrated_count,
        report.dirty_or_unintegrated_count, report.orphaned_or_missing_count, report.cleanup_candidate_count,
    ));
    for e in &report.entries {
        let head = if e.head_sha.is_empty() {
            "none"
        } else {
            &e.head_sha
        };
        lines.push(format!(
            "worktree|{}|class={}|primary={}|exists={}|linked={}|cleanup_candidate={}|dirty={}|dirty_count={}|integrated={}|branch={}|head={}|owners={}|reasons={}",
            sanitize_compact_field(&e.root), e.class.as_str(), e.is_primary, e.exists, e.is_linked,
            e.cleanup_candidate, e.is_dirty, e.dirty_count, e.integrated_into_parent,
            or_none(&e.branch), head, or_none(&e.owner_tasks.join(",")), or_none(&e.reasons.join(",")),
        ));
    }
    (lines.join("\n"), exit_code)
}

/// Runs standalone read-only worktree health inspection without run-state context.
pub fn run_health_standalone(repo_root_raw: &str, format: &str) -> Result<(String, i32), B3Error> {
    let fmt = format.trim();
    if !fmt.is_empty() && !fmt.eq_ignore_ascii_case("compact") && !fmt.eq_ignore_ascii_case("json")
    {
        return Err(fail(
            format!("WORKTREE_FAIL: invalid --format '{format}' (expected compact|json)"),
            1,
        ));
    }
    let report = inspect_worktrees_health(repo_root_raw, &[], &[])?;
    Ok(format_worktree_health_report(&report, fmt))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::normalize_resolved_git_path;
    use crate::guard::test_support::{git_ok, init_test_repo, StateDirGuard, TempDirGuard};
    use crate::json::parse_json;
    use std::fs;

    fn clean_wt_env(prefix: &str) -> (TempDirGuard, TempDirGuard, StateDirGuard) {
        let (repo, state) = init_test_repo(prefix);
        fs::write(repo.join("README.md"), "init\n").expect("write README");
        git_ok(&repo, &["add", "README.md"]);
        git_ok(&repo, &["commit", "-m", "initial commit"]);
        (repo, TempDirGuard::new(&format!("{prefix}-wts")), state)
    }

    fn add_wt(main_dir: &Path, branch: &str, wt_dir: &Path) {
        git_ok(
            main_dir,
            &[
                "worktree",
                "add",
                "-b",
                branch,
                &wt_dir.to_string_lossy(),
                "HEAD",
            ],
        );
    }

    #[test]
    fn post101_a09_locked_worktree_is_not_a_cleanup_candidate() {
        let (main, dirs, _state) = clean_wt_env("post101-a09");
        let work = dirs.join("held");
        add_wt(&main, "feat/post101-held", &work);
        let inspect = || {
            inspect_worktrees_health(&main.as_str(), &[], &[])
                .unwrap()
                .entries
                .into_iter()
                .find(|e| e.branch == "feat/post101-held")
                .unwrap()
        };
        assert!(inspect().cleanup_candidate);
        git_ok(&main, &["worktree", "lock", work.to_str().unwrap()]);
        let held = inspect();
        git_ok(&main, &["worktree", "unlock", work.to_str().unwrap()]);
        assert!(held.reasons.iter().any(|reason| reason == "locked"));
        assert!(!held.cleanup_candidate, "{held:?}");
        assert!(inspect().cleanup_candidate);

        // Even when a locked linked worktree directory is missing (e.g. unmounted removable drive),
        // Git worktree lock must prevent recommending cleanup.
        git_ok(&main, &["worktree", "lock", work.to_str().unwrap()]);
        crate::fs::remove_dir_tree_safely(&work).unwrap();
        let missing_locked = inspect();
        assert!(!missing_locked.exists);
        assert!(missing_locked.reasons.iter().any(|r| r == "locked"));
        assert!(!missing_locked.cleanup_candidate, "{missing_locked:?}");

        // F03: Running `--repo-root <linked_wt>` on an unmerged linked branch must anchor against
        // primary HEAD rather than comparing `<linked_wt>` HEAD against itself.
        let unmerged = dirs.join("unmerged-self");
        add_wt(&main, "feat/post101-unmerged-self", &unmerged);
        crate::fs::write_atomic_lf(&unmerged.join("feature.txt"), "unmerged\n").unwrap();
        git_ok(&unmerged, &["add", "feature.txt"]);
        git_ok(&unmerged, &["commit", "-m", "unmerged linked commit"]);
        let self_entry = inspect_worktrees_health(unmerged.to_str().unwrap(), &[], &[])
            .unwrap()
            .entries
            .into_iter()
            .find(|e| e.branch == "feat/post101-unmerged-self")
            .unwrap();
        assert!(!self_entry.integrated_into_parent, "{self_entry:?}");
        assert!(!self_entry.cleanup_candidate, "{self_entry:?}");
    }

    #[test]
    fn pr101sol_failed_status_must_not_recommend_cleanup() {
        let (main, dirs, _state) = clean_wt_env("pr101sol-status");
        let work = dirs.join("work");
        add_wt(&main, "feat/pr101sol-status", &work);
        let inspect = || {
            let report = inspect_worktrees_health(&main.as_str(), &[], &[]).unwrap();
            report
                .entries
                .into_iter()
                .find(|e| e.branch == "feat/pr101sol-status")
                .expect("worktree must be listed")
        };
        assert!(inspect().cleanup_candidate);
        fs::write(work.join("README.md"), "keep this change\n").unwrap();
        let git_dir = git_ok(&work, &["rev-parse", "--absolute-git-dir"]);
        let index = std::path::Path::new(&git_dir).join("index");
        let original = fs::read(&index).unwrap();
        // Only damage the disposable linked checkout's private index.
        fs::write(&index, b"invalid index").unwrap();
        let failed = inspect();
        fs::write(&index, original).unwrap();
        assert!(failed.exists && failed.is_linked);
        assert!(
            failed.reasons.iter().any(|s| s == "status_check_failed"),
            "{failed:?}"
        );
        assert!(!failed.cleanup_candidate, "{failed:?}");
        let restored = inspect();
        assert!(restored.is_dirty && !restored.cleanup_candidate);
    }

    #[test]
    fn health_classifies_clean_linked_worktree_as_completed_integrated() {
        let (main_dir, wts, _state) = clean_wt_env("wt-clean");
        add_wt(&main_dir, "feat/clean", &wts.join("wt-clean"));

        let report = inspect_worktrees_health(&main_dir.as_str(), &[], &[]).expect("inspect");
        assert_eq!(report.entries.len(), 2);
        assert_eq!(report.completed_integrated_count, 2);
        assert_eq!(report.active_owned_count, 0);
        assert_eq!(report.dirty_or_unintegrated_count, 0);
        assert_eq!(report.orphaned_or_missing_count, 0);
        assert_eq!(report.cleanup_candidate_count, 1);

        let primary = &report.entries[0];
        assert!(primary.is_primary && !primary.is_linked && !primary.cleanup_candidate);
        assert_eq!(primary.class, WorktreeHealthClass::CompletedIntegrated);

        let linked = &report.entries[1];
        assert!(!linked.is_primary && linked.is_linked && linked.exists && !linked.is_dirty);
        assert!(linked.integrated_into_parent && linked.cleanup_candidate);
        assert_eq!(linked.class, WorktreeHealthClass::CompletedIntegrated);

        let (compact, code) = format_worktree_health_report(&report, "compact");
        assert_eq!(code, 0);
        assert!(compact.starts_with("WORKTREE_HEALTH_OK:"), "{compact}");
        assert!(compact.contains("class=completed_integrated"), "{compact}");
        assert!(compact.contains("cleanup_candidate=true"), "{compact}");

        let (json_out, json_code) =
            run_health_standalone(&main_dir.as_str(), "json").expect("json");
        assert_eq!(json_code, 0);
        let parsed = parse_json(&json_out).expect("parse json");
        assert_eq!(
            parsed.get("status").and_then(|v| v.as_str()),
            Some("WORKTREE_HEALTH_OK")
        );
        assert_eq!(
            parsed
                .get("cleanup_candidate_count")
                .and_then(|v| v.as_i64()),
            Some(1)
        );
    }

    #[test]
    fn health_classifies_dirty_unintegrated_and_ignores_checkpoint_paths() {
        let (main_dir, wts, _state) = clean_wt_env("wt-dirty");
        let (wt_dirty, wt_unmerged) = (wts.join("wt-dirty"), wts.join("wt-unmerged"));
        add_wt(&main_dir, "feat/dirty", &wt_dirty);
        add_wt(&main_dir, "feat/unmerged", &wt_unmerged);

        fs::create_dir_all(wt_dirty.join(".b3/ship/run-1")).expect("mkdir checkpoint");
        fs::write(wt_dirty.join(".b3/ship/run-1/state.txt"), "ok\n").expect("write checkpoint");
        fs::write(wt_dirty.join("ignored.log"), "ignore\n").expect("write ignored");
        fs::write(wt_dirty.join("wip.txt"), "dirty\n").expect("write wip");

        fs::write(wt_unmerged.join("feature.txt"), "new work\n").expect("write feature");
        git_ok(&wt_unmerged, &["add", "feature.txt"]);
        git_ok(&wt_unmerged, &["commit", "-m", "unmerged work"]);

        let ignored = vec!["ignored.log".to_string()];
        let report = inspect_worktrees_health(&main_dir.as_str(), &[], &ignored).expect("inspect");
        assert_eq!(report.dirty_or_unintegrated_count, 2);
        assert_eq!(report.cleanup_candidate_count, 0);

        let dirty_entry = report
            .entries
            .iter()
            .find(|e| e.branch == "feat/dirty")
            .expect("dirty");
        assert!(dirty_entry.is_dirty && !dirty_entry.cleanup_candidate);
        assert_eq!(dirty_entry.dirty_count, 1);
        assert_eq!(dirty_entry.class, WorktreeHealthClass::DirtyOrUnintegrated);
        assert!(dirty_entry.reasons.iter().any(|r| r == "dirty"));

        let unmerged_entry = report
            .entries
            .iter()
            .find(|e| e.branch == "feat/unmerged")
            .expect("unmerged");
        assert!(
            !unmerged_entry.is_dirty
                && !unmerged_entry.integrated_into_parent
                && !unmerged_entry.cleanup_candidate
        );
        assert_eq!(
            unmerged_entry.class,
            WorktreeHealthClass::DirtyOrUnintegrated
        );
        assert!(unmerged_entry
            .reasons
            .iter()
            .any(|r| r == "unintegrated_commits"));

        let (compact, code) = format_worktree_health_report(&report, "compact");
        assert_eq!(code, 2);
        assert!(
            compact.starts_with("WORKTREE_HEALTH_ATTENTION:"),
            "{compact}"
        );

        fs::remove_file(wt_dirty.join("wip.txt")).expect("remove wip");
        let report_after =
            inspect_worktrees_health(&main_dir.as_str(), &[], &ignored).expect("after");
        let cleaned = report_after
            .entries
            .iter()
            .find(|e| e.branch == "feat/dirty")
            .expect("cleaned");
        assert!(!cleaned.is_dirty && cleaned.cleanup_candidate);
        assert_eq!(cleaned.dirty_count, 0);
        assert_eq!(cleaned.class, WorktreeHealthClass::CompletedIntegrated);
    }

    #[test]
    fn health_classifies_active_owned_and_orphaned_or_missing() {
        let (main_dir, wts, _state) = clean_wt_env("wt-orphan");
        let (wt_active, wt_missing) = (wts.join("wt-active"), wts.join("wt-missing"));
        let (wt_hint_missing, wt_hint_active_missing) = (
            wts.join("wt-hint-missing"),
            wts.join("wt-hint-active-missing"),
        );

        add_wt(&main_dir, "feat/active", &wt_active);
        fs::write(wt_active.join("in_progress.txt"), "wip\n").expect("write active wip");
        add_wt(&main_dir, "feat/missing", &wt_missing);
        fs::remove_dir_all(&wt_missing).expect("delete wt_missing directory");

        let hints = vec![
            KnownWorktreeHint {
                root: wt_active.to_string_lossy().into(),
                owner_tasks: vec!["T1".into()],
                has_active_dispatch: true,
                has_active_pointer: false,
                tasks_all_integrated: false,
                reasons: vec!["worker_running".into()],
            },
            KnownWorktreeHint {
                root: wt_hint_missing.to_string_lossy().into(),
                owner_tasks: vec!["T2".into()],
                has_active_dispatch: false,
                has_active_pointer: false,
                tasks_all_integrated: true,
                reasons: vec!["stale_hint".into()],
            },
            KnownWorktreeHint {
                root: wt_hint_active_missing.to_string_lossy().into(),
                owner_tasks: vec!["T3".into()],
                has_active_dispatch: false,
                has_active_pointer: true,
                tasks_all_integrated: false,
                reasons: Vec::new(),
            },
        ];

        let report = inspect_worktrees_health(&main_dir.as_str(), &hints, &[]).expect("inspect");
        assert_eq!(report.active_owned_count, 1);
        assert_eq!(report.completed_integrated_count, 1);
        assert_eq!(report.dirty_or_unintegrated_count, 0);
        assert_eq!(report.orphaned_or_missing_count, 3);
        assert_eq!(report.cleanup_candidate_count, 2);

        let active = report
            .entries
            .iter()
            .find(|e| e.branch == "feat/active")
            .expect("active");
        assert_eq!(active.class, WorktreeHealthClass::ActiveOwned);
        assert!(!active.cleanup_candidate);
        assert_eq!(active.owner_tasks, vec!["T1".to_string()]);
        assert!(active.reasons.iter().any(|r| r == "active_dispatch"));
        assert!(active.reasons.iter().any(|r| r == "dirty"));

        let missing = report
            .entries
            .iter()
            .find(|e| e.branch == "feat/missing")
            .expect("missing");
        assert_eq!(missing.class, WorktreeHealthClass::OrphanedOrMissing);
        assert!(!missing.exists && missing.prunable && missing.cleanup_candidate);

        let hint_missing_norm =
            normalize_resolved_git_path(&main_dir, &wt_hint_missing.to_string_lossy());
        let hint_missing = report
            .entries
            .iter()
            .find(|e| e.root == hint_missing_norm)
            .expect("hint missing");
        assert_eq!(hint_missing.class, WorktreeHealthClass::OrphanedOrMissing);
        assert!(!hint_missing.exists && hint_missing.cleanup_candidate);
        assert_eq!(hint_missing.owner_tasks, vec!["T2".to_string()]);

        let hint_active_norm =
            normalize_resolved_git_path(&main_dir, &wt_hint_active_missing.to_string_lossy());
        let hint_active = report
            .entries
            .iter()
            .find(|e| e.root == hint_active_norm)
            .expect("hint active");
        assert_eq!(hint_active.class, WorktreeHealthClass::OrphanedOrMissing);
        assert!(!hint_active.cleanup_candidate);

        let err = run_health_standalone(&main_dir.as_str(), "yaml").unwrap_err();
        assert_eq!(err.code, 1);
        assert!(err.message.contains("WORKTREE_FAIL"), "{}", err.message);
    }

    #[cfg(target_os = "linux")]
    fn pr101r6_verify_distinct_worktrees(plain: &str, unusual: &str) {
        let (main, dirs, _state) = clean_wt_env("pr101r6-distinct");
        let clean = dirs.join(plain);
        let dirty = dirs.join(unusual);
        add_wt(&main, "feat/pr101r6-clean", &clean);
        add_wt(&main, "feat/pr101r6-dirty", &dirty);
        fs::write(dirty.join("README.md"), "uncommitted\n").unwrap();
        assert!(git_ok(&clean, &["status", "--porcelain"]).is_empty());
        assert!(git_ok(&dirty, &["status", "--porcelain"]).contains("README.md"));

        let report = inspect_worktrees_health(&main.as_str(), &[], &[]).unwrap();
        let a = report
            .entries
            .iter()
            .find(|e| e.branch == "feat/pr101r6-clean")
            .unwrap();
        let b = report
            .entries
            .iter()
            .find(|e| e.branch == "feat/pr101r6-dirty")
            .unwrap();
        assert_eq!(std::path::Path::new(&a.root), clean.as_path());
        assert_eq!(std::path::Path::new(&b.root), dirty.as_path());
        assert!(!a.is_dirty && a.cleanup_candidate, "{a:?}");
        assert!(b.exists && b.is_linked && b.is_dirty, "{b:?}");
        assert_eq!(b.dirty_count, 1, "{b:?}");
        assert!(!b.cleanup_candidate, "{b:?}");
        assert_eq!(report.cleanup_candidate_count, 1);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn pr101r6_worktree_with_trailing_space_is_not_its_clean_sibling() {
        pr101r6_verify_distinct_worktrees("case", "case ");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn pr101r6_unix_backslash_is_a_literal_filename_character() {
        pr101r6_verify_distinct_worktrees("slash/leaf", r"slash\leaf");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn pr101r7_check_worktree_rejects_sibling_sha_for_trailing_space_root() {
        let (main, dirs, _state) = clean_wt_env("pr101r7-wt-space");
        let wt_a = dirs.join("case");
        let wt_b = dirs.join("case ");
        add_wt(&main, "feat/pr101r7-case-a", &wt_a);
        add_wt(&main, "feat/pr101r7-case-b", &wt_b);
        fs::write(wt_b.join("extra.txt"), "distinct commit\n").unwrap();
        git_ok(&wt_b, &["add", "extra.txt"]);
        git_ok(
            &wt_b,
            &["commit", "-m", "commit in trailing-space worktree"],
        );

        let sha_a = git_ok(&wt_a, &["rev-parse", "HEAD"]);
        let sha_b = git_ok(&wt_b, &["rev-parse", "HEAD"]);
        assert_ne!(sha_a, sha_b);

        // Passing wt_b ("case ") with wt_a's SHA must fail with base_mismatch, NOT accept wt_a's HEAD!
        let err = run(
            wt_b.to_str().unwrap(),
            &main.as_str(),
            &sha_a,
            wt_a.to_str().unwrap(),
            true,
        )
        .unwrap_err();
        assert!(
            err.message.contains("base_mismatch"),
            "check-worktree must reject sibling SHA for trailing-space worktree: {}",
            err.message
        );

        // Positive controls: both checkouts accept their own exact SHA and recognize each other as distinct peers.
        let ok_b = run(
            wt_b.to_str().unwrap(),
            &main.as_str(),
            &sha_b,
            wt_a.to_str().unwrap(),
            true,
        )
        .expect("trailing-space worktree must accept its own SHA");
        assert!(
            ok_b.contains("WORKTREE_OK") && ok_b.contains(&sha_b),
            "{ok_b}"
        );

        let ok_a = run(
            wt_a.to_str().unwrap(),
            &main.as_str(),
            &sha_a,
            wt_b.to_str().unwrap(),
            true,
        )
        .expect("plain worktree must accept its own SHA with trailing-space peer");
        assert!(
            ok_a.contains("WORKTREE_OK") && ok_a.contains(&sha_a),
            "{ok_a}"
        );
    }

    #[test]
    fn pr101r7_exact_peer_and_logical_path_preserve_trailing_space() {
        let peers = split_peer_roots_exact("/tmp/case ,/tmp/case");
        assert_eq!(
            peers,
            vec!["/tmp/case ".to_string(), "/tmp/case".to_string()]
        );
        assert!(split_peer_roots_exact("   ").is_empty());
        let p = normalize_logical_path_exact("case ").unwrap();
        assert!(
            p.to_string_lossy().ends_with("case "),
            "normalize_logical_path_exact must preserve trailing space: {}",
            p.display()
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn pr101r5_dirty_worktree_preserves_final_whitespace() {
        let (main, dirs, _state) = clean_wt_env("pr101r5-final");
        for (idx, leaf) in ["line\n", "space ", "tab\t"].iter().enumerate() {
            let branch = format!("feat/pr101r5-final-{idx}");
            let work = dirs.join(leaf);
            add_wt(&main, &branch, &work);
            fs::write(work.join("README.md"), "uncommitted edit\n").unwrap();
            assert!(!dirs.join(leaf.trim_end()).exists());

            let report = inspect_worktrees_health(&main.as_str(), &[], &[]).unwrap();
            let entry = report
                .entries
                .iter()
                .find(|e| e.branch == branch)
                .expect("linked worktree must remain visible");
            assert!(!entry.cleanup_candidate, "leaf={leaf:?} {entry:?}");
            assert!(
                entry.exists && entry.is_linked && entry.is_dirty,
                "{entry:?}"
            );
            assert_eq!(entry.dirty_count, 1, "{entry:?}");
            assert_eq!(entry.class, WorktreeHealthClass::DirtyOrUnintegrated);
            assert_eq!(report.cleanup_candidate_count, 0);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn pr101c_l10_newline_worktree_with_local_edits_is_not_a_cleanup_candidate() {
        let (main, dirs, _state) = clean_wt_env("pr101c-l10");
        let work = dirs.join("line\nbreak");
        add_wt(&main, "feat/pr101c-dirty", &work);
        fs::write(work.join("README.md"), "uncommitted work\n").unwrap();

        let report = inspect_worktrees_health(&main.as_str(), &[], &[]).unwrap();
        let entry = report
            .entries
            .iter()
            .find(|e| e.branch == "feat/pr101c-dirty")
            .expect("linked worktree must remain visible");
        assert!(
            !entry.cleanup_candidate,
            "dirty worktree flagged for cleanup"
        );
        assert!(entry.is_dirty && entry.is_linked && entry.exists);
        assert_eq!(entry.dirty_count, 1);
        assert_eq!(entry.class, WorktreeHealthClass::DirtyOrUnintegrated);
        assert_eq!(report.cleanup_candidate_count, 0);
    }
}
