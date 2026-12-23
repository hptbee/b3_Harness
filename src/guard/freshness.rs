use std::collections::HashMap;
use std::path::Path;

use crate::error::{fail, B3Error};
use crate::fs::{
    normalize_path_value, normalize_repo_root, sort_ordinal, split_path_csv_checked,
    test_checkpoint_path,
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

pub(crate) fn cached_is_ancestor(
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
    case_ins: bool,
    rev_cache: &mut HashMap<String, String>,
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
    let (resolved_approach, resolved_task_base, resolved_head) =
        if let (Some(a), Some(b), Some(h)) = (
            rev_cache.get(approach_trim),
            rev_cache.get(task_base_trim),
            rev_cache.get(head_trim),
        ) {
            (a.clone(), b.clone(), h.clone())
        } else {
            let mut to_resolve: Vec<&str> = Vec::with_capacity(3);
            for rev in [approach_trim, task_base_trim, head_trim] {
                if !rev.is_empty()
                    && !rev.starts_with('-')
                    && !rev_cache.contains_key(rev)
                    && !to_resolve.contains(&rev)
                {
                    to_resolve.push(rev);
                }
            }
            if !to_resolve.is_empty()
                && !approach_trim.is_empty()
                && !approach_trim.starts_with('-')
                && !task_base_trim.is_empty()
                && !task_base_trim.starts_with('-')
                && !head_trim.is_empty()
                && !head_trim.starts_with('-')
            {
                let specs: Vec<String> = to_resolve
                    .iter()
                    .map(|r| format!("{r}^{{commit}}"))
                    .collect();
                let mut args: Vec<&str> = Vec::with_capacity(2 + specs.len());
                args.push("rev-parse");
                args.push("--quiet");
                for s in &specs {
                    args.push(s.as_str());
                }
                let batch_res = run_git(repo_root, &args, &no_env, None)?;
                if batch_res.exit_code == 0 {
                    let txt = String::from_utf8_lossy(&batch_res.stdout);
                    let resolved: Vec<&str> = txt
                        .lines()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .collect();
                    if resolved.len() == to_resolve.len() && resolved.iter().all(|s| is_hex40(s)) {
                        for (raw, sha) in to_resolve.iter().zip(resolved.iter()) {
                            rev_cache.insert((*raw).to_string(), (*sha).to_string());
                            rev_cache.insert((*sha).to_string(), (*sha).to_string());
                        }
                    }
                }
            }
            let mut resolve_one = |rev: &str, opt_name: &str| -> Result<String, B3Error> {
                if let Some(hit) = rev_cache.get(rev) {
                    return Ok(hit.clone());
                }
                let sha =
                    assert_valid_git_rev(repo_root, rev, "commit", "FRESHNESS_FAIL", opt_name)?;
                rev_cache.insert(rev.to_string(), sha.clone());
                rev_cache.insert(sha.clone(), sha.clone());
                Ok(sha)
            };
            let a = resolve_one(approach_trim, "--approach-at-sha")?;
            let b = resolve_one(task_base_trim, "--task-base-sha")?;
            let h = resolve_one(head_trim, "HEAD")?;
            (a, b, h)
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

    let empty_committed: [String; 0] = [];
    let committed_slice: &[String] = if resolved_approach == resolved_head {
        &empty_committed
    } else {
        let diff_key = format!("{resolved_approach}..{resolved_head}");
        if !diff_cache.contains_key(&diff_key) {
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
            diff_cache.insert(diff_key.clone(), paths);
        }
        diff_cache
            .get(&diff_key)
            .map(Vec::as_slice)
            .unwrap_or(&empty_committed)
    };

    let matches_any = |p: &str, patterns: &[String]| {
        patterns
            .iter()
            .any(|pat| crate::fs::path_matches_prefix(p, pat, case_ins))
    };
    let committed_hits = sort_ordinal(
        committed_slice
            .iter()
            .filter(|p| !test_checkpoint_path(p) && matches_any(p, watched))
            .cloned(),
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

    let read_only_watched: Vec<&str> = watched
        .iter()
        .filter(|w| !matches_any(w, owned))
        .map(String::as_str)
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
                let needs_norm = raw_p.contains('\\')
                    || raw_p.starts_with("./")
                    || raw_p.ends_with('/')
                    || raw_p.trim() != raw_p.as_str();
                let owned_norm;
                let p: &str = if needs_norm {
                    owned_norm = normalize_path_value(raw_p);
                    owned_norm.as_str()
                } else {
                    raw_p.as_str()
                };
                if !p.is_empty()
                    && !test_checkpoint_path(p)
                    && !matches_any(p, ignored)
                    && !matches_any(p, owned)
                    && read_only_watched
                        .iter()
                        .any(|pat| crate::fs::path_matches_prefix(p, pat, case_ins))
                {
                    Some(p.to_string())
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
/// while reusing pre-collected `dirty_paths`, `case_ins`, `rev_cache`, `ancestry_cache`,
/// and `diff_cache`.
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
    case_ins: bool,
    rev_cache: &mut HashMap<String, String>,
    ancestry_cache: &mut HashMap<(String, String), bool>,
    diff_cache: &mut HashMap<String, Vec<String>>,
) -> Result<(), B3Error> {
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
        case_ins,
        rev_cache,
        ancestry_cache,
        diff_cache,
    )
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
    let case_ins = crate::git::test_repo_case_insensitive(&repo_root);
    let mut rev_cache = HashMap::new();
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
        case_ins,
        &mut rev_cache,
        &mut ancestry_cache,
        &mut diff_cache,
    )?;

    Ok("FRESH".to_string())
}

#[cfg(test)]
mod tests {
    use super::{check_freshness_with_snapshot, run as freshness_run};
    use crate::fs::write_atomic_lf;
    use crate::guard::test_support::{git_ok, init_test_repo};
    use crate::guard::verify::collect_tree_fingerprint_maps;
    use std::collections::HashMap;
    use std::fs;
    use std::path::Path;

    #[allow(clippy::too_many_arguments)]
    fn check_both(
        repo: &Path,
        repo_str: &str,
        live_head: &str,
        base: &str,
        case_ins: bool,
        rev_cache: &mut HashMap<String, String>,
        anc_cache: &mut HashMap<(String, String), bool>,
        diff_cache: &mut HashMap<String, Vec<String>>,
        expect_ok: bool,
    ) {
        let maps = collect_tree_fingerprint_maps(repo, &[], &[], "").unwrap();
        let standalone = freshness_run(
            repo_str,
            base,
            base,
            "src/dep.rs,src/own.rs",
            "src/own.rs",
            "",
        );
        let snap = check_freshness_with_snapshot(
            repo,
            live_head,
            base,
            base,
            &["src/dep.rs".into(), "src/own.rs".into()],
            &["src/own.rs".into()],
            &[],
            &maps.dirty_all,
            case_ins,
            rev_cache,
            anc_cache,
            diff_cache,
        );
        if expect_ok {
            assert_eq!(standalone.unwrap(), "FRESH");
            assert_eq!(snap, Ok(()));
        } else {
            let s_err = standalone.unwrap_err();
            let snap_err = snap.unwrap_err();
            assert_eq!(snap_err.message, s_err.message);
            assert_eq!(snap_err.code, s_err.code);
        }
    }

    #[test]
    fn snapshot_freshness_matches_standalone_and_populates_caches() {
        let (tmp, _state) = init_test_repo("freshness-snap");
        fs::create_dir_all(tmp.join("src")).unwrap();
        write_atomic_lf(&tmp.join("src/dep.rs"), "pub fn dep() {}\n").unwrap();
        write_atomic_lf(&tmp.join("src/own.rs"), "pub fn own() {}\n").unwrap();
        git_ok(&tmp, &["add", "src/dep.rs", "src/own.rs"]);
        git_ok(&tmp, &["commit", "-m", "c0"]);
        let c0 = git_ok(&tmp, &["rev-parse", "HEAD"]);
        git_ok(&tmp, &["commit", "--allow-empty", "-m", "c1"]);
        let c1 = git_ok(&tmp, &["rev-parse", "HEAD"]);

        let tmp_str = tmp.as_str();
        let case_ins = crate::git::test_repo_case_insensitive(&tmp);
        let mut rev_cache = HashMap::new();
        let mut anc_cache = HashMap::new();
        let mut diff_cache = HashMap::new();

        check_both(
            &tmp,
            &tmp_str,
            &c1,
            &c0,
            case_ins,
            &mut rev_cache,
            &mut anc_cache,
            &mut diff_cache,
            true,
        );
        assert_eq!(rev_cache.get(&c0).map(String::as_str), Some(c0.as_str()));
        assert_eq!(rev_cache.get(&c1).map(String::as_str), Some(c1.as_str()));
        assert!(anc_cache.contains_key(&(c0.clone(), c1.clone())));
        assert!(diff_cache.contains_key(&format!("{c0}..{c1}")));

        // Uncommitted edit to owned file stays FRESH; edit to read_only_deps becomes STALE.
        write_atomic_lf(&tmp.join("src/own.rs"), "pub fn own() { /* edit */ }\n").unwrap();
        check_both(
            &tmp,
            &tmp_str,
            &c1,
            &c0,
            case_ins,
            &mut rev_cache,
            &mut anc_cache,
            &mut diff_cache,
            true,
        );

        write_atomic_lf(&tmp.join("src/dep.rs"), "pub fn dep() { /* dirty */ }\n").unwrap();
        check_both(
            &tmp,
            &tmp_str,
            &c1,
            &c0,
            case_ins,
            &mut rev_cache,
            &mut anc_cache,
            &mut diff_cache,
            false,
        );
    }
}
