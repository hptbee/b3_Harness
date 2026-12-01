use std::collections::HashMap;
use std::path::Path;

use crate::error::{fail, B3Error};
use crate::fs::{
    normalize_path_value, normalize_repo_root, sort_ordinal, split_path_csv_checked,
    test_checkpoint_path, test_path_match,
};
use crate::git::{
    assert_valid_git_rev, collect_dirty_paths_z, is_hex40, merge_base_is_ancestor, run_git,
    run_git_paths_z, GitZMode,
};

fn normalize_freshness_paths(paths: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(paths.len());
    for raw in paths {
        let trimmed = raw.trim();
        let norm = if trimmed == "." || trimmed == "./" {
            ".".to_string()
        } else {
            normalize_path_value(trimmed)
        };
        if !norm.is_empty() && !out.iter().any(|existing| existing == &norm) {
            out.push(norm);
        }
    }
    out
}

fn cached_is_ancestor(
    repo_root: &Path,
    ancestor: &str,
    descendant: &str,
    ancestry_cache: &mut HashMap<(String, String), bool>,
) -> Result<bool, B3Error> {
    if ancestor == descendant {
        return Ok(true);
    }
    let key = (ancestor.to_string(), descendant.to_string());
    if let Some(&cached) = ancestry_cache.get(&key) {
        return Ok(cached);
    }
    let ok = merge_base_is_ancestor(repo_root, ancestor, descendant, "FRESHNESS_FAIL")?;
    ancestry_cache.insert(key, ok);
    Ok(ok)
}

