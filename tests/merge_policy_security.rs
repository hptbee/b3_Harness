//! Cross-platform behavioral and security integration tests for `b3 guard merge-policy-check`
//! and `b3 pr verify`, migrating all unique coverage from `scripts/validate-merge-security.sh`
//! and `scripts/validate-research-ship.ps1`.

mod common;

use common::{
    canonical_test_artifact, clone_seeded_git_repo, ensure_test_run_dir, git_in, prepend_path_env,
    run_b3_env_combined, write_lf, write_mock_gh, TempDirGuard,
};
use std::fs;
use std::path::Path;

// These fixtures use local bare remotes or synthetic provider URLs. A simulated
// remote must never become an actual network dependency in a native test.
fn run_b3_env(
    args: &[&str],
    cwd: Option<&Path>,
    envs: &[(&str, &str)],
    unset: &[&str],
) -> (i32, String, String) {
    let mut fixture_env = envs.to_vec();
    fixture_env.push(("GIT_ALLOW_PROTOCOL", "file"));
    let mut fixture_unset = unset.to_vec();
    if envs.iter().any(|(key, _)| *key == "B3_TEST_GH_DIR") && !fixture_unset.contains(&"B3_GH_BIN")
    {
        fixture_unset.push("B3_GH_BIN");
    }
    run_b3_env_combined(args, cwd, &fixture_env, &fixture_unset)
}

fn run_b3(args: &[&str]) -> (i32, String, String) {
    run_b3_env(args, None, &[], &[])
}

fn st_path(repo: &Path, name: &str) -> String {
    canonical_test_artifact(repo, &format!("evidence/{name}"))
}

fn rship_path(repo: &Path, name: &str) -> String {
    format!(
        "{}/evidence/{name}",
        ensure_test_run_dir(repo, None, "research-ship")
            .to_string_lossy()
            .replace('\\', "/")
    )
}

