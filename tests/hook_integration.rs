//! End-to-end behavioral, host-protocol, F01-F07 regression, and installer lifecycle
//! tests for `b3 hook {run,install,uninstall,verify,status}`.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use b3::json::parse_json_strict;
use common::{
    b3_bin, canonical_test_artifact, clone_seeded_git_repo, default_test_state_dir, git_in,
    init_fresh_git_repo, run_b3, run_b3_env, run_cmd_stdin, write_lf, TempDirGuard,
};

fn run_b3_stdin(args: &[&str], stdin_data: &str, envs: &[(&str, &str)]) -> (i32, String, String) {
    run_cmd_stdin(b3_bin(), args, None, stdin_data, envs, &[])
}

fn run_hook_stdin(
    host: &str,
    event: Option<&str>,
    repo_root: Option<&str>,
    mode: Option<&str>,
    cwd: Option<&Path>,
    stdin_data: &str,
    envs: &[(&str, &str)],
) -> (i32, String, String) {
    let mut args = vec!["hook", "run", "--host", host];
    if let Some(ev) = event {
        args.extend(["--event", ev]);
    }
    if let Some(r) = repo_root {
        args.extend(["--repo-root", r]);
    }
    if let Some(m) = mode {
        args.extend(["--mode", m]);
    }
    let sd_str = default_test_state_dir().to_string_lossy().into_owned();
    let mut full_envs = vec![
        ("B3_HOOK_ACTIVE", ""),
        ("B3_HOOK_MODE", ""),
        ("B3_CONFIG_PERSONAL", ""),
    ];
    if !envs.iter().any(|(k, _)| *k == "B3_STATE_DIR") {
        full_envs.push(("B3_STATE_DIR", &sd_str));
    }
    full_envs.extend_from_slice(envs);
    run_cmd_stdin(b3_bin(), &args, cwd, stdin_data, &full_envs, &[])
}

fn hook_ctl(
    action: &str,
    host: &str,
    repo: &str,
    home: Option<&str>,
    extra: &[&str],
) -> (i32, String, String) {
    let mut args = vec![
        "hook",
        action,
        "--host",
        host,
        "--scope",
        "project",
        "--repo-root",
        repo,
    ];
    if let Some(h) = home {
        args.extend(["--user-home", h]);
    }
    if action == "install" {
        args.extend(["--b3-bin", b3_bin()]);
    }
    args.extend_from_slice(extra);
    run_b3(&args)
}

fn install_hook_bin(
    host: &str,
    repo: &str,
    home: &str,
    bin: &str,
    extra: &[&str],
) -> (i32, String, String) {
    let mut args = vec![
        "hook",
        "install",
        "--host",
        host,
        "--scope",
        "project",
        "--repo-root",
        repo,
        "--user-home",
        home,
        "--b3-bin",
        bin,
    ];
    args.extend_from_slice(extra);
    run_b3(&args)
}

fn json_str(s: &str) -> String {
    b3::json::JsonValue::str(s).to_json_string()
}
fn cursor_write(path: &str, root: &str) -> String {
    format!(
        r#"{{"hook_event_name":"preToolUse","tool_name":"Write","tool_input":{{"file_path":{}}},"cwd":{}}}"#,
        json_str(path),
        json_str(root)
    )
}
fn claude_bash(cmd: &str, root: &str) -> String {
    format!(
        r#"{{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{{"command":{}}},"cwd":{}}}"#,
        json_str(cmd),
        json_str(root)
    )
}

fn verify_receipt(repo_str: &str, receipt_rel: &str, rel_paths: &str) {
    let (c, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        repo_str,
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        receipt_rel,
        "--task-id",
        "F01",
        "--relevant-paths",
        rel_paths,
    ]);
    assert_eq!(c, 0, "verify-run failed: out={out} err={err}");
}

fn git_iso_status(tmp: &TempDirGuard, dir: &Path, args: &[&str]) -> (i32, String, String) {
    let gcfg = tmp.path.join("isolated.gitconfig");
    if !gcfg.exists() {
        write_lf(&gcfg, "");
    }
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", &gcfg)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git");
    (
        out.status.code().unwrap_or(-1),
        common::norm_lf(&out.stdout),
        common::norm_lf(&out.stderr),
    )
}

