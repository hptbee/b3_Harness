use crate::error::{fail, B3Error};
use crate::fs::{
    normalize_repo_root, sort_ordinal, split_path_csv_checked, test_checkpoint_path,
    test_path_match,
};
use crate::git::{
    assert_valid_git_rev, is_hex40, merge_base_is_ancestor, run_git, run_git_paths_z, GitZMode,
};

/// Validates task/plan freshness against committed and uncommitted changes.
/// Returns `Ok("FRESH")` on exit 0, or `B3Error` with exit code `2` on stale
/// or `1` on validation/Git failure.
pub fn run(
    repo_root_raw: &str,
    approach_at_sha: &str,
    task_base_sha: &str,
    watched_paths: &str,
    owned_files: &str,
    ignore_dirty_paths: &str,
) -> Result<String, B3Error> {
    if approach_at_sha.is_empty() {
        return Err(fail("FRESHNESS_FAIL: missing --approach-at-sha", 1));
    }
    if task_base_sha.is_empty() {
        return Err(fail("FRESHNESS_FAIL: missing --task-base-sha", 1));
    }

    let watched = split_path_csv_checked(watched_paths, "FRESHNESS_FAIL", false, None)?;
    if watched.is_empty() {
        return Err(fail("FRESHNESS_FAIL: missing --watched-paths", 1));
    }
    let owned = split_path_csv_checked(owned_files, "FRESHNESS_FAIL", false, None)?;
    let ignored = split_path_csv_checked(ignore_dirty_paths, "FRESHNESS_FAIL", true, None)?;

    let repo_root = normalize_repo_root(repo_root_raw)?;
    let no_env: [(&str, &str); 0] = [];
    let approach_trim = approach_at_sha.trim();
    let task_base_trim = task_base_sha.trim();
    let batch_ok = if !approach_trim.is_empty()
        && !approach_trim.starts_with('-')
        && !task_base_trim.is_empty()
        && !task_base_trim.starts_with('-')
    {
        let a_spec = format!("{approach_trim}^{{commit}}");
        let b_spec = format!("{task_base_trim}^{{commit}}");
        let batch_res = run_git(
            &repo_root,
            &["rev-parse", "--quiet", &a_spec, &b_spec, "HEAD^{commit}"],
            &no_env,
            None,
        )?;
        if batch_res.exit_code == 0 {
            let txt = String::from_utf8_lossy(&batch_res.stdout);
            let mut lines = txt.lines().map(str::trim).filter(|s| !s.is_empty());
            match (lines.next(), lines.next(), lines.next(), lines.next()) {
                (Some(a), Some(b), Some(c), None) if is_hex40(a) && is_hex40(b) && is_hex40(c) => {
                    Some((a.to_string(), b.to_string(), c.to_string()))
                }
                _ => None,
            }
        } else {
            None
        }
    } else {
        None
    };
    let (resolved_approach, resolved_task_base, resolved_head) = match batch_ok {
        Some(triple) => triple,
        None => (
            assert_valid_git_rev(
                &repo_root,
                approach_trim,
                "commit",
                "FRESHNESS_FAIL",
                "--approach-at-sha",
            )?,
            assert_valid_git_rev(
                &repo_root,
                task_base_trim,
                "commit",
                "FRESHNESS_FAIL",
                "--task-base-sha",
            )?,
            assert_valid_git_rev(&repo_root, "HEAD", "commit", "FRESHNESS_FAIL", "HEAD")?,
        ),
    };

    if !merge_base_is_ancestor(
        &repo_root,
        &resolved_task_base,
        &resolved_head,
        "FRESHNESS_FAIL",
    )? {
        return Err(fail("STALE: HEAD is not a descendant of task_base", 2));
    }
    if !merge_base_is_ancestor(
        &repo_root,
        &resolved_approach,
        &resolved_head,
        "FRESHNESS_FAIL",
    )? {
        return Err(fail(
            "STALE: HEAD is not a descendant of approach_at_sha",
            2,
        ));
    }

    let committed = run_git_paths_z(
        &repo_root,
        &[
            "diff",
            "--no-ext-diff",
            "--no-renames",
            "--name-only",
            "-z",
            &resolved_approach,
            &resolved_head,
            "--",
        ],
        GitZMode::Names,
        "GIT_ERROR",
        &no_env,
    )?;

    let committed_hits = sort_ordinal(
        committed
            .into_iter()
            .filter(|p| !test_checkpoint_path(p) && test_path_match(p, &watched)),
        false,
    );
    if !committed_hits.is_empty() {
        return Err(fail(
            format!(
                "STALE: committed change in watched_paths ({})",
                committed_hits.join(", ")
            ),
            2,
        ));
    }

    let read_only_watched: Vec<String> = watched
        .into_iter()
        .filter(|w| !test_path_match(w, &owned))
        .collect();

    if !read_only_watched.is_empty() {
        let wt_diff = run_git_paths_z(
            &repo_root,
            &[
                "diff",
                "--no-ext-diff",
                "--no-renames",
                "--name-only",
                "-z",
                &resolved_approach,
                "--",
            ],
            GitZMode::Names,
            "GIT_ERROR",
            &no_env,
        )?;
        let cached = run_git_paths_z(
            &repo_root,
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
        let untracked = run_git_paths_z(
            &repo_root,
            &["ls-files", "--others", "--exclude-standard", "-z"],
            GitZMode::Names,
            "GIT_ERROR",
            &no_env,
        )?;

        let ro_hits = sort_ordinal(
            wt_diff
                .into_iter()
                .chain(cached)
                .chain(untracked)
                .filter(|p| {
                    !p.is_empty()
                        && !test_checkpoint_path(p)
                        && !test_path_match(p, &ignored)
                        && !test_path_match(p, &owned)
                        && test_path_match(p, &read_only_watched)
                }),
            false,
        );

        if !ro_hits.is_empty() {
            return Err(fail(
                format!(
                    "STALE: uncommitted change in read_only_deps ({})",
                    ro_hits.join(", ")
                ),
                2,
            ));
        }
    }

    Ok("FRESH".to_string())
}