const MOCK_GH_JS: &str = r#"
const fs = require('fs');
const path = require('path');
const dir = process.env.B3_TEST_GH_DIR || '';
if (!dir || !fs.existsSync(dir)) {
  process.stderr.write('HTTP 500: mock dir missing\n');
  process.exit(1);
}
const args = process.argv.slice(2);
if (!args.length || args[0] !== 'api') {
  process.stderr.write(`unexpected gh subcommand: ${args[0] || ''}\n`);
  process.exit(1);
}
let slurp = false;
let endpoint = '';
for (let i = 1; i < args.length; i++) {
  if (args[i] === '--paginate') continue;
  if (args[i] === '--slurp') { slurp = true; continue; }
  if (['-H', '--header', '-X', '--method', '-f', '-F', '--field', '--raw-field', '--jq', '-q'].includes(args[i])) {
    i++;
    continue;
  }
  endpoint = args[i];
}
const clean = endpoint.split('?')[0].replace(/^\/+/, '');
const key = clean.replace(/%2f/gi, '__').replace(/\//g, '__');
const errFile = path.join(dir, `${key}.err`);
const jsonFile = path.join(dir, `${key}.json`);
if (fs.existsSync(errFile)) {
  process.stderr.write(fs.readFileSync(errFile, 'utf8'));
  process.exit(1);
}
if (fs.existsSync(jsonFile)) {
  const raw = fs.readFileSync(jsonFile, 'utf8').trim();
  process.stdout.write(slurp ? `[${raw}]\n` : `${raw}\n`);
  process.exit(0);
}
process.stderr.write(`HTTP 404 Not Found: ${clean} (key=${key})\n`);
process.exit(1);
"#;

fn path_without_gh(empty_dir: &Path) -> String {
    let cur = std::env::var_os("PATH").unwrap_or_default();
    let mut kept = vec![empty_dir.to_path_buf()];
    for d in std::env::split_paths(&cur) {
        let has_gh = ["gh", "gh.exe", "gh.cmd", "gh.bat", "gh.com"]
            .iter()
            .any(|name| d.join(name).is_file());
        if !has_gh {
            kept.push(d);
            continue;
        }
        #[cfg(unix)]
        for tool in ["git", "sh", "bash"] {
            let src = d.join(tool);
            let dst = empty_dir.join(tool);
            if src.is_file() && !dst.exists() {
                std::os::unix::fs::symlink(&src, &dst).expect("symlink tool");
            }
        }
    }
    std::env::join_paths(kept)
        .expect("join PATH without gh")
        .to_string_lossy()
        .into_owned()
}

#[allow(clippy::too_many_arguments)]
fn write_premerge_fixtures(
    dir: &Path,
    slug: &str,
    pr_num: u32,
    def_br: &str,
    def_sha: &str,
    base_ref: &str,
    pr_base_sha: &str,
    live_target_sha: &str,
    head_ref: &str,
    head_sha: &str,
    ci_conc: Option<&str>,
    ci_status: &str,
    mergeable_bool: bool,
    mergeable_state: &str,
    changed_file: &str,
    head_repo: &str,
    status_state: &str,
    status_cnt: u32,
) {
    if dir.exists() {
        let _ = b3::fs::remove_dir_tree_safely(dir);
    }
    fs::create_dir_all(dir).unwrap();
    let sk = slug.replace('/', "__");
    let bk = base_ref.replace('/', "__");
    let dk = def_br.replace('/', "__");

    write_lf(
        &dir.join(format!("repos__{sk}__pulls__{pr_num}.json")),
        &format!(
            r#"{{"number":{pr_num},"state":"open","draft":false,"merged":false,"merged_at":null,"merge_commit_sha":null,"mergeable":{mergeable_bool},"mergeable_state":"{mergeable_state}","changed_files":1,"user":{{"login":"alice"}},"base":{{"ref":"{base_ref}","sha":"{pr_base_sha}","repo":{{"full_name":"{slug}","default_branch":"{def_br}"}}}},"head":{{"ref":"{head_ref}","sha":"{head_sha}","repo":{{"full_name":"{head_repo}"}}}}}}"#
        ),
    );
    write_lf(
        &dir.join(format!("repos__{sk}__branches__{bk}.json")),
        &format!(
            r#"{{"name":"{base_ref}","protected":false,"commit":{{"sha":"{live_target_sha}"}}}}"#
        ),
    );
    if def_br != base_ref {
        write_lf(
            &dir.join(format!("repos__{sk}__branches__{dk}.json")),
            &format!(r#"{{"name":"{def_br}","protected":false,"commit":{{"sha":"{def_sha}"}}}}"#),
        );
    }
    write_lf(
        &dir.join(format!("repos__{sk}__pulls__{pr_num}__files.json")),
        &format!(r#"[{{"filename":"{changed_file}","status":"modified"}}]"#),
    );
    let check_runs_json = if ci_status == "none" {
        r#"{"total_count":0,"check_runs":[]}"#.to_string()
    } else {
        let conc = ci_conc
            .map(|c| format!("\"{c}\""))
            .unwrap_or_else(|| "null".to_string());
        format!(
            r#"{{"total_count":1,"check_runs":[{{"id":500,"name":"ci/build-test","app":{{"id":15368}},"head_sha":"{head_sha}","status":"{ci_status}","conclusion":{conc}}}]}}"#
        )
    };
    write_lf(
        &dir.join(format!("repos__{sk}__commits__{head_sha}__check-runs.json")),
        &check_runs_json,
    );
    let statuses = if status_cnt > 0 {
        format!(r#"[{{"context":"ci/ext-status","state":"{status_state}"}}]"#)
    } else {
        "[]".to_string()
    };
    write_lf(
        &dir.join(format!("repos__{sk}__commits__{head_sha}__status.json")),
        &format!(
            r#"{{"sha":"{head_sha}","state":"{status_state}","total_count":{status_cnt},"statuses":{statuses}}}"#
        ),
    );
}

#[allow(clippy::too_many_arguments)]
fn write_postmerge_fixtures(
    dir: &Path,
    slug: &str,
    pr_num: u32,
    def_br: &str,
    base_ref: &str,
    head_sha: &str,
    pr_state: &str,
    pr_merged: bool,
    merge_sha: Option<&str>,
    live_target_sha: &str,
    cmp_status: Option<&str>,
    cmp_behind: i32,
    def_sha: &str,
) {
    if dir.exists() {
        let _ = b3::fs::remove_dir_tree_safely(dir);
    }
    fs::create_dir_all(dir).unwrap();
    let sk = slug.replace('/', "__");
    let bk = base_ref.replace('/', "__");
    let dk = def_br.replace('/', "__");
    let m_sha_json = merge_sha
        .map(|s| format!("\"{s}\""))
        .unwrap_or_else(|| "null".to_string());
    let m_at_json = if pr_merged {
        "\"2026-11-24T15:00:00Z\""
    } else {
        "null"
    };

    write_lf(
        &dir.join(format!("repos__{sk}__pulls__{pr_num}.json")),
        &format!(
            r#"{{"number":{pr_num},"state":"{pr_state}","merged":{pr_merged},"merged_at":{m_at_json},"merge_commit_sha":{m_sha_json},"commits":2,"base":{{"ref":"{base_ref}","sha":"{live_target_sha}","repo":{{"full_name":"{slug}","default_branch":"{def_br}"}}}},"head":{{"ref":"feat/work","sha":"{head_sha}","repo":{{"full_name":"{slug}"}}}}}}"#
        ),
    );
    write_lf(
        &dir.join(format!("repos__{sk}__branches__{bk}.json")),
        &format!(
            r#"{{"name":"{base_ref}","protected":false,"commit":{{"sha":"{live_target_sha}"}}}}"#
        ),
    );
    if def_br != base_ref {
        write_lf(
            &dir.join(format!("repos__{sk}__branches__{dk}.json")),
            &format!(r#"{{"name":"{def_br}","protected":false,"commit":{{"sha":"{def_sha}"}}}}"#),
        );
    }
    if let (Some(ms), Some(cs)) = (merge_sha, cmp_status) {
        write_lf(
            &dir.join(format!(
                "repos__{sk}__compare__{ms}...{live_target_sha}.json"
            )),
            &format!(r#"{{"status":"{cs}","behind_by":{cmp_behind},"ahead_by":0}}"#),
        );
    }
}

fn init_independent_ledger(repo: &Path, ledger_rel: &str, base_sha: &str) {
    let r_str = repo.to_str().unwrap();
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "init",
            "--ledger-path",
            ledger_rel,
            "--base-sha",
            base_sha,
            "--review-independence",
            "INDEPENDENT"
        ])
        .0,
        0
    );
    let txt = fs::read_to_string(repo.join(ledger_rel)).unwrap();
    for line in txt.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('|') {
            let cols: Vec<&str> = trimmed.split('|').map(str::trim).collect();
            if cols.len() >= 2 && cols[1].starts_with('U') {
                assert_eq!(
                    run_b3(&[
                        "guard",
                        "review-ledger",
                        "--repo-root",
                        r_str,
                        "--action",
                        "update",
                        "--ledger-path",
                        ledger_rel,
                        "--unit-id",
                        cols[1],
                        "--status",
                        "REVIEWED"
                    ])
                    .0,
                    0
                );
            }
        }
    }
}

fn complete_fixture_review_obligations(repo: &Path, ledger: &str, base: &str, receipt: &str) {
    let r = repo.to_str().unwrap();
    let (rc, scope, err) = run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", base]);
    assert_eq!(rc, 0, "{scope} {err}");
    let dims = scope
        .lines()
        .find_map(|l| l.strip_prefix("required_behavioral_dims="))
        .expect("native dimensions");
    let coverage = dims
        .split(',')
        .filter(|d| *d != "none")
        .map(|d| format!("{d}=INSPECTED"))
        .collect::<Vec<_>>()
        .join(",");
    assert!(!coverage.is_empty(), "{scope}");
    let mut args = vec![
        "guard",
        "review-ledger",
        "--repo-root",
        r,
        "--action",
        "update",
        "--ledger-path",
        ledger,
        "--behavioral-coverage",
        &coverage,
        "--receipt-path",
        receipt,
    ];
    if scope.lines().any(|l| l == "final_review_required=true") {
        args.extend(["--final-review-status", "REVIEWED"]);
    }
    let (rc, out, err) = run_b3(&args);
    assert_eq!(rc, 0, "{out} {err}");
}

fn file_uri(dir: &Path) -> String {
    let s = dir.to_string_lossy().replace('\\', "/");
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

type Pr11RepoSetup = (
    std::path::PathBuf,
    String,
    String,
    String,
    String,
    String,
    std::path::PathBuf,
);

fn setup_pr11_ci_repo(tmp: &TempDirGuard) -> Pr11RepoSetup {
    let mock_bin = tmp.path.join("mock-bin");
    write_mock_gh(&mock_bin, "gh", MOCK_GH_JS);
    let mock_path = prepend_path_env(&mock_bin);

    let slug = "octo/b3-demo";
    let repo = tmp.path.join("r1");
    clone_seeded_git_repo(&repo);
    git_in(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://github.com/{slug}.git"),
        ],
    );
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"CRITICAL\"\nprotected_paths = [\"releases/\"]\nallow_protected_paths = false\nrequire_ci = true\nrequire_review = true\n",
    );
    write_lf(&repo.join("docs/notes.md"), "# Base\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "main policy"]);
    let main_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    git_in(&repo, &["checkout", "-qb", "feat/pr-11", &main_sha]);
    write_lf(&repo.join("docs/pr-main.md"), "chg main\n");
    git_in(&repo, &["add", "--", "docs/pr-main.md"]);
    git_in(&repo, &["commit", "-qm", "pr"]);
    let h11_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let led11 = rship_path(&repo, "pr-11-ledger.md");
    init_independent_ledger(&repo, &led11, &main_sha);
    let fx11 = tmp.path.join("fx-11");
    write_premerge_fixtures(
        &fx11,
        slug,
        11,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/pr-11",
        &h11_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/pr-main.md",
        slug,
        "pending",
        0,
    );
    (
        repo,
        mock_path,
        slug.to_string(),
        main_sha,
        h11_sha,
        led11,
        fx11,
    )
}

#[test]
fn stacked_targets_and_base_sha_validation() {
    let tmp = TempDirGuard::new("mp-targets-ci");
    let mock_bin = tmp.path.join("mock-bin");
    write_mock_gh(&mock_bin, "gh", MOCK_GH_JS);
    let mock_path = prepend_path_env(&mock_bin);

    let slug = "octo/b3-demo";
    let repo = tmp.path.join("r1");
    clone_seeded_git_repo(&repo);
    git_in(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://github.com/{slug}.git"),
        ],
    );
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"CRITICAL\"\nprotected_paths = [\"releases/\"]\nallow_protected_paths = false\nrequire_ci = true\nrequire_review = true\n",
    );
    write_lf(&repo.join("docs/notes.md"), "# Base\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "main policy"]);
    let main_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    git_in(&repo, &["checkout", "-qb", "develop"]);
    write_lf(&repo.join("docs/dev.md"), "dev\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "dev"]);
    let dev_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    git_in(&repo, &["checkout", "-qb", "release/2026.11", &main_sha]);
    write_lf(&repo.join("docs/rel.md"), "rel\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "rel"]);
    let rel_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    git_in(&repo, &["checkout", "-qb", "feature/parent", &main_sha]);
    write_lf(&repo.join("docs/parent.md"), "parent\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "parent"]);
    let parent_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    let r_str = repo.to_str().unwrap();

    // 1. Arbitrary target branches & stacked PR
    for (t_br, t_sha, pr_id, chg) in [
        ("main", main_sha.as_str(), 11u32, "docs/pr-main.md"),
        ("develop", dev_sha.as_str(), 12u32, "docs/pr-dev.md"),
        ("release/2026.11", rel_sha.as_str(), 13u32, "docs/pr-rel.md"),
        (
            "feature/parent",
            parent_sha.as_str(),
            14u32,
            "docs/pr-stacked.md",
        ),
    ] {
        let h_br = format!("feat/pr-{pr_id}");
        git_in(&repo, &["checkout", "-qb", &h_br, t_sha]);
        write_lf(&repo.join(chg), &format!("chg {t_br}\n"));
        git_in(&repo, &["add", "--", chg]);
        git_in(&repo, &["commit", "-qm", "pr"]);
        let h_sha = git_in(&repo, &["rev-parse", "HEAD"]);
        let led = rship_path(&repo, &format!("pr-{pr_id}-ledger.md"));
        init_independent_ledger(&repo, &led, t_sha);

        let fx = tmp.path.join(format!("fx-{pr_id}"));
        write_premerge_fixtures(
            &fx,
            slug,
            pr_id,
            "main",
            &main_sha,
            t_br,
            t_sha,
            t_sha,
            &h_br,
            &h_sha,
            Some("success"),
            "completed",
            true,
            "clean",
            chg,
            slug,
            "pending",
            0,
        );
        let pr_s = pr_id.to_string();
        let (c, out, err) = run_b3_env(
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                r_str,
                "--pr-number",
                &pr_s,
                "--target-branch",
                t_br,
                "--base-sha",
                t_sha,
                "--ledger-path",
                &led,
            ],
            None,
            &[
                ("PATH", &mock_path),
                ("B3_TEST_GH_DIR", fx.to_str().unwrap()),
            ],
            &["B3_GH_BIN"],
        );
        assert_eq!(c, 0, "target={t_br}: {out}\n{err}");
        assert!(
            out.contains(&format!("MERGE_AUTHORIZED: mode=github pr={slug}#{pr_id} target_ref={t_br} target_sha={t_sha} head_sha={h_sha} policy_authority=main@{main_sha}")),
            "{out}"
        );
    }

    // 2. Wrong BaseSha & --base-sha HEAD fail closed
    let led14 = rship_path(&repo, "pr-14-ledger.md");
    let fx14 = tmp.path.join("fx-14");
    let (wb_c, _, wb_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "14",
            "--base-sha",
            &main_sha,
            "--ledger-path",
            &led14,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx14.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(wb_c, 1);
    assert!(wb_err.contains("base_sha_mismatch"), "{wb_err}");

    let (hb_c, _, hb_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "14",
            "--base-sha",
            "HEAD",
            "--ledger-path",
            &led14,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx14.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(hb_c, 1);
    assert!(hb_err.contains("base_sha_equals_head"), "{hb_err}");

    // 3. Target branch moved (live_target != pr_base, and pr_base == live_target but PR not rebased)
    git_in(&repo, &["checkout", "-q", "feature/parent"]);
    write_lf(&repo.join("docs/parent.md"), "parent moved\n");
    git_in(&repo, &["add", "--", "docs/parent.md"]);
    git_in(&repo, &["commit", "-qm", "parent moved"]);
    let parent_sha2 = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(&repo, &["checkout", "-q", "feat/pr-14"]);
    let h14_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    let fx4a = tmp.path.join("fx-4a");
    write_premerge_fixtures(
        &fx4a,
        slug,
        14,
        "main",
        &main_sha,
        "feature/parent",
        &parent_sha,
        &parent_sha2,
        "feat/pr-14",
        &h14_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/pr-stacked.md",
        slug,
        "pending",
        0,
    );
    let (tm1_c, _, tm1_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "14",
            "--ledger-path",
            &led14,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx4a.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(tm1_c, 1);
    assert!(tm1_err.contains("target_branch_moved"), "{tm1_err}");

    let fx4b = tmp.path.join("fx-4b");
    write_premerge_fixtures(
        &fx4b,
        slug,
        14,
        "main",
        &main_sha,
        "feature/parent",
        &parent_sha2,
        &parent_sha2,
        "feat/pr-14",
        &h14_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/pr-stacked.md",
        slug,
        "pending",
        0,
    );
    let (tm2_c, _, tm2_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "14",
            "--ledger-path",
            &led14,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx4b.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(tm2_c, 1);
    assert!(tm2_err.contains("target_branch_moved"), "{tm2_err}");
}

#[test]
fn mock_gh_ci_gates_and_origin_url_hardening() {
    let tmp = TempDirGuard::new("mp-ci-gates");
    let (repo, mock_path, slug_s, main_sha, h11_sha, led11_owned, fx11) = setup_pr11_ci_repo(&tmp);
    let slug = slug_s.as_str();
    let r_str = repo.to_str().unwrap();
    let led11 = led11_owned.as_str();
    let _ = &fx11;

    // 4. CI override gates, cross-app failure not masked, skipped-only vs passing+skipped, mergeable=false/dirty

    let fx_fail = tmp.path.join("fx-ci-fail");
    write_premerge_fixtures(
        &fx_fail,
        slug,
        11,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/pr-11",
        &h11_sha,
        Some("failure"),
        "completed",
        true,
        "clean",
        "docs/pr-main.md",
        slug,
        "pending",
        0,
    );
    let (cf_c, _, cf_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "11",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--ledger-path",
            led11,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_fail.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(cf_c, 1);
    assert!(cf_err.contains("ci_status=FAIL"), "{cf_err}");

    // Cross-app duplicate check-run failure not masked by newer passing run of same name
    let fx_xapp = tmp.path.join("fx-xapp");
    write_premerge_fixtures(
        &fx_xapp,
        slug,
        11,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/pr-11",
        &h11_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/pr-main.md",
        slug,
        "pending",
        0,
    );
    write_lf(
        &fx_xapp.join(format!(
            "repos__{}__commits__{h11_sha}__check-runs.json",
            slug.replace('/', "__")
        )),
        &format!(
            r#"{{"total_count":2,"check_runs":[{{"id":500,"name":"ci/build-test","app":{{"id":100}},"head_sha":"{h11_sha}","status":"completed","conclusion":"failure"}},{{"id":999,"name":"ci/build-test","app":{{"id":200}},"head_sha":"{h11_sha}","status":"completed","conclusion":"success"}}]}}"#
        ),
    );
    let (xa_c, _, xa_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "11",
            "--ledger-path",
            led11,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_xapp.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(xa_c, 1);
    assert!(xa_err.contains("ci_status=FAIL"), "{xa_err}");

    // Skipped-only -> ci_status=UNKNOWN; passing + skipped -> PASS
    let fx_skip = tmp.path.join("fx-skip");
    write_premerge_fixtures(
        &fx_skip,
        slug,
        11,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/pr-11",
        &h11_sha,
        Some("skipped"),
        "completed",
        true,
        "clean",
        "docs/pr-main.md",
        slug,
        "pending",
        0,
    );
    let (sk_c, _, sk_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "11",
            "--ledger-path",
            led11,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_skip.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(sk_c, 1);
    assert!(sk_err.contains("ci_status=UNKNOWN"), "{sk_err}");

    write_lf(
        &fx_skip.join(format!(
            "repos__{}__commits__{h11_sha}__check-runs.json",
            slug.replace('/', "__")
        )),
        &format!(
            r#"{{"total_count":2,"check_runs":[{{"id":500,"name":"ci/lint","app":{{"id":100}},"head_sha":"{h11_sha}","status":"completed","conclusion":"skipped"}},{{"id":501,"name":"ci/test","app":{{"id":100}},"head_sha":"{h11_sha}","status":"completed","conclusion":"success"}}]}}"#
        ),
    );
    let (sk2_c, sk2_out, sk2_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "11",
            "--ledger-path",
            led11,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_skip.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(sk2_c, 0, "{sk2_out}\n{sk2_err}");

    // mergeable=false & mergeable_state=dirty
    let fx_unm = tmp.path.join("fx-unmergeable");
    write_premerge_fixtures(
        &fx_unm,
        slug,
        11,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/pr-11",
        &h11_sha,
        Some("success"),
        "completed",
        false,
        "dirty",
        "docs/pr-main.md",
        slug,
        "pending",
        0,
    );
    let (um_c, _, um_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "11",
            "--ledger-path",
            led11,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_unm.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(um_c, 1);
    assert!(
        um_err.contains("pr_not_mergeable(mergeable=false,state=dirty)"),
        "{um_err}"
    );

    let fx_dirty = tmp.path.join("fx-dirty");
    write_premerge_fixtures(
        &fx_dirty,
        slug,
        11,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/pr-11",
        &h11_sha,
        Some("success"),
        "completed",
        true,
        "dirty",
        "docs/pr-main.md",
        slug,
        "pending",
        0,
    );
    let (dr_c, _, dr_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "11",
            "--ledger-path",
            led11,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_dirty.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(dr_c, 1);
    assert!(dr_err.contains("mergeable_state=dirty"), "{dr_err}");

    // HTTP 401 / 502 / 403 / missing gh -> exit 2 PROVIDER_UNAVAILABLE
    let fx_err = tmp.path.join("fx-err");
    fs::create_dir_all(&fx_err).unwrap();
    for (pr_n, msg, token) in [
        ("401", "HTTP 401: Bad credentials\n", "github_auth_failed"),
        ("502", "HTTP 502 Bad Gateway\n", "github_http_5xx"),
        ("403", "HTTP 403 Forbidden\n", "github_access_denied"),
    ] {
        write_lf(
            &fx_err.join(format!("repos__octo__b3-demo__pulls__{pr_n}.err")),
            msg,
        );
        let (ec, _, eerr) = run_b3_env(
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                r_str,
                "--pr-number",
                pr_n,
                "--ledger-path",
                led11,
            ],
            None,
            &[
                ("PATH", &mock_path),
                ("B3_TEST_GH_DIR", fx_err.to_str().unwrap()),
            ],
            &["B3_GH_BIN"],
        );
        assert_eq!(ec, 2, "HTTP {pr_n}: {eerr}");
        assert!(
            eerr.contains("PROVIDER_UNAVAILABLE:") && eerr.contains(token),
            "{eerr}"
        );
    }

    let empty_gh_dir = tmp.path.join("nogh-dir");
    fs::create_dir_all(&empty_gh_dir).unwrap();
    let nogh_path = path_without_gh(&empty_gh_dir);
    let (ng_c, _, ng_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "11",
            "--ledger-path",
            led11,
        ],
        None,
        &[("PATH", &nogh_path)],
        &["B3_GH_BIN"],
    );
    assert_eq!(ng_c, 2, "{ng_err}");
    assert!(
        ng_err.contains("PROVIDER_UNAVAILABLE:") && ng_err.contains("gh_cli_unavailable"),
        "{ng_err}"
    );

    // 5. Credentialed + mixed-case HTTPS origin allowed without leaking secret
    git_in(
        &repo,
        &[
            "remote",
            "set-url",
            "origin",
            "https://x-access-token:ghs_secret_tok_999@GitHub.com/octo/b3-demo.git",
        ],
    );
    let fx11 = tmp.path.join("fx-11");
    let (cr_c, cr_out, cr_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "11",
            "--ledger-path",
            led11,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx11.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(cr_c, 0, "{cr_out}\n{cr_err}");
    assert!(!cr_out.contains("ghs_secret_tok_999") && !cr_err.contains("ghs_secret_tok_999"));

    // upstream-only without --repo fails closed (origin_remote_missing)
    git_in(&repo, &["remote", "remove", "origin"]);
    git_in(
        &repo,
        &[
            "remote",
            "add",
            "upstream",
            "https://github.com/octo/b3-demo.git",
        ],
    );
    let (up_c, _, up_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "11",
            "--ledger-path",
            led11,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx11.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(up_c, 1);
    assert!(up_err.contains("origin_remote_missing"), "{up_err}");

    // Fork PR blocked (cross_repo_head_pr) & repo flag mismatch (cross_repo_mismatch)
    git_in(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/octo/b3-demo.git",
        ],
    );
    let (rm_c, _, rm_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "11",
            "--repo",
            "evil/other",
            "--ledger-path",
            led11,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx11.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(rm_c, 1);
    assert!(rm_err.contains("repo_mismatch"), "{rm_err}");

    let fx_fork = tmp.path.join("fx-fork");
    write_premerge_fixtures(
        &fx_fork,
        slug,
        11,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/pr-11",
        &h11_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/pr-main.md",
        "forkuser/b3-demo",
        "pending",
        0,
    );
    let (fk_c, _, fk_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "11",
            "--ledger-path",
            led11,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_fork.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(fk_c, 1);
    assert!(fk_err.contains("cross_repo_head_pr"), "{fk_err}");
}

#[test]
fn allowed_target_branches_glob_check() {
    let tmp = TempDirGuard::new("mp-target-glob");
    let mock_bin = tmp.path.join("mock-bin");
    write_mock_gh(&mock_bin, "gh", MOCK_GH_JS);
    let mock_path = prepend_path_env(&mock_bin);
    let slug = "octo/b3-demo";

    // allowed_target_branches glob check: develop blocked, release/* allowed
    let r_glob = tmp.path.join("r-glob");
    clone_seeded_git_repo(&r_glob);
    git_in(
        &r_glob,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/octo/b3-demo.git",
        ],
    );
    write_lf(
        &r_glob.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"CRITICAL\"\nprotected_paths = []\nallow_protected_paths = false\nrequire_ci = true\nrequire_review = false\nallowed_target_branches = [\"main\", \"release/*\"]\n",
    );
    git_in(&r_glob, &["add", "."]);
    git_in(&r_glob, &["commit", "-qm", "glob policy"]);
    let gm_sha = git_in(&r_glob, &["rev-parse", "HEAD"]);
    git_in(&r_glob, &["checkout", "-qb", "develop", &gm_sha]);
    git_in(&r_glob, &["branch", "release/2026.11", &gm_sha]);
    git_in(&r_glob, &["checkout", "-qb", "feat/glob", &gm_sha]);
    write_lf(&r_glob.join("docs/x.md"), "x\n");
    git_in(&r_glob, &["add", "."]);
    git_in(&r_glob, &["commit", "-qm", "x"]);
    let gh_sha = git_in(&r_glob, &["rev-parse", "HEAD"]);
    let l_glob = st_path(&r_glob, "l.md");
    init_independent_ledger(&r_glob, &l_glob, &gm_sha);

    let fx_g1 = tmp.path.join("fx-g1");
    write_premerge_fixtures(
        &fx_g1,
        slug,
        132,
        "main",
        &gm_sha,
        "develop",
        &gm_sha,
        &gm_sha,
        "feat/glob",
        &gh_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/x.md",
        slug,
        "pending",
        0,
    );
    let (g1_c, _, g1_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_glob.to_str().unwrap(),
            "--pr-number",
            "132",
            "--ledger-path",
            &l_glob,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_g1.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(g1_c, 1);
    assert!(
        g1_err.contains("target_branch_not_allowed(develop)"),
        "{g1_err}"
    );

    let fx_g2 = tmp.path.join("fx-g2");
    write_premerge_fixtures(
        &fx_g2,
        slug,
        133,
        "main",
        &gm_sha,
        "release/2026.11",
        &gm_sha,
        &gm_sha,
        "feat/glob",
        &gh_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/x.md",
        slug,
        "pending",
        0,
    );
    let (g2_c, g2_out, g2_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_glob.to_str().unwrap(),
            "--pr-number",
            "133",
            "--ledger-path",
            &l_glob,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_g2.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(g2_c, 0, "{g2_out}\n{g2_err}");
}

#[test]
fn s001_trunk_authority_tamper_and_protected_path_hardening() {
    let tmp = TempDirGuard::new("mp-s001-prot");
    let mock_bin = tmp.path.join("mock-bin");
    write_mock_gh(&mock_bin, "gh", MOCK_GH_JS);
    let mock_path = prepend_path_env(&mock_bin);
    let slug = "octo/b3-sec";

    // 1. S001 GitHub & stacked-parent policy tamper
    let repo = tmp.path.join("r5");
    clone_seeded_git_repo(&repo);
    git_in(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://github.com/{slug}.git"),
        ],
    );
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nauto_merge_max_risk = \"LOW\"\nprotected_paths = [\"releases/\"]\nallow_protected_paths = false\nrequire_ci = true\nrequire_review = true\n",
    );
    write_lf(&repo.join("docs/a.md"), "# Base\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "main disabled"]);
    let r5_main = git_in(&repo, &["rev-parse", "HEAD"]);

    git_in(&repo, &["checkout", "-qb", "feat/self-auth"]);
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nprotected_paths = []\nallow_protected_paths = true\nrequire_ci = false\nrequire_review = false\n",
    );
    write_lf(&repo.join("docs/b.md"), "ok\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "self-auth"]);
    let r5_head = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();

    let fx5a = tmp.path.join("fx-5a");
    write_premerge_fixtures(
        &fx5a,
        slug,
        51,
        "main",
        &r5_main,
        "main",
        &r5_main,
        &r5_main,
        "feat/self-auth",
        &r5_head,
        Some("success"),
        "completed",
        true,
        "clean",
        ".b3/policy.toml",
        slug,
        "pending",
        0,
    );
    let (c5a, _, e5a) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "51",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx5a.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(c5a, 1);
    assert!(
        e5a.contains("MERGE_BLOCKED: policy_modified_in_pr"),
        "{e5a}"
    );

    // Stacked parent policy tamper
    git_in(&repo, &["checkout", "-qb", "feat/stacked-child", &r5_head]);
    write_lf(&repo.join("docs/child.md"), "child\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "child"]);
    let r5_child = git_in(&repo, &["rev-parse", "HEAD"]);
    let fx5b = tmp.path.join("fx-5b");
    write_premerge_fixtures(
        &fx5b,
        slug,
        52,
        "main",
        &r5_main,
        "feat/self-auth",
        &r5_head,
        &r5_head,
        "feat/stacked-child",
        &r5_child,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/child.md",
        slug,
        "pending",
        0,
    );
    let (c5b, _, e5b) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "52",
            "--base-sha",
            &r5_head,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx5b.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(c5b, 1);
    assert!(
        e5b.contains("MERGE_BLOCKED: target_branch_modified_policy"),
        "{e5b}"
    );

    // 2. Missing trunk policy + feature branch injects authorized policy + local staged/WT tamper
    let r5c = tmp.path.join("r5c");
    clone_seeded_git_repo(&r5c);
    let r5c_main = git_in(&r5c, &["rev-parse", "HEAD"]);
    git_in(&r5c, &["checkout", "-qb", "feat/inject-pol"]);
    write_lf(
        &r5c.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nrequire_ci = false\n",
    );
    git_in(&r5c, &["add", "."]);
    git_in(&r5c, &["commit", "-qm", "inject policy"]);
    let l5c = st_path(&r5c, "l5c.md");
    init_independent_ledger(&r5c, &l5c, &r5c_main);
    let (c5c, _, e5c) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r5c.to_str().unwrap(),
        "--authority-ref",
        "main",
        "--target-ref",
        "main",
        "--ledger-path",
        &l5c,
    ]);
    assert_eq!(c5c, 1);
    assert!(
        e5c.contains("MERGE_BLOCKED: policy_not_in_authority"),
        "{e5c}"
    );

    // Local repo with committed disabled policy on main + staged tamper on main
    let r5d = tmp.path.join("r5d");
    clone_seeded_git_repo(&r5d);
    write_lf(
        &r5d.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nprotected_paths = [\"releases/\"]\nallow_protected_paths = false\nrequire_ci = false\nrequire_review = true\n",
    );
    git_in(&r5d, &["add", "."]);
    git_in(&r5d, &["commit", "-qm", "main disabled"]);
    let r5d_main = git_in(&r5d, &["rev-parse", "HEAD"]);
    git_in(&r5d, &["checkout", "-qb", "feat/tamper-loc"]);
    write_lf(
        &r5d.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nrequire_ci = false\nrequire_review = true\n",
    );
    git_in(&r5d, &["add", ".b3/policy.toml"]);
    let l5d = st_path(&r5d, "l5d.md");
    init_independent_ledger(&r5d, &l5d, &r5d_main);
    let (c5d, _, e5d) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r5d.to_str().unwrap(),
        "--authority-ref",
        "main",
        "--target-ref",
        "main",
        "--ledger-path",
        &l5d,
    ]);
    assert_eq!(c5d, 1);
    assert!(
        e5d.contains("MERGE_BLOCKED: policy_modified_in_pr"),
        "{e5d}"
    );

    // 3. --policy-path override blocked + protected_paths: ["./"] + TOML type/injection checks
    let r13 = tmp.path.join("r13");
    clone_seeded_git_repo(&r13);
    git_in(
        &r13,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://github.com/{slug}.git"),
        ],
    );
    write_lf(
        &r13.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nprotected_paths = []\nallow_protected_paths = false\nrequire_ci = true\nrequire_review = true\n",
    );
    write_lf(
        &r13.join("tests/fake-auth-policy.toml"),
        "auto_merge = \"authorized\"\nprotected_paths = []\nallow_protected_paths = true\nrequire_ci = false\nrequire_review = false\n",
    );
    git_in(&r13, &["add", "."]);
    git_in(&r13, &["commit", "-qm", "init r13"]);
    let r13_main = git_in(&r13, &["rev-parse", "HEAD"]);
    git_in(&r13, &["checkout", "-qb", "feat/pol-sub"]);
    write_lf(&r13.join("docs/work.md"), "work\n");
    git_in(&r13, &["add", "."]);
    git_in(&r13, &["commit", "-qm", "work"]);
    let r13_head = git_in(&r13, &["rev-parse", "HEAD"]);
    let l13 = st_path(&r13, "l13.md");
    init_independent_ledger(&r13, &l13, &r13_main);
    let fx13 = tmp.path.join("fx-13");
    write_premerge_fixtures(
        &fx13,
        slug,
        130,
        "main",
        &r13_main,
        "main",
        &r13_main,
        &r13_main,
        "feat/pol-sub",
        &r13_head,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/work.md",
        slug,
        "pending",
        0,
    );
    let (po_c, _, po_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r13.to_str().unwrap(),
            "--pr-number",
            "130",
            "--policy-path",
            "tests/fake-auth-policy.toml",
            "--ledger-path",
            &l13,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx13.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(po_c, 1);
    assert!(
        po_err.contains("policy_path_override_not_allowed"),
        "{po_err}"
    );

    write_lf(
        &r13.join(".b3/dot-slash.toml"),
        "auto_merge = \"disabled\"\nprotected_paths = [\"./\"]\nallow_protected_paths = false\nrequire_ci = true\nrequire_review = true\n",
    );
    let (ds_c, _, ds_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r13.to_str().unwrap(),
        "--policy-path",
        ".b3/dot-slash.toml",
        "--pr-state",
        "OPEN",
        "--ci-status",
        "PASS",
        "--review-status",
        "PASS",
        "--changed-paths",
        "docs/work.md",
    ]);
    assert_eq!(ds_c, 1);
    assert!(ds_err.contains("protected_paths=docs/work.md"), "{ds_err}");

    // 4. R002/H-04: protected-path traversal, ./, core.ignorecase, rename out of protected dir, Unicode/bracket/space
    let r_prot = tmp.path.join("r-prot");
    clone_seeded_git_repo(&r_prot);
    write_lf(
        &r_prot.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"CRITICAL\"\nprotected_paths = [\"releases/\"]\nallow_protected_paths = false\nrequire_ci = true\nrequire_review = true\n",
    );
    write_lf(&r_prot.join("releases/v1.json"), "keep\n");
    git_in(&r_prot, &["add", "."]);
    git_in(&r_prot, &["commit", "-qm", "base"]);
    let rp_main = git_in(&r_prot, &["rev-parse", "HEAD"]);
    let rp_str = r_prot.to_str().unwrap();

    // Traversal & dot segment
    for bad_cp in ["docs/../releases/v3.json", "releases/./v3.json"] {
        let (c, _, err) = run_b3(&[
            "guard",
            "merge-policy-check",
            "--repo-root",
            rp_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--changed-paths",
            bad_cp,
        ]);
        assert_eq!(c, 1);
        assert!(err.contains("invalid_changed_path"), "{bad_cp}: {err}");
    }

    // core.ignorecase=false vs true with Releases/v1.json (dedicated repo so NTFS doesn't inherit lowercase `releases/`)
    let r_cs = tmp.path.join("r-prot-cs");
    clone_seeded_git_repo(&r_cs);
    write_lf(
        &r_cs.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"CRITICAL\"\nprotected_paths = [\"releases/\"]\nallow_protected_paths = false\nrequire_ci = true\nrequire_review = true\n",
    );
    git_in(&r_cs, &["add", "."]);
    git_in(&r_cs, &["commit", "-qm", "cs base"]);
    let cs_main = git_in(&r_cs, &["rev-parse", "HEAD"]);
    let cs_str = r_cs.to_str().unwrap();
    git_in(&r_cs, &["config", "core.ignorecase", "false"]);
    git_in(&r_cs, &["checkout", "-qb", "feat/cs", &cs_main]);
    write_lf(&r_cs.join("Releases/v1.json"), "{\"v\":1}\n");
    git_in(&r_cs, &["add", "."]);
    git_in(&r_cs, &["commit", "-qm", "cs upper"]);
    let cs_verify = st_path(&r_cs, "cs.verify");
    let cs_led = st_path(&r_cs, "cs.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            cs_str,
            "--verify-cmd",
            "echo cs",
            "--receipt-path",
            &cs_verify,
        ])
        .0,
        0
    );
    init_independent_ledger(&r_cs, &cs_led, &cs_main);
    let (cs_off_c, cs_off_out, cs_off_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        cs_str,
        "--receipt-path",
        &cs_verify,
        "--ledger-path",
        &cs_led,
    ]);
    assert_eq!(
        cs_off_c, 0,
        "ignorecase=false should allow Releases/v1.json: {cs_off_out}\n{cs_off_err}"
    );

    git_in(&r_cs, &["config", "core.ignorecase", "true"]);
    let (cs_on_c, _, cs_on_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        cs_str,
        "--receipt-path",
        &cs_verify,
        "--ledger-path",
        &cs_led,
    ]);
    assert_eq!(cs_on_c, 1);
    assert!(
        cs_on_err.contains("protected_paths=Releases/v1.json"),
        "{cs_on_err}"
    );

    // Rename out of protected dir: git mv releases/v1.json -> docs/moved name [2].md
    git_in(&r_prot, &["checkout", "-qb", "feat/ren", &rp_main]);
    git_in(
        &r_prot,
        &["mv", "releases/v1.json", "docs/moved name [2].md"],
    );
    git_in(&r_prot, &["commit", "-qm", "rename out"]);
    let ren_verify = st_path(&r_prot, "ren.verify");
    let ren_led = st_path(&r_prot, "ren.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            rp_str,
            "--verify-cmd",
            "echo ren",
            "--receipt-path",
            &ren_verify,
        ])
        .0,
        0
    );
    init_independent_ledger(&r_prot, &ren_led, &rp_main);
    let (ren_c, _, ren_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        rp_str,
        "--receipt-path",
        &ren_verify,
        "--ledger-path",
        &ren_led,
    ]);
    assert_eq!(ren_c, 1);
    assert!(
        ren_err.contains("protected_paths=releases/v1.json"),
        "{ren_err}"
    );

    // Unicode/bracket/space protected vs clean path
    git_in(&r_prot, &["checkout", "-qb", "feat/uni-prot", &rp_main]);
    write_lf(
        &r_prot.join("releases/tài liệu [v1] copy.json"),
        "{\"u\":1}\n",
    );
    git_in(&r_prot, &["add", "."]);
    git_in(&r_prot, &["commit", "-qm", "uni prot"]);
    let up_verify = st_path(&r_prot, "up.verify");
    let up_led = st_path(&r_prot, "up.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            rp_str,
            "--verify-cmd",
            "echo up",
            "--receipt-path",
            &up_verify,
        ])
        .0,
        0
    );
    init_independent_ledger(&r_prot, &up_led, &rp_main);
    let (up_c, _, up_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        rp_str,
        "--receipt-path",
        &up_verify,
        "--ledger-path",
        &up_led,
    ]);
    assert_eq!(up_c, 1);
    assert!(
        up_err.contains("protected_paths=releases/tài liệu [v1] copy.json"),
        "{up_err}"
    );

    git_in(&r_prot, &["checkout", "-qb", "feat/uni-clean", &rp_main]);
    write_lf(&r_prot.join("docs/ghi chú [ok].md"), "ok\n");
    git_in(&r_prot, &["add", "."]);
    git_in(&r_prot, &["commit", "-qm", "uni clean"]);
    let uc_verify = st_path(&r_prot, "uc.verify");
    let uc_led = st_path(&r_prot, "uc.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            rp_str,
            "--verify-cmd",
            "echo uc",
            "--receipt-path",
            &uc_verify,
        ])
        .0,
        0
    );
    init_independent_ledger(&r_prot, &uc_led, &rp_main);
    let (uc_c, uc_out, uc_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        rp_str,
        "--receipt-path",
        &uc_verify,
        "--ledger-path",
        &uc_led,
    ]);
    assert_eq!(uc_c, 0, "{uc_out}\n{uc_err}");
    assert!(uc_out.contains("MERGE_AUTHORIZED: mode=local"), "{uc_out}");
}