#[allow(clippy::too_many_arguments)]
fn check_freshness_inner(
    repo_root: &Path,
    head_rev: &str,
    approach_at_sha: &str,
    task_base_sha: &str,
    watched: &[String],
    owned: &[String],
    ignored: &[String],
    precomputed_dirty: Option<&[String]>,
    ancestry_cache: &mut HashMap<(String, String), bool>,
    diff_cache: &mut HashMap<String, Vec<String>>,
) -> Result<(), B3Error> {
    if approach_at_sha.is_empty() {
        return Err(fail("FRESHNESS_FAIL: missing --approach-at-sha", 1));
    }
    if task_base_sha.is_empty() {
        return Err(fail("FRESHNESS_FAIL: missing --task-base-sha", 1));
    }
    if watched.is_empty() {
        return Err(fail("FRESHNESS_FAIL: missing --watched-paths", 1));
    }

    let no_env: [(&str, &str); 0] = [];
    let approach_trim = approach_at_sha.trim();
    let task_base_trim = task_base_sha.trim();
    let head_trim = head_rev.trim();
    let batch_ok = if !approach_trim.is_empty()
        && !approach_trim.starts_with('-')
        && !task_base_trim.is_empty()
        && !task_base_trim.starts_with('-')
        && !head_trim.is_empty()
        && !head_trim.starts_with('-')
    {
        let a_spec = format!("{approach_trim}^{{commit}}");
        let b_spec = format!("{task_base_trim}^{{commit}}");
        let h_spec = format!("{head_trim}^{{commit}}");
        let batch_res = run_git(
            repo_root,
            &["rev-parse", "--quiet", &a_spec, &b_spec, &h_spec],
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
                repo_root,
                approach_trim,
                "commit",
                "FRESHNESS_FAIL",
                "--approach-at-sha",
            )?,
            assert_valid_git_rev(
                repo_root,
                task_base_trim,
                "commit",
                "FRESHNESS_FAIL",
                "--task-base-sha",
            )?,
            assert_valid_git_rev(repo_root, head_trim, "commit", "FRESHNESS_FAIL", "HEAD")?,
        ),
    };

    if !cached_is_ancestor(
        repo_root,
        &resolved_task_base,
        &resolved_head,
        ancestry_cache,
    )? {
        return Err(fail("STALE: HEAD is not a descendant of task_base", 2));
    }
    if !cached_is_ancestor(
        repo_root,
        &resolved_approach,
        &resolved_head,
        ancestry_cache,
    )? {
        return Err(fail(
            "STALE: HEAD is not a descendant of approach_at_sha",
            2,
        ));
    }

    let committed = if resolved_approach == resolved_head {
        Vec::new()
    } else {
        let diff_key = format!("{resolved_approach}..{resolved_head}");
        if let Some(cached) = diff_cache.get(&diff_key) {
            cached.clone()
        } else {
            let paths = run_git_paths_z(
                repo_root,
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
            diff_cache.insert(diff_key, paths.clone());
            paths
        }
    };

    let committed_hits = sort_ordinal(
        committed
            .into_iter()
            .filter(|p| !test_checkpoint_path(p) && test_path_match(p, watched)),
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
        .iter()
        .filter(|w| !test_path_match(w, owned))
        .cloned()
        .collect();

    if !read_only_watched.is_empty() {
        let collected_dirty;
        let dirty_slice: &[String] = match precomputed_dirty {
            Some(dp) => dp,
            None => {
                collected_dirty =
                    collect_dirty_paths_z(repo_root, &resolved_approach, &[], false, "GIT_ERROR")?;
                &collected_dirty
            }
        };

        let ro_hits = sort_ordinal(
            dirty_slice.iter().filter_map(|raw_p| {
                let p = normalize_path_value(raw_p);
                if !p.is_empty()
                    && !test_checkpoint_path(&p)
                    && !test_path_match(&p, ignored)
                    && !test_path_match(&p, owned)
                    && test_path_match(&p, &read_only_watched)
                {
                    Some(p)
                } else {
                    None
                }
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

    Ok(())
}

/// Snapshot-reusable freshness check sharing exact validation rules with `freshness::run`
/// while reusing pre-collected `dirty_paths`, `ancestry_cache`, and `diff_cache`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_freshness_with_snapshot(
    repo_root: &Path,
    live_head: &str,
    approach_at_sha: &str,
    task_base_sha: &str,
    watched_paths: &[String],
    owned_files: &[String],
    ignore_dirty_paths: &[String],
    dirty_paths: &[String],
    ancestry_cache: &mut HashMap<(String, String), bool>,
    diff_cache: &mut HashMap<String, Vec<String>>,
) -> Result<(), (String, i32)> {
    let watched = normalize_freshness_paths(watched_paths);
    let owned = normalize_freshness_paths(owned_files);
    let ignored = normalize_freshness_paths(ignore_dirty_paths);
    check_freshness_inner(
        repo_root,
        live_head,
        approach_at_sha,
        task_base_sha,
        &watched,
        &owned,
        &ignored,
        Some(dirty_paths),
        ancestry_cache,
        diff_cache,
    )
    .map_err(|e| (e.message, e.code))
}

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
    let mut ancestry_cache = HashMap::new();
    let mut diff_cache = HashMap::new();
    check_freshness_inner(
        &repo_root,
        "HEAD",
        approach_at_sha,
        task_base_sha,
        &watched,
        &owned,
        &ignored,
        None,
        &mut ancestry_cache,
        &mut diff_cache,
    )?;

    Ok("FRESH".to_string())
}

#[cfg(test)]
mod tests {
    use super::{check_freshness_with_snapshot, run as freshness_run};
    use crate::fs::write_atomic_lf;
    use crate::git::run_git;
    use crate::guard::verify::collect_tree_fingerprint_maps;
    use std::collections::HashMap;
    use std::fs;

    #[test]
    fn snapshot_freshness_matches_standalone_and_populates_caches() {
        let tmp = std::env::temp_dir().join(format!(
            "b3-freshness-snap-{}-{}",
            std::process::id(),
            crate::fs::next_tmp_suffix()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("src")).unwrap();
        let no_env: [(&str, &str); 0] = [];
        let git_ok = |args: &[&str]| {
            let r = run_git(&tmp, args, &no_env, None).unwrap();
            assert_eq!(r.exit_code, 0);
            String::from_utf8_lossy(&r.stdout).trim().to_string()
        };
        git_ok(&["init"]);
        git_ok(&["config", "user.email", "t@example.com"]);
        git_ok(&["config", "user.name", "Test"]);
        write_atomic_lf(&tmp.join("src/dep.rs"), "pub fn dep() {}\n").unwrap();
        write_atomic_lf(&tmp.join("src/own.rs"), "pub fn own() {}\n").unwrap();
        git_ok(&["add", "src/dep.rs", "src/own.rs"]);
        git_ok(&["commit", "-m", "c0"]);
        let c0 = git_ok(&["rev-parse", "HEAD"]);

        git_ok(&["commit", "--allow-empty", "-m", "c1"]);
        let c1 = git_ok(&["rev-parse", "HEAD"]);

        let tmp_str = tmp.to_string_lossy().into_owned();
        let maps_clean = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        let mut anc_cache = HashMap::new();
        let mut diff_cache = HashMap::new();

        assert_eq!(
            freshness_run(
                &tmp_str,
                &c0,
                &c0,
                "src/dep.rs,src/own.rs",
                "src/own.rs",
                ""
            )
            .unwrap(),
            "FRESH"
        );
        assert_eq!(
            check_freshness_with_snapshot(
                &tmp,
                &c1,
                &c0,
                &c0,
                &["src/dep.rs".into(), "src/own.rs".into()],
                &["src/own.rs".into()],
                &[],
                &maps_clean.dirty_all,
                &mut anc_cache,
                &mut diff_cache,
            ),
            Ok(())
        );
        assert!(anc_cache.contains_key(&(c0.clone(), c1.clone())));
        assert!(diff_cache.contains_key(&format!("{c0}..{c1}")));

        // Uncommitted edit to owned file stays FRESH; edit to read_only_deps becomes STALE.
        write_atomic_lf(&tmp.join("src/own.rs"), "pub fn own() { /* edit */ }\n").unwrap();
        let maps_own = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        assert_eq!(
            freshness_run(
                &tmp_str,
                &c0,
                &c0,
                "src/dep.rs,src/own.rs",
                "src/own.rs",
                ""
            )
            .unwrap(),
            "FRESH"
        );
        assert_eq!(
            check_freshness_with_snapshot(
                &tmp,
                &c1,
                &c0,
                &c0,
                &["src/dep.rs".into(), "src/own.rs".into()],
                &["src/own.rs".into()],
                &[],
                &maps_own.dirty_all,
                &mut anc_cache,
                &mut diff_cache,
            ),
            Ok(())
        );

        write_atomic_lf(&tmp.join("src/dep.rs"), "pub fn dep() { /* dirty */ }\n").unwrap();
        let maps_dep = collect_tree_fingerprint_maps(&tmp, &[], &[], "").unwrap();
        let standalone_err = freshness_run(
            &tmp_str,
            &c0,
            &c0,
            "src/dep.rs,src/own.rs",
            "src/own.rs",
            "",
        )
        .unwrap_err();
        let snap_err = check_freshness_with_snapshot(
            &tmp,
            &c1,
            &c0,
            &c0,
            &["src/dep.rs".into(), "src/own.rs".into()],
            &["src/own.rs".into()],
            &[],
            &maps_dep.dirty_all,
            &mut anc_cache,
            &mut diff_cache,
        )
        .unwrap_err();
        assert_eq!(snap_err.0, standalone_err.message);
        assert_eq!(snap_err.1, standalone_err.code);

        let _ = fs::remove_dir_all(&tmp);
    }
}