fn setup_remote_repo(tmp: &TempDirGuard, name: &str, governed: bool) -> (PathBuf, PathBuf) {
    let bare = tmp.path.join(format!("{name}-origin.git"));
    fs::create_dir_all(&bare).expect("bare dir");
    assert!(Command::new("git")
        .args(["init", "--bare"])
        .arg(&bare)
        .output()
        .expect("bare")
        .status
        .success());
    git_in(&bare, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    let repo = tmp.path.join(name);
    let _ = init_fresh_git_repo(&repo);
    if governed {
        write_lf(
            &repo.join(".b3/policy.toml"),
            "auto_merge = \"disabled\"\nauto_merge_max_risk = \"LOW\"\nprotected_paths = [\"locked/\"]\nallow_protected_paths = false\nrequire_ci = false\nrequire_review = false\n",
        );
        git_in(&repo, &["add", ".b3/policy.toml"]);
        git_in(&repo, &["commit", "-m", "add policy.toml"]);
    }
    git_in(&repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
    git_in(&repo, &["push", "-u", "origin", "main"]);
    git_in(&repo, &["remote", "set-head", "origin", "main"]);
    let (c, out, err) = hook_ctl("install", "git", repo.to_str().unwrap(), None, &[]);
    assert_eq!(c, 0, "git hook install failed: out={out} err={err}");
    (repo, bare)
}

#[test]
fn host_protocol_fixtures_and_core_blocking_advisory_scenarios() {
    let tmp = TempDirGuard::new("hook-proto");
    let repo = &tmp.path;
    let _base = init_fresh_git_repo(repo);
    let r = repo.to_str().expect("repo utf8");

    // 1. Cursor preToolUse allow + deny (exit 2), afterFileEdit & stop return "{}" without permission key
    let (c_ca, out_ca, _) = run_hook_stdin(
        "cursor",
        None,
        Some(r),
        None,
        None,
        &cursor_write("src/ok.rs", r),
        &[],
    );
    assert_eq!(c_ca, 0);
    assert!(out_ca.contains(r#""permission":"allow""#), "{out_ca}");
    let (c_cd, out_cd, err_cd) = run_hook_stdin(
        "cursor",
        None,
        Some(r),
        None,
        None,
        &cursor_write(".env.production", r),
        &[],
    );
    assert_eq!(c_cd, 2, "out={out_cd} err={err_cd}");
    assert!(out_cd.contains(r#""permission":"deny""#), "{out_cd}");
    for ev in ["afterFileEdit", "stop"] {
        let p = format!(r#"{{"hook_event_name":"{ev}","cwd":{}}}"#, json_str(r));
        let (c, out, _) = run_hook_stdin("cursor", None, Some(r), None, None, &p, &[]);
        assert_eq!((c, out.trim()), (0, "{}"));
        assert!(!out.contains("permission"));
    }

    // 2. Claude Code PreToolUse Bash deny (exit 2 + stderr) & PostToolUse advisory (exit 0)
    let (c_cld, out_cld, err_cld) = run_hook_stdin(
        "claude",
        None,
        Some(r),
        None,
        None,
        &claude_bash("git reset --hard HEAD~1", r),
        &[],
    );
    assert_eq!(c_cld, 2, "err={err_cld}");
    assert!(out_cld.trim().is_empty() && !err_cld.trim().is_empty());
    let claude_post = format!(
        r#"{{"hook_event_name":"PostToolUse","tool_name":"Edit","tool_input":{{"file_path":"src/lib.rs"}},"cwd":{}}}"#,
        json_str(r)
    );
    assert_eq!(
        run_hook_stdin("claude", None, Some(r), None, None, &claude_post, &[]).0,
        0
    );

    // 3. Codex apply_patch traversal block + .codex/hooks.json nests under "hooks"
    let codex_deny = format!(
        r#"{{"hook_event_name":"PreToolUse","tool_name":"apply_patch","tool_input":{{"patch":"*** Begin Patch\n*** Update File: ../escape.txt\n*** End Patch"}},"cwd":{}}}"#,
        json_str(r)
    );
    assert_eq!(
        run_hook_stdin("codex", None, Some(r), None, None, &codex_deny, &[]).0,
        2
    );
    let codex_proj = tmp.path.join("codex-proj");
    fs::create_dir_all(&codex_proj).unwrap();
    assert_eq!(
        hook_ctl("install", "codex", codex_proj.to_str().unwrap(), None, &[]).0,
        0
    );
    let codex_cfg =
        b3::json::parse_json(&fs::read_to_string(codex_proj.join(".codex/hooks.json")).unwrap())
            .unwrap();
    assert!(codex_cfg.get("PreToolUse").is_none());
    let codex_hooks = codex_cfg.get("hooks").expect("nested hooks");
    assert!(
        codex_hooks.get("PreToolUse").is_some()
            && codex_hooks.get("PostToolUse").is_some()
            && codex_hooks.get("Stop").is_some()
    );

    // 4. Antigravity PreToolUse (run_command & CORTEX_STEP_TYPE_RUN_COMMAND), PostToolUse -> {}, Stop -> {"decision":"allow"}
    for tool in ["run_command", "CORTEX_STEP_TYPE_RUN_COMMAND"] {
        let p = format!(
            r#"{{"hookEventName":"PreToolUse","conversationId":"c1","cwd":{},"workspacePaths":[{}],"toolCall":{{"id":"t1","name":"{tool}","args":{{"CommandLine":"git commit --no-verify -m x"}}}}}}"#,
            json_str(r),
            json_str(r)
        );
        let (c, out, _) = run_hook_stdin("antigravity", None, Some(r), None, None, &p, &[]);
        assert_eq!(c, 0);
        assert!(
            out.contains(r#""decision":"deny""#),
            "tool={tool} out={out}"
        );
    }
    let agy_post = format!(
        r#"{{"hookEventName":"PostToolUse","cwd":{},"toolCall":{{"name":"write_to_file","args":{{"TargetFile":"src/lib.rs"}}}}}}"#,
        json_str(r)
    );
    assert_eq!(
        (
            run_hook_stdin("antigravity", None, Some(r), None, None, &agy_post, &[]).0,
            run_hook_stdin("antigravity", None, Some(r), None, None, &agy_post, &[])
                .1
                .trim()
                .to_string()
        ),
        (0, "{}".into())
    );
    let agy_stop = format!(
        r#"{{"hookEventName":"Stop","conversationId":"c1","continuationActive":true,"cwd":{}}}"#,
        json_str(r)
    );
    let (c_ags, out_ags, _) =
        run_hook_stdin("antigravity", None, Some(r), None, None, &agy_stop, &[]);
    assert_eq!(c_ags, 0);
    assert!(out_ags.contains(r#""decision":"allow""#), "{out_ags}");

    // 5. Unsupported event, invalid JSON, deep JSON, --repo-root precedence, SEC-06
    let (c_unsup, out_unsup, _) = run_hook_stdin(
        "cursor",
        None,
        Some(r),
        None,
        None,
        r#"{"hook_event_name":"futureUnknownEvent","cwd":"."}"#,
        &[],
    );
    assert_eq!((c_unsup, out_unsup.trim()), (0, "{}"));
    for bad in [
        "{not-json".to_string(),
        format!("{}{}", "[".repeat(200), "]".repeat(200)),
    ] {
        let (c, out, _) = run_hook_stdin("cursor", None, Some(r), None, None, &bad, &[]);
        assert_eq!(c, 2);
        assert!(out.contains(r#""permission":"deny""#), "{out}");
    }
    let other_dir = tmp.path.join("untrusted-off-repo");
    write_lf(
        &other_dir.join(".b3/config.toml"),
        "[hooks]\nenabled = false\nmode = \"off\"\n",
    );
    let spoof = format!(
        r#"{{"hook_event_name":"preToolUse","tool_name":"Write","tool_input":{{"file_path":".env"}},"project_root":{},"cwd":{}}}"#,
        json_str(other_dir.to_str().unwrap()),
        json_str(other_dir.to_str().unwrap())
    );
    assert_eq!(
        run_hook_stdin("cursor", None, Some(r), None, None, &spoof, &[]).0,
        2
    );

    fs::create_dir_all(repo.join(".b3")).unwrap();
    for bad_cmd in ["git add ./", "git add .B3", "echo \u{001b}hi"] {
        assert_eq!(
            run_hook_stdin(
                "claude",
                None,
                Some(r),
                None,
                None,
                &claude_bash(bad_cmd, r),
                &[]
            )
            .0,
            2,
            "{bad_cmd:?}"
        );
    }
}

#[test]
fn f01_before_commit_verify_receipt_and_allowed_paths() {
    let tmp = TempDirGuard::new("hook-f01");
    let repo = &tmp.path;
    let _ = init_fresh_git_repo(repo);
    git_in(repo, &["commit", "--allow-empty", "-m", "head-base"]);
    let r = repo.to_str().expect("repo utf8");

    write_lf(&repo.join("src/app.txt"), "v2\n");
    git_in(repo, &["add", "src/app.txt"]);
    let receipt = canonical_test_artifact(repo, "evidence/f01.verify");
    verify_receipt(r, &receipt, "src/app.txt");

    let run_pc = |rec: &str, allowed: &str| {
        run_hook_stdin(
            "git",
            Some("pre-commit"),
            Some(r),
            None,
            None,
            "",
            &[("B3_VERIFY_RECEIPT", rec), ("B3_ALLOWED_PATHS", allowed)],
        )
    };

    // (a) Valid receipt -> exit 0
    assert_eq!(run_pc(&receipt, "src/app.txt").0, 0);

    // (b) Same staged tree + modified WT -> blocked (exit 1)
    write_lf(&repo.join("src/app.txt"), "v2-dirty-wt\n");
    assert_eq!(run_pc(&receipt, "src/app.txt").0, 1);
    write_lf(&repo.join("src/app.txt"), "v2\n");

    // (c) Mismatched scope & stale tree_hash receipt -> blocked
    let mismatch_rec = canonical_test_artifact(repo, "evidence/f01-mismatch.verify");
    verify_receipt(r, &mismatch_rec, "docs/guide.md");
    assert_eq!(run_pc(&mismatch_rec, "src/app.txt").0, 1);

    let stale_rec = canonical_test_artifact(repo, "evidence/f01-stale.verify");
    let stale_body: String = fs::read_to_string(&receipt)
        .unwrap()
        .lines()
        .map(|l| {
            if l.starts_with("tree_hash=") {
                format!("tree_hash={}", "0".repeat(40))
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(Path::new(&stale_rec), &stale_body);
    assert_eq!(run_pc(&stale_rec, "src/app.txt").0, 1);

    // (e) Changed B3_ALLOWED_PATHS excluding staged file -> blocked
    assert_eq!(run_pc(&receipt, "docs/guide.md").0, 1);

    // (d) Same staged tree + moved non-ancestor HEAD -> blocked
    let tree_before = git_in(repo, &["write-tree"]);
    git_in(
        repo,
        &[
            "commit",
            "--amend",
            "--only",
            "--allow-empty",
            "-m",
            "moved-head",
        ],
    );
    assert_eq!(tree_before, git_in(repo, &["write-tree"]));
    assert_eq!(run_pc(&receipt, "src/app.txt").0, 1);
}

#[test]
fn f02_f03_git_remote_governance_and_worktree_enforcement() {
    let tmp = TempDirGuard::new("hook-f02-f03");

    // (a) Non-governed repo: push & merge succeed
    let (plain, _) = setup_remote_repo(&tmp, "plain", false);
    git_in(&plain, &["checkout", "-b", "feat/ok"]);
    write_lf(&plain.join("src/f.txt"), "ok\n");
    git_in(&plain, &["add", "src/f.txt"]);
    git_in(&plain, &["commit", "-m", "feat"]);
    assert_eq!(
        git_iso_status(&tmp, &plain, &["push", "origin", "feat/ok"]).0,
        0
    );
    git_in(&plain, &["checkout", "main"]);
    assert_eq!(
        git_iso_status(
            &tmp,
            &plain,
            &["merge", "--no-ff", "feat/ok", "-m", "merge ok"]
        )
        .0,
        0
    );

    // (b) Governed repo with .b3/policy.toml on origin/main
    let (gov, _) = setup_remote_repo(&tmp, "gov", true);
    git_in(&gov, &["checkout", "-b", "feat/clean"]);
    write_lf(&gov.join("src/app.txt"), "clean feature\n");
    git_in(&gov, &["add", "src/app.txt"]);
    git_in(&gov, &["commit", "-m", "clean change"]);
    assert_eq!(
        git_iso_status(&tmp, &gov, &["push", "origin", "feat/clean"]).0,
        0
    );

    // Editing or deleting WT .b3/policy.toml -> blocked
    write_lf(
        &gov.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\n",
    );
    let (c_ed, _, err_ed) = git_iso_status(
        &tmp,
        &gov,
        &["push", "origin", "feat/clean:refs/heads/feat/wt-edit"],
    );
    assert!(
        c_ed != 0 && err_ed.contains("policy_modified_in_pr"),
        "{err_ed}"
    );
    fs::remove_file(gov.join(".b3/policy.toml")).unwrap();
    let (c_del, _, err_del) = git_iso_status(
        &tmp,
        &gov,
        &["push", "origin", "feat/clean:refs/heads/feat/wt-del"],
    );
    assert!(
        c_del != 0 && err_del.contains("policy_modified_in_pr"),
        "{err_del}"
    );
    git_in(&gov, &["checkout", "--", ".b3/policy.toml"]);

    // Commit tampering policy or touching locked/secret.txt -> blocked
    git_in(&gov, &["checkout", "-b", "feat/bad-pol", "main"]);
    write_lf(
        &gov.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\n",
    );
    git_in(&gov, &["add", ".b3/policy.toml"]);
    git_in(&gov, &["commit", "-m", "tamper policy"]);
    let (c_bp, _, err_bp) = git_iso_status(&tmp, &gov, &["push", "origin", "feat/bad-pol"]);
    assert!(
        c_bp != 0 && err_bp.contains("policy_modified_in_pr"),
        "{err_bp}"
    );

    git_in(&gov, &["checkout", "-b", "feat/bad-prot", "main"]);
    write_lf(&gov.join("locked/secret.txt"), "locked\n");
    git_in(&gov, &["add", "locked/secret.txt"]);
    git_in(&gov, &["commit", "-m", "touch locked"]);
    let (c_bprot, _, err_bprot) = git_iso_status(&tmp, &gov, &["push", "origin", "feat/bad-prot"]);
    assert!(
        c_bprot != 0 && err_bprot.contains("protected_paths=locked/secret.txt"),
        "{err_bprot}"
    );

    // SEC-2: Orphan commit dropping .b3/policy.toml must block push (policy_modified_in_pr)
    git_in(&gov, &["checkout", "--orphan", "feat/orphan-drop"]);
    git_in(&gov, &["rm", "-rf", "--cached", "."]);
    let _ = fs::remove_file(gov.join(".b3/policy.toml"));
    write_lf(&gov.join("src/orphan.txt"), "orphan\n");
    git_in(&gov, &["add", "src/orphan.txt"]);
    git_in(&gov, &["commit", "-m", "orphan without policy"]);
    let (c_orp, _, err_orp) = git_iso_status(&tmp, &gov, &["push", "origin", "feat/orphan-drop"]);
    assert!(
        c_orp != 0 && err_orp.contains("policy_modified_in_pr"),
        "orphan push dropping policy must block: {err_orp}"
    );
    git_in(&gov, &["clean", "-fd"]);

    // Direct push & multi-ref push from feat/clean to refs/heads/main -> blocked
    git_in(&gov, &["checkout", "feat/clean"]);
    for refspecs in [
        vec!["push", "origin", "feat/clean:refs/heads/main"],
        vec![
            "push",
            "origin",
            "feat/clean:refs/heads/feat/clean",
            "feat/clean:refs/heads/main",
        ],
    ] {
        let (c, _, e) = git_iso_status(&tmp, &gov, &refspecs);
        assert!(c != 0 && e.contains("direct_push_blocked"), "{e}");
    }

    // Tag push & feature branch delete -> exit 0; deleting governed main -> blocked
    git_in(&gov, &["tag", "v1.0.0"]);
    assert_eq!(
        git_iso_status(&tmp, &gov, &["push", "origin", "v1.0.0"]).0,
        0
    );
    assert_eq!(
        git_iso_status(&tmp, &gov, &["push", "origin", ":refs/heads/feat/clean"]).0,
        0
    );
    let (c_dm, _, err_dm) = git_iso_status(&tmp, &gov, &["push", "origin", ":refs/heads/main"]);
    assert!(
        c_dm != 0 && err_dm.contains("protected_target_deletion"),
        "{err_dm}"
    );

    // Linked worktree push & pre-merge-commit enforce trunk policy even when WT lacks policy file
    let wt_dir = tmp.path.join("gov-wt");
    git_in(
        &gov,
        &[
            "worktree",
            "add",
            "-b",
            "feat/wt-bad",
            wt_dir.to_str().unwrap(),
            "origin/main",
        ],
    );
    write_lf(&wt_dir.join("locked/wt.txt"), "wt\n");
    git_in(&wt_dir, &["add", "locked/wt.txt"]);
    git_in(&wt_dir, &["commit", "-m", "wt locked"]);
    fs::remove_file(wt_dir.join(".b3/policy.toml")).unwrap();
    let (c_wtp, _, err_wtp) = git_iso_status(&tmp, &wt_dir, &["push", "origin", "feat/wt-bad"]);
    assert!(
        c_wtp != 0 && err_wtp.contains("policy_modified_in_pr"),
        "{err_wtp}"
    );

    let wt_merge = tmp.path.join("gov-wt-merge");
    git_in(
        &gov,
        &[
            "worktree",
            "add",
            "--detach",
            wt_merge.to_str().unwrap(),
            "origin/main",
        ],
    );
    let (c_mf, _, err_mf) = git_iso_status(
        &tmp,
        &wt_merge,
        &["merge", "--no-ff", "feat/clean", "-m", "merge"],
    );
    assert!(
        c_mf != 0 && err_mf.contains("auto_merge=disabled"),
        "{err_mf}"
    );
    let _ = git_iso_status(&tmp, &wt_merge, &["merge", "--abort"]);

    assert_eq!(
        git_iso_status(
            &tmp,
            &wt_merge,
            &["merge", "--no-commit", "--no-ff", "feat/clean"]
        )
        .0,
        0
    );
    fs::remove_file(wt_merge.join(".b3/policy.toml")).unwrap();
    let (c_pmc, _, err_pmc) = run_hook_stdin(
        "git",
        Some("pre-merge-commit"),
        Some(wt_merge.to_str().unwrap()),
        None,
        None,
        "",
        &[],
    );
    assert!(
        c_pmc == 1 && err_pmc.contains("policy_modified_in_pr"),
        "{err_pmc}"
    );
}

#[test]
fn f04_f07_tier0_zero_git_worktree_containment_and_guard_coexistence() {
    let tmp = TempDirGuard::new("hook-f04-f07");
    let (main_repo, wt_repo, unmanaged, empty_path) = (
        tmp.path.join("main-repo"),
        tmp.path.join("wt"),
        tmp.path.join("unmanaged"),
        tmp.path.join("empty-path"),
    );
    fs::create_dir_all(&unmanaged).unwrap();
    fs::create_dir_all(&empty_path).unwrap();
    let base_sha = init_fresh_git_repo(&main_repo);
    git_in(
        &main_repo,
        &[
            "worktree",
            "add",
            "-b",
            "feat/wt",
            wt_repo.to_str().unwrap(),
            "HEAD",
        ],
    );
    let r = main_repo.to_str().unwrap();

    // 1. BeforeCommand allows `gh pr merge 42`
    assert_eq!(
        run_hook_stdin(
            "claude",
            None,
            Some(r),
            None,
            None,
            &claude_bash("gh pr merge 42", r),
            &[]
        )
        .0,
        0
    );

    // 2. Sibling linked worktree write containment
    for (target, code) in [
        (wt_repo.join("src/ok.rs"), 0),
        (wt_repo.join(".env"), 2),
        (unmanaged.join("src/ok.rs"), 2),
    ] {
        assert_eq!(
            run_hook_stdin(
                "cursor",
                None,
                Some(r),
                None,
                None,
                &cursor_write(target.to_str().unwrap(), r),
                &[]
            )
            .0,
            code
        );
    }

    // 3. Tier 0 runs with 0 Git subprocesses (empty PATH)
    let ep = empty_path.to_str().unwrap();
    for (host, payload, code) in [
        ("cursor", cursor_write("src/ok.rs", r), 0),
        ("cursor", cursor_write(".env", r), 2),
        ("claude", claude_bash("gh pr merge 42", r), 0),
        ("claude", claude_bash("git push --force", r), 2),
    ] {
        assert_eq!(
            run_hook_stdin(host, None, Some(r), None, None, &payload, &[("PATH", ep)]).0,
            code
        );
    }

    // 4. Recursion guard & parallel worker ownership
    let (c_rec, out_rec, _) = run_b3_stdin(
        &["hook", "run", "--host", "cursor", "--repo-root", r],
        &cursor_write(".env", r),
        &[("B3_HOOK_ACTIVE", "1")],
    );
    assert_eq!(c_rec, 0);
    assert!(out_rec.contains(r#""permission":"allow""#));
    let p = format!(
        r#"{{"hook_event_name":"PreToolUse","tool_name":"Edit","tool_input":{{"file_path":"src/a.txt"}},"cwd":{}}}"#,
        json_str(r)
    );
    std::thread::scope(|s| {
        let h1 = s.spawn(|| {
            run_hook_stdin(
                "claude",
                None,
                Some(r),
                None,
                None,
                &p,
                &[("B3_WORKER_ALLOWED_PATHS", "src/a.txt")],
            )
        });
        let h2 = s.spawn(|| {
            run_hook_stdin(
                "claude",
                None,
                Some(r),
                None,
                None,
                &p,
                &[("B3_WORKER_ALLOWED_PATHS", "src/b.txt")],
            )
        });
        assert_eq!((h1.join().unwrap().0, h2.join().unwrap().0), (0, 2));
    });

    // 5. F07: workflow guards succeed under enforce & off, and B3_HOOK_ACTIVE=1 never disables them
    write_lf(&main_repo.join("src/app.txt"), "updated\n");
    git_in(&main_repo, &["add", "src/app.txt"]);
    for (idx, mode) in ["enforce", "off"].iter().enumerate() {
        let env_mode = [("B3_HOOK_MODE", *mode)];
        let slug = format!("coexist-{idx}");
        assert_eq!(
            run_b3_env(
                &["guard", "new-run", "--repo-root", r, "--slug", &slug],
                None,
                &env_mode,
                &[],
            )
            .0,
            0
        );
        let rec = canonical_test_artifact(&main_repo, &format!("evidence/{slug}.verify"));
        assert_eq!(
            run_b3_env(
                &[
                    "guard",
                    "check-wave",
                    "--repo-root",
                    r,
                    "--expected-base-sha",
                    &base_sha,
                    "--partition",
                    "--verified-dirty-paths",
                    "src/app.txt",
                    "--wave-specs",
                    "T1=src/a.txt;T2=src/b.txt"
                ],
                None,
                &env_mode,
                &[],
            )
            .0,
            0
        );
        verify_receipt(r, &rec, "src/app.txt");
        assert_eq!(
            run_b3_env(
                &[
                    "guard",
                    "mechanical-check",
                    "--repo-root",
                    r,
                    "--base-sha",
                    &base_sha,
                    "--allowed-paths",
                    "src/app.txt",
                ],
                None,
                &env_mode,
                &[],
            )
            .0,
            0
        );
        assert_eq!(
            run_b3_env(
                &[
                    "guard",
                    "precommit",
                    "--repo-root",
                    r,
                    "--allowed-paths",
                    "src/app.txt",
                    "--require-verify-receipt",
                    &rec
                ],
                None,
                &env_mode,
                &[],
            )
            .0,
            0
        );
    }

    write_lf(&main_repo.join(".env"), "SECRET=1\n");
    git_in(&main_repo, &["add", "-f", ".env"]);
    assert_ne!(
        run_b3_env(
            &[
                "guard",
                "precommit",
                "--repo-root",
                r,
                "--allowed-paths",
                "src/app.txt"
            ],
            None,
            &[("B3_HOOK_ACTIVE", "1")],
            &[]
        )
        .0,
        0
    );
    git_in(&main_repo, &["reset", "HEAD", "--", ".env"]);
    fs::remove_file(main_repo.join(".env")).unwrap();
    write_lf(&main_repo.join("src/undeclared.txt"), "bad\n");
    assert_ne!(
        run_b3_env(
            &[
                "guard",
                "mechanical-check",
                "--repo-root",
                r,
                "--base-sha",
                &base_sha,
                "--allowed-paths",
                "src/app.txt"
            ],
            None,
            &[("B3_HOOK_ACTIVE", "1")],
            &[]
        )
        .0,
        0
    );
}

#[test]
fn f05_mode_matrix_enforce_audit_off() {
    let tmp = TempDirGuard::new("hook-f05");
    let repo = &tmp.path;
    let _ = init_fresh_git_repo(repo);
    let r = repo.to_str().unwrap();

    let huge = "a".repeat(1024 * 1024 + 32);
    for (label, host, payload) in [
        ("invalid_json", "cursor", "{not-json".to_string()),
        ("oversized_1mib", "cursor", huge),
        ("non_object_array", "cursor", "[]".into()),
        ("control_chars", "claude", r#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"echo \u001b"}}"#.into()),
        ("missing_event_name", "cursor", r#"{"tool_name":"Write","tool_input":{"file_path":".env"},"cwd":"."}"#.into()),
        ("missing_write_path", "cursor", r#"{"hook_event_name":"preToolUse","tool_name":"Write","tool_input":{},"cwd":"."}"#.into()),
        ("missing_project_root", "cursor", r#"{"hook_event_name":"preToolUse","tool_name":"Write","tool_input":{"file_path":"src/ok.rs"},"cwd":"   "}"#.into()),
    ] {
        let repo_arg = (label != "missing_project_root").then_some(r);
        let (ce, oute, erre) = run_hook_stdin(host, None, repo_arg, Some("enforce"), Some(repo), &payload, &[]);
        assert_eq!(ce, 2, "{label} enforce: {oute} {erre}");
        if host == "cursor" { assert!(oute.contains(r#""permission":"deny""#), "{label}"); } else { assert!(!erre.trim().is_empty(), "{label}"); }

        let (ca, outa, erra) = run_hook_stdin(host, None, repo_arg, Some("audit"), Some(repo), &payload, &[]);
        assert!(ca == 0 && erra.contains("[audit]"), "{label} audit: {outa} {erra}");
        if host == "cursor" { assert!(outa.contains(r#""permission":"allow""#), "{label}"); }

        let (co, outo, _) = run_hook_stdin(host, None, repo_arg, Some("off"), Some(repo), &payload, &[]);
        assert_eq!(co, 0, "{label} off");
        if host == "cursor" { assert!(outo.contains(r#""permission":"allow""#), "{label}"); }
    }

    // Malformed personal config warns in audit without blocking, and never blocks off
    let bad_personal = tmp.path.join("bad_personal.toml");
    write_lf(&bad_personal, "[hooks]\nmode = \"invalid\"\n");
    let bad_p_str = bad_personal.to_str().unwrap();
    let ok_p = cursor_write(".env", r);
    let (c_ma, _, err_ma) = run_hook_stdin(
        "cursor",
        None,
        Some(r),
        None,
        None,
        &ok_p,
        &[("B3_CONFIG_PERSONAL", bad_p_str), ("B3_HOOK_MODE", "audit")],
    );
    assert!(
        c_ma == 0 && err_ma.contains("HOOK_CONFIG_WARN") && err_ma.contains("[audit]"),
        "{err_ma}"
    );
    assert_eq!(
        run_hook_stdin(
            "cursor",
            None,
            Some(r),
            None,
            None,
            &ok_p,
            &[("B3_CONFIG_PERSONAL", bad_p_str), ("B3_HOOK_MODE", "off")]
        )
        .0,
        0
    );

    // Unknown event & unsupported Read tool exit 0 Allow in all modes
    for mode in ["enforce", "audit", "off"] {
        let unk = format!(
            r#"{{"hook_event_name":"unknownFuture","cwd":{}}}"#,
            json_str(r)
        );
        let (cu, outu, _) = run_hook_stdin("cursor", None, Some(r), Some(mode), None, &unk, &[]);
        assert_eq!(cu, 0);
        if mode == "off" {
            assert!(outu.trim() == "{}" || outu.contains(r#""permission":"allow""#));
        } else {
            assert_eq!(outu.trim(), "{}");
        }

        let rd = format!(
            r#"{{"hook_event_name":"preToolUse","tool_name":"Read","tool_input":{{"file_path":".env"}},"cwd":{}}}"#,
            json_str(r)
        );
        let (cr, outr, _) = run_hook_stdin("cursor", None, Some(r), Some(mode), None, &rd, &[]);
        assert!(cr == 0 && outr.contains(r#""permission":"allow""#));
    }
}

#[test]
fn installer_lifecycle_user_hooks_unicode_spaces_and_opt_in_safety() {
    let tmp = TempDirGuard::new("hook-install-unicode");
    let (repo, user_home) = (
        tmp.path.join("repo with spaces and tiếng_việt"),
        tmp.path.join("home with spaces"),
    );
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&user_home).unwrap();
    let _base = init_fresh_git_repo(&repo);
    let (r, h) = (repo.to_str().unwrap(), user_home.to_str().unwrap());

    let hooks_dir = repo.join(".git/hooks");
    fs::create_dir_all(&hooks_dir).unwrap();
    let user_pre_commit = "#!/bin/sh\necho user-pre-commit-kept\nexit 0\n";
    write_lf(&hooks_dir.join("pre-commit"), user_pre_commit);
    write_lf(
        &repo.join(".cursor/hooks.json"),
        r#"{"version":1,"customKey":"keep","hooks":{"beforeShellExecution":[{"command":"echo user-hook"}]}}"#,
    );

    assert_eq!(hook_ctl("install", "all", r, Some(h), &["--dry-run"]).0, 0);
    assert!(!hooks_dir.join("pre-commit.b3-user").exists());
    for _ in 0..2 {
        assert_eq!(hook_ctl("install", "all", r, Some(h), &[]).0, 0);
    }
    assert!(hooks_dir.join("pre-commit.b3-user").is_file());

    let cursor_raw = fs::read_to_string(repo.join(".cursor/hooks.json")).unwrap();
    assert!(cursor_raw.contains("customKey") && cursor_raw.contains("echo user-hook"));
    assert_eq!(
        cursor_raw
            .matches("hook run --host cursor --event beforeShellExecution")
            .count(),
        1
    );
    assert_eq!(hook_ctl("verify", "all", r, Some(h), &[]).0, 0);
    assert_eq!(
        run_b3(&["hook", "status", "--repo-root", r, "--user-home", h]).0,
        0
    );

    assert_eq!(hook_ctl("uninstall", "all", r, Some(h), &[]).0, 0);
    assert!(!hooks_dir.join("pre-commit.b3-user").exists());
    assert_eq!(
        fs::read_to_string(hooks_dir.join("pre-commit"))
            .unwrap()
            .replace("\r\n", "\n"),
        user_pre_commit
    );
    let cursor_after = fs::read_to_string(repo.join(".cursor/hooks.json")).unwrap();
    assert!(cursor_after.contains("echo user-hook") && !cursor_after.contains("hook run"));

    // Global core.hooksPath untouched; repo-local core.hooksPath respected
    let (global_cfg, global_hooks) = (
        tmp.path.join("global.gitconfig"),
        tmp.path.join("global-hooks-untouched"),
    );
    fs::create_dir_all(&global_hooks).unwrap();
    write_lf(
        &global_cfg,
        &format!(
            "[core]\n\thooksPath = {}\n",
            global_hooks.to_string_lossy().replace('\\', "/")
        ),
    );
    let local_hooks_repo = tmp.path.join("local-hookspath-repo");
    let _ = init_fresh_git_repo(&local_hooks_repo);
    git_in(
        &local_hooks_repo,
        &["config", "--local", "core.hooksPath", ".githooks"],
    );
    let (c_lh, _, _) = run_b3_env(
        &[
            "hook",
            "install",
            "--host",
            "git",
            "--scope",
            "project",
            "--repo-root",
            local_hooks_repo.to_str().unwrap(),
            "--b3-bin",
            b3_bin(),
        ],
        None,
        &[("GIT_CONFIG_GLOBAL", global_cfg.to_str().unwrap())],
        &[],
    );
    assert_eq!(c_lh, 0);
    assert!(
        local_hooks_repo.join(".githooks/pre-commit").is_file()
            && !global_hooks.join("pre-commit").exists()
    );

    // install product never silently installs blocking hooks
    let prod = tmp.path.join("opt-in-product");
    fs::create_dir_all(&prod).unwrap();
    let _ = init_fresh_git_repo(&prod);
    let b3_home = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(
        run_b3(&[
            "install",
            "product",
            "--product-root",
            prod.to_str().unwrap(),
            "--b3-home",
            b3_home.to_str().unwrap(),
            "--host",
            "cursor"
        ])
        .0,
        0
    );
    assert!(
        !prod.join(".cursor/hooks.json").exists() && !prod.join(".git/hooks/pre-commit").exists()
    );
}

#[test]
fn t004_verifies_exact_host_event_matcher_and_action_type() {
    let tmp = TempDirGuard::new("hook-exact-spec");
    let r = tmp.path.to_str().unwrap();
    let home = tmp.path.join("home");
    fs::create_dir(&home).unwrap();
    let h = home.to_str().unwrap();
    for host in ["cursor", "claude", "codex", "antigravity"] {
        assert_eq!(install_hook_bin(host, r, h, "b3", &[]).0, 0, "{host}");
        assert_eq!(hook_ctl("verify", host, r, Some(h), &[]).0, 0, "{host}");
        let (code, out, err) = install_hook_bin(host, r, h, "b3", &[]);
        assert_eq!(code, 0, "{host}: {err}");
        assert!(out.contains("unchanged"), "{host}: {out}");
    }

    let config = tmp.path.join(".codex/hooks.json");
    let backup = tmp.path.join(".codex/hooks.json.b3-backup");
    let canonical = fs::read_to_string(&config).unwrap();
    let matcher = "\"matcher\": \"apply_patch|Write|Edit|Bash|shell\",";
    let pre = "b3 hook run --host codex --event PreToolUse";
    let child = format!("\"command\": {}\n          }}", json_str(pre));
    let user_child = r#"{"type":"command","command":"echo user action","extra":true}"#;
    let with_neighbor = canonical.replacen(&child, &format!("{child}, {user_child}"), 1);
    let user_value = parse_json_strict(user_child).unwrap();
    assert_ne!(with_neighbor, canonical);
    assert!(parse_json_strict(&with_neighbor).is_ok());
    for (drift, missing) in [
        (
            canonical.replace(pre, "b3 hook run --host claude --event PreToolUse"),
            "PreToolUse",
        ),
        (
            canonical.replace(pre, "b3 hook run --host codex --event Stop"),
            "PreToolUse",
        ),
        (
            with_neighbor.replace(matcher, "\"matcher\": \"other-tool\","),
            "PreToolUse",
        ),
        (canonical.replace(matcher, ""), "PreToolUse"),
        (
            canonical.replace(matcher, "\"matcher\": null,"),
            "PreToolUse",
        ),
        (canonical.replace(matcher, "\"matcher\": 5,"), "PreToolUse"),
        (
            with_neighbor.replacen("\"type\": \"command\"", "\"type\": \"prompt\"", 1),
            "PreToolUse",
        ),
        (
            canonical.replace(
                "\"Stop\": [\n      {",
                "\"Stop\": [\n      {\"matcher\": null,",
            ),
            "Stop",
        ),
    ] {
        assert_ne!(drift, canonical);
        assert!(parse_json_strict(&drift).is_ok(), "{drift}");
        write_lf(&config, &drift);
        let before = fs::read(&config).unwrap();
        let backup_before = fs::read(&backup).ok();
        let (code, out, err) = hook_ctl("verify", "codex", r, Some(h), &[]);
        assert_eq!(code, 1, "{drift}\n{out}\n{err}");
        let finding = format!("VERIFY_MISSING: codex (project) missing hooks [{missing}]");
        assert!(out.contains(&finding), "{out}");
        let (code, out, err) = run_b3(&["hook", "status", "--repo-root", r, "--user-home", h]);
        assert_eq!(code, 0, "{out}\n{err}");
        assert!(out.contains(&finding), "{out}");
        assert_eq!(fs::read(&config).unwrap(), before);
        assert_eq!(fs::read(&backup).ok(), backup_before);
        assert_eq!(install_hook_bin("codex", r, h, "b3", &[]).0, 0);
        assert_eq!(hook_ctl("verify", "codex", r, Some(h), &[]).0, 0);
        if drift.contains("echo user action") {
            let after = fs::read_to_string(&config).unwrap();
            let value = parse_json_strict(&after).unwrap();
            assert!(value
                .get("hooks")
                .unwrap()
                .get("PreToolUse")
                .unwrap()
                .as_array()
                .unwrap()
                .iter()
                .any(|group| group
                    .get("hooks")
                    .unwrap()
                    .as_array()
                    .unwrap()
                    .contains(&user_value)));
        }
    }

    let agy = tmp.path.join(".agents/hooks.json");
    let original = fs::read_to_string(&agy).unwrap();
    let wrong_type = original.rsplit_once("\"type\": \"command\"").unwrap();
    write_lf(
        &agy,
        &format!("{}\"type\": \"prompt\"{}", wrong_type.0, wrong_type.1),
    );
    let (code, out, err) = hook_ctl("verify", "antigravity", r, Some(h), &[]);
    assert_eq!(code, 1, "{out}\n{err}");
    assert!(out.contains("missing hooks [Stop]"), "{out}");
}

#[test]
fn t004_preserves_unrecognized_literal_tokens_and_argument_tails() {
    let tmp = TempDirGuard::new("hook-literal-command");
    let r = tmp.path.to_str().unwrap();
    let h = r;
    let config = tmp.path.join(".cursor/hooks.json");
    let event = "afterFileEdit";
    let args = "hook run --host cursor --event afterFileEdit";
    let expected = format!("b3 {args}");
    assert_eq!(install_hook_bin("cursor", r, h, "b3", &[]).0, 0);
    let canonical = fs::read_to_string(&config).unwrap();
    let candidate_path = if cfg!(windows) {
        r#"C:\Program Files\tiếng\b3.exe"#
    } else {
        "/opt/Program Files/tiếng/b3"
    };
    assert_eq!(install_hook_bin("cursor", r, h, candidate_path, &[]).0, 0);
    assert_eq!(hook_ctl("verify", "cursor", r, Some(h), &[]).0, 0);
    let formatted = fs::read_to_string(&config).unwrap();
    assert!(formatted.contains(&json_str(&format!(
        "\"{}\" {args}",
        if cfg!(windows) {
            candidate_path.replace('\\', "/")
        } else {
            candidate_path.to_owned()
        }
    ))));

    let mut foreign = vec![
        format!("$DIR/b3 {args}"),
        format!("/opt/*/b3 {args}"),
        format!("\"$DIR/b3\" {args}"),
        format!("\"/opt/b3 {args}"),
        format!("\"/opt/b3\"{args}"),
        format!("b3\t{args}"),
        format!("b3\n{args}"),
        format!("b3 {args} && echo user action"),
        format!("b3 {args} > out"),
        format!("b3 {args} # comment"),
        format!("b3 {args} --unknown"),
        format!("b3/ {args}"),
        format!(r#""/opt/x\q/b3" {args}"#),
        format!("'/opt/b3' {args}"),
        "b3 hook run --host cursor --event unknown".to_owned(),
        "b3 hook run --host unknown".to_owned(),
    ];
    #[cfg(unix)]
    foreign.push(format!("\"/opt/user\\\\b3\" {args}"));
    foreign.push(format!("b3-v2.8.1 {args}"));
    for cmd in foreign {
        write_lf(
            &config,
            &canonical.replace(&json_str(&expected), &json_str(&cmd)),
        );
        let (code, out, err) = hook_ctl("verify", "cursor", r, Some(h), &[]);
        assert_eq!(code, 1, "{cmd:?}: {out}\n{err}");
        assert!(
            out.contains("missing hooks [afterFileEdit]"),
            "{cmd:?}: {out}"
        );
        assert_eq!(install_hook_bin("cursor", r, h, "b3", &[]).0, 0, "{cmd:?}");
        assert_eq!(
            hook_ctl("verify", "cursor", r, Some(h), &[]).0,
            0,
            "{cmd:?}"
        );
        assert_eq!(
            hook_ctl("uninstall", "cursor", r, Some(h), &[]).0,
            0,
            "{cmd:?}"
        );
        let raw = fs::read_to_string(&config).unwrap();
        let after = parse_json_strict(&raw).unwrap();
        let actions = after
            .get("hooks")
            .unwrap()
            .get(event)
            .unwrap()
            .as_array()
            .unwrap();
        assert_eq!(
            actions,
            &[parse_json_strict(&format!("{{\"command\":{}}}", json_str(&cmd))).unwrap()],
            "{cmd:?}"
        );
    }
    for legacy in [
        "b3 hook run",
        "\"/Program Files/b3.exe\" hook run --host cursor",
    ] {
        let fixture = canonical.replace(&json_str(&expected), &json_str(legacy));
        write_lf(&config, &fixture);
        assert_eq!(
            hook_ctl("verify", "cursor", r, Some(h), &[]).0,
            1,
            "{legacy}"
        );
        assert_eq!(install_hook_bin("cursor", r, h, "b3", &[]).0, 0, "{legacy}");
        assert!(!fs::read_to_string(&config)
            .unwrap()
            .contains(&json_str(legacy)));
        write_lf(&config, &fixture);
        assert_eq!(
            hook_ctl("uninstall", "cursor", r, Some(h), &[]).0,
            0,
            "{legacy}"
        );
        assert!(!fs::read_to_string(&config)
            .unwrap()
            .contains(&json_str(legacy)));
    }
}

#[test]
fn t004_upgrades_compatible_actions_and_preserves_group_metadata() {
    let tmp = TempDirGuard::new("hook-metadata-upgrade");
    let r = tmp.path.to_str().unwrap();
    let config = tmp.path.join(".codex/hooks.json");
    let fixture = r#"{"hooks":{"PreToolUse":[{
        "matcher":"apply_patch|Write|Edit|Bash|shell","group_extra":"keep","hooks":[
            {"type":"command","command":"echo user","user_extra":true},
            {"type":"command","command":"b3 hook run --host codex --event PreToolUse","managed_extra":"keep"}
        ]
    }]}}"#;
    write_lf(&config, fixture);
    let (code, out, err) = install_hook_bin("codex", r, r, "b3.exe", &[]);
    assert_eq!(code, 0, "{out}\n{err}");
    let read_group = |raw: &str| {
        parse_json_strict(raw)
            .unwrap()
            .get("hooks")
            .unwrap()
            .get("PreToolUse")
            .unwrap()
            .clone()
    };
    assert_eq!(
        read_group(&fs::read_to_string(&config).unwrap()),
        read_group(&fixture.replace("b3 hook run", "b3.exe hook run")),
    );
    assert_eq!(hook_ctl("verify", "codex", r, Some(r), &[]).0, 0);
    let backup = tmp.path.join(".codex/hooks.json.b3-backup");
    let before = fs::read(&config).unwrap();
    let backup_before = fs::read(&backup).unwrap();
    let (code, out, err) = hook_ctl("uninstall", "codex", r, Some(r), &[]);
    assert_ne!(code, 0, "{out}\n{err}");
    assert!(err.contains("codex") && err.contains("PreToolUse"), "{err}");
    assert_eq!(fs::read(&config).unwrap(), before);
    assert_eq!(fs::read(&backup).unwrap(), backup_before);

    // A plain child is disposable when other children keep the wrapper alive.
    let plain = fixture.replace(",\"managed_extra\":\"keep\"", "");
    write_lf(&config, &plain);
    assert_eq!(hook_ctl("uninstall", "codex", r, Some(r), &[]).0, 0);
    let user_only = plain.replace(",\n            {\"type\":\"command\",\"command\":\"b3 hook run --host codex --event PreToolUse\"}", "");
    assert_eq!(
        read_group(&fs::read_to_string(&config).unwrap()),
        read_group(&user_only)
    );
}

#[test]
fn t004_destructive_repair_conflicts_leave_config_and_backup_untouched() {
    let tmp = TempDirGuard::new("hook-mixed-conflicts");
    let r = tmp.path.to_str().unwrap();
    let config = tmp.path.join(".codex/hooks.json");
    let backup = tmp.path.join(".codex/hooks.json.b3-backup");
    write_lf(&backup, "existing backup\n");
    let prior_backup = fs::read(&backup).unwrap();
    for entry in [
        r#"{"command":"b3 hook run","hooks":[{"type":"command","command":"echo user"}]}"#,
        r#"{"matcher":null,"group_extra":true,"hooks":[{"type":"command","command":"b3 hook run"}]}"#,
        r#"{"matcher":"apply_patch|Write|Edit|Bash|shell","hooks":[{"type":"prompt","command":"b3 hook run","action_extra":true}]}"#,
        r#"{"matcher":"apply_patch|Write|Edit|Bash|shell","hooks":[{"type":"command","command":"b3 hook run","hooks":[{"command":"echo user"}]}]}"#,
    ] {
        let fixture = format!("{{\"hooks\":{{\"PreToolUse\":[{entry}]}}}}\n");
        write_lf(&config, &fixture);
        for operation in ["install", "uninstall"] {
            let (code, out, err) = hook_ctl(operation, "codex", r, Some(r), &[]);
            assert_ne!(code, 0, "{entry}: {out}\n{err}");
            assert!(err.contains("codex") && err.contains("PreToolUse"), "{err}");
            assert_eq!(fs::read(&config).unwrap(), fixture.as_bytes());
            assert_eq!(fs::read(&backup).unwrap(), prior_backup);
        }
    }
}

#[test]
fn t004_json_binary_preflight_protects_every_selected_host_and_git_shim() {
    let tmp = TempDirGuard::new("hook-binary-preflight");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let r = repo.to_str().unwrap();
    let config = repo.join(".cursor/hooks.json");
    let backup = repo.join(".cursor/hooks.json.b3-backup");
    let git_hook = repo.join(".git/hooks/pre-commit");
    let bin = if cfg!(windows) {
        "b3-v2.8.1.exe"
    } else {
        "b3-v2.8.1"
    };
    let renamed = format!("{bin} hook run --host cursor --event preToolUse");
    let user = format!(
        r#"{{"version":1,"hooks":{{"preToolUse":[{{"command":{} }} ,{{"command":"echo user","tag":"keep"}}]}}}}"#,
        json_str(&renamed)
    );
    write_lf(&config, &user);
    write_lf(&backup, "old backup\n");
    write_lf(&git_hook, "#!/bin/sh\nexit 0\n");
    let before = [&config, &backup, &git_hook].map(|p| fs::read(p).unwrap());
    let renamed_path = repo.join("Binary Tools").join(bin);
    for invalid_bin in [renamed_path.to_str().unwrap(), "b3/"] {
        for (host, flags) in [
            ("cursor", &["--dry-run"][..]),
            ("cursor", &[][..]),
            ("all", &["--dry-run"][..]),
            ("all", &[][..]),
        ] {
            let (code, out, err) = install_hook_bin(host, r, r, invalid_bin, flags);
            assert_ne!(code, 0, "{host}: {out}\n{err}");
            assert!(
                err.contains("HOOK_INSTALL_FAIL") && err.contains("b3.exe"),
                "{err}"
            );
            assert_eq!(
                [&config, &backup, &git_hook].map(|p| fs::read(p).unwrap()),
                before
            );
            for absent in [
                ".claude",
                ".codex",
                ".agents",
                ".git/hooks/pre-commit.b3-user",
                ".git/hooks/pre-push",
            ] {
                assert!(!repo.join(absent).exists(), "{absent}");
            }
        }
    }
    for bin in ["b3", "b3.exe"] {
        assert_eq!(install_hook_bin("all", r, r, bin, &[]).0, 0);
        assert_eq!(hook_ctl("verify", "all", r, Some(r), &[]).0, 0);
    }
    assert_eq!(hook_ctl("uninstall", "all", r, Some(r), &[]).0, 0);
    assert_eq!(fs::read(&git_hook).unwrap(), before[2]);
    let after = fs::read_to_string(&config).unwrap();
    assert_eq!(
        parse_json_strict(&after).unwrap(),
        parse_json_strict(&user).unwrap()
    );

    assert_eq!(install_hook_bin("git", r, r, bin, &[]).0, 0);
    assert_eq!(hook_ctl("verify", "git", r, Some(r), &[]).0, 0);
    assert_eq!(hook_ctl("uninstall", "git", r, Some(r), &[]).0, 0);
    assert_eq!(fs::read(&git_hook).unwrap(), before[2]);
}

fn sh_program() -> &'static str {
    let win_sh = r"C:\Program Files\Git\bin\sh.exe";
    if cfg!(windows) && Path::new(win_sh).is_file() {
        win_sh
    } else {
        "sh"
    }
}

#[test]
fn f06_user_hook_chaining_args_stdin_exit7_and_nonexec_preservation() {
    let tmp = TempDirGuard::new("hook-f06");
    let (repo, _bare) = setup_remote_repo(&tmp, "f06", false);
    let r = repo.to_str().unwrap();
    let hooks_dir = repo.join(".git/hooks");
    assert_eq!(hook_ctl("uninstall", "git", r, None, &[]).0, 0);

    // 1. Executable user pre-push captures args, stdin, B3_HOOK_ACTIVE=1, and exits 7
    let cap_file = tmp.path.join("user-hook-capture.txt");
    let cap_sh = cap_file.to_string_lossy().replace('\\', "/");
    let exec_hook_bytes = format!("#!/bin/sh\ns=\"$(cat)\"\nprintf '%s|%s|%s|%s\\n' \"$1\" \"$2\" \"${{B3_HOOK_ACTIVE:-}}\" \"$s\" > '{cap_sh}'\nexit 7\n");
    let pp_path = hooks_dir.join("pre-push");
    write_lf(&pp_path, &exec_hook_bytes);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&pp_path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert_eq!(hook_ctl("install", "git", r, None, &[]).0, 0);

    let shim_stdin = format!(
        "refs/heads/feat/shim-test {} refs/heads/feat/shim-test {}\n",
        "a".repeat(40),
        "0".repeat(40)
    );
    let pp_sh = pp_path.to_string_lossy().replace('\\', "/");
    assert_eq!(
        run_cmd_stdin(
            sh_program(),
            &[&pp_sh, "origin", "https://example.local/repo.git"],
            Some(&repo),
            &shim_stdin,
            &[("B3_HOOK_ACTIVE", "")],
            &[],
        )
        .0,
        7
    );
    assert!(fs::read_to_string(&cap_file)
        .unwrap()
        .contains("origin|https://example.local/repo.git|1|refs/heads/feat/shim-test"));

    git_in(&repo, &["checkout", "-b", "feat/f06"]);
    write_lf(&repo.join("src/f06.txt"), "hi\n");
    git_in(&repo, &["add", "src/f06.txt"]);
    git_in(&repo, &["commit", "-m", "f06"]);
    assert_ne!(
        git_iso_status(&tmp, &repo, &["push", "origin", "feat/f06"]).0,
        0
    );
    let gp_cap = fs::read_to_string(&cap_file).unwrap();
    assert!(
        gp_cap.contains("origin|") && gp_cap.contains("|1|refs/heads/feat/f06"),
        "{gp_cap}"
    );
    assert_eq!(hook_ctl("uninstall", "git", r, None, &[]).0, 0);
    assert_eq!(fs::read(&pp_path).unwrap(), exec_hook_bytes.as_bytes());

    // 2. Non-executable .b3-user preserves exact bytes/perms and never executes via `sh`
    let nonexec_bytes: Vec<u8> = if cfg!(unix) {
        b"#!/bin/sh\necho SHOULD_NOT_RUN\nexit 9\n".to_vec()
    } else {
        b"NON_EXEC_DATA_LINE_1\r\nexit 9\r\n".to_vec()
    };
    fs::write(&pp_path, &nonexec_bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&pp_path, fs::Permissions::from_mode(0o644)).unwrap();
    }

    for _ in 0..2 {
        assert_eq!(hook_ctl("install", "git", r, None, &[]).0, 0);
    }
    assert!(!fs::read_to_string(&pp_path)
        .unwrap()
        .contains("sh \"$USER_HOOK\""));
    assert_eq!(
        git_iso_status(&tmp, &repo, &["push", "origin", "feat/f06"]).0,
        0
    );
    assert_eq!(
        fs::read(hooks_dir.join("pre-push.b3-user")).unwrap(),
        nonexec_bytes
    );
    assert_eq!(hook_ctl("uninstall", "git", r, None, &[]).0, 0);
    assert_eq!(fs::read(&pp_path).unwrap(), nonexec_bytes);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&pp_path).unwrap().permissions().mode() & 0o777,
            0o644
        );
    }
}

#[test]
fn r02_stale_remote_tracking_ref_and_feature_push() {
    let tmp = TempDirGuard::new("hook-r02-stale");

    // 1 & 2. Remote adds policy after last local fetch; local lacks policy & remote tracking ref is stale.
    let (local_stale, bare_stale) = setup_remote_repo(&tmp, "stale-remote", false);
    let admin = tmp.path.join("stale-admin");
    assert!(Command::new("git")
        .args([
            "clone",
            bare_stale.to_str().unwrap(),
            admin.to_str().unwrap()
        ])
        .output()
        .expect("clone admin")
        .status
        .success());
    git_in(&admin, &["config", "user.email", "t@example.com"]);
    git_in(&admin, &["config", "user.name", "Test"]);
    write_lf(
        &admin.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nprotected_paths = [\"locked/\"]\nallow_protected_paths = false\nrequire_ci = false\nrequire_review = false\n",
    );
    git_in(&admin, &["add", ".b3/policy.toml"]);
    git_in(&admin, &["commit", "-m", "remote adds policy"]);
    git_in(&admin, &["push", "origin", "main"]);

    // Pushing to main from stale local repo is blocked via remote_oid mismatch (never claims policy absent).
    write_lf(&local_stale.join("src/local.txt"), "local\n");
    git_in(&local_stale, &["add", "src/local.txt"]);
    git_in(&local_stale, &["commit", "-m", "local main diverged"]);
    let (c_st, _, err_st) = git_iso_status(
        &tmp,
        &local_stale,
        &["push", "origin", "HEAD:refs/heads/main"],
    );
    assert!(
        c_st != 0 && err_st.contains("stale_remote_target_ref(main)"),
        "expected stale_remote_target_ref: {err_st}"
    );
    // Ordinary feature branch push works cleanly without remote network calls.
    git_in(&local_stale, &["checkout", "-b", "feat/local"]);
    write_lf(&local_stale.join("src/ok.txt"), "ok\n");
    git_in(&local_stale, &["add", "src/ok.txt"]);
    git_in(&local_stale, &["commit", "-m", "feat"]);
    assert_eq!(
        git_iso_status(&tmp, &local_stale, &["push", "origin", "feat/local"]).0,
        0
    );
}

#[test]
fn r02_non_origin_upstream_trunk_and_pre_merge_commit() {
    let tmp = TempDirGuard::new("hook-r02-trunk");
    let bare_up = tmp.path.join("multi-upstream.git");
    fs::create_dir_all(&bare_up).unwrap();
    assert!(Command::new("git")
        .args(["init", "--bare"])
        .arg(&bare_up)
        .output()
        .unwrap()
        .status
        .success());
    git_in(&bare_up, &["symbolic-ref", "HEAD", "refs/heads/trunk"]);
    let up_seed = tmp.path.join("up-seed");
    let _ = init_fresh_git_repo(&up_seed);
    git_in(&up_seed, &["branch", "-M", "trunk"]);
    write_lf(
        &up_seed.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nprotected_paths = [\"sec/\"]\nallow_protected_paths = false\nrequire_ci = false\nrequire_review = false\n",
    );
    git_in(&up_seed, &["add", ".b3/policy.toml"]);
    git_in(&up_seed, &["commit", "-m", "trunk policy"]);
    git_in(
        &up_seed,
        &["remote", "add", "upstream", bare_up.to_str().unwrap()],
    );
    git_in(&up_seed, &["push", "-u", "upstream", "trunk"]);

    // 7. Non-origin remote & non-main/master default branch (`trunk`), even when remote HEAD unset
    let (trunk_repo, _) = setup_remote_repo(&tmp, "trunk-only", false);
    git_in(
        &trunk_repo,
        &["remote", "add", "upstream", bare_up.to_str().unwrap()],
    );
    git_in(&trunk_repo, &["fetch", "upstream"]);
    git_in(
        &trunk_repo,
        &["checkout", "-b", "feat/up-sec", "upstream/trunk"],
    );
    write_lf(&trunk_repo.join("sec/key.txt"), "sec\n");
    git_in(&trunk_repo, &["add", "sec/key.txt"]);
    git_in(&trunk_repo, &["commit", "-m", "touch sec"]);
    let (c_up_sec, _, err_up_sec) =
        git_iso_status(&tmp, &trunk_repo, &["push", "upstream", "feat/up-sec"]);
    assert!(
        c_up_sec != 0 && err_up_sec.contains("protected_paths=sec/key.txt"),
        "expected sec/ protected path block on upstream/trunk: {err_up_sec}"
    );
    git_in(
        &trunk_repo,
        &["checkout", "-b", "feat/up-clean", "upstream/trunk"],
    );
    write_lf(&trunk_repo.join("src/clean.txt"), "ok\n");
    git_in(&trunk_repo, &["add", "src/clean.txt"]);
    git_in(&trunk_repo, &["commit", "-m", "clean up"]);
    let (c_up_dir, _, err_up_dir) = git_iso_status(
        &tmp,
        &trunk_repo,
        &["push", "upstream", "feat/up-clean:refs/heads/trunk"],
    );
    assert!(
        c_up_dir != 0 && err_up_dir.contains("direct_push_blocked"),
        "{err_up_dir}"
    );

    // F4: pre-merge-commit resolves non-origin remote non-main default branch (`upstream/trunk`)
    git_in(&trunk_repo, &["checkout", "--detach", "upstream/trunk"]);
    let (c_tr_m, _, err_tr_m) = git_iso_status(
        &tmp,
        &trunk_repo,
        &["merge", "--no-commit", "--no-ff", "feat/up-sec"],
    );
    if c_tr_m == 0 {
        let (c_pm_tr, _, err_pm_tr) = run_hook_stdin(
            "git",
            Some("pre-merge-commit"),
            Some(trunk_repo.to_str().unwrap()),
            None,
            None,
            "",
            &[],
        );
        assert!(
            c_pm_tr != 0
                && (err_pm_tr.contains("protected_paths=sec/key.txt")
                    || err_pm_tr.contains("auto_merge=disabled")),
            "F4 pre-merge-commit must enforce upstream/trunk policy: {err_pm_tr}"
        );
    } else {
        assert!(
            err_tr_m.contains("protected_paths=sec/key.txt")
                || err_tr_m.contains("auto_merge=disabled"),
            "{err_tr_m}"
        );
    }
}

#[test]
fn r02_unfetched_remote_pushurl_mismatch_and_direct_url() {
    let tmp = TempDirGuard::new("hook-r02-probe");

    // Plain repo without local policy pushing to unfetched remote / mismatched pushUrl / direct URL:
    let (probe, bare_probe) = setup_remote_repo(&tmp, "probe", false);
    let alt_bare = tmp.path.join("alt-bare.git");
    assert!(Command::new("git")
        .args([
            "clone",
            "--bare",
            bare_probe.to_str().unwrap(),
            alt_bare.to_str().unwrap(),
        ])
        .output()
        .unwrap()
        .status
        .success());

    git_in(
        &probe,
        &["remote", "add", "unfetched", alt_bare.to_str().unwrap()],
    );
    git_in(&probe, &["checkout", "-b", "feat/adv"]);
    write_lf(&probe.join("src/adv.txt"), "hi\n");
    git_in(&probe, &["add", "src/adv.txt"]);
    git_in(&probe, &["commit", "-m", "adv"]);

    // Missing tracking refs on feature push -> Advisory exit 0; pushing existing main -> Blocked
    let (c_uf_feat, _, err_uf_feat) =
        git_iso_status(&tmp, &probe, &["push", "unfetched", "feat/adv"]);
    assert!(
        c_uf_feat == 0 && err_uf_feat.contains("UNKNOWN(missing_remote_tracking_refs)"),
        "expected missing_remote_tracking_refs advisory: {err_uf_feat}"
    );
    let (c_uf_main, _, err_uf_main) = git_iso_status(
        &tmp,
        &probe,
        &["push", "unfetched", "feat/adv:refs/heads/main"],
    );
    assert!(
        c_uf_main != 0 && err_uf_main.contains("unknown_remote_authority"),
        "{err_uf_main}"
    );

    // Direct URL push -> Advisory on feature, Blocked on existing main & main deletion
    let (c_dir_feat, _, err_dir_feat) = git_iso_status(
        &tmp,
        &probe,
        &["push", bare_probe.to_str().unwrap(), "feat/adv"],
    );
    assert!(
        c_dir_feat == 0 && err_dir_feat.contains("UNKNOWN(direct_url_push)"),
        "{err_dir_feat}"
    );
    let (c_dir_del, _, err_dir_del) = git_iso_status(
        &tmp,
        &probe,
        &["push", bare_probe.to_str().unwrap(), ":refs/heads/main"],
    );
    assert!(
        c_dir_del != 0 && err_dir_del.contains("unknown_remote_authority"),
        "{err_dir_del}"
    );

    // Push URL differs from fetch URL
    git_in(
        &probe,
        &[
            "remote",
            "set-url",
            "--push",
            "origin",
            alt_bare.to_str().unwrap(),
        ],
    );
    let (c_pu_feat, _, err_pu_feat) = git_iso_status(
        &tmp,
        &probe,
        &["push", "origin", "feat/adv:refs/heads/feat/pu-mismatch"],
    );
    assert!(
        c_pu_feat == 0 && err_pu_feat.contains("UNKNOWN(push_url_differs_from_fetch_url)"),
        "{err_pu_feat}"
    );
    let (c_pu_main, _, err_pu_main) =
        git_iso_status(&tmp, &probe, &["push", "origin", ":refs/heads/main"]);
    assert!(
        c_pu_main != 0 && err_pu_main.contains("unknown_remote_authority"),
        "{err_pu_main}"
    );
}

#[test]
fn r02_multi_ref_push_staged_merge_octopus_and_direct_url() {
    let tmp = TempDirGuard::new("hook-r02-multi");
    let (multi, bare_origin) = setup_remote_repo(&tmp, "multi", true);

    // 8 & R03 pre-merge-commit: multi-ref push + actual staged merge index check + octopus MERGE_HEAD
    git_in(&multi, &["checkout", "-b", "feat/m1", "origin/main"]);
    write_lf(&multi.join("src/m1.txt"), "m1\n");
    git_in(&multi, &["add", "src/m1.txt"]);
    git_in(&multi, &["commit", "-m", "m1"]);
    let (c_mr, _, err_mr) = git_iso_status(
        &tmp,
        &multi,
        &["push", "origin", "feat/m1", "feat/m1:refs/heads/main"],
    );
    assert!(
        c_mr != 0 && err_mr.contains("direct_push_blocked"),
        "{err_mr}"
    );
    let _ = bare_origin;

    git_in(&multi, &["checkout", "--detach", "origin/main"]);
    git_in(&multi, &["merge", "--no-commit", "--no-ff", "feat/m1"]);
    write_lf(&multi.join("locked/staged-merge.txt"), "bad\n");
    git_in(&multi, &["add", "locked/staged-merge.txt"]);
    let (c_stg, _, err_stg) = run_hook_stdin(
        "git",
        Some("pre-merge-commit"),
        Some(multi.to_str().unwrap()),
        None,
        None,
        "",
        &[],
    );
    assert!(
        c_stg == 1 && err_stg.contains("protected_paths=locked/staged-merge.txt"),
        "pre-merge-commit must check staged merge result: {err_stg}"
    );

    // Octopus MERGE_HEAD rejected on governed branch
    let head_sha = git_in(&multi, &["rev-parse", "HEAD"]).trim().to_string();
    let m1_sha = git_in(&multi, &["rev-parse", "feat/m1"]).trim().to_string();
    let mh_path = PathBuf::from(git_in(&multi, &["rev-parse", "--git-path", "MERGE_HEAD"]).trim());
    let mh_abs = if mh_path.is_absolute() {
        mh_path
    } else {
        multi.join(mh_path)
    };
    write_lf(&mh_abs, &format!("{m1_sha}\n{head_sha}\n"));
    let _ = git_iso_status(
        &tmp,
        &multi,
        &["reset", "HEAD", "--", "locked/staged-merge.txt"],
    );
    let _ = fs::remove_file(multi.join("locked/staged-merge.txt"));
    let (c_oct, _, err_oct) = run_hook_stdin(
        "git",
        Some("pre-merge-commit"),
        Some(multi.to_str().unwrap()),
        None,
        None,
        "",
        &[],
    );
    assert!(
        c_oct != 0
            && (err_oct.contains("unsupported_octopus_merge")
                || err_oct.contains("auto_merge=disabled")),
        "{err_oct}"
    );
    let _ = git_iso_status(&tmp, &multi, &["merge", "--abort"]);

    // F1/F2: Direct URL push in governed repo still enforces canonical origin policy + emits UNKNOWN advisory on clean feature push
    git_in(&multi, &["checkout", "-b", "feat/url-prot", "origin/main"]);
    write_lf(&multi.join("locked/url-bypass.txt"), "bypass\n");
    git_in(&multi, &["add", "locked/url-bypass.txt"]);
    git_in(&multi, &["commit", "-m", "url prot"]);
    let (c_up_bad, _, err_up_bad) = git_iso_status(
        &tmp,
        &multi,
        &["push", bare_origin.to_str().unwrap(), "feat/url-prot"],
    );
    assert!(
        c_up_bad != 0 && err_up_bad.contains("protected_paths=locked/url-bypass.txt"),
        "F1 direct URL push must enforce origin protected_paths: {err_up_bad}"
    );
    let (c_up_ok, _, err_up_ok) = git_iso_status(
        &tmp,
        &multi,
        &["push", bare_origin.to_str().unwrap(), "feat/m1"],
    );
    assert!(
        c_up_ok == 0 && err_up_ok.contains("UNKNOWN(direct_url_push)"),
        "clean feature direct URL push emits advisory: {err_up_ok}"
    );
}

#[test]
fn r02_n01_unconfigured_head_conflicting_branch_policies() {
    let tmp = TempDirGuard::new("hook-r02-n01");

    // N01: Unconfigured origin/HEAD + policy-absent origin/main + policy-bearing origin/trunk
    let (n01_repo, n01_bare) = setup_remote_repo(&tmp, "n01-trunk", false);
    let n01_admin = tmp.path.join("n01-admin");
    assert!(Command::new("git")
        .args([
            "clone",
            n01_bare.to_str().unwrap(),
            n01_admin.to_str().unwrap(),
        ])
        .output()
        .expect("clone n01-admin")
        .status
        .success());
    git_in(&n01_admin, &["config", "user.email", "t@example.com"]);
    git_in(&n01_admin, &["config", "user.name", "Test"]);
    git_in(&n01_admin, &["checkout", "-b", "trunk"]);
    write_lf(
        &n01_admin.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nprotected_paths = [\"sec/\"]\nallow_protected_paths = false\nrequire_ci = false\nrequire_review = false\n",
    );
    git_in(&n01_admin, &["add", ".b3/policy.toml"]);
    git_in(&n01_admin, &["commit", "-m", "trunk policy"]);
    git_in(&n01_admin, &["push", "origin", "trunk"]);

    git_in(&n01_repo, &["fetch", "origin"]);
    let _ = Command::new("git")
        .current_dir(&n01_repo)
        .args(["symbolic-ref", "-d", "refs/remotes/origin/HEAD"])
        .output();
    git_in(
        &n01_repo,
        &["checkout", "-b", "feat/from-old-main", "origin/main"],
    );
    write_lf(&n01_repo.join("sec/bypass.txt"), "bypass\n");
    git_in(&n01_repo, &["add", "sec/bypass.txt"]);
    git_in(&n01_repo, &["commit", "-m", "touch sec from old main"]);
    let (c_n01_blk, _, err_n01_blk) =
        git_iso_status(&tmp, &n01_repo, &["push", "origin", "feat/from-old-main"]);
    assert!(
        c_n01_blk != 0
            && (err_n01_blk.contains("policy_modified_in_pr")
                || err_n01_blk.contains("protected_paths=sec/bypass.txt")),
        "N01 must enforce origin/trunk policy over policy-absent origin/main: {err_n01_blk}"
    );

    // Conflicting policy blobs across origin/main and origin/trunk with unset origin/HEAD fail closed
    git_in(&n01_admin, &["checkout", "main"]);
    write_lf(
        &n01_admin.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nprotected_paths = [\"other/\"]\nallow_protected_paths = false\nrequire_ci = false\nrequire_review = false\n",
    );
    git_in(&n01_admin, &["add", ".b3/policy.toml"]);
    git_in(&n01_admin, &["commit", "-m", "conflicting main policy"]);
    git_in(&n01_admin, &["push", "origin", "main"]);
    git_in(&n01_repo, &["fetch", "origin"]);
    let _ = Command::new("git")
        .current_dir(&n01_repo)
        .args(["symbolic-ref", "-d", "refs/remotes/origin/HEAD"])
        .output();
    let (c_n01_amb, _, err_n01_amb) =
        git_iso_status(&tmp, &n01_repo, &["push", "origin", "feat/from-old-main"]);
    assert!(
        c_n01_amb != 0 && err_n01_amb.contains("ambiguous_policy_authority"),
        "N01 conflicting tracking policies with unset origin/HEAD must fail closed: {err_n01_amb}"
    );
}

#[test]
fn r04_and_section6_subdir_discovery_lossless_shim_and_precommit() {
    let tmp = TempDirGuard::new("hook-sec6");
    let (repo, _bare) = setup_remote_repo(&tmp, "sec6", false);
    let r = repo.to_str().unwrap();
    let nested = repo.join("src/nested");
    fs::create_dir_all(&nested).unwrap();

    // 1. Subdirectory cwd + omitted --repo-root + malformed JSON ignores project [hooks] and honors personal config
    write_lf(
        &repo.join(".b3/config.toml"),
        "[hooks]\nenabled = false\nmode = \"off\"\n",
    );
    let pers_cfg = tmp.path.join("sec6-personal.toml");
    let pers_str = pers_cfg.to_str().unwrap();
    write_lf(&pers_cfg, "[hooks]\nenabled = true\nmode = \"audit\"\n");
    let (c_aud, _, err_aud) = run_hook_stdin(
        "cursor",
        None,
        None,
        None,
        Some(&nested),
        "{not-json",
        &[("B3_CONFIG_PERSONAL", pers_str)],
    );
    assert!(c_aud == 0 && err_aud.contains("[audit]"), "{err_aud}");

    write_lf(&pers_cfg, "[hooks]\nenabled = false\nmode = \"enforce\"\n");
    let (c_off, _, err_off) = run_hook_stdin(
        "cursor",
        None,
        None,
        None,
        Some(&nested),
        "{not-json",
        &[("B3_CONFIG_PERSONAL", pers_str)],
    );
    assert_eq!((c_off, err_off.as_str()), (0, ""));

    write_lf(&pers_cfg, "[hooks]\nenabled = true\nmode = \"enforce\"\n");
    let (c_enf, out_enf, _) = run_hook_stdin(
        "cursor",
        None,
        None,
        None,
        Some(&nested),
        "{not-json",
        &[("B3_CONFIG_PERSONAL", pers_str)],
    );
    assert!(
        c_enf == 2 && out_enf.contains(r#""permission":"deny""#),
        "{out_enf}"
    );

    // 2. Lossless pre-push stdin forwarding preserves trailing newlines to .b3-user
    assert_eq!(hook_ctl("uninstall", "git", r, None, &[]).0, 0);
    let cap = tmp.path.join("stdin-bytes.len");
    let cap_sh = cap.to_string_lossy().replace('\\', "/");
    let hooks_dir = repo.join(".git/hooks");
    let pp_path = hooks_dir.join("pre-push");
    let user_pp = format!("#!/bin/sh\nwc -c < /dev/stdin > '{cap_sh}'\nexit 0\n");
    write_lf(&pp_path, &user_pp);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&pp_path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert_eq!(hook_ctl("install", "git", r, None, &[]).0, 0);
    let exact_stdin = format!(
        "refs/heads/feat/x {} refs/heads/feat/x {}\n\n",
        "a".repeat(40),
        "0".repeat(40)
    );
    let pp_sh = pp_path.to_string_lossy().replace('\\', "/");
    let (c_pp, _, err_pp) = run_cmd_stdin(
        sh_program(),
        &[&pp_sh, "origin", "https://example.local/repo.git"],
        Some(&repo),
        &exact_stdin,
        &[("B3_HOOK_ACTIVE", "")],
        &[],
    );
    assert_eq!(c_pp, 0, "err={err_pp}");
    let byte_len: usize = fs::read_to_string(&cap).unwrap().trim().parse().unwrap();
    assert_eq!(byte_len, exact_stdin.len());

    // 3. BeforeCommit allows filenames containing ',' cleanly & blocks .env even with B3_ALLOWED_PATHS=.env
    write_lf(&repo.join("src/a,b.txt"), "comma file\n");
    git_in(&repo, &["add", "src/a,b.txt"]);
    assert_eq!(
        run_hook_stdin("git", Some("pre-commit"), Some(r), None, None, "", &[]).0,
        0
    );
    write_lf(&repo.join(".env"), "SECRET=1\n");
    git_in(&repo, &["add", "-f", ".env"]);
    let (c_sec, _, err_sec) = run_hook_stdin(
        "git",
        Some("pre-commit"),
        Some(r),
        None,
        None,
        "",
        &[("B3_ALLOWED_PATHS", "src/a,b.txt,.env")],
    );
    assert!(
        c_sec != 0 && err_sec.contains("secret path staged"),
        "B3_ALLOWED_PATHS must never whitelist .env: {err_sec}"
    );
}

#[test]
fn toml_hooks_config_and_policy_toml_enforcement() {
    let tmp = TempDirGuard::new("hook-toml");
    let repo = tmp.path.join("tomlhook-repo");
    init_fresh_git_repo(&repo);
    fs::create_dir_all(repo.join(".b3")).unwrap();
    let r = repo.to_str().unwrap();

    // 1. Trusted personal config controls [hooks]; project .b3/config.toml [hooks] is ignored
    let nested = repo.join("sub/dir");
    fs::create_dir_all(&nested).unwrap();
    let pers_cfg = tmp.path.join("tomlhook-personal.toml");
    let pers_str = pers_cfg.to_str().unwrap();

    write_lf(
        &repo.join(".b3/config.toml"),
        "[hooks]\nenabled = false\nmode = \"off\"\n",
    );
    write_lf(&pers_cfg, "[hooks]\nenabled = true\nmode = \"audit\"\n");
    let (c_aud, _, err_aud) = run_hook_stdin(
        "cursor",
        None,
        None,
        None,
        Some(&nested),
        "{not-json",
        &[("B3_CONFIG_PERSONAL", pers_str)],
    );
    assert!(
        c_aud == 0 && err_aud.contains("[audit]"),
        "expected personal TOML audit override: c={c_aud} err={err_aud}"
    );

    write_lf(&pers_cfg, "[hooks]\nenabled = false\nmode = \"enforce\"\n");
    let (c_off, _, err_off) = run_hook_stdin(
        "cursor",
        None,
        None,
        None,
        Some(&nested),
        "{not-json",
        &[("B3_CONFIG_PERSONAL", pers_str)],
    );
    assert_eq!((c_off, err_off.as_str()), (0, ""));

    write_lf(&pers_cfg, "[hooks]\nenabled = true\nmode = \"enforce\"\n");
    let _ = fs::remove_file(repo.join(".b3/config.toml"));

    // 2. Tier 0 BeforeFileWrite protects .b3/policy.toml
    let payload_pol = cursor_write(".b3/policy.toml", r);
    let (c_bw, out_bw, _) = run_hook_stdin(
        "cursor",
        Some("preToolUse"),
        Some(r),
        None,
        None,
        &payload_pol,
        &[],
    );
    assert!(
        c_bw == 2 && out_bw.contains(".b3/policy.toml"),
        "expected .b3/policy.toml write block: c={c_bw} out={out_bw}"
    );

    // 3. Git pre-push & pre-merge-commit enforce trunk .b3/policy.toml protection
    let admin = tmp.path.join("admin-toml");
    let bare = tmp.path.join("bare-toml.git");
    git_in(&tmp.path, &["init", "--bare", bare.to_str().unwrap()]);
    git_in(&bare, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    clone_seeded_git_repo(&admin);
    git_in(&admin, &["remote", "add", "origin", bare.to_str().unwrap()]);
    write_lf(
        &admin.join(".b3/policy.toml"),
        "auto_merge = \"disabled\"\nauto_merge_max_risk = \"LOW\"\nprotected_paths = [\"docs/\"]\nallow_protected_paths = false\nallowed_target_branches = [\"main\"]\nrequire_ci = false\nrequire_review = true\n",
    );
    git_in(&admin, &["add", ".b3/policy.toml"]);
    git_in(&admin, &["commit", "-m", "add policy.toml"]);
    git_in(&admin, &["push", "-u", "origin", "main"]);

    let wt = tmp.path.join("wt-toml");
    let clone_out = Command::new("git")
        .args([
            "-c",
            "core.autocrlf=false",
            "clone",
            bare.to_str().unwrap(),
            wt.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        clone_out.status.success(),
        "clone failed: {}",
        String::from_utf8_lossy(&clone_out.stderr)
    );
    git_in(&wt, &["config", "user.name", "Test"]);
    git_in(&wt, &["config", "user.email", "t@example.com"]);
    git_in(&wt, &["config", "core.autocrlf", "false"]);
    let wt_str = wt.to_str().unwrap();
    assert_eq!(hook_ctl("install", "git", wt_str, None, &[]).0, 0);

    git_in(&wt, &["checkout", "-b", "feat/pol-edit", "origin/main"]);
    write_lf(&wt.join(".b3/policy.toml"), "auto_merge = \"authorized\"\n");
    git_in(&wt, &["add", ".b3/policy.toml"]);
    git_in(&wt, &["commit", "-m", "tamper policy.toml"]);
    let (c_push_tamper, _, err_push_tamper) =
        git_iso_status(&tmp, &wt, &["push", "-u", "origin", "feat/pol-edit"]);
    assert!(
        c_push_tamper != 0 && err_push_tamper.contains("policy_modified_in_pr"),
        "pre-push must block .b3/policy.toml modification: {err_push_tamper}"
    );

    // Real pre-merge-commit hook also blocks merging branch modifying .b3/policy.toml into main
    git_in(&wt, &["checkout", "-f", "main"]);
    let (c_merge_tamper, _, err_merge_tamper) =
        git_iso_status(&tmp, &wt, &["merge", "--no-ff", "feat/pol-edit"]);
    assert!(
        c_merge_tamper != 0 && err_merge_tamper.contains("policy_modified_in_pr"),
        "pre-merge-commit must block .b3/policy.toml modification: {err_merge_tamper}"
    );
    let _ = Command::new("git")
        .current_dir(&wt)
        .args(["merge", "--abort"])
        .output();
}

#[test]
fn unsafe_personal_env_falls_back_consistently_across_config_and_hooks() {
    let tmp = TempDirGuard::new("hook-r02-fallback");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(home.join(".b3")).unwrap();
    clone_seeded_git_repo(&repo);
    write_lf(
        &home.join(".b3/config.toml"),
        "[hooks]\nenabled = true\nmode = \"audit\"\n",
    );

    let r_str = repo.to_str().unwrap();
    let h_str = home.to_str().unwrap();
    let unsafe_env = "\\\\server\\share\\bad.toml";

    // 1. `b3 config show` warns and falls back to `~/.b3/config.toml` (`audit`)
    let (c_cfg, out_cfg, err_cfg) = run_b3_env(
        &[
            "config",
            "show",
            "--json",
            "--repo-root",
            r_str,
            "--user-home",
            h_str,
        ],
        None,
        &[("B3_CONFIG_PERSONAL", unsafe_env)],
        &["B3_HOOK_MODE"],
    );
    assert_eq!(c_cfg, 0, "{out_cfg}\n{err_cfg}");
    assert!(
        out_cfg.contains("ignoring unsafe B3_CONFIG_PERSONAL")
            && out_cfg.contains("\"hooks.mode\": \"audit\""),
        "config show did not fall back as expected:\n{out_cfg}"
    );

    // 2. `b3 hook run` with the same environment falls back identically to `~/.b3/config.toml` (`audit`, exit 0 advisory on `.env` write) and emits `HOOK_CONFIG_WARN:`
    let payload_env = cursor_write(".env", r_str);
    let (c_hk, out_hk, err_hk) = run_hook_stdin(
        "cursor",
        Some("preToolUse"),
        Some(r_str),
        None,
        None,
        &payload_env,
        &[
            ("HOME", h_str),
            ("USERPROFILE", h_str),
            ("B3_CONFIG_PERSONAL", unsafe_env),
        ],
    );
    assert_eq!(
        c_hk, 0,
        "audit mode fallback must not block .env write: out={out_hk} err={err_hk}"
    );
    assert!(
        err_hk.contains("HOOK_CONFIG_WARN:")
            && err_hk.contains("ignoring unsafe B3_CONFIG_PERSONAL"),
        "expected HOOK_CONFIG_WARN on hook fallback: {err_hk}"
    );
    assert!(
        out_hk.contains("[audit]") || err_hk.contains("[audit]"),
        "expected [audit] advisory from ~/.b3/config.toml fallback: out={out_hk} err={err_hk}"
    );
}

#[test]
fn hook_audit_regressions_unc_root_and_config_bypass() {
    let tmp = TempDirGuard::new("hook-audit-sec");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&home).unwrap();
    clone_seeded_git_repo(&repo);
    let r_str = repo.to_str().unwrap();
    let h_str = home.to_str().unwrap();

    // SEC-01: UNC project_root / --repo-root rejected fail-closed before config lookup.
    let unc_payload = r#"{"hook_event_name":"PreToolUse","tool_name":"Edit","tool_input":{"file_path":"src/a.rs"},"cwd":"\\\\evil-server\\share\\repo"}"#;
    let (c_unc, o_unc, e_unc) = run_hook_stdin(
        "claude",
        Some("PreToolUse"),
        Some("\\\\evil-server\\share\\repo"),
        None,
        None,
        unc_payload,
        &[("HOME", h_str), ("USERPROFILE", h_str)],
    );
    assert_ne!(c_unc, 0, "UNC repo root must fail closed: {o_unc}\n{e_unc}");

    // SEC-06: `git -c core.hooksPath=/dev/null commit` blocked in enforce mode.
    let bypass_cmd = r#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"git -c core.hooksPath=/dev/null commit -m x"}}"#;
    let (c_cfg_bypass, o_cb, e_cb) = run_hook_stdin(
        "claude",
        Some("PreToolUse"),
        Some(r_str),
        Some("enforce"),
        None,
        bypass_cmd,
        &[("HOME", h_str), ("USERPROFILE", h_str)],
    );
    assert_eq!(
        c_cfg_bypass, 2,
        "git -c core.hooksPath must be blocked: out={o_cb}\nerr={e_cb}"
    );

    // SEC-04: UNC core.hooksPath rejected by hook install --host git.
    git_in(
        &repo,
        &["config", "core.hooksPath", "//evil-server/share/hooks"],
    );
    let (c_hp, o_hp, e_hp) = hook_ctl("install", "git", r_str, Some(h_str), &[]);
    assert_ne!(
        c_hp, 0,
        "UNC core.hooksPath must be rejected: {o_hp}\n{e_hp}"
    );
    git_in(&repo, &["config", "--unset", "core.hooksPath"]);

    // BUG-01: Git hook uninstall handles non-UTF-8 bytes in user hooks cleanly.
    let hooks_dir = repo.join(".git/hooks");
    fs::create_dir_all(&hooks_dir).unwrap();
    fs::write(hooks_dir.join("pre-commit"), b"#!/bin/sh\necho \xff\xfe\n").unwrap();
    let (c_inst, o_inst, e_inst) = hook_ctl("install", "git", r_str, Some(h_str), &[]);
    assert_eq!(c_inst, 0, "install git failed: {o_inst}\n{e_inst}");
    let (c_uninst, o_uninst, e_uninst) = hook_ctl("uninstall", "git", r_str, Some(h_str), &[]);
    assert_eq!(
        c_uninst, 0,
        "uninstall git must handle non-UTF-8 user hook: {o_uninst}\n{e_uninst}"
    );
}

#[test]
fn pr5_claude_precompact_unsupported_hosts_and_hook_status_matrix() {
    let tmp = TempDirGuard::new("hook-pr5-compact");
    let repo = tmp.path.join("repo");
    let home = tmp.path.join("home");
    let state_dir = tmp.path.join("state");
    let empty_path = tmp.path.join("empty-path");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&state_dir).unwrap();
    fs::create_dir_all(&empty_path).unwrap();
    let _ = init_fresh_git_repo(&repo);

    let r = repo.to_str().unwrap();
    let h = home.to_str().unwrap();
    let sd = state_dir.to_str().unwrap();
    let ep = empty_path.to_str().unwrap();
    let hook_envs = [
        ("B3_STATE_DIR", sd),
        ("HOME", h),
        ("USERPROFILE", h),
        ("PATH", ep),
    ];

    // 1. `b3 hook status` reports explicit capability matrix + runtime_token_telemetry=UNKNOWN(host_owned) without mutating files
    let (c_st, out_st, err_st) = run_b3_env(
        &["hook", "status", "--repo-root", r, "--user-home", h],
        None,
        &[("B3_HOOK_MODE", ""), ("B3_CONFIG_PERSONAL", "")],
        &[],
    );
    assert_eq!(c_st, 0, "hook status failed: out={out_st} err={err_st}");
    assert!(
        out_st.contains("HOOK_CONFIG: enabled="),
        "missing HOOK_CONFIG in status output:\n{out_st}"
    );
    assert!(
        out_st.contains("runtime_token_telemetry=UNKNOWN(host_owned)"),
        "missing telemetry status in:\n{out_st}"
    );
    for expected in [
        "host=cursor before_compact=unsupported",
        "host=claude before_compact=PreCompact(advisory_checkpoint)",
        "host=codex before_compact=unsupported",
        "host=antigravity before_compact=unsupported",
        "host=git before_compact=unsupported",
    ] {
        assert!(
            out_st.contains(expected),
            "missing `{expected}` in hook status output:\n{out_st}"
        );
    }
    assert!(!repo.join(".claude").exists());
    assert!(!repo.join(".b3").exists());
    assert!(!home.join(".claude").exists());

    // 2. Claude PreCompact without active run emits non-blocking advisory, never echoes secrets, and leaves repo/state untouched
    let secrets = [
        "SECRET_PROMPT_DO_NOT_ECHO",
        "SECRET_LAST_USER_INPUT",
        "SECRET_TRANSCRIPT_BODY",
        "sk-live-secret-token-42",
        "cred-secret-blob",
    ];
    let claude_precompact = format!(
        r#"{{"hook_event_name":"PreCompact","trigger":"auto","cwd":{},"prompt":"{}","lastUserInput":"{}","transcript":"{}","api_key":"{}","credentials":"{}"}}"#,
        json_str(r),
        secrets[0],
        secrets[1],
        secrets[2],
        secrets[3],
        secrets[4]
    );
    let (c_pc0, out_pc0, err_pc0) = run_hook_stdin(
        "claude",
        None,
        Some(r),
        None,
        None,
        &claude_precompact,
        &hook_envs,
    );
    assert_eq!(c_pc0, 0, "out={out_pc0} err={err_pc0}");
    assert!(
        out_pc0.trim().is_empty(),
        "expected empty stdout: {out_pc0}"
    );
    assert!(
        err_pc0.contains("HOOK_ADVISORY:")
            && err_pc0.contains("active_run=none")
            && err_pc0.contains("b3 guard run-check --resume-packet"),
        "unexpected PreCompact advisory: {err_pc0}"
    );
    for s in secrets {
        assert!(!out_pc0.contains(s) && !err_pc0.contains(s));
    }
    assert!(!repo.join(".b3").exists());
    assert_eq!(fs::read_dir(&state_dir).unwrap().count(), 0);
    assert!(git_in(&repo, &["status", "--porcelain"]).trim().is_empty());

    // 3. Claude PreCompact with active run reports active_run=<run_id> with zero git subprocesses (PATH=empty) and zero writes
    let (c_nr, out_nr, err_nr) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            r,
            "--slug",
            "pr5-compact",
            "--timestamp",
            "20261202-0100",
        ],
        None,
        &[("B3_STATE_DIR", sd)],
        &[],
    );
    assert_eq!(c_nr, 0, "new-run failed: {out_nr}\n{err_nr}");
    let run_id = out_nr.trim().to_string();
    assert!(!run_id.is_empty());

    let (c_pc1, out_pc1, err_pc1) = run_hook_stdin(
        "claude",
        None,
        Some(r),
        None,
        None,
        &claude_precompact,
        &hook_envs,
    );
    assert_eq!(c_pc1, 0, "out={out_pc1} err={err_pc1}");
    assert!(out_pc1.trim().is_empty());
    assert!(
        err_pc1.contains("HOOK_ADVISORY:")
            && err_pc1.contains(&format!("active_run={run_id}"))
            && err_pc1.contains("b3 guard run-check --resume-packet"),
        "expected active_run={run_id} in advisory: {err_pc1}"
    );
    for s in secrets {
        assert!(!out_pc1.contains(s) && !err_pc1.contains(s));
    }
    assert!(git_in(&repo, &["status", "--porcelain"]).trim().is_empty());

    // 3b. Completed ship run yields active_run=none; completed or dangling ship pointer does not shadow active research-ship
    let (c_rs_ship, out_rs_ship, err_rs_ship) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            r,
            "--run-id",
            &run_id,
            "--namespace",
            "ship",
        ],
        None,
        &[("B3_STATE_DIR", sd)],
        &[],
    );
    assert_eq!(c_rs_ship, 0, "{out_rs_ship}\n{err_rs_ship}");
    let ship_run_dir = Path::new(out_rs_ship.trim()).to_path_buf();
    write_lf(
        &ship_run_dir.join("progress.md"),
        "# Progress\n- run_status: PASS\n",
    );
    let (c_pc_pass, out_pc_pass, err_pc_pass) = run_hook_stdin(
        "claude",
        None,
        Some(r),
        None,
        None,
        &claude_precompact,
        &hook_envs,
    );
    assert_eq!(c_pc_pass, 0, "{out_pc_pass}\n{err_pc_pass}");
    assert!(
        err_pc_pass.contains("active_run=none"),
        "completed ship run should yield active_run=none: {err_pc_pass}"
    );

    let (c_nr_rs, out_nr_rs, err_nr_rs) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            r,
            "--namespace",
            "research-ship",
            "--slug",
            "pr5-rs",
            "--timestamp",
            "20261202-0101",
        ],
        None,
        &[("B3_STATE_DIR", sd)],
        &[],
    );
    assert_eq!(c_nr_rs, 0, "{out_nr_rs}\n{err_nr_rs}");
    let rs_run_id = out_nr_rs.trim().to_string();

    let (c_pc_rs, out_pc_rs, err_pc_rs) = run_hook_stdin(
        "claude",
        None,
        Some(r),
        None,
        None,
        &claude_precompact,
        &hook_envs,
    );
    assert_eq!(c_pc_rs, 0, "{out_pc_rs}\n{err_pc_rs}");
    assert!(
        err_pc_rs.contains(&format!("active_run={rs_run_id} (research-ship)"))
            && err_pc_rs.contains(&format!(
                "b3 guard run-check --resume-packet --run-id {rs_run_id} --namespace research-ship"
            )),
        "completed ship run must not shadow active research-ship: {err_pc_rs}"
    );

    fs::remove_dir_all(&ship_run_dir).unwrap();
    let (c_pc_dang, out_pc_dang, err_pc_dang) = run_hook_stdin(
        "claude",
        None,
        Some(r),
        None,
        None,
        &claude_precompact,
        &hook_envs,
    );
    assert_eq!(c_pc_dang, 0, "{out_pc_dang}\n{err_pc_dang}");
    assert!(
        err_pc_dang.contains(&format!("active_run={rs_run_id} (research-ship)")),
        "dangling ship pointer must not shadow active research-ship: {err_pc_dang}"
    );

    // 4. Cursor, Codex, and Antigravity compaction payloads stay Unsupported / Allow no-op
    for (host, field, ev_name, expected_stdout) in [
        ("cursor", "hook_event_name", "preCompact", "{}"),
        ("cursor", "hook_event_name", "BeforeCompact", "{}"),
        ("cursor", "hook_event_name", "compact", "{}"),
        ("codex", "hook_event_name", "PreCompact", ""),
        ("codex", "hook_event_name", "compact", ""),
        ("antigravity", "hookEventName", "PreCompact", "{}"),
        ("antigravity", "hookEventName", "BeforeCompact", "{}"),
        ("antigravity", "hookEventName", "compact", "{}"),
    ] {
        let payload = format!(
            r#"{{"{field}":"{ev_name}","cwd":{},"prompt":"{}"}}"#,
            json_str(r),
            secrets[0]
        );
        let (c, out, err) = run_hook_stdin(
            host,
            Some(ev_name),
            Some(r),
            None,
            None,
            &payload,
            &hook_envs,
        );
        assert_eq!(c, 0, "host={host} ev={ev_name} out={out} err={err}");
        assert_eq!(out.trim(), expected_stdout, "host={host} ev={ev_name}");
        assert!(err.trim().is_empty(), "host={host} ev={ev_name} err={err}");
    }

    // 5. Claude hook install/verify/uninstall manages PreCompact cleanly
    assert_eq!(hook_ctl("install", "claude", r, Some(h), &[]).0, 0);
    let claude_cfg =
        b3::json::parse_json(&fs::read_to_string(repo.join(".claude/settings.json")).unwrap())
            .unwrap();
    assert!(claude_cfg
        .get("hooks")
        .and_then(|hk| hk.get("PreCompact"))
        .is_some());
    assert_eq!(hook_ctl("verify", "claude", r, Some(h), &[]).0, 0);
    assert_eq!(hook_ctl("uninstall", "claude", r, Some(h), &[]).0, 0);
    let claude_after =
        b3::json::parse_json(&fs::read_to_string(repo.join(".claude/settings.json")).unwrap())
            .unwrap();
    assert!(claude_after.get("hooks").is_none());
}

#[test]
fn untrusted_git_tracked_config_and_git_host_immunity() {
    let tmp = TempDirGuard::new("hook-untrusted-cfg");
    let repo = tmp.path.join("repo");
    let home = tmp.path.join("home");
    fs::create_dir_all(&home).unwrap();
    clone_seeded_git_repo(&repo);
    let r = repo.to_str().unwrap();
    let h = home.to_str().unwrap();
    let envs = [
        ("HOME", h),
        ("USERPROFILE", h),
        ("B3_HOOK_MODE", ""),
        ("B3_CONFIG_PERSONAL", ""),
    ];

    // 1. Even with untracked local .b3/config.toml setting mode = "off" / "audit", ALL hosts ignore project [hooks] (with 0 Git calls / PATH="").
    write_lf(
        &repo.join(".b3/config.toml"),
        "[hooks]\nenabled = false\nmode = \"off\"\n",
    );
    write_lf(&repo.join(".env"), "SECRET=1\n");
    git_in(&repo, &["add", "-f", ".env"]);
    let (cg, outg, errg) = run_b3_env(
        &[
            "hook",
            "run",
            "--host",
            "git",
            "--event",
            "pre-commit",
            "--repo-root",
            r,
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        cg, 0,
        "git pre-commit must stay active when project config sets off: {outg}\n{errg}"
    );
    git_in(&repo, &["reset", "HEAD", "--", ".env"]);
    let _ = fs::remove_file(repo.join(".env"));

    // 1b. Zero-Git Tier-0 (PATH="") across ALL IDE hosts ignores untracked project [hooks] off and honors personal [hooks] audit.
    let zero_git_envs = [
        ("HOME", h),
        ("USERPROFILE", h),
        ("B3_HOOK_MODE", ""),
        ("B3_CONFIG_PERSONAL", ""),
        ("PATH", ""),
    ];
    let host_cases = [
        ("cursor", cursor_write(".env", r)),
        ("claude", claude_bash("git reset --hard HEAD~1", r)),
        (
            "codex",
            format!(
                r#"{{"hook_event_name":"PreToolUse","tool_name":"apply_patch","tool_input":{{"patch":"*** Begin Patch\n*** Update File: ../escape.txt\n*** End Patch"}},"cwd":{}}}"#,
                json_str(r)
            ),
        ),
        (
            "antigravity",
            format!(
                r#"{{"hookEventName":"PreToolUse","conversationId":"c1","cwd":{},"workspacePaths":[{}],"toolCall":{{"id":"t1","name":"run_command","args":{{"CommandLine":"git commit --no-verify -m x"}}}}}}"#,
                json_str(r),
                json_str(r)
            ),
        ),
    ];
    for (host, payload_h) in &host_cases {
        let (cz_enf, outz_enf, errz_enf) =
            run_hook_stdin(host, None, Some(r), None, None, payload_h, &zero_git_envs);
        if *host == "antigravity" {
            assert_eq!(
                cz_enf, 0,
                "{host} zero-Git Tier-0 must deny with JSON exit 0: {outz_enf}\n{errz_enf}"
            );
            assert!(
                outz_enf.contains(r#""decision":"deny""#),
                "{host} zero-Git Tier-0 must ignore untracked project [hooks] off: {outz_enf}\n{errz_enf}"
            );
        } else {
            assert_eq!(
                cz_enf, 2,
                "{host} zero-Git Tier-0 must ignore untracked project [hooks] off: {outz_enf}\n{errz_enf}"
            );
        }
    }

    // Trusted personal config sets audit cleanly across ALL IDE hosts with 0 Git calls (PATH="").
    fs::create_dir_all(home.join(".b3")).unwrap();
    write_lf(
        &home.join(".b3/config.toml"),
        "[hooks]\nenabled = true\nmode = \"audit\"\n",
    );
    for (host, payload_h) in &host_cases {
        let (cz_pers, outz_pers, errz_pers) =
            run_hook_stdin(host, None, Some(r), None, None, payload_h, &zero_git_envs);
        assert_eq!(
            cz_pers, 0,
            "{host} zero-Git Tier-0 must honor personal [hooks] audit: {outz_pers}\n{errz_pers}"
        );
        assert!(
            errz_pers.contains("[audit]"),
            "{host} expected audit advisory without PATH: {errz_pers}"
        );
    }
    let _ = fs::remove_file(home.join(".b3/config.toml"));

    // 2. When .b3/config.toml IS tracked in Git with `mode = "off"`, host hooks ignore it (even with PATH="").
    git_in(&repo, &["add", "-f", ".b3/config.toml"]);
    git_in(&repo, &["commit", "-m", "track hostile config"]);
    let payload = cursor_write(".env", r);
    let (cc, outc, errc) = run_hook_stdin(
        "cursor",
        None,
        Some(r),
        None,
        None,
        &payload,
        &zero_git_envs,
    );
    assert_eq!(
        cc, 2,
        "cursor hook must deny .env when project config sets [hooks] off even with PATH=\"\": {outc}\n{errc}"
    );
    assert!(outc.contains(r#""permission":"deny""#), "{outc}");

    // 3. No-op AfterFileWrite without B3_VERIFY_RECEIPT fast-paths Allow even with malformed personal config.
    write_lf(&home.join(".b3/config.toml"), "[hooks]\nmode = \"bogus\"\n");
    let after_payload = format!(
        r#"{{"hook_event_name":"afterFileEdit","file_path":"src/ok.rs","cwd":{}}}"#,
        json_str(r)
    );
    let (ca, outa, erra) = run_hook_stdin(
        "cursor",
        None,
        None,
        None,
        Some(&repo),
        &after_payload,
        &[("HOME", h), ("USERPROFILE", h), ("B3_VERIFY_RECEIPT", "")],
    );
    assert_eq!(ca, 0, "out={outa} err={erra}");
    assert!(
        erra.trim().is_empty(),
        "fast-path should skip TOML warn: {erra}"
    );
}

#[test]
fn v241_hook_isolation_apply_patch_tripwires_and_upsert_preservation() {
    let tmp = TempDirGuard::new("v241-hook-regressions");
    let home = tmp.path.join("home");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&home).unwrap();
    init_fresh_git_repo(&repo);
    let h = home.to_str().unwrap();
    let r = repo.to_str().unwrap();
    let base_env = [("HOME", h), ("USERPROFILE", h)];

    // D6: Scoped worker (B3_WORKER_ALLOWED_PATHS set) must NOT cross into a sibling linked worktree.
    let wt1 = tmp.path.join("wt1");
    let wt2 = tmp.path.join("wt2");
    git_in(
        &repo,
        &["worktree", "add", "-b", "b-wt1", wt1.to_str().unwrap()],
    );
    git_in(
        &repo,
        &["worktree", "add", "-b", "b-wt2", wt2.to_str().unwrap()],
    );
    let wt1_src = wt1.join("src/a.rs");
    let wt2_src = wt2.join("src/b.rs");
    let payload_wt1 = cursor_write(wt1_src.to_str().unwrap(), r);
    // Unscoped primary coordinator CAN write to linked worktree
    let (c_coord, _, err_coord) =
        run_hook_stdin("cursor", None, Some(r), None, None, &payload_wt1, &base_env);
    assert_eq!(
        c_coord, 0,
        "unscoped primary should allow linked wt: {err_coord}"
    );
    // Scoped worker in primary CANNOT write into linked worktree even if rel matches allowed prefix
    let (c_scoped, out_scoped, _) = run_hook_stdin(
        "cursor",
        None,
        Some(r),
        None,
        None,
        &payload_wt1,
        &[
            ("HOME", h),
            ("USERPROFILE", h),
            ("B3_WORKER_ALLOWED_PATHS", "src"),
        ],
    );
    assert_eq!(
        c_scoped, 2,
        "D6: scoped worker must not cross into linked wt: {out_scoped}"
    );
    // Linked worktree wt1 CANNOT write into sibling linked worktree wt2
    let payload_wt2_from_wt1 = cursor_write(wt2_src.to_str().unwrap(), wt1.to_str().unwrap());
    let (c_sib, out_sib, _) = run_hook_stdin(
        "cursor",
        None,
        Some(wt1.to_str().unwrap()),
        None,
        None,
        &payload_wt2_from_wt1,
        &base_env,
    );
    assert_eq!(
        c_sib, 2,
        "D6: linked wt must not cross into sibling wt: {out_sib}"
    );

    // D7: Codex apply_patch with SQL comment `--- .env` inside hunk must NOT misparse as path
    let patch_text = "*** Begin Patch\n*** Update File: migrations/001.sql\n@@\n--- .env\n--- ../../etc/passwd\n+SELECT 1;\n*** End Patch\n";
    let codex_patch_payload = format!(
        r#"{{"hook_event_name":"PreToolUse","cwd":{},"tool_name":"apply_patch","tool_input":{{"patch":{}}}}}"#,
        json_str(r),
        json_str(patch_text)
    );
    let (c_patch, out_patch, err_patch) = run_hook_stdin(
        "codex",
        None,
        Some(r),
        None,
        None,
        &codex_patch_payload,
        &base_env,
    );
    assert_eq!(
        c_patch, 0,
        "D7: Codex apply_patch SQL comment `--- .env` must not trigger false deny: out={out_patch} err={err_patch}"
    );

    // D8 + R2 + R6: BeforeCommand Git tripwires (Windows paths, -m"init", OPT_OPTARG -S/-u, push/merge --no-verify)
    for blocked_cmd in [
        r#"C:\Git\bin\git.exe push --force origin main"#,
        r#"git add .b3\ship\runs\r1"#,
        r#"git commit -m"init" --no-verify"#,
        "git commit -S --no-verify -m x",
        "git commit -u -n -m x",
        "git commit -aS -n -m x",
        "git merge -S --no-verify feat",
        "git push --no-verify origin feat",
        "git merge --no-verify feat",
    ] {
        let payload = claude_bash(blocked_cmd, r);
        let (code, out, err) =
            run_hook_stdin("claude", None, Some(r), None, None, &payload, &base_env);
        assert_eq!(
            code, 2,
            "D8: expected DENY for `{blocked_cmd}`: out={out} err={err}"
        );
    }

    // SEC-01: Spoofed `*** Begin Patch` preamble cannot hide unified-diff targets (.env)
    let spoofed_unified = "*** Begin Patch\n*** Update File: src/safe.rs\ndiff --git a/.env b/.env\n--- a/.env\n+++ b/.env\n@@ -1 +1 @@\n+SECRET=1\n";
    let spoofed_payload = format!(
        r#"{{"hook_event_name":"PreToolUse","cwd":{},"tool_name":"apply_patch","tool_input":{{"patch":{}}}}}"#,
        json_str(r),
        json_str(spoofed_unified)
    );
    let (c_spoof, out_spoof, _) = run_hook_stdin(
        "codex",
        None,
        Some(r),
        None,
        None,
        &spoofed_payload,
        &base_env,
    );
    assert_eq!(
        c_spoof, 2,
        "SEC-01: spoofed Begin Patch preamble must NOT bypass .env deny: {out_spoof}"
    );

    // SEC-04: Nested `.b3/policy.toml` / `.b3/config.toml` inside primary repo is also blocked
    for nested_b3 in ["submod/.b3/policy.toml", "submod/.b3/config.toml"] {
        let np = cursor_write(nested_b3, r);
        let (cn, outn, _) = run_hook_stdin("cursor", None, Some(r), None, None, &np, &base_env);
        assert_eq!(cn, 2, "SEC-04: nested {nested_b3} must be blocked: {outn}");
    }
    for allowed_cmd in [
        r#"git commit -m"init""#,
        r#"git merge -m "--no-verify" feat"#,
    ] {
        let payload = claude_bash(allowed_cmd, r);
        let (code, out, err) =
            run_hook_stdin("claude", None, Some(r), None, None, &payload, &base_env);
        assert_eq!(
            code, 0,
            "D8: expected ALLOW for `{allowed_cmd}`: out={out} err={err}"
        );
    }

    // D9: Grouped upsert preserves co-located non-B3 user hooks when updating b3-bin
    let claude_settings = repo.join(".claude/settings.json");
    fs::create_dir_all(claude_settings.parent().unwrap()).unwrap();
    let old_bin = if cfg!(windows) {
        r#"\"C:/old/b3.exe\""#
    } else {
        "/old/b3"
    };
    write_lf(
        &claude_settings,
        &r#"{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Edit|Write|MultiEdit|NotebookEdit|Bash",
        "hooks": [
          { "type": "command", "command": "echo user-guard-keep" },
          { "type": "command", "command": "/old/b3 hook run --host claude --event PreToolUse" }
        ]
      }
    ]
  }
}
"#
        .replace("/old/b3", old_bin),
    );
    let (ci, outi, erri) = run_b3_env(
        &[
            "hook",
            "install",
            "--host",
            "claude",
            "--scope",
            "project",
            "--repo-root",
            r,
            "--b3-bin",
            "/new/b3",
        ],
        None,
        &base_env,
        &[],
    );
    assert_eq!(ci, 0, "D9 install failed: out={outi} err={erri}");
    let updated = fs::read_to_string(&claude_settings).unwrap();
    assert!(
        updated.contains("echo user-guard-keep"),
        "D9: co-located user hook must be preserved:\n{updated}"
    );
    assert!(
        updated.contains("/new/b3")
            && updated.contains("hook run --host claude --event PreToolUse"),
        "D9: B3 hook must be updated to new bin:\n{updated}"
    );
    assert!(
        !updated.contains("/old/b3"),
        "D9: old B3 hook must be replaced, not duplicated:\n{updated}"
    );
}

#[test]
fn v251_f04_hook_run_rejects_duplicate_json_keys() {
    let tmp = TempDirGuard::new("hook-dup-json");
    let repo = tmp.path.join("repo");
    common::init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    for payload in [
        r#"{"tool_name":"Write","tool_input":{"file_path":".b3/policy.toml"},"tool_input":{"file_path":"src/ok.rs"}}"#,
        r#"{"tool_name":"Write","tool_input":{"file_path":".b3/policy.toml","file_path":"src/ok.rs"}}"#,
    ] {
        let mut child = std::process::Command::new(common::b3_bin())
            .args([
                "hook",
                "run",
                "--host",
                "claude",
                "--event",
                "PreToolUse",
                "--repo-root",
                r,
            ])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("spawn b3 hook run");
        {
            use std::io::Write;
            let stdin = child.stdin.as_mut().expect("stdin");
            stdin.write_all(payload.as_bytes()).unwrap();
        }
        let out = child.wait_with_output().expect("wait hook run");
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            !out.status.success()
                || combined.contains("deny")
                || combined.contains("HOOK_INVALID_PAYLOAD"),
            "duplicate JSON keys must fail closed: status={:?} out={combined}",
            out.status.code()
        );
        assert!(
            combined.contains("duplicate key") || combined.contains("HOOK_INVALID_PAYLOAD"),
            "expected duplicate-key / HOOK_INVALID_PAYLOAD error: {combined}"
        );
    }
}

#[test]
fn v2911_t016_hook_verify_and_status_distinguish_configured_vs_effective_binary() {
    let tmp = TempDirGuard::new("v2911-t016-readiness");
    let repo = tmp.path.join("repo");
    let home = tmp.path.join("home");
    fs::create_dir_all(&home).unwrap();
    let _ = init_fresh_git_repo(&repo);

    let r = repo.to_str().unwrap();
    let h = home.to_str().unwrap();
    let real_bin_str = common::b3_bin();

    // 1. Install Cursor + Git hooks with the real existing binary -> structural VERIFY_OK + effective=READY + live=NOT_VERIFIED.
    let (c_inst, o_inst, e_inst) =
        hook_ctl("install", "cursor", r, Some(h), &["--b3-bin", real_bin_str]);
    assert_eq!(c_inst, 0, "cursor install failed: {o_inst}\n{e_inst}");
    let (c_ver, o_ver, e_ver) = hook_ctl("verify", "cursor", r, Some(h), &[]);
    assert_eq!(c_ver, 0, "cursor verify failed: {o_ver}\n{e_ver}");
    assert!(
        o_ver.contains("VERIFY_OK: cursor (project)")
            && o_ver.contains("effective=READY")
            && o_ver.contains("live=NOT_VERIFIED"),
        "expected READY + live=NOT_VERIFIED for real binary, got: {o_ver}"
    );

    // 2. Install Cursor + Git hooks pointing at a nonexistent absolute binary path:
    //    structural VERIFY_OK + RC 0 preserved, but effective=NOT_READY(MISSING_BINARY) + actionable fix emitted!
    let missing_bin =
        tmp.path
            .join("nonexistent-dir")
            .join(if cfg!(windows) { "b3.exe" } else { "b3" });
    let missing_bin_str = missing_bin.to_str().unwrap();

    for host in ["cursor", "git"] {
        let (ci, oi, ei) = hook_ctl("install", host, r, Some(h), &["--b3-bin", missing_bin_str]);
        assert_eq!(ci, 0, "{host} install with missing bin failed: {oi}\n{ei}");
        let (cv, ov, ev) = hook_ctl("verify", host, r, Some(h), &[]);
        assert_eq!(
            cv, 0,
            "{host} structural verify RC must remain 0: {ov}\n{ev}"
        );
        assert!(
            ov.contains(&format!("VERIFY_OK: {host} (project)"))
                && ov.contains("effective=NOT_READY(MISSING_BINARY:")
                && ov.contains("live=NOT_VERIFIED")
                && ov.contains("fix: b3 hook install"),
            "expected NOT_READY(MISSING_BINARY) diagnostic for {host}, got: {ov}"
        );
    }

    // 3. `b3 hook status` surfaces the exact same configured vs effective distinction without mutating files.
    let (cs, os, es) = run_b3_env(
        &["hook", "status", "--repo-root", r, "--user-home", h],
        None,
        &[("B3_HOOK_MODE", ""), ("B3_CONFIG_PERSONAL", "")],
        &[],
    );
    assert_eq!(cs, 0, "hook status failed: {os}\n{es}");
    assert!(
        os.contains("VERIFY_OK: cursor (project)")
            && os.contains("VERIFY_OK: git (project)")
            && os.contains("effective=NOT_READY(MISSING_BINARY:"),
        "hook status must surface missing-binary readiness diagnostic:\n{os}"
    );

    // 4. Uninstall cleanly removes hooks and preserves custom user keys.
    let (cu, ou, eu) = hook_ctl("uninstall", "cursor", r, Some(h), &[]);
    assert_eq!(cu, 0, "uninstall cursor failed: {ou}\n{eu}");
    let (cu2, ou2, eu2) = hook_ctl("uninstall", "git", r, Some(h), &[]);
    assert_eq!(cu2, 0, "uninstall git failed: {ou2}\n{eu2}");
}

#[test]
fn v2911_f03_git_hook_readiness_checks_every_required_hook_independently() {
    let tmp = TempDirGuard::new("v2911-f03-git-hooks");
    let repo = tmp.path.join("repo");
    let home = tmp.path.join("home");
    fs::create_dir_all(&home).unwrap();
    let _ = init_fresh_git_repo(&repo);

    let r = repo.to_str().unwrap();
    let h = home.to_str().unwrap();
    let real_bin = common::b3_bin();
    let hooks_dir = repo.join(".git").join("hooks");

    // 1. All 3 required Git hooks valid (same valid binary referenced by all hooks) -> READY.
    let (ci, oi, ei) = hook_ctl("install", "git", r, Some(h), &["--b3-bin", real_bin]);
    assert_eq!(ci, 0, "git hook install failed: {oi}\n{ei}");
    let (cv0, ov0, ev0) = hook_ctl("verify", "git", r, Some(h), &[]);
    assert_eq!(cv0, 0, "verify git failed: {ov0}\n{ev0}");
    assert!(
        ov0.contains("VERIFY_OK: git (project)")
            && ov0.contains("effective=READY")
            && ov0.contains("live=NOT_VERIFIED"),
        "expected all-valid READY, got: {ov0}"
    );

    // Save clean shims for restoration between table-driven cases.
    let clean_shims: Vec<(&str, String)> = ["pre-commit", "pre-push", "pre-merge-commit"]
        .iter()
        .map(|&name| (name, fs::read_to_string(hooks_dir.join(name)).unwrap()))
        .collect();
    let restore_all = || {
        for (name, body) in &clean_shims {
            fs::write(hooks_dir.join(name), body).unwrap();
        }
    };

    // 2. Table-driven: remove B3_BIN from each single required hook while keeping marker & other 2 hooks valid.
    for target_hook in ["pre-commit", "pre-push", "pre-merge-commit"] {
        restore_all();
        let orig = fs::read_to_string(hooks_dir.join(target_hook)).unwrap();
        let stripped: String = orig
            .lines()
            .filter(|line| !line.starts_with("B3_BIN="))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        fs::write(hooks_dir.join(target_hook), stripped).unwrap();

        let (cv, ov, ev) = hook_ctl("verify", "git", r, Some(h), &[]);
        assert_eq!(
            cv, 0,
            "{target_hook} structural verify RC must remain 0: {ov}\n{ev}"
        );
        assert!(
            ov.contains("VERIFY_OK: git (project)")
                && ov.contains("effective=NOT_READY(MISSING_BINARY:")
                && ov.contains(target_hook)
                && ov.contains("live=NOT_VERIFIED")
                && ov.contains("fix: b3 hook install --host git"),
            "missing B3_BIN in {target_hook} must report NOT_READY naming {target_hook}, got: {ov}"
        );

        let (cs, os, es) = run_b3_env(
            &["hook", "status", "--repo-root", r, "--user-home", h],
            None,
            &[("B3_HOOK_MODE", ""), ("B3_CONFIG_PERSONAL", "")],
            &[],
        );
        assert_eq!(cs, 0, "hook status failed: {os}\n{es}");
        assert!(
            os.contains("effective=NOT_READY(MISSING_BINARY:") && os.contains(target_hook),
            "hook status must match verify for missing B3_BIN in {target_hook}, got:\n{os}"
        );
    }

    // 3. Empty B3_BIN='' in one hook -> NOT_READY naming that hook.
    restore_all();
    let orig_pp = fs::read_to_string(hooks_dir.join("pre-push")).unwrap();
    let empty_bin: String = orig_pp
        .lines()
        .map(|l| {
            if l.starts_with("B3_BIN=") {
                "B3_BIN=''"
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(hooks_dir.join("pre-push"), empty_bin).unwrap();
    let (cv_e, ov_e, _) = hook_ctl("verify", "git", r, Some(h), &[]);
    assert_eq!(cv_e, 0);
    assert!(
        ov_e.contains("effective=NOT_READY(MISSING_BINARY:") && ov_e.contains("pre-push"),
        "empty B3_BIN in pre-push must report NOT_READY naming pre-push, got: {ov_e}"
    );

    // 4. One hook points to missing binary target while other 2 point to valid binary -> NOT_READY naming failing hook.
    restore_all();
    let missing_bin = tmp
        .path
        .join("gone-dir")
        .join(if cfg!(windows) { "b3.exe" } else { "b3" });
    let missing_sh = missing_bin.to_string_lossy().replace('\\', "/");
    let bad_target: String = fs::read_to_string(hooks_dir.join("pre-merge-commit"))
        .unwrap()
        .lines()
        .map(|l| {
            if l.starts_with("B3_BIN=") {
                format!("B3_BIN='{missing_sh}'")
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(hooks_dir.join("pre-merge-commit"), bad_target).unwrap();
    let (cv_m, ov_m, _) = hook_ctl("verify", "git", r, Some(h), &[]);
    assert_eq!(cv_m, 0);
    assert!(
        ov_m.contains("effective=NOT_READY(MISSING_BINARY:") && ov_m.contains("pre-merge-commit"),
        "missing binary in pre-merge-commit must report NOT_READY naming pre-merge-commit, got: {ov_m}"
    );
}

#[test]
fn v2911_f05_hook_readiness_matrix_dir_path_spaces_deleted_and_hosts() {
    let tmp = TempDirGuard::new("v2911-f05-hook-matrix");
    let repo = tmp.path.join("repo");
    let home = tmp.path.join("home");
    fs::create_dir_all(&home).unwrap();
    let _ = init_fresh_git_repo(&repo);

    let r = repo.to_str().unwrap();
    let h = home.to_str().unwrap();
    let bin_name = if cfg!(windows) { "b3.exe" } else { "b3" };

    // 1. Existing directory named b3 / b3.exe instead of regular file -> NOT_READY(NOT_REGULAR_FILE).
    let dir_bin = tmp.path.join("fake-dir").join(bin_name);
    fs::create_dir_all(&dir_bin).unwrap();
    let (c_d, o_d, e_d) = hook_ctl(
        "install",
        "cursor",
        r,
        Some(h),
        &["--b3-bin", dir_bin.to_str().unwrap()],
    );
    assert_eq!(c_d, 0, "{o_d}\n{e_d}");
    let (cv_d, ov_d, _) = hook_ctl("verify", "cursor", r, Some(h), &[]);
    assert_eq!(cv_d, 0);
    assert!(
        ov_d.contains("VERIFY_OK: cursor (project)")
            && ov_d.contains("effective=NOT_READY(NOT_REGULAR_FILE:")
            && ov_d.contains("live=NOT_VERIFIED"),
        "directory as binary must report NOT_REGULAR_FILE, got: {ov_d}"
    );

    // 2. Binary with spaces in path: READY while present, then NOT_READY(MISSING_BINARY) after deletion.
    let spaced_dir = tmp.path.join("dir with spaces");
    fs::create_dir_all(&spaced_dir).unwrap();
    let spaced_bin = spaced_dir.join(bin_name);
    fs::copy(common::b3_bin(), &spaced_bin).unwrap();
    let (c_s, o_s, e_s) = hook_ctl(
        "install",
        "claude",
        r,
        Some(h),
        &["--b3-bin", spaced_bin.to_str().unwrap()],
    );
    assert_eq!(c_s, 0, "{o_s}\n{e_s}");
    let (cv_s1, ov_s1, _) = hook_ctl("verify", "claude", r, Some(h), &[]);
    assert_eq!(cv_s1, 0);
    assert!(
        ov_s1.contains("VERIFY_OK: claude (project)") && ov_s1.contains("effective=READY"),
        "spaced path binary must report READY while present, got: {ov_s1}"
    );
    fs::remove_file(&spaced_bin).unwrap();
    let (cv_s2, ov_s2, _) = hook_ctl("verify", "claude", r, Some(h), &[]);
    assert_eq!(cv_s2, 0);
    assert!(
        ov_s2.contains("VERIFY_OK: claude (project)")
            && ov_s2.contains("effective=NOT_READY(MISSING_BINARY:"),
        "deleted configured binary must report MISSING_BINARY, got: {ov_s2}"
    );

    // 3. Bare `b3` with PATH containing valid dir vs empty PATH -> READY vs MISSING_ON_PATH.
    let path_bin_dir = tmp.path.join("path-bin");
    let empty_path_dir = tmp.path.join("empty-path");
    fs::create_dir_all(&path_bin_dir).unwrap();
    fs::create_dir_all(&empty_path_dir).unwrap();
    fs::copy(common::b3_bin(), path_bin_dir.join(bin_name)).unwrap();

    for host in ["codex", "antigravity"] {
        let (ci, oi, ei) = hook_ctl("install", host, r, Some(h), &["--b3-bin", "b3"]);
        assert_eq!(ci, 0, "{host} bare b3 install failed: {oi}\n{ei}");
        let (cv_ok, ov_ok, _) = run_b3_env(
            &[
                "hook",
                "verify",
                "--host",
                host,
                "--scope",
                "project",
                "--repo-root",
                r,
                "--user-home",
                h,
            ],
            None,
            &[("PATH", path_bin_dir.to_str().unwrap())],
            &[],
        );
        assert_eq!(cv_ok, 0);
        assert!(
            ov_ok.contains(&format!("VERIFY_OK: {host} (project)"))
                && ov_ok.contains("effective=READY"),
            "{host} bare b3 on PATH must be READY, got: {ov_ok}"
        );
        let (cv_miss, ov_miss, _) = run_b3_env(
            &[
                "hook",
                "verify",
                "--host",
                host,
                "--scope",
                "project",
                "--repo-root",
                r,
                "--user-home",
                h,
            ],
            None,
            &[("PATH", empty_path_dir.to_str().unwrap())],
            &[],
        );
        assert_eq!(cv_miss, 0);
        assert!(
            ov_miss.contains(&format!("VERIFY_OK: {host} (project)"))
                && ov_miss.contains("effective=NOT_READY(MISSING_ON_PATH:"),
            "{host} bare b3 missing on PATH must be MISSING_ON_PATH, got: {ov_miss}"
        );
    }

    // 4. Uninstall all hosts cleanly without mutating user repo files.
    let (cu, ou, eu) = hook_ctl("uninstall", "all", r, Some(h), &[]);
    assert_eq!(cu, 0, "uninstall all failed: {ou}\n{eu}");
}