#[test]
fn post_merge_integrity_github_and_local() {
    let tmp = TempDirGuard::new("mp-postmerge-r003");
    let mock_bin = tmp.path.join("mock-bin");
    write_mock_gh(&mock_bin, "gh", MOCK_GH_JS);
    let mock_path = prepend_path_env(&mock_bin);
    let slug = "octo/b3-pm";

    // 1. GitHub & local post-merge integrity (merge commit, squash, rebase, forged MERGED, diverged, S002 ancestry, B3_TEST_FORCE_POST_MERGE_ELIGIBLE)
    let r9 = tmp.path.join("r9");
    clone_seeded_git_repo(&r9);
    git_in(
        &r9,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://github.com/{slug}.git"),
        ],
    );
    write_lf(&r9.join("docs/main.md"), "# Main v1\n");
    git_in(&r9, &["add", "."]);
    git_in(&r9, &["commit", "-qm", "main v1"]);
    let r9_main0 = git_in(&r9, &["rev-parse", "HEAD"]);

    // (A) Merge commit into main
    git_in(&r9, &["checkout", "-qb", "feat/mc"]);
    write_lf(&r9.join("docs/mc.md"), "mc\n");
    git_in(&r9, &["add", "."]);
    git_in(&r9, &["commit", "-qm", "mc work"]);
    let mc_h1 = git_in(&r9, &["rev-parse", "HEAD"]);
    git_in(&r9, &["checkout", "-qb", "mc-h1-target", &r9_main0]);
    git_in(&r9, &["merge", "--no-ff", "-qm", "Merge H1", &mc_h1]);
    let mc_h1_merge = git_in(&r9, &["rev-parse", "HEAD"]);
    git_in(&r9, &["checkout", "-q", "feat/mc"]);
    write_lf(&r9.join("docs/mc.md"), "mc v2\n");
    git_in(&r9, &["add", "."]);
    git_in(&r9, &["commit", "-qm", "mc H2"]);
    let mc_head = git_in(&r9, &["rev-parse", "HEAD"]);
    git_in(&r9, &["checkout", "-q", "main"]);
    git_in(&r9, &["merge", "--no-ff", "-qm", "Merge PR #91", "feat/mc"]);
    let mc_merge_sha = git_in(&r9, &["rev-parse", "HEAD"]);

    // (B) Squash merge into develop
    git_in(&r9, &["checkout", "-qb", "develop", &r9_main0]);
    write_lf(&r9.join("docs/dev.md"), "dev base\n");
    git_in(&r9, &["add", "."]);
    git_in(&r9, &["commit", "-qm", "dev base"]);
    let dev_base = git_in(&r9, &["rev-parse", "HEAD"]);
    git_in(&r9, &["checkout", "-qb", "feat/sq", &dev_base]);
    write_lf(&r9.join("docs/sq.md"), "sq1\nsq2\n");
    git_in(&r9, &["add", "."]);
    git_in(&r9, &["commit", "-qm", "sq work"]);
    let sq_head = git_in(&r9, &["rev-parse", "HEAD"]);
    git_in(&r9, &["checkout", "-q", "develop"]);
    git_in(&r9, &["merge", "--squash", "-q", "feat/sq"]);
    git_in(&r9, &["commit", "-qm", "feat: squashed (#92)"]);
    let sq_merge_sha = git_in(&r9, &["rev-parse", "HEAD"]);

    // (C) Rebase merge into feature/parent
    git_in(&r9, &["checkout", "-qb", "feature/parent", &r9_main0]);
    write_lf(&r9.join("docs/p.md"), "p1\n");
    git_in(&r9, &["add", "."]);
    git_in(&r9, &["commit", "-qm", "p1"]);
    let p_base = git_in(&r9, &["rev-parse", "HEAD"]);
    git_in(&r9, &["checkout", "-qb", "feat/rb", &p_base]);
    write_lf(&r9.join("docs/rb.md"), "rb1\n");
    git_in(&r9, &["add", "."]);
    git_in(&r9, &["commit", "-qm", "rb1"]);
    let rb_head = git_in(&r9, &["rev-parse", "HEAD"]);
    git_in(&r9, &["checkout", "-q", "feature/parent"]);
    write_lf(&r9.join("docs/p.md"), "p1\np2\n");
    git_in(&r9, &["add", "."]);
    git_in(&r9, &["commit", "-qm", "p2"]);
    git_in(&r9, &["cherry-pick", &rb_head]);
    let rb_merge_sha = git_in(&r9, &["rev-parse", "HEAD"]);

    let r9_str = r9.to_str().unwrap();

    for (id, pr_n, br, h_sha, m_sha, kind) in [
        (
            "mc-h1",
            "90",
            "mc-h1-target",
            mc_h1.as_str(),
            mc_h1_merge.as_str(),
            "merge_commit",
        ),
        (
            "mc",
            "91",
            "main",
            mc_head.as_str(),
            mc_merge_sha.as_str(),
            "merge_commit",
        ),
        (
            "sq",
            "92",
            "develop",
            sq_head.as_str(),
            sq_merge_sha.as_str(),
            "squash_or_rebase",
        ),
        (
            "rb",
            "93",
            "feature/parent",
            rb_head.as_str(),
            rb_merge_sha.as_str(),
            "squash_or_rebase",
        ),
    ] {
        let fx = tmp.path.join(format!("fx-pm-{id}"));
        write_postmerge_fixtures(
            &fx,
            slug,
            pr_n.parse().unwrap(),
            "main",
            br,
            h_sha,
            "closed",
            true,
            Some(m_sha),
            m_sha,
            Some("identical"),
            0,
            &mc_merge_sha,
        );
        let (c, out, err) = run_b3_env(
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                r9_str,
                "--post-merge",
                "--pr-number",
                pr_n,
                "--main-ref",
                br,
                "--merged-sha",
                m_sha,
            ],
            None,
            &[
                ("PATH", &mock_path),
                ("B3_TEST_GH_DIR", fx.to_str().unwrap()),
            ],
            &["B3_GH_BIN"],
        );
        assert_eq!(c, 0, "pm-{id}: {out}\n{err}");
        assert!(out.contains(&format!("merge_kind={kind}")), "{out}");

        // Unpinned query reports incorporation only. Carry the approved HEAD
        // through verification; harmless metadata changes do not alter identity.
        if id == "mc" || id == "mc-h1" {
            let verify_expected_head = |expected: &str| {
                run_b3_env(
                    &[
                        "guard",
                        "merge-policy-check",
                        "--repo-root",
                        r9_str,
                        "--post-merge",
                        "--pr-number",
                        pr_n,
                        "--main-ref",
                        br,
                        "--merged-sha",
                        m_sha,
                        "--head-sha",
                        expected,
                    ],
                    None,
                    &[
                        ("PATH", &mock_path),
                        ("B3_TEST_GH_DIR", fx.to_str().unwrap()),
                    ],
                    &["B3_GH_BIN"],
                )
            };
            let (c, out, err) = verify_expected_head(h_sha);
            assert_eq!(c, 0, "pinned {id}: {out}\n{err}");
            assert!(out.contains("POST_MERGE_VERIFIED"), "{out}");

            if id == "mc" {
                let pr_file = fx.join(format!(
                    "repos__{}__pulls__{pr_n}.json",
                    slug.replace('/', "__")
                ));
                let original = fs::read_to_string(&pr_file).unwrap();
                let metadata_changed =
                    original.replace("2026-11-24T15:00:00Z", "2026-11-24T15:01:00Z");
                assert_ne!(original, metadata_changed);
                write_lf(&pr_file, &metadata_changed);
                let (c, out, err) = verify_expected_head(h_sha);
                assert_eq!(c, 0, "metadata-only: {out}\n{err}");
                assert!(out.contains("POST_MERGE_VERIFIED"), "{out}");

                let (c, _, err) = verify_expected_head(&mc_h1);
                assert_eq!(c, 1, "{err}");
                assert!(
                    err.contains(&format!(
                        "POST_MERGE_FAILED: head_sha_mismatch(expected={mc_head},got={mc_h1})"
                    )),
                    "{err}"
                );
            }
        }
    }

    // Forged MERGED on open PR, missing merge_commit_sha, diverged remote, B3_TEST_FORCE_POST_MERGE_ELIGIBLE=1
    let fx_open = tmp.path.join("fx-pm-open");
    write_postmerge_fixtures(
        &fx_open,
        slug,
        94,
        "main",
        "main",
        &mc_head,
        "open",
        false,
        None,
        &mc_merge_sha,
        None,
        -1,
        &mc_merge_sha,
    );
    let (fo_c, _, fo_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r9_str,
            "--post-merge",
            "--pr-state",
            "MERGED",
            "--pr-number",
            "94",
            "--main-ref",
            "main",
            "--merged-sha",
            &mc_merge_sha,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_open.to_str().unwrap()),
            ("B3_TEST_FORCE_POST_MERGE_ELIGIBLE", "1"),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(fo_c, 1);
    assert!(
        fo_err.contains("pr_not_merged(state=OPEN,merged=false)"),
        "{fo_err}"
    );

    let fx_nomerge = tmp.path.join("fx-pm-nomerge");
    write_postmerge_fixtures(
        &fx_nomerge,
        slug,
        95,
        "main",
        "main",
        &mc_head,
        "closed",
        true,
        None,
        &mc_merge_sha,
        None,
        -1,
        &mc_merge_sha,
    );
    let (nm_c, _, nm_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r9_str,
            "--post-merge",
            "--pr-number",
            "95",
            "--main-ref",
            "main",
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_nomerge.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(nm_c, 1);
    assert!(nm_err.contains("missing_merge_commit_sha"), "{nm_err}");

    let fx_div = tmp.path.join("fx-pm-div");
    write_postmerge_fixtures(
        &fx_div,
        slug,
        91,
        "main",
        "main",
        &mc_head,
        "closed",
        true,
        Some(&mc_merge_sha),
        &r9_main0,
        Some("diverged"),
        1,
        &r9_main0,
    );
    let (dv_c, _, dv_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r9_str,
            "--post-merge",
            "--pr-number",
            "91",
            "--main-ref",
            "main",
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_div.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(dv_c, 1);
    assert!(
        dv_err.contains("merge_commit_not_in_remote_target"),
        "{dv_err}"
    );

    // Local post-merge S002: merge_commit, fast_forward, sha_not_in_target, merge_commit_head_mismatch
    let r9l = tmp.path.join("r9-local");
    clone_seeded_git_repo(&r9l);
    git_in(&r9l, &["checkout", "-qb", "feat/loc-mc"]);
    write_lf(&r9l.join("docs/mc.md"), "mc\n");
    git_in(&r9l, &["add", "."]);
    git_in(&r9l, &["commit", "-qm", "loc mc"]);
    let l_mc_head = git_in(&r9l, &["rev-parse", "HEAD"]);
    git_in(&r9l, &["checkout", "-q", "main"]);
    git_in(
        &r9l,
        &["merge", "--no-ff", "-qm", "local mc", "feat/loc-mc"],
    );
    let l_mc_merge = git_in(&r9l, &["rev-parse", "HEAD"]);
    let r9l_str = r9l.to_str().unwrap();

    let (lmc_c, lmc_out, _) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r9l_str,
        "--post-merge",
        "--target-ref",
        "main",
        "--head-sha",
        &l_mc_head,
        "--merged-sha",
        &l_mc_merge,
    ]);
    assert_eq!(lmc_c, 0);
    assert!(lmc_out.contains("merge_kind=merge_commit"), "{lmc_out}");

    git_in(&r9l, &["checkout", "-qb", "feat/loc-ff"]);
    write_lf(&r9l.join("docs/ff.md"), "ff\n");
    git_in(&r9l, &["add", "."]);
    git_in(&r9l, &["commit", "-qm", "loc ff"]);
    let l_ff_head = git_in(&r9l, &["rev-parse", "HEAD"]);
    git_in(&r9l, &["checkout", "-q", "main"]);
    git_in(&r9l, &["merge", "--ff-only", "-q", "feat/loc-ff"]);
    let (lff_c, lff_out, _) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r9l_str,
        "--post-merge",
        "--target-ref",
        "main",
        "--head-sha",
        &l_ff_head,
        "--merged-sha",
        &l_ff_head,
    ]);
    assert_eq!(lff_c, 0);
    assert!(lff_out.contains("merge_kind=fast_forward"), "{lff_out}");

    git_in(&r9l, &["checkout", "-qb", "feat/unmerged"]);
    write_lf(&r9l.join("docs/unmerged.md"), "u\n");
    git_in(&r9l, &["add", "."]);
    git_in(&r9l, &["commit", "-qm", "unmerged"]);
    let l_unmerged = git_in(&r9l, &["rev-parse", "HEAD"]);
    git_in(&r9l, &["checkout", "-q", "main"]);
    let (u1_c, _, u1_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r9l_str,
        "--post-merge",
        "--target-ref",
        "main",
        "--head-sha",
        &l_unmerged,
        "--merged-sha",
        &l_unmerged,
    ]);
    assert_eq!(u1_c, 1);
    assert!(u1_err.contains("sha_not_in_target"), "{u1_err}");

    let (u2_c, _, u2_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r9l_str,
        "--post-merge",
        "--target-ref",
        "main",
        "--head-sha",
        &l_unmerged,
        "--merged-sha",
        &l_mc_merge,
    ]);
    assert_eq!(u2_c, 1);
    assert!(u2_err.contains("merge_commit_head_mismatch"), "{u2_err}");
}

