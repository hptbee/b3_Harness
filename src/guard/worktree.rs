use std::path::{Path, PathBuf};

use crate::error::{fail, B3Error};
use crate::fs::{
    expand_windows_long_existing_prefix, find_reparse_in_path_hierarchy, is_reparse_or_symlink,
    normalize_logical_path, normalize_path_value, paths_equal_fs, resolve_unresolved_path,
    split_csv_list, strip_unsafe_control_chars, test_checkpoint_path, test_path_match,
    test_worktree_root_overlap,
};
use crate::git::{
    git_err_detail, is_hex40, merge_base_is_ancestor, normalize_resolved_git_path, run_git,
    run_git_paths_z, test_git_dir_mid_operation, GitZMode,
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

pub(crate) fn resolve_safe_worktree_identity(
    raw_path: &str,
    missing_code: &str,
    not_git_code: &str,
    require_head: bool,
) -> Result<WorktreeIdentity, B3Error> {
    let logical = normalize_logical_path(raw_path)?;
    if let Some(reparse_hit) = find_reparse_in_path_hierarchy(&logical) {
        return Err(fail(
            format!(
                "WORKTREE_UNSAFE: unsafe_reparse_root({})",
                reparse_hit.display()
            ),
            2,
        ));
    }
    if !logical.is_dir() {
        return Err(fail(
            format!("WORKTREE_UNSAFE: {missing_code}({raw_path})"),
            2,
        ));
    }
    let dot_git = logical.join(".git");
    if is_reparse_or_symlink(&dot_git) {
        return Err(fail(
            format!(
                "WORKTREE_UNSAFE: unsafe_reparse_root({})",
                dot_git.display()
            ),
            2,
        ));
    }

    let no_env: [(&str, &str); 0] = [];
    let rp_args: &[&str] = if require_head {
        &[
            "rev-parse",
            "--show-toplevel",
            "--git-common-dir",
            "--git-dir",
            "HEAD",
        ]
    } else {
        &[
            "rev-parse",
            "--show-toplevel",
            "--git-common-dir",
            "--git-dir",
        ]
    };
    let rp_res = run_git(&logical, rp_args, &no_env, None)?;
    let rp_lines: Vec<String> = String::from_utf8_lossy(&rp_res.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if rp_res.exit_code != 0 {
        if require_head && rp_lines.len() >= 3 {
            return Err(fail("WORKTREE_UNSAFE: unborn_or_invalid_head", 2));
        }
        if not_git_code == "not_a_git_repo" {
            return Err(fail("WORKTREE_UNSAFE: not_a_git_repo", 2));
        }
        return Err(fail(
            format!("WORKTREE_UNSAFE: {not_git_code}({raw_path})"),
            2,
        ));
    }
    if rp_lines.len() < if require_head { 4 } else { 3 } {
        if not_git_code == "not_a_git_repo" {
            return Err(fail("WORKTREE_UNSAFE: not_a_git_repo", 2));
        }
        return Err(fail(
            format!("WORKTREE_UNSAFE: {not_git_code}({raw_path})"),
            2,
        ));
    }
    let top_raw = &rp_lines[0];
    let common_raw = &rp_lines[1];
    let git_dir_raw = &rp_lines[2];
    let head = if require_head {
        let h = &rp_lines[3];
        if !is_hex40(h) {
            return Err(fail("WORKTREE_UNSAFE: unborn_or_invalid_head", 2));
        }
        h.clone()
    } else {
        String::new()
    };

    let top_full = resolve_unresolved_path(&logical, top_raw);
    if let Some(hit) = find_reparse_in_path_hierarchy(&top_full) {
        return Err(fail(
            format!("WORKTREE_UNSAFE: unsafe_reparse_root({})", hit.display()),
            2,
        ));
    }
    let top_dot_git = top_full.join(".git");
    if is_reparse_or_symlink(&top_dot_git) {
        return Err(fail(
            format!(
                "WORKTREE_UNSAFE: unsafe_reparse_root({})",
                top_dot_git.display()
            ),
            2,
        ));
    }

    let top_norm = normalize_resolved_git_path(&logical, top_raw);
    let common_dir = normalize_resolved_git_path(&logical, common_raw);
    let git_dir = normalize_resolved_git_path(&logical, git_dir_raw);
    let git_dir_path = resolve_unresolved_path(&logical, git_dir_raw);

    Ok(WorktreeIdentity {
        top_norm,
        common_dir,
        git_dir,
        git_dir_path,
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
    let actual_root_norm = repo_id.top_norm;
    let act_common = repo_id.common_dir;
    let act_git_dir = repo_id.git_dir;
    let head_raw = repo_id.head;

    if let Some(mid_op) = test_git_dir_mid_operation(&repo_id.git_dir_path) {
        return Err(fail(
            format!("WORKTREE_UNSAFE: git_op_in_progress({mid_op})"),
            2,
        ));
    }

    let case_insensitive = cfg!(windows) || cfg!(target_os = "macos");
    let same_git_dir = paths_equal_fs(&act_git_dir, &act_common, case_insensitive);
    let is_linked = !same_git_dir;

    let peer_list = split_csv_list(peer_roots);
    let exp_trim = expected_root.trim();
    let has_expected_root = !exp_trim.is_empty();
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
            exp_trim,
            "expected_root_missing",
            "expected_root_not_git",
            false,
        )?;
        exp_top_norm = exp_id.top_norm;
        let exp_common = exp_id.common_dir;

        let top_same = paths_equal_fs(&actual_root_norm, &exp_top_norm, case_insensitive);
        if !act_common.is_empty() && !exp_common.is_empty() {
            common_same = paths_equal_fs(&act_common, &exp_common, case_insensitive);
        }
        if !top_same && !common_same {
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
            let peer_top_norm = peer_id.top_norm;
            let peer_common = peer_id.common_dir;
            if !paths_equal_fs(&act_common, &peer_common, case_insensitive) {
                return Err(fail(
                    format!("WORKTREE_UNSAFE: peer_repo_mismatch(expected={act_common},actual={peer_common})"),
                    2,
                ));
            }
            if check_isolation
                && has_expected_root
                && test_worktree_root_overlap(&peer_top_norm, &exp_top_norm, case_insensitive)
            {
                return Err(fail(
                    format!("WORKTREE_UNSAFE: parent_root_reused_or_nested(parent={exp_top_norm},worker={peer_top_norm})"),
                    2,
                ));
            }
            for prev_top in &seen_tops {
                if test_worktree_root_overlap(&peer_top_norm, prev_top, case_insensitive) {
                    return Err(fail(
                        format!("WORKTREE_UNSAFE: duplicate_or_nested_worktree({peer_top_norm})"),
                        2,
                    ));
                }
            }
            seen_tops.push(peer_top_norm);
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorktreeHealthClass {
    ActiveOwned,
    CompletedIntegrated,
    DirtyOrUnintegrated,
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

#[derive(Debug, Clone)]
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

#[derive(Debug, Clone)]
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

#[derive(Debug, Clone)]
struct MergedWorktreeHint {
    root_norm: String,
    owner_tasks: Vec<String>,
    has_active_dispatch: bool,
    has_active_pointer: bool,
    tasks_all_integrated: bool,
    reasons: Vec<String>,
    matched: bool,
}

fn parse_worktree_list_porcelain(stdout: &[u8]) -> Vec<PorcelainWorktreeRecord> {
    let text = String::from_utf8_lossy(stdout);
    let mut records = Vec::new();
    let mut current: Option<PorcelainWorktreeRecord> = None;

    for line in text.lines() {
        if line.trim().is_empty() {
            if let Some(rec) = current.take() {
                if !rec.raw_path.is_empty() {
                    records.push(rec);
                }
            }
            continue;
        }
        if let Some(path) = line.strip_prefix("worktree ") {
            if let Some(rec) = current.take() {
                if !rec.raw_path.is_empty() {
                    records.push(rec);
                }
            }
            current = Some(PorcelainWorktreeRecord {
                raw_path: path.to_string(),
                ..Default::default()
            });
            continue;
        }
        if let Some(rec) = current.as_mut() {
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
                let r = reason.trim();
                if !r.is_empty() {
                    rec.prunable_reason = Some(r.to_string());
                }
            }
        }
    }
    if let Some(rec) = current.take() {
        if !rec.raw_path.is_empty() {
            records.push(rec);
        }
    }
    records
}

fn normalize_hint_root(parent_path: &Path, raw: &str) -> String {
    let resolved = resolve_unresolved_path(parent_path, raw.trim());
    let expanded = expand_windows_long_existing_prefix(&resolved);
    let norm = normalize_path_value(&expanded.to_string_lossy());
    #[cfg(target_os = "macos")]
    {
        if norm == "/var"
            || norm.starts_with("/var/")
            || norm == "/tmp"
            || norm.starts_with("/tmp/")
        {
            return format!("/private{norm}");
        }
    }
    norm
}

fn merge_hints(
    parent_path: &Path,
    hints: &[KnownWorktreeHint],
    case_insensitive: bool,
) -> Vec<MergedWorktreeHint> {
    let mut merged: Vec<MergedWorktreeHint> = Vec::new();
    for hint in hints {
        if hint.root.trim().is_empty() {
            continue;
        }
        let root_norm = normalize_hint_root(parent_path, &hint.root);
        if root_norm.is_empty() {
            continue;
        }
        if let Some(existing) = merged
            .iter_mut()
            .find(|m| paths_equal_fs(&m.root_norm, &root_norm, case_insensitive))
        {
            for t in &hint.owner_tasks {
                push_unique_str(&mut existing.owner_tasks, t.clone());
            }
            existing.has_active_dispatch |= hint.has_active_dispatch;
            existing.has_active_pointer |= hint.has_active_pointer;
            existing.tasks_all_integrated &= hint.tasks_all_integrated;
            for r in &hint.reasons {
                push_unique_str(&mut existing.reasons, r.clone());
            }
        } else {
            let mut owner_tasks = Vec::new();
            for t in &hint.owner_tasks {
                push_unique_str(&mut owner_tasks, t.clone());
            }
            let mut reasons = Vec::new();
            for r in &hint.reasons {
                push_unique_str(&mut reasons, r.clone());
            }
            merged.push(MergedWorktreeHint {
                root_norm,
                owner_tasks,
                has_active_dispatch: hint.has_active_dispatch,
                has_active_pointer: hint.has_active_pointer,
                tasks_all_integrated: hint.tasks_all_integrated,
                reasons,
                matched: false,
            });
        }
    }
    merged
}

struct EntryClassifyInput<'a> {
    root: String,
    is_primary: bool,
    exists: bool,
    is_linked: bool,
    head_sha: String,
    branch: String,
    is_dirty: bool,
    dirty_count: usize,
    mid_operation: Option<String>,
    prunable: bool,
    has_valid_git: bool,
    unsafe_reparse: bool,
    integrated_into_parent: bool,
    hint: Option<&'a MergedWorktreeHint>,
    reasons: Vec<String>,
}

fn classify_and_finalize_entry(input: EntryClassifyInput<'_>) -> WorktreeHealthEntry {
    let mut reasons = input.reasons;
    let mut owner_tasks = Vec::new();
    let mut has_active_dispatch = false;
    let mut has_active_pointer = false;
    let mut tasks_all_integrated = true;

    if let Some(h) = input.hint {
        for t in &h.owner_tasks {
            push_unique_str(&mut owner_tasks, t.clone());
        }
        has_active_dispatch = h.has_active_dispatch;
        has_active_pointer = h.has_active_pointer;
        tasks_all_integrated = h.tasks_all_integrated;
        for r in &h.reasons {
            push_unique_str(&mut reasons, r.clone());
        }
    }

    if input.unsafe_reparse {
        push_unique_str(&mut reasons, "unsafe_reparse_root".to_string());
    }
    if !input.exists {
        push_unique_str(&mut reasons, "missing_directory".to_string());
    }
    if input.prunable {
        push_unique_str(&mut reasons, "prunable".to_string());
    }
    if has_active_dispatch {
        push_unique_str(&mut reasons, "active_dispatch".to_string());
    }
    if has_active_pointer {
        push_unique_str(&mut reasons, "active_pointer".to_string());
    }
    if input.is_dirty {
        push_unique_str(&mut reasons, "dirty".to_string());
    }
    if let Some(op) = &input.mid_operation {
        push_unique_str(&mut reasons, format!("mid_operation({op})"));
    }
    if input.exists && input.has_valid_git && !input.integrated_into_parent {
        push_unique_str(&mut reasons, "unintegrated_commits".to_string());
    }
    if !tasks_all_integrated {
        push_unique_str(&mut reasons, "unintegrated_tasks".to_string());
    }

    let (class, cleanup_candidate) = if !input.exists || input.prunable || !input.has_valid_git {
        (
            WorktreeHealthClass::OrphanedOrMissing,
            input.is_linked
                && !input.is_primary
                && !input.unsafe_reparse
                && !has_active_dispatch
                && !has_active_pointer,
        )
    } else if has_active_dispatch || has_active_pointer {
        (WorktreeHealthClass::ActiveOwned, false)
    } else if input.is_dirty
        || input.mid_operation.is_some()
        || !input.integrated_into_parent
        || !tasks_all_integrated
    {
        (WorktreeHealthClass::DirtyOrUnintegrated, false)
    } else {
        let candidate = input.is_linked
            && !input.is_primary
            && !input.is_dirty
            && input.integrated_into_parent
            && !has_active_dispatch
            && !has_active_pointer;
        if candidate {
            push_unique_str(&mut reasons, "cleanup_candidate".to_string());
        }
        (WorktreeHealthClass::CompletedIntegrated, candidate)
    };

    WorktreeHealthEntry {
        root: input.root,
        is_primary: input.is_primary,
        exists: input.exists,
        is_linked: input.is_linked,
        head_sha: input.head_sha,
        branch: input.branch,
        is_dirty: input.is_dirty,
        dirty_count: input.dirty_count,
        mid_operation: input.mid_operation,
        prunable: input.prunable,
        integrated_into_parent: input.integrated_into_parent,
        class,
        cleanup_candidate,
        owner_tasks,
        reasons,
    }
}

/// Inspects all registered Git worktrees and any hinted run worktree roots in strict read-only mode.
pub(crate) fn inspect_worktrees_health(
    repo_root_raw: &str,
    hints: &[KnownWorktreeHint],
    ignore_dirty_paths: &[String],
) -> Result<WorktreeHealthReport, B3Error> {
    let parent_id =
        resolve_safe_worktree_identity(repo_root_raw, "missing_repo_root", "not_a_git_repo", true)?;
    let parent_root = parent_id.top_norm.clone();
    let parent_head = parent_id.head.clone();
    let parent_path = PathBuf::from(&parent_root);
    let case_insensitive = cfg!(windows) || cfg!(target_os = "macos");

    let no_env: [(&str, &str); 0] = [];
    let wt_list_res = run_git(
        &parent_path,
        &["worktree", "list", "--porcelain"],
        &no_env,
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
    let mut merged_hints = merge_hints(&parent_path, hints, case_insensitive);
    let mut entries = Vec::with_capacity(records.len() + merged_hints.len());

    for (idx, rec) in records.into_iter().enumerate() {
        let wt_root_norm = normalize_resolved_git_path(&parent_path, &rec.raw_path);
        let wt_path = PathBuf::from(&wt_root_norm);
        let porcelain_primary = idx == 0;

        let branch = if !rec.branch.is_empty() {
            rec.branch
        } else if rec.is_detached {
            "detached".to_string()
        } else if rec.is_bare {
            "bare".to_string()
        } else {
            String::new()
        };

        let mut reasons = Vec::new();
        if rec.is_locked {
            push_unique_str(&mut reasons, "locked".to_string());
        }
        if let Some(pr_reason) = &rec.prunable_reason {
            push_unique_str(&mut reasons, format!("prunable({pr_reason})"));
        }

        let mut is_primary = porcelain_primary;
        let mut is_linked = !porcelain_primary;
        let mut unsafe_reparse = false;
        let exists;
        let mut has_valid_git = false;
        let mut is_dirty = false;
        let mut dirty_count = 0usize;
        let mut mid_operation: Option<String> = None;

        if find_reparse_in_path_hierarchy(&wt_path).is_some() {
            unsafe_reparse = true;
            exists = std::fs::symlink_metadata(&wt_path).is_ok();
        } else {
            exists = wt_path.is_dir();
            if exists {
                if rec.is_bare {
                    is_primary = true;
                    is_linked = false;
                    has_valid_git = true;
                } else if is_reparse_or_symlink(&wt_path.join(".git")) {
                    unsafe_reparse = true;
                } else {
                    match resolve_safe_worktree_identity(
                        &wt_root_norm,
                        "missing_worktree",
                        "not_a_git_repo",
                        false,
                    ) {
                        Ok(wt_id) => {
                            if !paths_equal_fs(
                                &wt_id.common_dir,
                                &parent_id.common_dir,
                                case_insensitive,
                            ) {
                                push_unique_str(&mut reasons, "repo_mismatch".to_string());
                            } else {
                                is_primary = paths_equal_fs(
                                    &wt_id.git_dir,
                                    &wt_id.common_dir,
                                    case_insensitive,
                                );
                                is_linked = !is_primary;
                                mid_operation = test_git_dir_mid_operation(&wt_id.git_dir_path)
                                    .map(str::to_string);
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
                                    &no_env,
                                ) {
                                    Ok(dirty_paths) => {
                                        dirty_count = dirty_paths
                                            .into_iter()
                                            .filter(|p| {
                                                !test_checkpoint_path(p)
                                                    && (ignore_dirty_paths.is_empty()
                                                        || !test_path_match(p, ignore_dirty_paths))
                                            })
                                            .count();
                                        is_dirty = dirty_count > 0;
                                        has_valid_git = true;
                                    }
                                    Err(_) => {
                                        push_unique_str(
                                            &mut reasons,
                                            "status_check_failed".to_string(),
                                        );
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            if err.message.contains("unsafe_reparse_root") {
                                unsafe_reparse = true;
                            } else {
                                push_unique_str(&mut reasons, "invalid_git_worktree".to_string());
                            }
                        }
                    }
                }
            }
        }

        let head_sha = if is_hex40(&rec.head_sha) {
            rec.head_sha
        } else {
            String::new()
        };

        let integrated_into_parent = if !exists || !has_valid_git {
            false
        } else if rec.is_bare
            || (is_primary && paths_equal_fs(&wt_root_norm, &parent_root, case_insensitive))
        {
            true
        } else if !head_sha.is_empty() && !parent_head.is_empty() {
            if head_sha == parent_head {
                true
            } else {
                merge_base_is_ancestor(&parent_path, &head_sha, &parent_head, "WORKTREE_UNSAFE")
                    .unwrap_or(false)
            }
        } else {
            false
        };

        let hint_idx = merged_hints
            .iter()
            .position(|h| paths_equal_fs(&h.root_norm, &wt_root_norm, case_insensitive));
        if let Some(hi) = hint_idx {
            merged_hints[hi].matched = true;
        }

        let entry = classify_and_finalize_entry(EntryClassifyInput {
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
            has_valid_git,
            unsafe_reparse,
            integrated_into_parent,
            hint: hint_idx.map(|hi| &merged_hints[hi]),
            reasons,
        });
        entries.push(entry);
    }

    let mut orphaned_hints: Vec<MergedWorktreeHint> =
        merged_hints.into_iter().filter(|h| !h.matched).collect();
    orphaned_hints.sort_by(|a, b| a.root_norm.cmp(&b.root_norm));

    for hint in orphaned_hints {
        let wt_path = PathBuf::from(&hint.root_norm);
        let (exists, unsafe_reparse) = if find_reparse_in_path_hierarchy(&wt_path).is_some() {
            (std::fs::symlink_metadata(&wt_path).is_ok(), true)
        } else {
            (wt_path.is_dir(), false)
        };
        let mut reasons = Vec::new();
        if exists && !unsafe_reparse {
            push_unique_str(&mut reasons, "not_registered_worktree".to_string());
        }
        let entry = classify_and_finalize_entry(EntryClassifyInput {
            root: hint.root_norm.clone(),
            is_primary: false,
            exists,
            is_linked: true,
            head_sha: String::new(),
            branch: String::new(),
            is_dirty: false,
            dirty_count: 0,
            mid_operation: None,
            prunable: false,
            has_valid_git: false,
            unsafe_reparse,
            integrated_into_parent: false,
            hint: Some(&hint),
            reasons,
        });
        entries.push(entry);
    }

    let mut active_owned_count = 0usize;
    let mut completed_integrated_count = 0usize;
    let mut dirty_or_unintegrated_count = 0usize;
    let mut orphaned_or_missing_count = 0usize;
    let mut cleanup_candidate_count = 0usize;

    for e in &entries {
        match e.class {
            WorktreeHealthClass::ActiveOwned => active_owned_count += 1,
            WorktreeHealthClass::CompletedIntegrated => completed_integrated_count += 1,
            WorktreeHealthClass::DirtyOrUnintegrated => dirty_or_unintegrated_count += 1,
            WorktreeHealthClass::OrphanedOrMissing => orphaned_or_missing_count += 1,
        }
        if e.cleanup_candidate {
            cleanup_candidate_count += 1;
        }
    }

    Ok(WorktreeHealthReport {
        parent_root,
        parent_head,
        entries,
        active_owned_count,
        completed_integrated_count,
        dirty_or_unintegrated_count,
        orphaned_or_missing_count,
        cleanup_candidate_count,
    })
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
    let exit_code = if needs_attention { 2 } else { 0 };
    let status = if needs_attention {
        "WORKTREE_HEALTH_ATTENTION"
    } else {
        "WORKTREE_HEALTH_OK"
    };

    if format.trim().eq_ignore_ascii_case("json") {
        let entries_json: Vec<JsonValue> = report
            .entries
            .iter()
            .map(|e| {
                JsonValue::obj(vec![
                    ("root".to_string(), JsonValue::str(&e.root)),
                    ("is_primary".to_string(), JsonValue::Bool(e.is_primary)),
                    ("exists".to_string(), JsonValue::Bool(e.exists)),
                    ("is_linked".to_string(), JsonValue::Bool(e.is_linked)),
                    ("head_sha".to_string(), JsonValue::str(&e.head_sha)),
                    ("branch".to_string(), JsonValue::str(&e.branch)),
                    ("is_dirty".to_string(), JsonValue::Bool(e.is_dirty)),
                    (
                        "dirty_count".to_string(),
                        JsonValue::num_u64(e.dirty_count as u64),
                    ),
                    (
                        "mid_operation".to_string(),
                        match &e.mid_operation {
                            Some(op) => JsonValue::str(op),
                            None => JsonValue::Null,
                        },
                    ),
                    ("prunable".to_string(), JsonValue::Bool(e.prunable)),
                    (
                        "integrated_into_parent".to_string(),
                        JsonValue::Bool(e.integrated_into_parent),
                    ),
                    ("class".to_string(), JsonValue::str(e.class.as_str())),
                    (
                        "cleanup_candidate".to_string(),
                        JsonValue::Bool(e.cleanup_candidate),
                    ),
                    (
                        "owner_tasks".to_string(),
                        JsonValue::Array(e.owner_tasks.iter().map(JsonValue::str).collect()),
                    ),
                    (
                        "reasons".to_string(),
                        JsonValue::Array(e.reasons.iter().map(JsonValue::str).collect()),
                    ),
                ])
            })
            .collect();

        let payload = JsonValue::obj(vec![
            ("status".to_string(), JsonValue::str(status)),
            (
                "parent_root".to_string(),
                JsonValue::str(&report.parent_root),
            ),
            (
                "parent_head".to_string(),
                JsonValue::str(&report.parent_head),
            ),
            (
                "total".to_string(),
                JsonValue::num_u64(report.entries.len() as u64),
            ),
            (
                "active_owned_count".to_string(),
                JsonValue::num_u64(report.active_owned_count as u64),
            ),
            (
                "completed_integrated_count".to_string(),
                JsonValue::num_u64(report.completed_integrated_count as u64),
            ),
            (
                "dirty_or_unintegrated_count".to_string(),
                JsonValue::num_u64(report.dirty_or_unintegrated_count as u64),
            ),
            (
                "orphaned_or_missing_count".to_string(),
                JsonValue::num_u64(report.orphaned_or_missing_count as u64),
            ),
            (
                "cleanup_candidate_count".to_string(),
                JsonValue::num_u64(report.cleanup_candidate_count as u64),
            ),
            ("entries".to_string(), JsonValue::Array(entries_json)),
        ]);
        return (payload.to_json_pretty(), exit_code);
    }

    let mut lines = Vec::with_capacity(report.entries.len() + 1);
    lines.push(format!(
        "{status}: parent={} head={} total={} active_owned={} completed_integrated={} dirty_or_unintegrated={} orphaned_or_missing={} cleanup_candidates={}",
        sanitize_compact_field(&report.parent_root),
        report.parent_head,
        report.entries.len(),
        report.active_owned_count,
        report.completed_integrated_count,
        report.dirty_or_unintegrated_count,
        report.orphaned_or_missing_count,
        report.cleanup_candidate_count,
    ));

    for e in &report.entries {
        let owners = if e.owner_tasks.is_empty() {
            "none".to_string()
        } else {
            sanitize_compact_field(&e.owner_tasks.join(","))
        };
        let reasons = if e.reasons.is_empty() {
            "none".to_string()
        } else {
            sanitize_compact_field(&e.reasons.join(","))
        };
        let branch = if e.branch.is_empty() {
            "none".to_string()
        } else {
            sanitize_compact_field(&e.branch)
        };
        let head = if e.head_sha.is_empty() {
            "none"
        } else {
            &e.head_sha
        };
        lines.push(format!(
            "worktree|{}|class={}|primary={}|exists={}|linked={}|cleanup_candidate={}|dirty={}|dirty_count={}|integrated={}|branch={}|head={}|owners={}|reasons={}",
            sanitize_compact_field(&e.root),
            e.class.as_str(),
            e.is_primary,
            e.exists,
            e.is_linked,
            e.cleanup_candidate,
            e.is_dirty,
            e.dirty_count,
            e.integrated_into_parent,
            branch,
            head,
            owners,
            reasons,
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
    use crate::fs::next_tmp_suffix;
    use crate::json::parse_json;
    use std::fs;

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn new(label: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("b3-wt-health-{label}-{}", next_tmp_suffix()));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn git_ok(dir: &Path, args: &[&str]) -> String {
        let no_env: [(&str, &str); 0] = [];
        let out = run_git(dir, args, &no_env, None).expect("run_git");
        assert_eq!(
            out.exit_code,
            0,
            "git {:?} failed in {}: {}",
            args,
            dir.display(),
            git_err_detail(&out)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn init_test_repo(root: &Path) {
        git_ok(root, &["init", "-b", "main"]);
        git_ok(root, &["config", "user.name", "B3 Test"]);
        git_ok(root, &["config", "user.email", "b3@example.com"]);
        fs::write(root.join("README.md"), "init\n").expect("write README");
        git_ok(root, &["add", "README.md"]);
        git_ok(root, &["commit", "-m", "initial commit"]);
    }

    #[test]
    fn health_classifies_clean_linked_worktree_as_completed_integrated() {
        let tmp = TempDirGuard::new("clean");
        let main_dir = tmp.path.join("repo");
        let wt_clean = tmp.path.join("wt-clean");
        fs::create_dir_all(&main_dir).expect("mkdir main");
        init_test_repo(&main_dir);

        git_ok(
            &main_dir,
            &[
                "worktree",
                "add",
                "-b",
                "feat/clean",
                &wt_clean.to_string_lossy(),
                "HEAD",
            ],
        );

        let report = inspect_worktrees_health(&main_dir.to_string_lossy(), &[], &[])
            .expect("inspect_worktrees_health");
        assert_eq!(report.entries.len(), 2);
        assert_eq!(report.completed_integrated_count, 2);
        assert_eq!(report.active_owned_count, 0);
        assert_eq!(report.dirty_or_unintegrated_count, 0);
        assert_eq!(report.orphaned_or_missing_count, 0);
        assert_eq!(report.cleanup_candidate_count, 1);

        let primary = &report.entries[0];
        assert!(primary.is_primary);
        assert!(!primary.is_linked);
        assert!(!primary.cleanup_candidate);
        assert_eq!(primary.class, WorktreeHealthClass::CompletedIntegrated);

        let linked = &report.entries[1];
        assert!(!linked.is_primary);
        assert!(linked.is_linked);
        assert!(linked.exists);
        assert!(!linked.is_dirty);
        assert!(linked.integrated_into_parent);
        assert!(linked.cleanup_candidate);
        assert_eq!(linked.class, WorktreeHealthClass::CompletedIntegrated);

        let (compact, code) = format_worktree_health_report(&report, "compact");
        assert_eq!(code, 0);
        assert!(compact.starts_with("WORKTREE_HEALTH_OK:"), "{compact}");
        assert!(compact.contains("class=completed_integrated"), "{compact}");
        assert!(compact.contains("cleanup_candidate=true"), "{compact}");

        let (json_out, json_code) = run_health_standalone(&main_dir.to_string_lossy(), "json")
            .expect("run_health_standalone json");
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
        let tmp = TempDirGuard::new("dirty");
        let main_dir = tmp.path.join("repo");
        let wt_dirty = tmp.path.join("wt-dirty");
        let wt_unmerged = tmp.path.join("wt-unmerged");
        fs::create_dir_all(&main_dir).expect("mkdir main");
        init_test_repo(&main_dir);

        git_ok(
            &main_dir,
            &[
                "worktree",
                "add",
                "-b",
                "feat/dirty",
                &wt_dirty.to_string_lossy(),
                "HEAD",
            ],
        );
        git_ok(
            &main_dir,
            &[
                "worktree",
                "add",
                "-b",
                "feat/unmerged",
                &wt_unmerged.to_string_lossy(),
                "HEAD",
            ],
        );

        fs::create_dir_all(wt_dirty.join(".b3/ship/run-1")).expect("mkdir checkpoint");
        fs::write(wt_dirty.join(".b3/ship/run-1/state.txt"), "ok\n").expect("write checkpoint");
        fs::write(wt_dirty.join("ignored.log"), "ignore\n").expect("write ignored");
        fs::write(wt_dirty.join("wip.txt"), "dirty\n").expect("write wip");

        fs::write(wt_unmerged.join("feature.txt"), "new work\n").expect("write feature");
        git_ok(&wt_unmerged, &["add", "feature.txt"]);
        git_ok(&wt_unmerged, &["commit", "-m", "unmerged work"]);

        let ignored = vec!["ignored.log".to_string()];
        let report = inspect_worktrees_health(&main_dir.to_string_lossy(), &[], &ignored)
            .expect("inspect_worktrees_health");
        assert_eq!(report.dirty_or_unintegrated_count, 2);
        assert_eq!(report.cleanup_candidate_count, 0);

        let dirty_entry = report
            .entries
            .iter()
            .find(|e| e.branch == "feat/dirty")
            .expect("dirty entry");
        assert!(dirty_entry.is_dirty);
        assert_eq!(dirty_entry.dirty_count, 1);
        assert!(!dirty_entry.cleanup_candidate);
        assert_eq!(dirty_entry.class, WorktreeHealthClass::DirtyOrUnintegrated);
        assert!(dirty_entry.reasons.iter().any(|r| r == "dirty"));

        let unmerged_entry = report
            .entries
            .iter()
            .find(|e| e.branch == "feat/unmerged")
            .expect("unmerged entry");
        assert!(!unmerged_entry.is_dirty);
        assert!(!unmerged_entry.integrated_into_parent);
        assert!(!unmerged_entry.cleanup_candidate);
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

        // Remove wip.txt so only checkpoint and ignored.log remain -> wt-dirty becomes clean.
        fs::remove_file(wt_dirty.join("wip.txt")).expect("remove wip");
        let report_after = inspect_worktrees_health(&main_dir.to_string_lossy(), &[], &ignored)
            .expect("inspect_worktrees_health after");
        let cleaned_entry = report_after
            .entries
            .iter()
            .find(|e| e.branch == "feat/dirty")
            .expect("cleaned entry");
        assert!(!cleaned_entry.is_dirty);
        assert_eq!(cleaned_entry.dirty_count, 0);
        assert_eq!(
            cleaned_entry.class,
            WorktreeHealthClass::CompletedIntegrated
        );
        assert!(cleaned_entry.cleanup_candidate);
    }

    #[test]
    fn health_classifies_active_owned_and_orphaned_or_missing() {
        let tmp = TempDirGuard::new("active-orphan");
        let main_dir = tmp.path.join("repo");
        let wt_active = tmp.path.join("wt-active");
        let wt_missing = tmp.path.join("wt-missing");
        let wt_hint_missing = tmp.path.join("wt-hint-missing");
        let wt_hint_active_missing = tmp.path.join("wt-hint-active-missing");
        fs::create_dir_all(&main_dir).expect("mkdir main");
        init_test_repo(&main_dir);

        git_ok(
            &main_dir,
            &[
                "worktree",
                "add",
                "-b",
                "feat/active",
                &wt_active.to_string_lossy(),
                "HEAD",
            ],
        );
        fs::write(wt_active.join("in_progress.txt"), "wip\n").expect("write active wip");

        git_ok(
            &main_dir,
            &[
                "worktree",
                "add",
                "-b",
                "feat/missing",
                &wt_missing.to_string_lossy(),
                "HEAD",
            ],
        );
        fs::remove_dir_all(&wt_missing).expect("delete wt_missing directory");

        let hints = vec![
            KnownWorktreeHint {
                root: wt_active.to_string_lossy().to_string(),
                owner_tasks: vec!["T1".to_string()],
                has_active_dispatch: true,
                has_active_pointer: false,
                tasks_all_integrated: false,
                reasons: vec!["worker_running".to_string()],
            },
            KnownWorktreeHint {
                root: wt_hint_missing.to_string_lossy().to_string(),
                owner_tasks: vec!["T2".to_string()],
                has_active_dispatch: false,
                has_active_pointer: false,
                tasks_all_integrated: true,
                reasons: vec!["stale_hint".to_string()],
            },
            KnownWorktreeHint {
                root: wt_hint_active_missing.to_string_lossy().to_string(),
                owner_tasks: vec!["T3".to_string()],
                has_active_dispatch: false,
                has_active_pointer: true,
                tasks_all_integrated: false,
                reasons: Vec::new(),
            },
        ];

        let report = inspect_worktrees_health(&main_dir.to_string_lossy(), &hints, &[])
            .expect("inspect_worktrees_health");
        assert_eq!(report.active_owned_count, 1);
        assert_eq!(report.completed_integrated_count, 1);
        assert_eq!(report.dirty_or_unintegrated_count, 0);
        assert_eq!(report.orphaned_or_missing_count, 3);
        assert_eq!(report.cleanup_candidate_count, 2);

        let active_entry = report
            .entries
            .iter()
            .find(|e| e.branch == "feat/active")
            .expect("active entry");
        assert_eq!(active_entry.class, WorktreeHealthClass::ActiveOwned);
        assert!(!active_entry.cleanup_candidate);
        assert_eq!(active_entry.owner_tasks, vec!["T1".to_string()]);
        assert!(active_entry.reasons.iter().any(|r| r == "active_dispatch"));
        assert!(active_entry.reasons.iter().any(|r| r == "dirty"));

        let missing_entry = report
            .entries
            .iter()
            .find(|e| e.branch == "feat/missing")
            .expect("missing entry");
        assert_eq!(missing_entry.class, WorktreeHealthClass::OrphanedOrMissing);
        assert!(!missing_entry.exists);
        assert!(missing_entry.prunable);
        assert!(missing_entry.cleanup_candidate);

        let hint_missing_norm = normalize_hint_root(&main_dir, &wt_hint_missing.to_string_lossy());
        let hint_missing_entry = report
            .entries
            .iter()
            .find(|e| e.root == hint_missing_norm)
            .expect("hint missing entry");
        assert_eq!(
            hint_missing_entry.class,
            WorktreeHealthClass::OrphanedOrMissing
        );
        assert!(!hint_missing_entry.exists);
        assert!(hint_missing_entry.cleanup_candidate);
        assert_eq!(hint_missing_entry.owner_tasks, vec!["T2".to_string()]);

        let hint_active_missing_norm =
            normalize_hint_root(&main_dir, &wt_hint_active_missing.to_string_lossy());
        let hint_active_missing_entry = report
            .entries
            .iter()
            .find(|e| e.root == hint_active_missing_norm)
            .expect("hint active missing entry");
        assert_eq!(
            hint_active_missing_entry.class,
            WorktreeHealthClass::OrphanedOrMissing
        );
        assert!(!hint_active_missing_entry.cleanup_candidate);

        let err = run_health_standalone(&main_dir.to_string_lossy(), "yaml").unwrap_err();
        assert_eq!(err.code, 1);
        assert!(err.message.contains("WORKTREE_FAIL"), "{}", err.message);
    }
}
