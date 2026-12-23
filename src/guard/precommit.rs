use crate::error::{fail, B3Error};
use crate::fs::{
    normalize_repo_root, sort_ordinal, split_path_csv_checked, test_checkpoint_staging_path,
    test_path_match, test_secret_path,
};
use crate::git::{
    run_git_name_status_z, run_git_paths_z, test_git_mid_operation, test_repo_case_insensitive,
    GitZMode,
};
use crate::guard::test_proof::parse_required_cases;
use crate::guard::verify::{test_verify_receipt_checked_with_cases, validate_receipt_covers_paths};

#[derive(Clone, Copy)]
enum AllowedScope<'a> {
    ExplicitCli(&'a str),
    HookExplicit(&'a str),
    HookImplicit,
}

fn is_dot_b3_path(p: &str, case_insensitive: bool) -> bool {
    if case_insensitive {
        p.eq_ignore_ascii_case(".b3") || p.to_ascii_lowercase().starts_with(".b3/")
    } else {
        p == ".b3" || p.starts_with(".b3/")
    }
}

/// Validates staged index state, allowed paths, secrets, checkpoint exclusion,
/// and optional verification receipt binding prior to commit.
pub fn run(
    repo_root_raw: &str,
    allowed_paths: &str,
    require_verify_receipt: &str,
    ignore_dirty_paths: &str,
    expected_cmd: &str,
    relevant_paths: &str,
) -> Result<String, B3Error> {
    run_with_cases(
        repo_root_raw,
        allowed_paths,
        require_verify_receipt,
        ignore_dirty_paths,
        expected_cmd,
        relevant_paths,
        &[],
    )
}

/// Validates staged index state, allowed paths, secrets, checkpoint exclusion,
/// and optional verification receipt binding including required test cases prior to commit.
pub fn run_with_cases(
    repo_root_raw: &str,
    allowed_paths: &str,
    require_verify_receipt: &str,
    ignore_dirty_paths: &str,
    expected_cmd: &str,
    relevant_paths: &str,
    required_cases: &[String],
) -> Result<String, B3Error> {
    run_inner(
        repo_root_raw,
        AllowedScope::ExplicitCli(allowed_paths),
        require_verify_receipt,
        ignore_dirty_paths,
        expected_cmd,
        relevant_paths,
        required_cases,
    )
}

/// Validates staged index state for `b3 hook` `pre-commit` events without CSV
/// round-tripping when `explicit_allowed_paths` is `None`.
pub(crate) fn run_for_hook(
    repo_root_raw: &str,
    explicit_allowed_paths: Option<&str>,
    require_verify_receipt: &str,
) -> Result<String, B3Error> {
    let scope = match explicit_allowed_paths {
        Some(csv) => AllowedScope::HookExplicit(csv),
        None => AllowedScope::HookImplicit,
    };
    run_inner(
        repo_root_raw,
        scope,
        require_verify_receipt,
        "",
        "",
        "",
        &[],
    )
}

fn run_inner(
    repo_root_raw: &str,
    scope: AllowedScope<'_>,
    require_verify_receipt: &str,
    ignore_dirty_paths: &str,
    expected_cmd: &str,
    relevant_paths: &str,
    required_cases_raw: &[String],
) -> Result<String, B3Error> {
    let req_receipt = require_verify_receipt.trim();
    if req_receipt.is_empty()
        && (!expected_cmd.trim().is_empty()
            || !relevant_paths.trim().is_empty()
            || !required_cases_raw.is_empty())
    {
        return Err(fail(
            "PRECOMMIT_FAIL: --expected-cmd, --relevant-paths, and --required-case require --require-verify-receipt",
            1,
        ));
    }
    let parsed_required_cases = parse_required_cases(required_cases_raw)
        .map_err(|e| fail(format!("PRECOMMIT_FAIL: invalid --required-case: {e}"), 1))?;

    let no_env: [(&str, &str); 0] = [];
    let repo_root = normalize_repo_root(repo_root_raw)?;
    let active_shared = crate::guard::runs::active_shared_dispatches_for_repo(&repo_root)?;
    if !active_shared.is_empty() {
        let peers: Vec<String> = active_shared
            .into_iter()
            .map(|(t, a)| format!("{t}:{a}"))
            .collect();
        return Err(fail(
            format!(
                "PRECOMMIT_FAIL: shared-WT commit barrier active while SHARED_DISJOINT_WRITES worker(s) running ({}); {}",
                peers.join(", "),
                crate::guard::runs::ACTIVE_DISPATCH_HINT
            ),
            1,
        ));
    }
    if std::env::var_os("GIT_OBJECT_DIRECTORY").is_some()
        || std::env::var_os("GIT_ALTERNATE_OBJECT_DIRECTORIES").is_some()
    {
        return Err(fail(
            "PRECOMMIT_FAIL: unsupported GIT_OBJECT_DIRECTORY/GIT_ALTERNATE_OBJECT_DIRECTORIES override",
            1,
        ));
    }
    if [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
        "GIT_INDEX_FILE",
    ]
    .iter()
    .any(|k| std::env::var_os(k).is_some())
    {
        let (expected_git_dir, expected_common_dir) =
            crate::git::resolve_verified_git_dirs_pure_fs(&repo_root).ok_or_else(|| {
                fail(
                    "PRECOMMIT_FAIL: cannot verify git directories for repo_root",
                    1,
                )
            })?;
        let out = crate::git::run_git(
            &repo_root,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--show-toplevel",
                "--git-dir",
                "--git-common-dir",
            ],
            &no_env,
            None,
        )?;
        if out.timed_out || out.exit_code != 0 {
            return Err(fail(
                "PRECOMMIT_FAIL: git rev-parse --show-toplevel --git-dir --git-common-dir failed",
                1,
            ));
        }
        let stdout_text = String::from_utf8_lossy(&out.stdout);
        let lines: Vec<&str> = stdout_text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if lines.len() != 3 {
            return Err(fail(
                "PRECOMMIT_FAIL: unexpected git rev-parse output line count",
                1,
            ));
        }
        let actual_top = std::path::Path::new(lines[0]);
        let actual_git_dir = std::path::Path::new(lines[1]);
        let actual_common_dir = std::path::Path::new(lines[2]);
        if crate::fs::has_reparse_in_path_steps(&repo_root, actual_top)
            || crate::fs::has_reparse_in_path_steps(&repo_root, actual_git_dir)
            || crate::fs::has_reparse_in_path_steps(&repo_root, actual_common_dir)
        {
            return Err(fail(
                "PRECOMMIT_FAIL: git path override traverses symlink or reparse point",
                1,
            ));
        }
        if crate::fs::norm_cmp_path(actual_top) != crate::fs::norm_cmp_path(&repo_root)
            || crate::fs::norm_cmp_path(actual_git_dir)
                != crate::fs::norm_cmp_path(&expected_git_dir)
            || crate::fs::norm_cmp_path(actual_common_dir)
                != crate::fs::norm_cmp_path(&expected_common_dir)
        {
            return Err(fail(
                "PRECOMMIT_FAIL: GIT_DIR/GIT_WORK_TREE/GIT_COMMON_DIR does not match repo_root",
                1,
            ));
        }
        if let Some(raw_idx) = std::env::var_os("GIT_INDEX_FILE") {
            let idx_raw = raw_idx
                .to_str()
                .ok_or_else(|| fail("PRECOMMIT_FAIL: non-UTF-8 GIT_INDEX_FILE", 1))?;
            if idx_raw.is_empty()
                || idx_raw != idx_raw.trim()
                || crate::fs::has_control_chars(idx_raw)
            {
                return Err(fail("PRECOMMIT_FAIL: invalid GIT_INDEX_FILE", 1));
            }
            let raw_path = std::path::Path::new(idx_raw);
            if raw_path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return Err(fail(
                    "PRECOMMIT_FAIL: GIT_INDEX_FILE must not contain '..' segments",
                    1,
                ));
            }
            let joined = if raw_path.is_absolute() {
                raw_path.to_path_buf()
            } else {
                repo_root.join(raw_path)
            };
            if crate::fs::is_reparse_or_symlink(&joined)
                || crate::fs::has_reparse_in_path_steps(&repo_root, &joined)
                || crate::fs::has_reparse_in_path_steps(&expected_git_dir, &joined)
            {
                return Err(fail(
                    "PRECOMMIT_FAIL: GIT_INDEX_FILE traverses symlink or reparse point",
                    1,
                ));
            }
            let idx_path = crate::fs::resolve_unresolved_path(&repo_root, idx_raw);
            let same_direct_parent = idx_path.parent().is_some_and(|p| {
                crate::fs::norm_cmp_path(p) == crate::fs::norm_cmp_path(&expected_git_dir)
            });
            if !same_direct_parent {
                return Err(fail(
                    "PRECOMMIT_FAIL: GIT_INDEX_FILE must reside directly inside verified git_dir",
                    1,
                ));
            }
        }
    }
    if let Some(mid_op) = test_git_mid_operation(&repo_root) {
        return Err(fail(
            format!("PRECOMMIT_FAIL: git operation in progress ({mid_op})"),
            1,
        ));
    }

    let allowed = match scope {
        AllowedScope::ExplicitCli(csv) | AllowedScope::HookExplicit(csv) => {
            Some(split_path_csv_checked(csv, "PRECOMMIT_FAIL", false, None)?)
        }
        AllowedScope::HookImplicit => None,
    };
    let ignored = split_path_csv_checked(ignore_dirty_paths, "PRECOMMIT_FAIL", true, None)?;

    let staged_ns = run_git_name_status_z(
        &repo_root,
        &[
            "diff",
            "--no-ext-diff",
            "--no-renames",
            "--cached",
            "--name-status",
            "-z",
            "--",
        ],
        "GIT_ERROR",
        &no_env,
    )?;
    let staged = staged_ns.all;
    let staged_del = staged_ns.deleted;
    if staged.is_empty() {
        return Err(fail("PRECOMMIT_FAIL: nothing staged", 1));
    }

    let checkpoint_hits: Vec<String> = if staged.iter().any(|p| is_dot_b3_path(p, true)) {
        let case_insensitive = test_repo_case_insensitive(&repo_root);
        staged
            .iter()
            .filter(|p| match scope {
                AllowedScope::ExplicitCli(_) | AllowedScope::HookExplicit(_) => {
                    let dot_b3 = is_dot_b3_path(p, case_insensitive);
                    let allowed_dot_b3 =
                        allowed.as_deref().is_some_and(|al| test_path_match(p, al));
                    test_checkpoint_staging_path(p, case_insensitive) || (dot_b3 && !allowed_dot_b3)
                }
                AllowedScope::HookImplicit => test_checkpoint_staging_path(p, case_insensitive),
            })
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    if !checkpoint_hits.is_empty() {
        return Err(fail(
            format!(
                "PRECOMMIT_FAIL: checkpoint staged ({})",
                checkpoint_hits.join(", ")
            ),
            1,
        ));
    }

    if let Some(ref al) = allowed {
        if al.is_empty() {
            return Err(fail("PRECOMMIT_FAIL: missing --allowed-paths", 1));
        }
    }

    let allow_exact_secret = matches!(scope, AllowedScope::ExplicitCli(_));
    let mut secret_hits = Vec::new();
    for p in &staged {
        if test_secret_path(p)
            && !(allow_exact_secret
                && allowed
                    .as_deref()
                    .is_some_and(|al| al.iter().any(|a| a == p)))
        {
            secret_hits.push(p.clone());
        }
    }
    if !secret_hits.is_empty() {
        let detail = if allow_exact_secret {
            "secret path staged without exact allow"
        } else {
            "secret path staged"
        };
        return Err(fail(
            format!("PRECOMMIT_FAIL: {detail} ({})", secret_hits.join(", ")),
            1,
        ));
    }

    if let Some(ref al) = allowed {
        let undeclared: Vec<String> = staged
            .iter()
            .filter(|p| !test_path_match(p, al))
            .cloned()
            .collect();
        if !undeclared.is_empty() {
            return Err(fail(
                format!(
                    "PRECOMMIT_FAIL: undeclared staged path ({})",
                    undeclared.join(", ")
                ),
                1,
            ));
        }
    }

    if !req_receipt.is_empty() {
        let mut wt_args: Vec<String> = vec![
            "diff".into(),
            "--no-ext-diff".into(),
            "--no-renames".into(),
            "--ignore-submodules=none".into(),
            "--name-only".into(),
            "-z".into(),
            "--".into(),
        ];
        wt_args.extend(staged.iter().cloned());
        let mut wt_mismatch =
            run_git_paths_z(&repo_root, &wt_args, GitZMode::Names, "GIT_ERROR", &no_env)?;

        for d in staged_del {
            let full_d = repo_root.join(d.replace('/', std::path::MAIN_SEPARATOR_STR));
            if std::fs::symlink_metadata(&full_d).is_ok() && !wt_mismatch.iter().any(|x| x == &d) {
                wt_mismatch.push(d);
            }
        }
        if !wt_mismatch.is_empty() {
            let sorted = sort_ordinal(wt_mismatch, false).join(", ");
            return Err(fail(
                format!("PRECOMMIT_FAIL: staged content differs from working tree ({sorted})"),
                1,
            ));
        }

        if !ignored.is_empty() {
            let staged_ign = sort_ordinal(
                staged
                    .iter()
                    .filter(|p| test_path_match(p, &ignored))
                    .cloned(),
                false,
            );
            if !staged_ign.is_empty() {
                return Err(fail(
                    format!(
                        "PRECOMMIT_FAIL: staged path excluded by ignore-dirty-paths ({})",
                        staged_ign.join(", ")
                    ),
                    1,
                ));
            }
        }

        let vr = test_verify_receipt_checked_with_cases(
            &repo_root,
            req_receipt,
            &ignored,
            expected_cmd,
            relevant_paths,
            "",
            "",
            &parsed_required_cases,
        );
        if !vr.state.is_valid() {
            return Err(fail(
                format!(
                    "PRECOMMIT_FAIL: verification receipt check failed ({})",
                    vr.message
                ),
                1,
            ));
        }

        if let Some(outside) = validate_receipt_covers_paths(&vr.relevant_paths_csv, &staged) {
            return Err(fail(
                format!(
                    "PRECOMMIT_FAIL: staged path outside receipt scope ({})",
                    outside.join(", ")
                ),
                1,
            ));
        }

        if !vr.unstaged_in_scope.is_empty() || !vr.unstaged_manifests.is_empty() {
            let sorted = crate::fs::sort_ordinal(
                vr.unstaged_in_scope
                    .into_iter()
                    .chain(vr.unstaged_manifests),
                false,
            )
            .join(", ");
            return Err(fail(
                format!("PRECOMMIT_FAIL: unstaged changes in receipt scope ({sorted})"),
                1,
            ));
        }
    }

    Ok("PRECOMMIT_OK".to_string())
}