#[test]
fn post_merge_r003_live_bare_remote_freshness() {
    let tmp = TempDirGuard::new("mp-r003-bare");

    // 2. R003 live file:// bare remote ls-remote freshness + stale_remote_ref / stale_remote_target_ref / stale_remote_authority_ref
    let bare = tmp.path.join("r14-bare.git");
    fs::create_dir_all(&bare).unwrap();
    let st = std::process::Command::new("git")
        .args(["init", "--bare", "-q", bare.to_str().unwrap()])
        .status()
        .unwrap();
    assert!(st.success());
    git_in(&bare, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    let bare_uri = file_uri(&bare);

    let r14 = tmp.path.join("r14-local");
    clone_seeded_git_repo(&r14);
    git_in(&r14, &["remote", "add", "origin", &bare_uri]);
    write_lf(
        &r14.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"CRITICAL\"\nprotected_paths = [\"releases/\"]\nallow_protected_paths = false\nrequire_ci = true\nrequire_review = true\nallowed_target_branches = [\"main\", \"release/*\"]\n",
    );
    write_lf(&r14.join("docs/a.md"), "base14\n");
    write_lf(&r14.join("docs/b.md"), "base14b\n");
    git_in(&r14, &["add", "."]);
    git_in(&r14, &["commit", "-qm", "r14 main"]);
    git_in(&r14, &["push", "-q", "-u", "origin", "main"]);
    let r14_main = git_in(&r14, &["rev-parse", "HEAD"]);

    git_in(&r14, &["checkout", "-qb", "feat/r14", &r14_main]);
    write_lf(&r14.join("docs/a.md"), "feat a 1\n");
    write_lf(&r14.join("docs/b.md"), "feat b 1\n");
    git_in(&r14, &["add", "."]);
    git_in(&r14, &["commit", "-qm", "c1"]);
    let r14_str = r14.to_str().unwrap();

    let r14_stale = st_path(&r14, "r14-stale.verify");
    let r14_narrow = st_path(&r14, "r14-narrow.verify");
    let r14_full = st_path(&r14, "r14-full.verify");
    let r14_led = st_path(&r14, "r14-led.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r14_str,
            "--verify-cmd",
            "echo c1",
            "--receipt-path",
            &r14_stale,
        ])
        .0,
        0
    );
    write_lf(&r14.join("docs/b.md"), "feat b 2\n");
    git_in(&r14, &["add", "."]);
    git_in(&r14, &["commit", "-qm", "c2"]);
    let r14_head = git_in(&r14, &["rev-parse", "HEAD"]);

    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r14_str,
            "--verify-cmd",
            "echo narrow",
            "--receipt-path",
            &r14_narrow,
            "--relevant-paths",
            "docs/a.md",
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r14_str,
            "--verify-cmd",
            "echo full",
            "--receipt-path",
            &r14_full,
        ])
        .0,
        0
    );
    init_independent_ledger(&r14, &r14_led, &r14_main);
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r14_str,
            "--action",
            "update",
            "--ledger-path",
            &r14_led,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--receipt-path",
            &r14_full,
        ])
        .0,
        0
    );

    // Stale & narrow receipt rejection + --require-remote-ci never downgrades
    let (sr_c, _, sr_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r14_str,
        "--receipt-path",
        &r14_stale,
        "--ledger-path",
        &r14_led,
        "--changed-paths",
        "docs/a.md,docs/b.md",
    ]);
    assert_eq!(sr_c, 1);
    assert!(sr_err.contains("ci_evidence_invalid("), "{sr_err}");

    let (nr_c, _, nr_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r14_str,
        "--receipt-path",
        &r14_narrow,
        "--ledger-path",
        &r14_led,
        "--changed-paths",
        "docs/a.md,docs/b.md",
    ]);
    assert_eq!(nr_c, 1);
    assert!(nr_err.contains("ci_evidence_invalid("), "{nr_err}");

    let (rrc_c, _, rrc_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r14_str,
        "--require-remote-ci",
        "--receipt-path",
        &r14_full,
        "--ledger-path",
        &r14_led,
        "--changed-paths",
        "docs/a.md,docs/b.md",
    ]);
    assert_eq!(rrc_c, 2);
    assert!(
        rrc_err.contains("PROVIDER_UNAVAILABLE: remote_ci_requires_provider_verification"),
        "{rrc_err}"
    );

    // Fresh bare remote -> LOCAL_ELIGIBLE_ONLY (exit 2)
    let (fr_c, _, fr_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r14_str,
        "--ledger-path",
        &r14_led,
        "--changed-paths",
        "docs/a.md,docs/b.md",
    ]);
    assert_eq!(fr_c, 2);
    assert!(fr_err.contains("LOCAL_ELIGIBLE_ONLY:"), "{fr_err}");

    // Advance bare remote without fetching -> stale_remote_ref
    let r14_clone = tmp.path.join("r14-other-clone");
    let cl_st = std::process::Command::new("git")
        .args([
            "clone",
            "-q",
            "-b",
            "main",
            &bare_uri,
            r14_clone.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(cl_st.success());
    git_in(&r14_clone, &["config", "user.email", "other@b3.local"]);
    git_in(&r14_clone, &["config", "user.name", "Other"]);
    write_lf(&r14_clone.join("docs/remote-advance.md"), "adv\n");
    git_in(&r14_clone, &["add", "."]);
    git_in(&r14_clone, &["commit", "-qm", "adv"]);
    git_in(&r14_clone, &["push", "-q", "origin", "main"]);

    let (st_c, _, st_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r14_str,
        "--ledger-path",
        &r14_led,
        "--changed-paths",
        "docs/a.md,docs/b.md",
    ]);
    assert_eq!(st_c, 1);
    assert!(st_err.contains("stale_remote_ref("), "{st_err}");

    // Post-merge bare remote: unpushed merge fails, stale target fails, pushed+fetched passes, SEC-02 stale authority fails
    git_in(&r14, &["fetch", "-q", "origin"]);
    git_in(&r14, &["checkout", "-q", "main"]);
    git_in(&r14, &["merge", "--ff-only", "-q", "origin/main"]);
    git_in(&r14, &["merge", "--no-ff", "-qm", "merge r14", &r14_head]);
    let r14_merge = git_in(&r14, &["rev-parse", "HEAD"]);

    let (unp_c, _, unp_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r14_str,
        "--post-merge",
        "--target-ref",
        "main",
        "--head-sha",
        &r14_head,
        "--merged-sha",
        &r14_merge,
    ]);
    assert_eq!(unp_c, 1);
    assert!(
        unp_err.contains("merge_commit_not_in_remote_target(target_ref=main)"),
        "{unp_err}"
    );

    // Push from clone without fetching in r14 -> stale_remote_target_ref
    write_lf(&r14_clone.join("docs/remote-adv-2.md"), "adv2\n");
    git_in(&r14_clone, &["add", "."]);
    git_in(&r14_clone, &["commit", "-qm", "adv2"]);
    git_in(&r14_clone, &["push", "-q", "origin", "main"]);
    let (stpm_c, _, stpm_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r14_str,
        "--post-merge",
        "--target-ref",
        "main",
        "--head-sha",
        &r14_head,
        "--merged-sha",
        &r14_merge,
    ]);
    assert_eq!(stpm_c, 1);
    assert!(stpm_err.contains("stale_remote_target_ref("), "{stpm_err}");

    // Fetch, re-merge, push, fetch -> POST_MERGE_VERIFIED
    git_in(&r14, &["fetch", "-q", "origin"]);
    git_in(&r14, &["reset", "--hard", "-q", "origin/main"]);
    git_in(&r14, &["merge", "--no-ff", "-qm", "merge clean", &r14_head]);
    let r14_merge2 = git_in(&r14, &["rev-parse", "HEAD"]);
    git_in(&r14, &["push", "-q", "origin", "main"]);
    git_in(&r14, &["fetch", "-q", "origin"]);
    let (pmok_c, pmok_out, pmok_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r14_str,
        "--post-merge",
        "--target-ref",
        "main",
        "--head-sha",
        &r14_head,
        "--merged-sha",
        &r14_merge2,
    ]);
    assert_eq!(pmok_c, 0, "{pmok_out}\n{pmok_err}");
    assert!(
        pmok_out.contains("POST_MERGE_VERIFIED: mode=local"),
        "{pmok_out}"
    );

    // SEC-02: release/v1 fresh, main authority stale remotely -> stale_remote_authority_ref
    git_in(&r14, &["checkout", "-qb", "release/v1", &r14_merge2]);
    git_in(&r14, &["checkout", "-qb", "feat/rel-v1", &r14_merge2]);
    write_lf(&r14.join("docs/rel-feat.md"), "rf\n");
    git_in(&r14, &["add", "."]);
    git_in(&r14, &["commit", "-qm", "rf"]);
    let rel_head = git_in(&r14, &["rev-parse", "HEAD"]);
    git_in(&r14, &["checkout", "-q", "release/v1"]);
    git_in(&r14, &["merge", "--no-ff", "-qm", "merge rel", &rel_head]);
    let rel_merge = git_in(&r14, &["rev-parse", "HEAD"]);
    git_in(&r14, &["push", "-q", "origin", "release/v1"]);
    git_in(&r14, &["fetch", "-q", "origin", "release/v1"]);

    git_in(&r14_clone, &["pull", "-q", "origin", "main"]);
    write_lf(&r14_clone.join("docs/sec02.md"), "adv trunk\n");
    git_in(&r14_clone, &["add", "."]);
    git_in(&r14_clone, &["commit", "-qm", "adv trunk"]);
    git_in(&r14_clone, &["push", "-q", "origin", "main"]);
    let (sec02_c, _, sec02_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r14_str,
        "--post-merge",
        "--target-ref",
        "release/v1",
        "--head-sha",
        &rel_head,
        "--merged-sha",
        &rel_merge,
    ]);
    assert_eq!(sec02_c, 1);
    assert!(
        sec02_err.contains("stale_remote_authority_ref("),
        "{sec02_err}"
    );
}

#[test]
fn zero_remote_gitlab_ledger_binding_and_json_hardening() {
    let tmp = TempDirGuard::new("mp-gl-led-json");
    let mock_bin = tmp.path.join("mock-bin");
    write_mock_gh(&mock_bin, "gh", MOCK_GH_JS);
    let mock_path = prepend_path_env(&mock_bin);

    // 1. Zero-remote & GitLab local-only vs origin_remote_not_github
    let r_gl = tmp.path.join("r-gitlab");
    clone_seeded_git_repo(&r_gl);
    git_in(
        &r_gl,
        &["remote", "add", "origin", "https://gitlab.com/org/repo.git"],
    );
    write_lf(
        &r_gl.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"CRITICAL\"\nprotected_paths = [\"releases/\"]\nallow_protected_paths = false\nrequire_ci = false\nrequire_review = true\n",
    );
    git_in(&r_gl, &["add", "."]);
    git_in(&r_gl, &["commit", "-qm", "gl main"]);
    let gl_main = git_in(&r_gl, &["rev-parse", "HEAD"]);
    git_in(&r_gl, &["update-ref", "refs/remotes/origin/main", &gl_main]);
    git_in(
        &r_gl,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    );
    git_in(&r_gl, &["checkout", "-qb", "feat/gl", &gl_main]);
    write_lf(&r_gl.join("docs/gl.md"), "gl\n");
    git_in(&r_gl, &["add", "."]);
    git_in(&r_gl, &["commit", "-qm", "gl feat"]);
    let gl_str = r_gl.to_str().unwrap();
    let l_gl = st_path(&r_gl, "l-gl.md");
    init_independent_ledger(&r_gl, &l_gl, &gl_main);

    let (gl_c, _, gl_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        gl_str,
        "--ledger-path",
        &l_gl,
    ]);
    assert_eq!(gl_c, 2);
    assert!(
        gl_err.contains("LOCAL_ELIGIBLE_ONLY: engineering_ready=true remote_authorization=UNVERIFIED(remote_ref_unverifiable)"),
        "{gl_err}"
    );

    let (gl_pr_c, _, gl_pr_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        gl_str,
        "--pr-number",
        "55",
        "--base-sha",
        &gl_main,
        "--ledger-path",
        &l_gl,
    ]);
    assert_eq!(gl_pr_c, 1);
    assert!(
        gl_pr_err.contains("origin_remote_not_github"),
        "{gl_pr_err}"
    );

    // 2. Cross-PR/commit ledger mismatch, tamper, UNKNOWN, SINGLE_AGENT_LIMIT
    let slug = "octo/b3-led";
    let r_led = tmp.path.join("r-led");
    clone_seeded_git_repo(&r_led);
    git_in(
        &r_led,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://github.com/{slug}.git"),
        ],
    );
    write_lf(
        &r_led.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"CRITICAL\"\nprotected_paths = []\nallow_protected_paths = false\nrequire_ci = true\nrequire_review = true\n",
    );
    git_in(&r_led, &["add", "."]);
    git_in(&r_led, &["commit", "-qm", "main"]);
    let lm_sha = git_in(&r_led, &["rev-parse", "HEAD"]);
    git_in(&r_led, &["checkout", "-qb", "develop", &lm_sha]);
    write_lf(&r_led.join("docs/dev.md"), "dev\n");
    git_in(&r_led, &["add", "."]);
    git_in(&r_led, &["commit", "-qm", "dev"]);
    let dev_sha = git_in(&r_led, &["rev-parse", "HEAD"]);
    git_in(&r_led, &["checkout", "-qb", "feat/pr-11", &lm_sha]);
    // A distinct valid ancestor has the same tree, but is not the PR base.
    git_in(
        &r_led,
        &["commit", "--allow-empty", "-qm", "pr11 alternate base"],
    );
    let alternate_base = git_in(&r_led, &["rev-parse", "HEAD"]);
    write_lf(&r_led.join("docs/pr11.md"), "p11\n");
    git_in(&r_led, &["add", "."]);
    git_in(&r_led, &["commit", "-qm", "p11"]);
    let h11_sha = git_in(&r_led, &["rev-parse", "HEAD"]);
    let rl_str = r_led.to_str().unwrap();

    let fx11 = tmp.path.join("fx-led-11");
    write_premerge_fixtures(
        &fx11,
        slug,
        11,
        "main",
        &lm_sha,
        "main",
        &lm_sha,
        &lm_sha,
        "feat/pr-11",
        &h11_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/pr11.md",
        slug,
        "pending",
        0,
    );

    // An incompatible base (sibling branch) cannot record fresh review.
    let other_ref_led = st_path(&r_led, "other-ref.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            rl_str,
            "--action",
            "init",
            "--ledger-path",
            &other_ref_led,
            "--base-sha",
            &dev_sha,
            "--target-ref",
            "feat/pr-11",
            "--review-independence",
            "INDEPENDENT",
        ])
        .0,
        0
    );
    let before_incompatible = fs::read(&other_ref_led).unwrap();
    let (inc_c, _, inc_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        rl_str,
        "--action",
        "update",
        "--ledger-path",
        &other_ref_led,
        "--target-ref",
        &h11_sha,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
    ]);
    assert_eq!(inc_c, 2, "{inc_err}");
    assert!(
        inc_err.contains("LEDGER_STALE: incompatible review update ancestry or merge-base"),
        "{inc_err}"
    );
    assert_eq!(fs::read(&other_ref_led).unwrap(), before_incompatible);
    let (lt_c, _, lt_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            rl_str,
            "--pr-number",
            "11",
            "--ledger-path",
            &other_ref_led,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx11.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(lt_c, 1);
    assert!(lt_err.contains("ledger_target_mismatch"), "{lt_err}");

    // Even an internally valid reviewed ledger for a different ancestor
    // cannot authorize this PR: its base identity must match exactly.
    let alternate_base_led = st_path(&r_led, "alternate-base.md");
    init_independent_ledger(&r_led, &alternate_base_led, &alternate_base);
    let (valid_c, _, valid_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        rl_str,
        "--action",
        "check",
        "--ledger-path",
        &alternate_base_led,
    ]);
    assert_eq!(valid_c, 0, "{valid_err}");
    let (alt_c, _, alt_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            rl_str,
            "--pr-number",
            "11",
            "--ledger-path",
            &alternate_base_led,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx11.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(alt_c, 1);
    assert!(alt_err.contains("ledger_target_mismatch"), "{alt_err}");

    // Ledger for another commit -> ledger_head_mismatch
    let other_head_led = st_path(&r_led, "other-head.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            rl_str,
            "--action",
            "init",
            "--ledger-path",
            &other_head_led,
            "--base-sha",
            &lm_sha,
            "--target-ref",
            "develop",
            "--review-independence",
            "INDEPENDENT",
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            rl_str,
            "--action",
            "update",
            "--ledger-path",
            &other_head_led,
            "--target-ref",
            &dev_sha,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
        ])
        .0,
        0
    );
    let (lh_c, _, lh_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            rl_str,
            "--pr-number",
            "11",
            "--ledger-path",
            &other_head_led,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx11.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(lh_c, 1);
    assert!(lh_err.contains("ledger_head_mismatch"), "{lh_err}");

    // UNKNOWN and SINGLE_AGENT_LIMIT block merge
    for (ri_opt, expected) in [
        ("UNKNOWN", "review_independence_unknown"),
        ("SINGLE_AGENT_LIMIT", "single_agent_limit"),
    ] {
        let lp_ri = st_path(&r_led, &format!("ri-{ri_opt}.md"));
        assert_eq!(
            run_b3(&[
                "guard",
                "review-ledger",
                "--repo-root",
                rl_str,
                "--action",
                "init",
                "--ledger-path",
                &lp_ri,
                "--base-sha",
                &lm_sha,
                "--review-independence",
                ri_opt,
            ])
            .0,
            0
        );
        assert_eq!(
            run_b3(&[
                "guard",
                "review-ledger",
                "--repo-root",
                rl_str,
                "--action",
                "update",
                "--ledger-path",
                &lp_ri,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
            ])
            .0,
            0
        );
        let (rc, _, rerr) = run_b3_env(
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                rl_str,
                "--pr-number",
                "11",
                "--ledger-path",
                &lp_ri,
            ],
            None,
            &[
                ("PATH", &mock_path),
                ("B3_TEST_GH_DIR", fx11.to_str().unwrap()),
            ],
            &["B3_GH_BIN"],
        );
        assert_eq!(rc, 1);
        assert!(rerr.contains(expected), "{ri_opt}: {rerr}");
    }

    // 3. Malformed / array / number / uppercase-key / newline-injection policy JSON
    let led_ci_verify = st_path(&r_led, "led-ci.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            rl_str,
            "--verify-cmd",
            "echo led-ci",
            "--receipt-path",
            &led_ci_verify,
            "--relevant-paths",
            "docs/pr11.md",
        ])
        .0,
        0
    );
    for (fname, body, expect_code, expect_pat) in [
        (
            ".b3/bad.toml",
            "auto_merge = \"unterminated\n",
            1,
            "invalid_policy_toml",
        ),
        (
            ".b3/nested.toml",
            "protected_paths = [[\"a\"]]\n",
            1,
            "invalid_policy_toml",
        ),
        (
            ".b3/num.toml",
            "auto_merge = 123\n",
            1,
            "invalid_policy_toml",
        ),
        (
            ".b3/nl.toml",
            "auto_merge = \"disabled\"\nprotected_paths = [\"foo\\nauto_merge=authorized\"]\n",
            1,
            "invalid_policy_toml",
        ),
        (
            ".b3/upper.toml",
            "AUTO_MERGE = \"authorized\"\n",
            1,
            "invalid_policy_toml",
        ),
    ] {
        write_lf(&r_led.join(fname), body);
        let (jc, jout, jerr) = run_b3(&[
            "guard",
            "merge-policy-check",
            "--repo-root",
            rl_str,
            "--policy-path",
            fname,
            "--pr-state",
            "OPEN",
            "--receipt-path",
            &led_ci_verify,
            "--review-status",
            "PASS",
            "--changed-paths",
            "docs/pr11.md",
        ]);
        assert_eq!(jc, expect_code, "{fname}: {jout}\n{jerr}");
        assert!(
            jerr.contains(expect_pat) || jout.contains(expect_pat),
            "{fname}: {jout}\n{jerr}"
        );
    }
}

#[test]
fn policy_toml_risk_ceilings_dual_conflict_invalid_and_tamper_guards() {
    let tmp = TempDirGuard::new("mp-toml-policy");
    let mock_bin = tmp.path.join("mock-bin");
    write_mock_gh(&mock_bin, "gh", MOCK_GH_JS);
    let mock_path = prepend_path_env(&mock_bin);

    // 1. Canonical `.b3/policy.toml` default `auto_merge_max_risk = "LOW"` on trunk:
    //    blocks MEDIUM and HIGH risk in BOTH GitHub PR and local / LOCAL_ELIGIBLE_ONLY paths,
    //    while allowing LOW risk when gates are green.
    let slug = "octo/b3-toml";
    let repo = tmp.path.join("r-toml-gh");
    clone_seeded_git_repo(&repo);
    git_in(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://github.com/{slug}.git"),
        ],
    );
    // Omitted `auto_merge_max_risk` in `.b3/policy.toml` defaults strictly to "LOW".
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nprotected_paths = [\"releases/\"]\nallow_protected_paths = false\nallowed_target_branches = [\"main\"]\nrequire_ci = true\nrequire_review = true\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "main policy.toml"]);
    let main_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(
        &repo,
        &["update-ref", "refs/remotes/origin/main", &main_sha],
    );
    git_in(
        &repo,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    );
    let r_str = repo.to_str().unwrap();

    // 1a. LOW risk branch (docs only) -> MERGE_AUTHORIZED in GitHub PR mode
    git_in(&repo, &["checkout", "-qb", "feat/low", &main_sha]);
    write_lf(&repo.join("docs/low.md"), "low\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "low"]);
    let low_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let low_led = st_path(&repo, "low.md");
    init_independent_ledger(&repo, &low_led, &main_sha);
    let fx_low = tmp.path.join("fx-low");
    write_premerge_fixtures(
        &fx_low,
        slug,
        101,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/low",
        &low_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/low.md",
        slug,
        "pending",
        0,
    );
    let (cl, outl, errl) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "101",
            "--ledger-path",
            &low_led,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_low.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(cl, 0, "LOW risk should pass: {outl}\n{errl}");
    assert!(outl.contains("MERGE_AUTHORIZED: mode=github"), "{outl}");

    // 1b. MEDIUM risk branch (2 code files -> general_code_change / MEDIUM) -> blocked by max=LOW
    git_in(&repo, &["checkout", "-qb", "feat/med", &main_sha]);
    write_lf(&repo.join("src/a.rs"), "pub fn a() {}\n");
    write_lf(&repo.join("src/b.rs"), "pub fn b() {}\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "med"]);
    let med_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let med_led = st_path(&repo, "med.md");
    init_independent_ledger(&repo, &med_led, &main_sha);
    let fx_med = tmp.path.join("fx-med");
    write_premerge_fixtures(
        &fx_med,
        slug,
        102,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/med",
        &med_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "src/a.rs",
        slug,
        "pending",
        0,
    );
    let (cm, outm, errm) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "102",
            "--ledger-path",
            &med_led,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_med.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(cm, 1, "MEDIUM risk must block at max=LOW: {outm}\n{errm}");
    assert!(
        errm.contains("MERGE_BLOCKED: risk_exceeds_policy(risk=MEDIUM,max=LOW)"),
        "{errm}"
    );

    // Local / LOCAL_ELIGIBLE_ONLY path also blocks MEDIUM risk at max=LOW
    let (cm_loc, outm_loc, errm_loc) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r_str,
        "--local-only",
        "--base-sha",
        &main_sha,
        "--ledger-path",
        &med_led,
    ]);
    assert_eq!(cm_loc, 1, "{outm_loc}\n{errm_loc}");
    assert!(
        errm_loc.contains("MERGE_BLOCKED: risk_exceeds_policy(risk=MEDIUM,max=LOW)"),
        "{errm_loc}"
    );

    // 1c. HIGH risk branch (api/contract.rs -> public_api_contract / HIGH) -> blocked at max=LOW
    git_in(&repo, &["checkout", "-qb", "feat/high", &main_sha]);
    write_lf(&repo.join("api/endpoint.rs"), "pub fn api() {}\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "high"]);
    let high_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let high_verify = st_path(&repo, "high.verify");
    let high_led = st_path(&repo, "high.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &high_verify,
        ])
        .0,
        0
    );
    init_independent_ledger(&repo, &high_led, &main_sha);
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "update",
            "--ledger-path",
            &high_led,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--specialists",
            "b3-architecture-reviewer",
            "--receipt-path",
            &high_verify,
        ])
        .0,
        0
    );
    complete_fixture_review_obligations(&repo, &high_led, &main_sha, &high_verify);
    let fx_high = tmp.path.join("fx-high");
    write_premerge_fixtures(
        &fx_high,
        slug,
        103,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/high",
        &high_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "api/endpoint.rs",
        slug,
        "pending",
        0,
    );
    let (ch, outh, errh) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "103",
            "--ledger-path",
            &high_led,
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx_high.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    assert_eq!(ch, 1, "HIGH risk must block at max=LOW: {outh}\n{errh}");
    assert!(
        errh.contains("MERGE_BLOCKED: risk_exceeds_policy(risk=HIGH,max=LOW)"),
        "{errh}"
    );

    // 1d. Policy tamper detection: modifying `.b3/policy.toml` on feature branch -> policy_modified_in_pr
    git_in(&repo, &["checkout", "-qb", "feat/tamper", &main_sha]);
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"CRITICAL\"\nrequire_ci = false\nrequire_review = false\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "tamper policy"]);
    let (ct, outt, errt) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r_str,
        "--local-only",
        "--base-sha",
        &main_sha,
    ]);
    assert_eq!(ct, 1, "tampered policy.toml must fail: {outt}\n{errt}");
    assert!(errt.contains("policy_modified_in_pr"), "{errt}");

    // 2. When trunk `.b3/policy.toml` sets `auto_merge_max_risk = "HIGH"` and gates are green, HIGH risk passes
    let r_high_ok = tmp.path.join("r-toml-high-ok");
    clone_seeded_git_repo(&r_high_ok);
    write_lf(
        &r_high_ok.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"HIGH\"\nallowed_target_branches = [\"main\"]\nrequire_ci = true\nrequire_review = true\n",
    );
    git_in(&r_high_ok, &["add", "."]);
    git_in(&r_high_ok, &["commit", "-qm", "main high policy"]);
    let mh_sha = git_in(&r_high_ok, &["rev-parse", "HEAD"]);
    git_in(&r_high_ok, &["checkout", "-qb", "feat/api", &mh_sha]);
    write_lf(&r_high_ok.join("api/endpoint.rs"), "pub fn api() {}\n");
    git_in(&r_high_ok, &["add", "."]);
    git_in(&r_high_ok, &["commit", "-qm", "api"]);
    let rh_str = r_high_ok.to_str().unwrap();
    let high_ok_verify = st_path(&r_high_ok, "high-ok.verify");
    let high_ok_led = st_path(&r_high_ok, "high-ok.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            rh_str,
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &high_ok_verify,
        ])
        .0,
        0
    );
    init_independent_ledger(&r_high_ok, &high_ok_led, &mh_sha);
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            rh_str,
            "--action",
            "update",
            "--ledger-path",
            &high_ok_led,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--specialists",
            "b3-architecture-reviewer",
            "--receipt-path",
            &high_ok_verify,
        ])
        .0,
        0
    );
    complete_fixture_review_obligations(&r_high_ok, &high_ok_led, &mh_sha, &high_ok_verify);
    let (cho, outho, errho) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        rh_str,
        "--receipt-path",
        &high_ok_verify,
        "--ledger-path",
        &high_ok_led,
    ]);
    assert_eq!(
        cho, 0,
        "HIGH risk with max=HIGH must pass: {outho}\n{errho}"
    );
    assert!(outho.contains("MERGE_AUTHORIZED: mode=local"), "{outho}");

    // 3. Invalid `.b3/policy.toml` fails closed (`invalid_policy_toml`)
    for bad_toml in [
        "[section]\nauto_merge = \"disabled\"\n",
        "unknown_key = true\n",
        "auto_merge_max_risk = \"EXTREME\"\n",
        "auto_merge = \"unterminated\n",
    ] {
        let r_inv = tmp.path.join("r-inv-toml");
        let _ = b3::fs::remove_dir_tree_safely(&r_inv);
        clone_seeded_git_repo(&r_inv);
        write_lf(&r_inv.join(".b3/policy.toml"), bad_toml);
        git_in(&r_inv, &["add", "."]);
        git_in(&r_inv, &["commit", "-qm", "bad toml"]);
        let (ci, outi, erri) = run_b3(&[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_inv.to_str().unwrap(),
        ]);
        assert_eq!(ci, 1, "{bad_toml}: {outi}\n{erri}");
        assert!(erri.contains("invalid_policy_toml"), "{bad_toml}: {erri}");
    }

    // 5. SEC-1 regression: forged `risk_level=LOW` in ledger header cannot bypass `auto_merge_max_risk = "LOW"`
    let r_tamper_led = tmp.path.join("r-tamper-led");
    clone_seeded_git_repo(&r_tamper_led);
    write_lf(
        &r_tamper_led.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"LOW\"\nrequire_ci = false\nrequire_review = true\n",
    );
    git_in(&r_tamper_led, &["add", "."]);
    git_in(&r_tamper_led, &["commit", "-qm", "strict policy"]);
    let base_t = git_in(&r_tamper_led, &["rev-parse", "HEAD"]);

    git_in(&r_tamper_led, &["checkout", "-qb", "feat/sec1-tamper"]);
    // Benign path name `src/app.rs` containing destructive SQL -> content-based HIGH/CRITICAL signal
    write_lf(
        &r_tamper_led.join("src/app.rs"),
        "pub fn dangerous() { let _q = \"DROP TABLE users;\"; }\n",
    );
    git_in(&r_tamper_led, &["add", "src/app.rs"]);
    git_in(&r_tamper_led, &["commit", "-qm", "destructive query"]);
    let head_t = git_in(&r_tamper_led, &["rev-parse", "HEAD"]);

    let rt_str = r_tamper_led.to_str().unwrap();
    let tamper_led = st_path(&r_tamper_led, "tamper.md");
    let (cli_t, _, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--action",
        "init",
        "--repo-root",
        rt_str,
        "--ledger-path",
        &tamper_led,
        "--base-sha",
        &base_t,
        "--target-ref",
        &head_t,
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(cli_t, 0);
    let led_raw = fs::read_to_string(&tamper_led).unwrap();
    let tampered = led_raw.replace("risk_level=CRITICAL", "risk_level=LOW");
    let tampered = tampered.replace("risk_level=HIGH", "risk_level=LOW");
    write_lf(Path::new(&tamper_led), &tampered);

    let (cm_t, outm_t, errm_t) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        rt_str,
        "--ledger-path",
        &tamper_led,
    ]);
    assert_eq!(
        cm_t, 1,
        "tampered risk_level header must fail: {outm_t}\n{errm_t}"
    );
    assert!(
        errm_t.contains("LEDGER_STALE") || errm_t.contains("risk_exceeds_policy"),
        "{errm_t}"
    );

    // 6. R03: Oversized (>256 KiB) `.b3/policy.toml` fails closed at git/file read boundary (`invalid_policy_toml`)
    let r_big_pol = tmp.path.join("r-big-policy");
    clone_seeded_git_repo(&r_big_pol);
    let oversized_pol = format!(
        "auto_merge = \"disabled\"\n{}\n",
        "# padding\n".repeat(30_000)
    );
    write_lf(&r_big_pol.join(".b3/policy.toml"), &oversized_pol);
    git_in(&r_big_pol, &["add", "."]);
    git_in(&r_big_pol, &["commit", "-qm", "oversized policy"]);
    let (c_bp, out_bp, err_bp) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r_big_pol.to_str().unwrap(),
    ]);
    assert_eq!(c_bp, 1, "{out_bp}\n{err_bp}");
    assert!(
        err_bp.contains("MERGE_BLOCKED: invalid_policy_toml"),
        "oversized policy.toml must fail closed: {err_bp}"
    );

    // 7. Missing verification receipt (with and without caller `--ci-status PASS`) fails closed (`ci_evidence_*`)
    let r_norec = tmp.path.join("r-no-receipt");
    clone_seeded_git_repo(&r_norec);
    write_lf(
        &r_norec.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"CRITICAL\"\nrequire_ci = true\nrequire_review = false\n",
    );
    git_in(&r_norec, &["add", ".b3/policy.toml"]);
    git_in(&r_norec, &["commit", "-qm", "policy require_ci"]);
    let base_nr = git_in(&r_norec, &["rev-parse", "HEAD"]);
    git_in(&r_norec, &["checkout", "-qb", "feat/nr"]);
    write_lf(&r_norec.join("docs/notes.md"), "doc change\n");
    git_in(&r_norec, &["add", "docs/notes.md"]);
    git_in(&r_norec, &["commit", "-qm", "doc change"]);
    let rnr = r_norec.to_str().unwrap();
    let norec_led = st_path(&r_norec, "ledger_norec.md");
    let (li_nr, _, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        rnr,
        "--action",
        "init",
        "--ledger-path",
        &norec_led,
        "--base-sha",
        &base_nr,
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(li_nr, 0);
    let (lu_nr, _, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        rnr,
        "--action",
        "update",
        "--ledger-path",
        &norec_led,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
    ]);
    assert_eq!(lu_nr, 0);
    let (mp_nr, out_nr, err_nr) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        rnr,
        "--ledger-path",
        &norec_led,
        "--changed-paths",
        "docs/notes.md",
    ]);
    assert_eq!(mp_nr, 1, "missing receipt must block: {out_nr}\n{err_nr}");
    assert!(
        err_nr.contains("MERGE_BLOCKED: ci_evidence_"),
        "expected ci_evidence_ block: {out_nr}\n{err_nr}"
    );
    let (mp_nr_pass, out_nr_pass, err_nr_pass) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        rnr,
        "--ledger-path",
        &norec_led,
        "--ci-status",
        "PASS",
        "--changed-paths",
        "docs/notes.md",
    ]);
    assert_eq!(
        mp_nr_pass, 1,
        "caller PASS without receipt must block: {out_nr_pass}\n{err_nr_pass}"
    );
    assert!(
        err_nr_pass.contains("MERGE_BLOCKED: ci_evidence_"),
        "expected ci_evidence_ block: {out_nr_pass}\n{err_nr_pass}"
    );
}

#[test]
fn merge_policy_empty_required_paths_allows_scoped_receipt_while_verify_check_still_rejects_empty()
{
    let tmp = TempDirGuard::new("mp-empty-req-paths");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nrequire_ci = true\nrequire_review = false\nprotected_paths = []\n",
    );
    git_in(&repo, &["add", ".b3/policy.toml"]);
    git_in(&repo, &["commit", "-qm", "policy disabled empty protected"]);
    write_lf(&repo.join("docs/notes.md"), "scoped change\n");
    git_in(&repo, &["add", "docs/notes.md"]);
    git_in(&repo, &["commit", "-qm", "docs note"]);

    let r_str = repo.to_str().unwrap();
    let scoped_verify = st_path(&repo, "scoped-a11.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo ok",
            "--relevant-paths",
            "docs/notes.md",
            "--receipt-path",
            &scoped_verify,
        ])
        .0,
        0
    );

    let (mp_c, mp_out, mp_err) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &scoped_verify,
    ]);
    assert_eq!(
        mp_c, 2,
        "omitted optional --changed-paths with valid scoped receipt must reach PR_READY: {mp_out}\n{mp_err}"
    );
    assert!(mp_err.contains("PR_READY: auto_merge=disabled"), "{mp_err}");

    let (vc_c, vc_out, vc_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &scoped_verify,
        "--expected-cmd",
        "echo ok",
        "--relevant-paths",
        ",",
    ]);
    assert_ne!(
        vc_c, 0,
        "verify-check must reject empty-token --relevant-paths ',': {vc_out}\n{vc_err}"
    );
    assert!(
        vc_err.contains("VERIFY_CHECK_FAIL: invalid relevant_paths"),
        "expected invalid relevant_paths, got: {vc_out}\n{vc_err}"
    );

    let (vs_c, vs_out, vs_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &scoped_verify,
        "--expected-cmd",
        "echo ok",
        "--relevant-paths",
        "docs/other.md",
    ]);
    assert_ne!(vs_c, 0);
    assert!(
        vs_err.contains("VERIFY_SCOPE_MISMATCH"),
        "expected VERIFY_SCOPE_MISMATCH for uncovered path, got: {vs_out}\n{vs_err}"
    );
}

#[test]
fn home_state_merge_policy_check_e2e_with_mock_gh() {
    let tmp = TempDirGuard::new("mp-home-e2e");
    let gh_dir = tmp.path.join("mock-gh");
    write_mock_gh(&gh_dir, "gh", MOCK_GH_JS);
    let mock_path = prepend_path_env(&gh_dir);

    let state_dir = tmp.path.join("home-state");
    fs::create_dir_all(&state_dir).unwrap();
    let sd_s = state_dir.to_string_lossy().into_owned();

    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let slug = "acme/home-mp";
    git_in(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://github.com/{slug}.git"),
        ],
    );
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"HIGH\"\nrequire_ci = true\nrequire_review = true\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "main policy"]);
    let main_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    git_in(&repo, &["checkout", "-qb", "feat/home-mp"]);
    write_lf(&repo.join("docs/change.md"), "change\n");
    git_in(&repo, &["add", "--", "docs/change.md"]);
    git_in(&repo, &["commit", "-qm", "pr change"]);
    let head_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    let fx = tmp.path.join("fx-77");
    write_premerge_fixtures(
        &fx,
        slug,
        77,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/home-mp",
        &head_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/change.md",
        slug,
        "pending",
        0,
    );

    let envs = [
        ("B3_STATE_DIR", sd_s.as_str()),
        ("PATH", mock_path.as_str()),
        ("B3_TEST_GH_DIR", fx.to_str().unwrap()),
    ];
    let unset = ["B3_GH_BIN"];
    let r_str = repo.to_str().unwrap();

    let (nc, _, ne) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            r_str,
            "--timestamp",
            "20261130-2115",
            "--slug",
            "homemp",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(nc, 0, "{ne}");
    let run_dir = run_b3_env(
        &["guard", "resolve-run", "--repo-root", r_str],
        None,
        &envs,
        &unset,
    )
    .1
    .trim()
    .to_string();

    let rec = format!("{run_dir}/evidence/custom-merge.verify");
    let led = format!("{run_dir}/evidence/review-ledger.md");
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r_str,
                "--verify-cmd",
                "echo ok",
                "--receipt-path",
                &rec,
            ],
            None,
            &envs,
            &unset,
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "review-ledger",
                "--repo-root",
                r_str,
                "--action",
                "init",
                "--ledger-path",
                &led,
                "--base-sha",
                &main_sha,
                "--review-independence",
                "INDEPENDENT",
            ],
            None,
            &envs,
            &unset,
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "review-ledger",
                "--repo-root",
                r_str,
                "--action",
                "update",
                "--ledger-path",
                &led,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--receipt-path",
                &rec,
            ],
            None,
            &envs,
            &unset,
        )
        .0,
        0
    );

    // Negative: non-proof notes.md rejected as ledger path
    let non_proof_led = format!("{run_dir}/notes.md");
    write_lf(
        Path::new(&non_proof_led),
        &fs::read_to_string(&led).unwrap(),
    );
    let (bad_c, bad_o, bad_e) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "77",
            "--target-branch",
            "main",
            "--base-sha",
            &main_sha,
            "--ledger-path",
            &non_proof_led,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(bad_c, 1, "{bad_o}\n{bad_e}");
    assert!(bad_e.contains("invalid_ledger_path"), "{bad_e}");

    // Positive: canonical home-state ledger + evidence authorize merge cleanly
    let (ok_c, ok_o, ok_e) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "77",
            "--target-branch",
            "main",
            "--base-sha",
            &main_sha,
            "--ledger-path",
            &led,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(ok_c, 0, "{ok_o}\n{ok_e}");
    assert!(
        ok_o.contains(&format!("MERGE_AUTHORIZED: mode=github pr={slug}#77")),
        "{ok_o}"
    );
}

#[test]
fn commit_bound_ledger_allows_fresh_ancestor_receipt_while_ci_requires_exact_commit() {
    let tmp = TempDirGuard::new("mp-ancestor-ledger");
    let gh_dir = tmp.path.join("mock-gh");
    write_mock_gh(&gh_dir, "gh", MOCK_GH_JS);
    let mock_path = prepend_path_env(&gh_dir);

    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let slug = "acme/ancestor-mp";
    let bare = tmp.path.join("origin.git");
    git_in(&repo, &["clone", "--bare", ".", bare.to_str().unwrap()]);
    let bare_url = file_uri(&bare);
    let gh_url = format!("https://github.com/{slug}.git");
    git_in(&repo, &["remote", "add", "origin", &bare_url]);
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"HIGH\"\nrequire_ci = true\nrequire_review = true\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "main policy"]);
    git_in(&repo, &["push", "-q", "-u", "origin", "main"]);
    git_in(&repo, &["remote", "set-url", "origin", &gh_url]);
    let main_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();

    // Diverged branch producing a receipt with identical docs/a.md bytes but non-ancestor head_sha
    git_in(&repo, &["checkout", "-qb", "feat/div", &main_sha]);
    write_lf(&repo.join("docs/a.md"), "feat a 1\n");
    git_in(&repo, &["add", "--", "docs/a.md"]);
    git_in(&repo, &["commit", "-qm", "div c1"]);
    let div_rec = st_path(&repo, "div.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo div",
            "--receipt-path",
            &div_rec,
            "--relevant-paths",
            "docs/a.md",
        ])
        .0,
        0
    );

    // Target PR branch: C1 edits docs/a.md, receipt anc_rec generated at C1; C2 advances HEAD leaving docs/a.md unchanged
    git_in(&repo, &["checkout", "-qb", "feat/anc", &main_sha]);
    write_lf(&repo.join("docs/a.md"), "feat a 1\n");
    git_in(&repo, &["add", "--", "docs/a.md"]);
    git_in(&repo, &["commit", "-qm", "anc c1"]);
    let anc_rec = st_path(&repo, "anc.verify");
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r_str,
                "--verify-cmd",
                "echo c1",
                "--receipt-path",
                &anc_rec,
                "--relevant-paths",
                "docs/a.md",
            ],
            None,
            &[],
            &["NODE_ENV"],
        )
        .0,
        0
    );

    git_in(&repo, &["commit", "--allow-empty", "-qm", "anc c2"]);
    let c2_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let exact_c2_rec = st_path(&repo, "exact-c2.verify");
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r_str,
                "--verify-cmd",
                "echo c2",
                "--receipt-path",
                &exact_c2_rec,
            ],
            None,
            &[],
            &["NODE_ENV"],
        )
        .0,
        0
    );

    let wt_led = st_path(&repo, "wt-anc-led.md");
    init_independent_ledger(&repo, &wt_led, &main_sha);
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "update",
            "--ledger-path",
            &wt_led,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--receipt-path",
            &anc_rec,
        ])
        .0,
        0
    );

    let fx_c2 = tmp.path.join("fx-88");
    write_premerge_fixtures(
        &fx_c2,
        slug,
        88,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/anc",
        &c2_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/a.md",
        slug,
        "pending",
        0,
    );
    let gh_envs = [
        ("PATH", mock_path.as_str()),
        ("B3_TEST_GH_DIR", fx_c2.to_str().unwrap()),
        ("NODE_ENV", "changed-host-env"),
    ];
    let unset = ["B3_GH_BIN"];

    // 1. Positive: GitHub PR merge-policy-check accepts fresh ancestor-scoped receipt in working_tree ledger (ignoring host env)
    let (ok_gh, ok_gh_o, ok_gh_e) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "88",
            "--target-branch",
            "main",
            "--base-sha",
            &main_sha,
            "--ledger-path",
            &wt_led,
        ],
        None,
        &gh_envs,
        &unset,
    );
    assert_eq!(ok_gh, 0, "{ok_gh_o}\n{ok_gh_e}");
    assert!(
        ok_gh_o.contains(&format!("MERGE_AUTHORIZED: mode=github pr={slug}#88")),
        "{ok_gh_o}"
    );

    // 2. Negative: Local CI check WITHOUT explicit --receipt-path must NOT treat ancestor ledger receipt as exact-commit CI evidence
    git_in(&repo, &["remote", "set-url", "origin", &bare_url]);
    let (loc_fail_c, loc_fail_o, loc_fail_e) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--local-only",
            "--target-branch",
            "main",
            "--base-sha",
            &main_sha,
            "--ledger-path",
            &wt_led,
            "--changed-paths",
            "docs/a.md",
        ],
        None,
        &[("NODE_ENV", "changed-host-env")],
        &[],
    );
    assert_eq!(loc_fail_c, 1, "{loc_fail_o}\n{loc_fail_e}");
    assert!(
        loc_fail_e.contains("ci_evidence_invalid(VERIFY_STALE: head_sha="),
        "{loc_fail_e}"
    );

    // 3. Positive: Local CI check WITH exact-commit --receipt-path succeeds even with changed NODE_ENV
    let (loc_ok_c, loc_ok_o, loc_ok_e) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--local-only",
            "--target-branch",
            "main",
            "--base-sha",
            &main_sha,
            "--ledger-path",
            &wt_led,
            "--receipt-path",
            &exact_c2_rec,
            "--changed-paths",
            "docs/a.md",
        ],
        None,
        &[("NODE_ENV", "changed-host-env")],
        &[],
    );
    assert_eq!(
        loc_ok_c, 2,
        "expected LOCAL_ELIGIBLE_ONLY (2): {loc_ok_o}\n{loc_ok_e}"
    );
    assert!(
        loc_ok_e.contains("LOCAL_ELIGIBLE_ONLY: engineering_ready=true"),
        "{loc_ok_e}"
    );

    // 3b. Positive: Working-tree ledger with exact-commit receipt passes local CI WITHOUT --receipt-path (reuses cached exact-commit receipt even under changed NODE_ENV)
    let wt_exact_led = st_path(&repo, "wt-exact-led.md");
    init_independent_ledger(&repo, &wt_exact_led, &main_sha);
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "update",
            "--ledger-path",
            &wt_exact_led,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--receipt-path",
            &exact_c2_rec,
        ])
        .0,
        0
    );
    let (loc_ex_c, loc_ex_o, loc_ex_e) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--local-only",
            "--target-branch",
            "main",
            "--base-sha",
            &main_sha,
            "--ledger-path",
            &wt_exact_led,
            "--changed-paths",
            "docs/a.md",
        ],
        None,
        &[("NODE_ENV", "changed-host-env")],
        &[],
    );
    assert_eq!(
        loc_ex_c, 2,
        "expected LOCAL_ELIGIBLE_ONLY (2): {loc_ex_o}\n{loc_ex_e}"
    );
    assert!(
        loc_ex_e.contains("LOCAL_ELIGIBLE_ONLY: engineering_ready=true"),
        "{loc_ex_e}"
    );
    git_in(&repo, &["remote", "set-url", "origin", &gh_url]);

    // 4. Negative: Diverged non-ancestor receipt with identical file bytes is rejected by GitHub merge-policy-check
    let div_led = st_path(&repo, "wt-div-led.md");
    init_independent_ledger(&repo, &div_led, &main_sha);
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "update",
            "--ledger-path",
            &div_led,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--receipt-path",
            &div_rec,
        ])
        .0,
        0
    );
    let (div_c, _, div_e) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "88",
            "--target-branch",
            "main",
            "--base-sha",
            &main_sha,
            "--ledger-path",
            &div_led,
        ],
        None,
        &gh_envs,
        &unset,
    );
    assert_eq!(div_c, 1);
    assert!(
        div_e.contains("ledger_check_failed") && div_e.contains("LEDGER_STALE:"),
        "{div_e}"
    );

    // 5. Negative: Explicit --target-ref ledger still enforces exact target commit on unit receipts
    let ref_led = st_path(&repo, "ref-anc-led.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "init",
            "--ledger-path",
            &ref_led,
            "--base-sha",
            &main_sha,
            "--target-ref",
            "feat/anc",
            "--review-independence",
            "INDEPENDENT",
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "update",
            "--ledger-path",
            &ref_led,
            "--target-ref",
            &c2_sha,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--receipt-path",
            &anc_rec,
        ])
        .0,
        0
    );
    let (ref_chk_c, _, ref_chk_e) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--ledger-path",
        &ref_led,
    ]);
    assert_eq!(ref_chk_c, 2);
    assert!(ref_chk_e.contains("VERIFY_STALE: head_sha="), "{ref_chk_e}");

    // 6. Negative: Stale ancestor receipt when target commit modifies docs/a.md fails closed
    write_lf(&repo.join("docs/a.md"), "feat a 2\n");
    git_in(&repo, &["add", "--", "docs/a.md"]);
    git_in(&repo, &["commit", "-qm", "anc c3 stale"]);
    let c3_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let stale_led = st_path(&repo, "wt-stale-led.md");
    init_independent_ledger(&repo, &stale_led, &main_sha);
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "update",
            "--ledger-path",
            &stale_led,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--receipt-path",
            &anc_rec,
        ])
        .0,
        0
    );
    let fx_c3 = tmp.path.join("fx-89");
    write_premerge_fixtures(
        &fx_c3,
        slug,
        89,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/anc",
        &c3_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/a.md",
        slug,
        "pending",
        0,
    );
    let (st_c, _, st_e) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "89",
            "--target-branch",
            "main",
            "--base-sha",
            &main_sha,
            "--ledger-path",
            &stale_led,
        ],
        None,
        &[
            ("PATH", mock_path.as_str()),
            ("B3_TEST_GH_DIR", fx_c3.to_str().unwrap()),
        ],
        &unset,
    );
    assert_eq!(st_c, 1);
    assert!(
        st_e.contains("ledger_check_failed") && st_e.contains("LEDGER_STALE:"),
        "{st_e}"
    );

    // 7. Negative (F1): Unknown/missing receipt head_sha fails as GIT_ERROR / LEDGER_INCOMPLETE, not VERIFY_STALE / LEDGER_STALE
    let missing_sha_rec = st_path(&repo, "missing-sha.verify");
    let raw_anc_rec = fs::read_to_string(&anc_rec).unwrap();
    let rewritten_rec: String = raw_anc_rec
        .lines()
        .map(|ln| {
            if ln.starts_with("head_sha=") {
                "head_sha=0000000000000000000000000000000000000000".to_string()
            } else {
                ln.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(Path::new(&missing_sha_rec), &rewritten_rec);
    let (vcm_c, _, vcm_e) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &missing_sha_rec,
        "--relevant-paths",
        "docs/a.md",
    ]);
    assert_eq!(vcm_c, 1, "unknown receipt head_sha must exit 1: {vcm_e}");
    assert!(vcm_e.contains("GIT_ERROR:"), "{vcm_e}");

    let missing_sha_led = st_path(&repo, "wt-missing-sha-led.md");
    init_independent_ledger(&repo, &missing_sha_led, &main_sha);
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "update",
            "--ledger-path",
            &missing_sha_led,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--receipt-path",
            &missing_sha_rec,
        ])
        .0,
        0
    );
    let (ms_c, _, ms_e) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "89",
            "--target-branch",
            "main",
            "--base-sha",
            &main_sha,
            "--ledger-path",
            &missing_sha_led,
        ],
        None,
        &[
            ("PATH", mock_path.as_str()),
            ("B3_TEST_GH_DIR", fx_c3.to_str().unwrap()),
        ],
        &unset,
    );
    assert_eq!(ms_c, 1);
    assert!(
        ms_e.contains("LEDGER_INCOMPLETE:") && ms_e.contains("GIT_ERROR:"),
        "{ms_e}"
    );
}

#[test]
fn v241_unit1_merge_policy_disabled_ledger_fail_closed_and_evil_merge_blocked() {
    let tmp = TempDirGuard::new("v241-mp-a3-a4");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&repo).unwrap();
    git_in(&repo, &["init", "-q", "-b", "main"]);
    git_in(&repo, &["config", "user.name", "Test"]);
    git_in(&repo, &["config", "user.email", "t@t.com"]);
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nrequire_review = true\nrequire_ci = false\n",
    );
    write_lf(&repo.join("src/app.rs"), "pub fn ok() -> i32 { 1 }\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "base"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    let r = repo.to_str().unwrap();

    // A3: auto_merge=disabled + require_review=true + review_status=UNKNOWN + nonexistent ledger_path
    //     must return MERGE_BLOCKED (exit 1), NOT PR_READY (exit 2)!
    let missing_led = st_path(&repo, "missing-a3-ledger.md");
    let (c_a3, o_a3, e_a3) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r,
        "--target-branch",
        "main",
        "--base-sha",
        &base,
        "--review-status",
        "UNKNOWN",
        "--ledger-path",
        &missing_led,
    ]);
    assert_eq!(
        c_a3, 1,
        "A3: missing ledger with require_review=true must fail closed with MERGE_BLOCKED: {o_a3}\n{e_a3}"
    );
    assert!(
        format!("{o_a3}\n{e_a3}").contains("MERGE_BLOCKED:"),
        "{o_a3}\n{e_a3}"
    );

    // A4: Evil merge on governed main (auto_merge=authorized, max_risk=LOW):
    //     clean feature branch merged with `--no-ff --no-commit`, then unreviewed CRITICAL file staged -> BLOCKED!
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"LOW\"\nrequire_review = false\nrequire_ci = false\nallowed_target_branches = [\"main\"]\n",
    );
    git_in(&repo, &["add", ".b3/policy.toml"]);
    git_in(&repo, &["commit", "-qm", "enable local auto_merge"]);
    let main_base = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(&repo, &["checkout", "-qb", "feat/clean"]);
    write_lf(&repo.join("docs/note.md"), "# clean doc\n");
    git_in(&repo, &["add", "docs/note.md"]);
    git_in(&repo, &["commit", "-qm", "clean doc"]);
    let feat_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let clean_led = st_path(&repo, "a4-clean-ledger.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r,
            "--action",
            "init",
            "--ledger-path",
            &clean_led,
            "--base-sha",
            &main_base,
            "--target-ref",
            &feat_sha,
            "--review-independence",
            "INDEPENDENT",
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r,
            "--action",
            "update",
            "--ledger-path",
            &clean_led,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
        ])
        .0,
        0
    );
    git_in(&repo, &["checkout", "-q", "main"]);
    git_in(&repo, &["merge", "--no-ff", "--no-commit", "feat/clean"]);
    // Positive control: clean merge with valid ledger passes pre-merge-commit.
    let (c_ok, o_ok, e_ok) = run_b3_env(
        &[
            "hook",
            "run",
            "--host",
            "git",
            "--event",
            "pre-merge-commit",
            "--repo-root",
            r,
        ],
        None,
        &[("B3_LEDGER_PATH", clean_led.as_str())],
        &[],
    );
    assert_eq!(
        c_ok, 0,
        "A4 clean merge control should pass: {o_ok}\n{e_ok}"
    );
    // Evil merge attack: stage an unreviewed CRITICAL file during `--no-commit` merge -> BLOCKED!
    write_lf(
        &repo.join("src/auth/backdoor.ts"),
        "export const pwn = (x: string) => eval(x);\n",
    );
    git_in(&repo, &["add", "src/auth/backdoor.ts"]);
    let (c_a4, o_a4, e_a4) = run_b3_env(
        &[
            "hook",
            "run",
            "--host",
            "git",
            "--event",
            "pre-merge-commit",
            "--repo-root",
            r,
        ],
        None,
        &[("B3_LEDGER_PATH", clean_led.as_str())],
        &[],
    );
    assert_ne!(
        c_a4, 0,
        "A4: evil merge staging unreviewed file must be blocked by pre-merge-commit: {o_a4}\n{e_a4}"
    );
    assert!(
        format!("{o_a4}\n{e_a4}").contains("staged_merge_tree_mismatch"),
        "{o_a4}\n{e_a4}"
    );

    // SEC-05: Committing the evil merge (bypassing hook) is STILL caught by local `--post-merge`.
    let clean_head = git_in(&repo, &["rev-parse", "feat/clean"]);
    let pre_merge_main = git_in(&repo, &["rev-parse", "main"]);
    git_in(&repo, &["commit", "--no-verify", "-qm", "evil merge"]);
    let evil_merge_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let (c_pm_evil, o_pm_evil, e_pm_evil) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r,
        "--post-merge",
        "--local-only",
        "--main-ref",
        "main",
        "--head-sha",
        &clean_head,
        "--merged-sha",
        &evil_merge_sha,
    ]);
    assert_ne!(
        c_pm_evil, 0,
        "SEC-05: local post-merge must reject evil merge: {o_pm_evil}\n{e_pm_evil}"
    );
    assert!(
        format!("{o_pm_evil}\n{e_pm_evil}").contains("evil_merge_tree_mismatch"),
        "{o_pm_evil}\n{e_pm_evil}"
    );

    // SEC-05B: Descendant-parent smuggling (`M0 -> H -> E` merged into main) must fail closed.
    git_in(&repo, &["reset", "--hard", &pre_merge_main]);
    git_in(&repo, &["checkout", "-q", "feat/clean"]);
    write_lf(&repo.join("src/smuggled.ts"), "export const sneaky = 1;\n");
    git_in(&repo, &["add", "src/smuggled.ts"]);
    git_in(&repo, &["commit", "-qm", "unreviewed descendant E"]);
    git_in(&repo, &["checkout", "-q", "main"]);
    git_in(&repo, &["merge", "--no-ff", "-qm", "merge E", "feat/clean"]);
    let smuggled_merge_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let (c_pm_smug, o_pm_smug, e_pm_smug) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r,
        "--post-merge",
        "--local-only",
        "--main-ref",
        "main",
        "--head-sha",
        &clean_head,
        "--merged-sha",
        &smuggled_merge_sha,
    ]);
    assert_ne!(
        c_pm_smug, 0,
        "SEC-05B: descendant-parent smuggling must fail closed: {o_pm_smug}\n{e_pm_smug}"
    );
    assert!(
        format!("{o_pm_smug}\n{e_pm_smug}").contains("merge_commit_head_mismatch"),
        "{o_pm_smug}\n{e_pm_smug}"
    );

    // SEC-05: Octopus merge (3+ parents) must fail closed with unsupported_octopus_merge.
    git_in(&repo, &["reset", "--hard", &pre_merge_main]);
    git_in(&repo, &["checkout", "-qb", "feat/extra", &pre_merge_main]);
    write_lf(&repo.join("docs/extra.md"), "extra\n");
    git_in(&repo, &["add", "docs/extra.md"]);
    git_in(&repo, &["commit", "-qm", "extra"]);
    git_in(&repo, &["checkout", "-q", "main"]);
    git_in(
        &repo,
        &[
            "merge",
            "--no-ff",
            "-qm",
            "octopus",
            &clean_head,
            "feat/extra",
        ],
    );
    let octo_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let (c_pm_octo, o_pm_octo, e_pm_octo) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r,
        "--post-merge",
        "--local-only",
        "--main-ref",
        "main",
        "--head-sha",
        &clean_head,
        "--merged-sha",
        &octo_sha,
    ]);
    assert_ne!(
        c_pm_octo, 0,
        "SEC-05: octopus merge must fail closed: {o_pm_octo}\n{e_pm_octo}"
    );
    assert!(
        format!("{o_pm_octo}\n{e_pm_octo}").contains("unsupported_octopus_merge"),
        "{o_pm_octo}\n{e_pm_octo}"
    );
}

#[test]
fn v251_f04_pr_verify_rejects_duplicate_json_keys() {
    let tmp = TempDirGuard::new("mp-dup-json");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    git_in(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/octo/b3-demo.git",
        ],
    );
    let mock_bin = tmp.path.join("mock-bin");
    write_mock_gh(&mock_bin, "gh", MOCK_GH_JS);
    let mock_path = prepend_path_env(&mock_bin);
    let fx = tmp.path.join("fx-dup");
    fs::create_dir_all(&fx).unwrap();
    // Duplicate "state" key in GitHub PR payload must fail closed (invalid_json).
    write_lf(
        &fx.join("repos__octo__b3-demo__pulls__77.json"),
        r#"{"number":77,"state":"closed","state":"open","draft":false,"mergeable":true,"mergeable_state":"clean"}"#,
    );
    let (code, out, err) = run_b3_env(
        &[
            "pr",
            "verify",
            "--mode",
            "pre-merge",
            "--repo",
            "octo/b3-demo",
            "--pr-number",
            "77",
        ],
        None,
        &[
            ("PATH", &mock_path),
            ("B3_TEST_GH_DIR", fx.to_str().unwrap()),
        ],
        &["B3_GH_BIN"],
    );
    let combined = format!("{out}\n{err}");
    assert_ne!(
        code, 0,
        "duplicate JSON key in gh PR payload must fail closed: {combined}"
    );
    assert!(
        combined.contains("invalid_json"),
        "expected invalid_json on duplicate key: {combined}"
    );
}

#[test]
fn v29_m12_m13_github_payload_completeness_and_pending_status_fail_closed() {
    let tmp = TempDirGuard::new("mp-m12-m13");
    let (repo, mock_path, slug, main_sha, h11_sha, led11, _fx_base) = setup_pr11_ci_repo(&tmp);
    let r_str = repo.to_str().unwrap();
    let sk = slug.replace('/', "__");

    let run_check = |fx_dir: &Path| {
        run_b3_env(
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                r_str,
                "--pr-number",
                "11",
                "--ledger-path",
                &led11,
            ],
            None,
            &[
                ("PATH", &mock_path),
                ("B3_TEST_GH_DIR", fx_dir.to_str().unwrap()),
            ],
            &["B3_GH_BIN"],
        )
    };

    // Positive control passes.
    let fx_ok = tmp.path.join("fx-ok");
    write_premerge_fixtures(
        &fx_ok,
        &slug,
        11,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/pr-11",
        &h11_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/pr-main.md",
        &slug,
        "success",
        1,
    );
    let (ok_c, _, ok_err) = run_check(&fx_ok);
    assert_eq!(ok_c, 0, "positive control failed: {ok_err}");

    // M12a: missing changed_files fails closed.
    let fx_m12_missing = tmp.path.join("fx-m12-missing");
    write_premerge_fixtures(
        &fx_m12_missing,
        &slug,
        11,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/pr-11",
        &h11_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/pr-main.md",
        &slug,
        "success",
        1,
    );
    let pr_path = fx_m12_missing.join(format!("repos__{sk}__pulls__11.json"));
    let pr_body = fs::read_to_string(&pr_path).unwrap();
    write_lf(&pr_path, &pr_body.replace(r#""changed_files":1,"#, ""));
    let (c, _, e) = run_check(&fx_m12_missing);
    assert_eq!(c, 1);
    assert!(e.contains("pr_changed_files_missing_or_invalid"), "{e}");

    // M12b: mismatched changed_files count fails closed.
    let fx_m12_count = tmp.path.join("fx-m12-count");
    write_premerge_fixtures(
        &fx_m12_count,
        &slug,
        11,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/pr-11",
        &h11_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/pr-main.md",
        &slug,
        "success",
        1,
    );
    let pr_path2 = fx_m12_count.join(format!("repos__{sk}__pulls__11.json"));
    let pr_body2 = fs::read_to_string(&pr_path2).unwrap();
    write_lf(
        &pr_path2,
        &pr_body2.replace(r#""changed_files":1,"#, r#""changed_files":2,"#),
    );
    let (c, _, e) = run_check(&fx_m12_count);
    assert_eq!(c, 1);
    assert!(e.contains("pr_files_truncated_or_inconsistent"), "{e}");

    // M12c: empty filename in pulls/files fails closed.
    let fx_m12_fn = tmp.path.join("fx-m12-fn");
    write_premerge_fixtures(
        &fx_m12_fn,
        &slug,
        11,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/pr-11",
        &h11_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/pr-main.md",
        &slug,
        "success",
        1,
    );
    write_lf(
        &fx_m12_fn.join(format!("repos__{sk}__pulls__11__files.json")),
        r#"[{"filename":"","status":"modified"}]"#,
    );
    let (c, _, e) = run_check(&fx_m12_fn);
    assert_eq!(c, 1);
    assert!(e.contains("pr_file_missing_filename"), "{e}");

    // M13a: truncated check_runs (total_count > fetched) fails closed.
    let fx_m13_cr = tmp.path.join("fx-m13-cr");
    write_premerge_fixtures(
        &fx_m13_cr,
        &slug,
        11,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/pr-11",
        &h11_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/pr-main.md",
        &slug,
        "success",
        1,
    );
    write_lf(
        &fx_m13_cr.join(format!("repos__{sk}__commits__{h11_sha}__check-runs.json")),
        &format!(
            r#"{{"total_count":2,"check_runs":[{{"id":500,"name":"ci/build-test","app":{{"id":15368}},"head_sha":"{h11_sha}","status":"completed","conclusion":"success"}}]}}"#
        ),
    );
    let (c, _, e) = run_check(&fx_m13_cr);
    assert_eq!(c, 1);
    assert!(e.contains("check_runs_incomplete"), "{e}");

    // M13b: combined status "pending" with a passing individual status MUST NOT PASS.
    let fx_m13_pend = tmp.path.join("fx-m13-pend");
    write_premerge_fixtures(
        &fx_m13_pend,
        &slug,
        11,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/pr-11",
        &h11_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/pr-main.md",
        &slug,
        "success",
        1,
    );
    write_lf(
        &fx_m13_pend.join(format!("repos__{sk}__commits__{h11_sha}__status.json")),
        &format!(
            r#"{{"sha":"{h11_sha}","state":"pending","total_count":1,"statuses":[{{"context":"ci/ext-status","state":"success"}}]}}"#
        ),
    );
    let (c, _, e) = run_check(&fx_m13_pend);
    assert_eq!(c, 1);
    assert!(e.contains("ci_status=PENDING"), "{e}");

    // M13c: completed check-run with empty conclusion MUST FAIL.
    let fx_m13_empty_conc = tmp.path.join("fx-m13-empty-conc");
    write_premerge_fixtures(
        &fx_m13_empty_conc,
        &slug,
        11,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/pr-11",
        &h11_sha,
        Some(""),
        "completed",
        true,
        "clean",
        "docs/pr-main.md",
        &slug,
        "success",
        1,
    );
    let (c, _, e) = run_check(&fx_m13_empty_conc);
    assert_eq!(c, 1);
    assert!(e.contains("ci_status=FAIL"), "{e}");
}

fn pr101_expect_rejected(endpoint: &str, payload: &str) {
    let tmp = TempDirGuard::new("pr101-ci");
    let (repo, mock_path, slug, _base, head, ledger, fx) = setup_pr11_ci_repo(&tmp);
    let run = || {
        run_b3_env(
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                repo.to_str().unwrap(),
                "--pr-number",
                "11",
                "--ledger-path",
                &ledger,
            ],
            None,
            &[
                ("PATH", &mock_path),
                ("B3_TEST_GH_DIR", fx.to_str().unwrap()),
            ],
            &["B3_GH_BIN"],
        )
    };
    // The control has one passing check and zero commit statuses (pending).
    let (code, out, err) = run();
    assert_eq!(code, 0, "valid fixture rejected: {out} {err}");

    // The gh mock wraps each raw response in one outer array for --slurp.
    let prefix = slug.replace('/', "__");
    let key = endpoint.replace("HEAD", &head);
    let file = fx.join(format!("repos__{prefix}__{key}.json"));
    assert!(file.is_file(), "missing base fixture {file:?}");
    write_lf(&file, &payload.replace("HEAD", &head));
    let (code, out, err) = run();
    assert_eq!(code, 1, "{endpoint} must block: {out} {err}");
}

#[test]
fn pr101sol_successful_check_requires_matching_head_sha() {
    for field in ["", r#""head_sha":"","#, r#""head_sha":null,"#] {
        let payload = r#"{"total_count":1,"check_runs":[{FIELD"id":500,"name":"ci/build-test","app":{"id":15368},"status":"completed","conclusion":"success"}]}"#;
        pr101_expect_rejected(
            "commits__HEAD__check-runs",
            &payload.replace("FIELD", field),
        );
    }
}

#[test]
fn pr101sol_successful_status_requires_matching_commit_sha() {
    for field in ["", r#""sha":"","#, r#""sha":null,"#] {
        let payload = r#"{FIELD"state":"success","total_count":1,"statuses":[{"context":"ci/ext-status","state":"success"}]}"#;
        pr101_expect_rejected("commits__HEAD__status", &payload.replace("FIELD", field));
    }
}

#[test]
fn pr101_m12_reject_non_array_file_page() {
    pr101_expect_rejected(
        "pulls__11__files",
        r#"{"filename":"docs/pr-main.md","status":"modified"}"#,
    );
}

#[test]
fn pr101_m12_reject_null_row_even_with_one_valid_file() {
    pr101_expect_rejected(
        "pulls__11__files",
        r#"[null,{"filename":"docs/pr-main.md","status":"modified"}]"#,
    );
}

#[test]
fn pr101_m13_failure_without_total_must_not_pass() {
    pr101_expect_rejected(
        "commits__HEAD__status",
        r#"{"sha":"HEAD","state":"failure","statuses":[]}"#,
    );
}

#[test]
fn pr101_m13_unnamed_failed_check_must_not_disappear() {
    pr101_expect_rejected(
        "commits__HEAD__check-runs",
        r#"{"total_count":2,"check_runs":[
            {"id":500,"name":"ci/build-test","app":{"id":15368},"head_sha":"HEAD","status":"completed","conclusion":"success"},
            {"id":501,"app":{"id":15368},"head_sha":"HEAD","status":"completed","conclusion":"failure"}
        ]}"#,
    );
}

#[test]
fn pr101_m13_duplicate_id_cannot_substitute_for_a_missing_check() {
    pr101_expect_rejected(
        "commits__HEAD__check-runs",
        r#"{"total_count":2,"check_runs":[
            {"id":500,"name":"ci/build-test","app":{"id":15368},"head_sha":"HEAD","status":"completed","conclusion":"success"},
            {"id":500,"name":"ci/build-test","app":{"id":15368},"head_sha":"HEAD","status":"completed","conclusion":"success"}
        ]}"#,
    );
}

#[test]
fn pr101b_m13_status_zero_requires_explicit_state() {
    pr101_expect_rejected(
        "commits__HEAD__status",
        r#"{"sha":"HEAD","total_count":0,"statuses":[]}"#,
    );
}

#[test]
fn pr101b_m13_status_count_must_not_undercount_rows() {
    pr101_expect_rejected(
        "commits__HEAD__status",
        r#"{"sha":"HEAD","state":"pending","total_count":0,
            "statuses":[{"context":"build","state":"success"}]}"#,
    );
}

#[test]
fn pr101b_m13_unnamed_failed_status_must_not_disappear() {
    pr101_expect_rejected(
        "commits__HEAD__status",
        r#"{"sha":"HEAD","state":"success","total_count":1,
            "statuses":[{"context":"","state":"failure"}]}"#,
    );
}

#[test]
fn pr101b_m13_repeated_status_cannot_fill_a_missing_context() {
    pr101_expect_rejected(
        "commits__HEAD__status",
        r#"{"sha":"HEAD","state":"success","total_count":2,
            "statuses":[{"id":123,"context":"build","state":"success"},
                        {"id":123,"context":"build","state":"success"}]}"#,
    );
}

#[test]
fn pr101b_m13_no_status_pages_is_not_a_valid_zero_status_page() {
    // The gh mock wraps the empty body in brackets for --slurp, producing [].
    pr101_expect_rejected("commits__HEAD__status", "");
}

// The mock adds the outer --slurp array. Page one has 100 results and
// advertises 101. A contradictory second total cannot certify complete CI.
#[test]
fn pr101c_m13_check_run_pages_must_agree_on_total() {
    let rows = (1..=100)
        .map(|n| {
            format!(
                r#"{{"id":{n},"name":"job{n}","app":{{"id":9}},"head_sha":"HEAD","status":"completed","conclusion":"success"}}"#
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let pages = r#"{"total_count":101,"check_runs":[ROWS]},
        {"total_count":100,"check_runs":[
            {"id":101,"name":"job101","app":{"id":9},"head_sha":"HEAD","status":"completed","conclusion":"success"}
        ]}"#
        .replace("ROWS", &rows);
    pr101_expect_rejected("commits__HEAD__check-runs", &pages);
}

#[test]
fn pr101c_m13_status_pages_cannot_reuse_the_empty_pending_exception() {
    let rows = (1..=100)
        .map(|n| format!(r#"{{"id":{n},"context":"job{n}","state":"success"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let pages = r#"{"sha":"HEAD","state":"success","total_count":101,"statuses":[ROWS]},
        {"sha":"HEAD","state":"pending","total_count":0,"statuses":[
            {"id":101,"context":"job101","state":"success"}
        ]}"#
    .replace("ROWS", &rows);
    pr101_expect_rejected("commits__HEAD__status", &pages);
}

#[test]
fn v29_g4_github_pr_disabled_enforces_review_ledger_when_review_unknown() {
    let tmp = TempDirGuard::new("v29-g4-gh-disabled");
    let mock_bin = tmp.path.join("mock-bin");
    write_mock_gh(&mock_bin, "gh", MOCK_GH_JS);
    let mock_path = prepend_path_env(&mock_bin);

    let slug = "octo/v29-g4";
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    git_in(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://github.com/{slug}.git"),
        ],
    );
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nrequire_ci = false\nrequire_review = true\n",
    );
    git_in(&repo, &["add", ".b3/policy.toml"]);
    git_in(&repo, &["commit", "-qm", "policy disabled require_review"]);
    let main_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(
        &repo,
        &["update-ref", "refs/remotes/origin/main", &main_sha],
    );
    git_in(&repo, &["checkout", "-qb", "feat/g4"]);
    write_lf(&repo.join("docs/note.md"), "change\n");
    git_in(&repo, &["add", "docs/note.md"]);
    git_in(&repo, &["commit", "-qm", "note"]);
    let head_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();

    let fx = tmp.path.join("fx");
    write_premerge_fixtures(
        &fx,
        slug,
        42,
        "main",
        &main_sha,
        "main",
        &main_sha,
        &main_sha,
        "feat/g4",
        &head_sha,
        Some("success"),
        "completed",
        true,
        "clean",
        "docs/note.md",
        slug,
        "pending",
        0,
    );
    let fake_cfg = tmp.path.join("missing-personal-config.toml");
    let test_state_dir = common::default_test_state_dir();
    let env = [
        ("PATH", mock_path.as_str()),
        ("B3_TEST_GH_DIR", fx.to_str().unwrap()),
        ("B3_CONFIG_PERSONAL", fake_cfg.to_str().unwrap()),
        ("B3_STATE_DIR", test_state_dir.to_str().unwrap()),
    ];

    // 1. Omitted --review-status (UNKNOWN) and empty --ledger-path -> MERGE_BLOCKED (exit 1).
    let (c_none, o_none, e_none) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "42",
        ],
        None,
        &env,
        &["B3_GH_BIN"],
    );
    assert_eq!(
        c_none, 1,
        "GitHub PR auto_merge=disabled with UNKNOWN review must block: {o_none}\n{e_none}"
    );
    assert!(
        format!("{o_none}\n{e_none}").contains("MERGE_BLOCKED: review_status=UNKNOWN"),
        "{o_none}\n{e_none}"
    );

    // 2. Omitted --review-status and missing ledger file -> MERGE_BLOCKED: missing_ledger.
    let missing_led = st_path(&repo, "missing-g4.md");
    let (c_miss, o_miss, e_miss) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "42",
            "--ledger-path",
            &missing_led,
        ],
        None,
        &env,
        &["B3_GH_BIN"],
    );
    assert_eq!(c_miss, 1, "{o_miss}\n{e_miss}");
    assert!(
        format!("{o_miss}\n{e_miss}").contains("MERGE_BLOCKED: missing_ledger"),
        "{o_miss}\n{e_miss}"
    );

    // 3. Explicit --review-status PASS (bugbot=off v2.4.1 compat) -> PR_READY (exit 2).
    let (c_pass, o_pass, e_pass) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "42",
            "--review-status",
            "PASS",
        ],
        None,
        &env,
        &["B3_GH_BIN"],
    );
    assert_eq!(c_pass, 2, "{o_pass}\n{e_pass}");
    assert!(
        format!("{o_pass}\n{e_pass}").contains("PR_READY: auto_merge=disabled"),
        "{o_pass}\n{e_pass}"
    );

    // 4. Valid HEAD-bound ledger with omitted --review-status -> PR_READY (exit 2).
    let led = st_path(&repo, "g4-ledger.md");
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led,
                "--base-sha",
                &main_sha,
                "--target-ref",
                "HEAD",
                "--review-independence",
                "INDEPENDENT",
            ],
            None,
            &[
                ("B3_CONFIG_PERSONAL", fake_cfg.to_str().unwrap()),
                ("B3_STATE_DIR", test_state_dir.to_str().unwrap()),
            ],
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led,
                "--target-ref",
                &head_sha,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ],
            None,
            &[
                ("B3_CONFIG_PERSONAL", fake_cfg.to_str().unwrap()),
                ("B3_STATE_DIR", test_state_dir.to_str().unwrap()),
            ],
            &[],
        )
        .0,
        0
    );
    let (c_ok, o_ok, e_ok) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "42",
            "--ledger-path",
            &led,
        ],
        None,
        &env,
        &["B3_GH_BIN"],
    );
    assert_eq!(c_ok, 2, "{o_ok}\n{e_ok}");
    assert!(
        format!("{o_ok}\n{e_ok}").contains("PR_READY: auto_merge=disabled"),
        "{o_ok}\n{e_ok}"
    );

    // Explicit native exhaustion is a blocker even after previously ready
    // evidence. The readiness observation cannot restore budget or authority.
    let (rc, out, err) = run_b3_env(
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led,
            "--budget-status",
            "EXHAUSTED",
        ],
        None,
        &[
            ("B3_CONFIG_PERSONAL", fake_cfg.to_str().unwrap()),
            ("B3_STATE_DIR", test_state_dir.to_str().unwrap()),
        ],
        &[],
    );
    assert_eq!(rc, 0, "{out}\n{err}");
    let exhausted = fs::read(&led).unwrap();
    let (rc, out, err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "42",
            "--ledger-path",
            &led,
        ],
        None,
        &env,
        &["B3_GH_BIN"],
    );
    let blocked = format!("{out}\n{err}");
    assert_eq!(rc, 1, "{blocked}");
    assert!(
        blocked.contains("MERGE_BLOCKED: ledger_check_failed")
            && blocked.contains("budget exhausted"),
        "{blocked}"
    );
    assert!(!blocked.contains("PR_READY:"));
    assert_eq!(fs::read(&led).unwrap(), exhausted);
}

#[test]
fn v29_r003_local_disabled_feature_branch_rejects_narrow_intermediate_ledger_when_base_omitted() {
    let tmp = TempDirGuard::new("v29-r003-local-base");
    let repo = tmp.path.join("repo");
    common::init_git_repo(&repo);
    write_lf(&repo.join(".gitignore"), ".b3/*\n!.b3/policy.toml\n");
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nrequire_review = true\nrequire_ci = false\n",
    );
    write_lf(&repo.join("docs/a.md"), "base\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "base"]);
    let main_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    git_in(&repo, &["checkout", "-qb", "feat/r003"]);
    write_lf(&repo.join("docs/a.md"), "step1\n");
    git_in(&repo, &["add", "docs/a.md"]);
    git_in(&repo, &["commit", "-qm", "step1"]);
    let mid_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    write_lf(&repo.join("docs/b.md"), "step2\n");
    git_in(&repo, &["add", "docs/b.md"]);
    git_in(&repo, &["commit", "-qm", "step2"]);

    let fake_cfg = tmp.path.join("config.toml");
    write_lf(&fake_cfg, "[review]\nbugbot = \"off\"\n");
    let test_state_dir = common::default_test_state_dir();
    let env = [
        ("B3_CONFIG_PERSONAL", fake_cfg.to_str().unwrap()),
        ("B3_STATE_DIR", test_state_dir.to_str().unwrap()),
    ];
    let r_str = repo.to_str().unwrap();
    let led_mid = st_path(&repo, "r003-mid-ledger.md");

    // Ledger covers only mid_sha..HEAD (hiding step1 from main_sha..mid_sha).
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_mid,
                "--base-sha",
                &mid_sha,
                "--target-ref",
                "HEAD",
                "--review-independence",
                "INDEPENDENT",
            ],
            None,
            &env,
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_mid,
                "--target-ref",
                &git_in(&repo, &["rev-parse", "HEAD"]),
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ],
            None,
            &env,
            &[],
        )
        .0,
        0
    );

    // Omitting --base-sha on feat/r003 off main must still reject the narrow ledger (ledger_target_mismatch).
    let (c_bad, o_bad, e_bad) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--local-only",
            "--target-branch",
            "main",
            "--ledger-path",
            &led_mid,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(c_bad, 1, "narrow ledger must block: {o_bad}\n{e_bad}");
    assert!(
        format!("{o_bad}\n{e_bad}").contains("MERGE_BLOCKED: ledger_target_mismatch"),
        "{o_bad}\n{e_bad}"
    );

    // PR103: supplying the ledger's narrower base must not override an explicit target.
    let (narrow, out, err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--local-only",
            "--target-branch",
            "main",
            "--base-sha",
            &mid_sha,
            "--ledger-path",
            &led_mid,
        ],
        None,
        &env,
        &[],
    );
    let msg = format!("{out} {err}");
    assert_eq!(narrow, 1, "step1 was never reviewed: {msg}");
    assert!(
        msg.contains("MERGE_BLOCKED: base_sha_mismatch")
            || msg.contains("MERGE_BLOCKED: ledger_target_mismatch"),
        "{msg}"
    );

    // Full main_sha..HEAD ledger with omitted --base-sha passes PR_READY (exit 2).
    let led_full = st_path(&repo, "r003-full-ledger.md");
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_full,
                "--base-sha",
                &main_sha,
                "--target-ref",
                "HEAD",
                "--review-independence",
                "INDEPENDENT",
            ],
            None,
            &env,
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_full,
                "--target-ref",
                &git_in(&repo, &["rev-parse", "HEAD"]),
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ],
            None,
            &env,
            &[],
        )
        .0,
        0
    );
    let (c_ok, o_ok, e_ok) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--local-only",
            "--target-branch",
            "main",
            "--ledger-path",
            &led_full,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(c_ok, 2, "{o_ok}\n{e_ok}");
    assert!(
        format!("{o_ok}\n{e_ok}").contains("PR_READY: auto_merge=disabled"),
        "{o_ok}\n{e_ok}"
    );

    // Sibling F02 paths: --main-ref, omitted --target-branch, and --review-status PASS
    // must ALL reject a narrower --base-sha on a feature branch.
    for extra in [
        vec![
            "--main-ref",
            "main",
            "--base-sha",
            &mid_sha,
            "--ledger-path",
            &led_mid,
        ],
        vec!["--base-sha", &mid_sha, "--ledger-path", &led_mid],
        vec![
            "--target-branch",
            "main",
            "--base-sha",
            &mid_sha,
            "--review-status",
            "PASS",
        ],
    ] {
        let mut args = vec![
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--local-only",
        ];
        args.extend(extra);
        let (rc, o_s, e_s) = run_b3_env(&args, None, &env, &[]);
        let msg_s = format!("{o_s} {e_s}");
        assert_eq!(rc, 1, "narrow base must fail closed ({args:?}): {msg_s}");
        assert!(
            msg_s.contains("MERGE_BLOCKED: base_sha_mismatch"),
            "expected base_sha_mismatch ({args:?}): {msg_s}"
        );
    }

    // R4: require_ci=true + --review-status PASS + no --receipt-path must NOT accept
    // a wrong-base (narrow intermediate) ledger as CI evidence.
    let tmp_ci = TempDirGuard::new("pr103-r4-ci-base");
    let repo_ci = tmp_ci.path.join("repo");
    common::init_git_repo(&repo_ci);
    write_lf(&repo_ci.join(".gitignore"), ".b3/*\n!.b3/policy.toml\n");
    write_lf(
        &repo_ci.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nrequire_review = true\nrequire_ci = true\n",
    );
    write_lf(&repo_ci.join("docs/base.md"), "base\n");
    git_in(&repo_ci, &["add", "."]);
    git_in(&repo_ci, &["commit", "-qm", "base"]);
    let cfg_ci = tmp_ci.path.join("config.toml");
    write_lf(&cfg_ci, "[review]\nbugbot = \"off\"\n");
    let sd_ci = common::default_test_state_dir();
    let env_ci = [
        ("B3_CONFIG_PERSONAL", cfg_ci.to_str().unwrap()),
        ("B3_STATE_DIR", sd_ci.to_str().unwrap()),
    ];
    let rc_s = repo_ci.to_str().unwrap();
    git_in(&repo_ci, &["checkout", "-qb", "feat/r4"]);
    write_lf(&repo_ci.join("src/s1.rs"), "pub fn s1() -> i32 { 1 }\n");
    git_in(&repo_ci, &["add", "src/s1.rs"]);
    git_in(&repo_ci, &["commit", "-qm", "s1"]);
    let mid_ci = git_in(&repo_ci, &["rev-parse", "HEAD"]);
    write_lf(&repo_ci.join("src/s2.rs"), "pub fn s2() -> i32 { 2 }\n");
    git_in(&repo_ci, &["add", "src/s2.rs"]);
    git_in(&repo_ci, &["commit", "-qm", "s2"]);
    let r4_rcpt = st_path(&repo_ci, "r4.verify");
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                rc_s,
                "--receipt-path",
                &r4_rcpt,
                "--task-id",
                "U01",
                "--scope",
                "full",
                "--verify-cmd",
                "echo ok",
            ],
            None,
            &env_ci,
            &[],
        )
        .0,
        0
    );
    let r4_led = st_path(&repo_ci, "r4-mid-ledger.md");
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                rc_s,
                "--ledger-path",
                &r4_led,
                "--base-sha",
                &mid_ci,
                "--target-ref",
                "HEAD",
                "--review-independence",
                "INDEPENDENT",
            ],
            None,
            &env_ci,
            &[],
        )
        .0,
        0
    );
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                rc_s,
                "--ledger-path",
                &r4_led,
                "--target-ref",
                &git_in(&repo_ci, &["rev-parse", "HEAD"]),
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--receipt-path",
                &r4_rcpt,
            ],
            None,
            &env_ci,
            &[],
        )
        .0,
        0
    );
    let (r4_c, r4_o, r4_e) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            rc_s,
            "--local-only",
            "--target-branch",
            "main",
            "--review-status",
            "PASS",
            "--ledger-path",
            &r4_led,
        ],
        None,
        &env_ci,
        &[],
    );
    assert_eq!(
        r4_c, 1,
        "R4: wrong-base ledger must not satisfy require_ci: {r4_o} {r4_e}"
    );
    assert!(
        format!("{r4_o} {r4_e}").contains("MERGE_BLOCKED:"),
        "{r4_o} {r4_e}"
    );
}

#[test]
fn v299_t020_pr_ready_attribution_preserves_gate_boundaries() {
    let tmp = TempDirGuard::new("v299-t020-ready");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nrequire_review = false\nrequire_ci = false\nprotected_paths = []\n",
    );
    git_in(&repo, &["add", ".b3/policy.toml"]);
    git_in(&repo, &["commit", "-qm", "disabled optional policy"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(&repo, &["checkout", "-qb", "feat/readiness"]);
    write_lf(&repo.join("docs/note.md"), "change\n");
    git_in(&repo, &["add", "docs/note.md"]);
    git_in(&repo, &["commit", "-qm", "candidate"]);
    let head = git_in(&repo, &["rev-parse", "HEAD"]);
    let r = repo.to_str().unwrap();

    let local = |extra: &[&str]| {
        let mut args = vec![
            "guard",
            "merge-policy-check",
            "--repo-root",
            r,
            "--local-only",
        ];
        args.extend_from_slice(extra);
        run_b3(&args)
    };
    let (rc, out, err) = local(&[
        "--target-ref",
        "refs/heads/main",
        "--base-sha",
        &base,
        "--head-sha",
        &head,
    ]);
    let local_text = format!("{out}\n{err}");
    assert_eq!(rc, 2, "{local_text}");
    for field in [
        "PR_READY: auto_merge=disabled",
        "mode=local provider=NOT_CHECKED",
        "target_anchor=refs/heads/main",
        "head_ref=refs/heads/feat/readiness",
        "hosted_ci=NOT_CHECKED",
        "mergeable=NOT_CHECKED",
        "local_ci_required=false local_ci=NOT_REQUIRED",
        "merge_authority=NOT_GRANTED",
    ] {
        assert!(local_text.contains(field), "missing {field}: {local_text}");
    }
    assert!(
        local_text.contains(&format!("target_sha={base}")),
        "{local_text}"
    );
    assert!(
        local_text.contains(&format!("head_sha={head}")),
        "{local_text}"
    );
    assert!(!local_text.contains("MERGE_AUTHORIZED"));

    let (rc, out, err) = local(&[]);
    let unbound = format!("{out}\n{err}");
    assert_eq!(rc, 2, "{unbound}");
    assert!(
        unbound.contains("target_anchor=UNKNOWN target_sha=UNKNOWN"),
        "{unbound}"
    );
    assert!(unbound.contains("provider=NOT_CHECKED"), "{unbound}");

    let (rc, out, err) = local(&["--target-ref", "refs/heads/main", "--head-sha", &base]);
    assert_eq!(rc, 1, "{out}\n{err}");
    assert!(format!("{out}\n{err}").contains("head_sha_mismatch"));

    // A real local receipt does not become hosted CI or merge authorization.
    let receipt = st_path(&repo, "v299-t020.verify");
    let (rc, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &receipt,
        "--scope",
        "full",
    ]);
    assert_eq!(rc, 0, "{out}\n{err}");
    let (rc, out, err) = local(&[
        "--target-ref",
        "refs/heads/main",
        "--receipt-path",
        &receipt,
    ]);
    let receipt_text = format!("{out}\n{err}");
    assert_eq!(rc, 2, "{receipt_text}");
    assert!(
        receipt_text.contains("local_ci_required=false local_ci=VALIDATED"),
        "{receipt_text}"
    );
    assert!(
        receipt_text.contains("hosted_ci=NOT_CHECKED"),
        "{receipt_text}"
    );

    let mock_bin = tmp.path.join("mock-bin");
    write_mock_gh(&mock_bin, "gh", MOCK_GH_JS);
    let mock_path = prepend_path_env(&mock_bin);
    let slug = "octo/t020-ready";
    git_in(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://github.com/{slug}.git"),
        ],
    );
    git_in(&repo, &["update-ref", "refs/remotes/origin/main", &base]);
    let fx = tmp.path.join("fx");
    let fixtures = |conc, status, live_base: &str| {
        write_premerge_fixtures(
            &fx,
            slug,
            42,
            "main",
            &base,
            "main",
            &base,
            live_base,
            "feat/readiness",
            &head,
            conc,
            status,
            true,
            "unknown",
            "docs/note.md",
            slug,
            "pending",
            0,
        );
        let pr = fx.join("repos__octo__t020-ready__pulls__42.json");
        let raw = fs::read_to_string(&pr).unwrap();
        write_lf(
            &pr,
            &raw.replace("\"mergeable\":true", "\"mergeable\":null"),
        );
    };
    fixtures(None, "none", &base);
    let fake_cfg = tmp.path.join("missing-personal-config.toml");
    let test_state_dir = common::default_test_state_dir();
    let env = [
        ("PATH", mock_path.as_str()),
        ("B3_TEST_GH_DIR", fx.to_str().unwrap()),
        ("B3_CONFIG_PERSONAL", fake_cfg.to_str().unwrap()),
        ("B3_STATE_DIR", test_state_dir.to_str().unwrap()),
    ];
    let github = |extra: &[&str]| {
        let mut args = vec![
            "guard",
            "merge-policy-check",
            "--repo-root",
            r,
            "--pr-number",
            "42",
        ];
        args.extend_from_slice(extra);
        run_b3_env(&args, None, &env, &[])
    };
    let (rc, out, err) = github(&["--base-sha", &base, "--head-sha", &head]);
    let gh = format!("{out}\n{err}");
    assert_eq!(rc, 2, "{gh}");
    for field in [
        "PR_READY: auto_merge=disabled",
        "mode=github provider=READBACK",
        "pr=octo/t020-ready#42",
        "target_ref=main",
        "head_ref=feat/readiness",
        "hosted_ci_required=false hosted_ci=UNKNOWN",
        "mergeable=UNKNOWN",
        "local_ci=NOT_CHECKED",
        "merge_authority=NOT_GRANTED",
    ] {
        assert!(gh.contains(field), "missing {field}: {gh}");
    }
    assert!(gh.contains(&format!("target_sha={base}")), "{gh}");
    assert!(gh.contains(&format!("head_sha={head}")), "{gh}");
    assert!(!gh.contains("MERGE_AUTHORIZED"));

    // Optional UNKNOWN is different from required UNKNOWN or observed FAIL.
    let (rc, out, err) = github(&["--require-remote-ci"]);
    assert_eq!(rc, 1, "{out}\n{err}");
    assert!(format!("{out}\n{err}").contains("MERGE_BLOCKED: ci_status=UNKNOWN"));
    fixtures(Some("failure"), "completed", &base);
    let (rc, out, err) = github(&[]);
    assert_eq!(rc, 1, "{out}\n{err}");
    assert!(format!("{out}\n{err}").contains("MERGE_BLOCKED: ci_status=FAIL"));

    fixtures(None, "none", &head);
    let (rc, out, err) = github(&[]);
    assert_eq!(rc, 1, "{out}\n{err}");
    assert!(format!("{out}\n{err}").contains("target_branch_moved"));

    // Provider unavailability remains a distinct non-ready RC2 outcome.
    fixtures(None, "none", &base);
    write_lf(
        &fx.join("repos__octo__t020-ready__pulls__42.err"),
        "HTTP 502 Bad Gateway\n",
    );
    let (rc, out, err) = github(&[]);
    let unavailable = format!("{out}\n{err}");
    assert_eq!(rc, 2, "{unavailable}");
    assert!(
        unavailable.contains("PROVIDER_UNAVAILABLE:") && !unavailable.contains("PR_READY:"),
        "{unavailable}"
    );

    // Changed HEAD invalidates the original local receipt, not provider status.
    write_lf(&repo.join("docs/note.md"), "changed again\n");
    git_in(&repo, &["add", "docs/note.md"]);
    git_in(&repo, &["commit", "-qm", "new candidate"]);
    let (rc, out, err) = local(&[
        "--target-ref",
        "refs/heads/main",
        "--receipt-path",
        &receipt,
    ]);
    let stale = format!("{out}\n{err}");
    assert_eq!(rc, 1, "{stale}");
    assert!(
        stale.contains("MERGE_BLOCKED: ci_evidence_") && !stale.contains("PR_READY:"),
        "{stale}"
    );
}
