//! Integration tests for single canonical multi-worktree state storage under `~/.b3/state` (or `state.dir`).

mod common;

use common::{
    b3_bin, create_dir_link, git_in, init_fresh_git_repo, run_b3_env_combined as run_b3_env,
    write_lf, TempDirGuard,
};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn remove_dir_link_only(link: &Path) {
    #[cfg(windows)]
    {
        let _ = fs::remove_dir(link);
    }
    #[cfg(not(windows))]
    {
        let _ = fs::remove_file(link);
    }
}

fn write_personal_state_cfg(cfg_path: &Path, state_dir: &Path) {
    write_lf(
        cfg_path,
        &format!(
            "[state]\ndir = \"{}\"\n",
            state_dir.to_string_lossy().replace('\\', "/")
        ),
    );
}

fn add_worktree_branch(repo: &Path, branch: &str, wt: &Path) {
    git_in(
        repo,
        &["worktree", "add", "-b", branch, wt.to_str().unwrap()],
    );
}

fn new_run_with_envs(
    repo: &Path,
    slug: &str,
    timestamp: Option<&str>,
    namespace: Option<&str>,
    envs: &[(&str, &str)],
    unset: &[&str],
) -> String {
    let repo_s = repo.to_string_lossy().into_owned();
    let mut args = vec!["guard", "new-run", "--repo-root", &repo_s, "--slug", slug];
    if let Some(ts) = timestamp {
        args.extend(["--timestamp", ts]);
    }
    if let Some(ns) = namespace {
        args.extend(["--namespace", ns]);
    }
    let (code, out, err) = run_b3_env(&args, None, envs, unset);
    assert_eq!(code, 0, "new-run ({slug}) failed: {out}\n{err}");
    out.trim().to_string()
}

fn resolve_run_with_envs(
    repo: &Path,
    run_id: Option<&str>,
    namespace: Option<&str>,
    envs: &[(&str, &str)],
    unset: &[&str],
) -> String {
    let repo_s = repo.to_string_lossy().into_owned();
    let mut args = vec!["guard", "resolve-run", "--repo-root", &repo_s];
    if let Some(id) = run_id {
        args.extend(["--run-id", id]);
    }
    if let Some(ns) = namespace {
        args.extend(["--namespace", ns]);
    }
    let (code, out, err) = run_b3_env(&args, None, envs, unset);
    assert_eq!(code, 0, "resolve-run failed: {out}\n{err}");
    out.trim().to_string()
}

fn assert_repo_json_rejected(
    repo: &Path,
    repo_json: &Path,
    bad_contents: &[&str],
    envs: &[(&str, &str)],
    unset: &[&str],
) {
    for bad_rj in bad_contents {
        write_lf(repo_json, bad_rj);
        let (rc_bad, ro_b, re_b) = run_b3_env(
            &["guard", "list-runs", "--repo-root", repo.to_str().unwrap()],
            None,
            envs,
            unset,
        );
        assert_ne!(rc_bad, 0, "bad repo.json must fail: {ro_b}\n{re_b}");
        assert!(re_b.contains("STATE_UNSAFE"), "{bad_rj}: {re_b}");
    }
}

fn run_cursor_write_hook(
    hook_root: &Path,
    target_path: &str,
    state_dir: Option<&Path>,
    personal_cfg: &Path,
    worker_allowed: Option<&str>,
) -> (i32, String) {
    let payload = format!(
        "{{\"hook_event_name\":\"preToolUse\",\"tool_name\":\"Write\",\"tool_input\":{{\"file_path\":{}}},\"cwd\":{}}}",
        b3::json::JsonValue::str(target_path.replace('\\', "/")).to_json_string(),
        b3::json::JsonValue::str(hook_root.to_string_lossy().replace('\\', "/")).to_json_string(),
    );
    let mut cmd = Command::new(b3_bin());
    cmd.args([
        "hook",
        "run",
        "--host",
        "cursor",
        "--event",
        "preToolUse",
        "--repo-root",
        hook_root.to_str().unwrap(),
        "--mode",
        "enforce",
    ])
    .current_dir(hook_root)
    .env("B3_HOOK_MODE", "enforce")
    .env("B3_CONFIG_PERSONAL", personal_cfg)
    .env_remove("B3_HOOK_ACTIVE")
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    match state_dir {
        Some(dir) => {
            cmd.env("B3_STATE_DIR", dir);
        }
        None => {
            cmd.env_remove("B3_STATE_DIR");
        }
    }
    match worker_allowed {
        Some(ap) => {
            cmd.env("B3_WORKER_ALLOWED_PATHS", ap);
        }
        None => {
            cmd.env_remove("B3_WORKER_ALLOWED_PATHS");
        }
    }
    let mut child = cmd.spawn().expect("spawn b3 hook");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let msg = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), msg)
}

#[test]
fn canonical_state_shares_repo_across_worktrees_survives_removal_and_protects_active_prune() {
    let tmp = TempDirGuard::new("state-home-wt");
    let home = tmp.path.join("home");
    let state_dir = tmp.path.join("b3-state");
    fs::create_dir_all(home.join(".b3")).unwrap();
    fs::create_dir_all(&state_dir).unwrap();

    // Configure personal config with custom state.dir
    let personal_cfg = home.join(".b3/config.toml");
    write_personal_state_cfg(&personal_cfg, &state_dir);

    let main_repo = tmp.path.join("my-project");
    init_fresh_git_repo(&main_repo);
    write_lf(&main_repo.join("src.txt"), "seed\n");
    git_in(&main_repo, &["add", "src.txt"]);
    git_in(&main_repo, &["commit", "-qm", "seed"]);

    // Two sibling linked worktrees for parallel tasks
    let wt_a = tmp.path.join("wt-a");
    let wt_b = tmp.path.join("wt-b");
    add_worktree_branch(&main_repo, "feat/task-a", &wt_a);
    add_worktree_branch(&main_repo, "feat/task-b", &wt_b);

    let envs = [("B3_CONFIG_PERSONAL", personal_cfg.to_str().unwrap())];
    let unset = ["B3_STATE_DIR"];

    // 1. Create parallel runs in wt-a and wt-b
    let id_a = new_run_with_envs(&wt_a, "task-a", Some("20261130-1000"), None, &envs, &unset);
    let id_b = new_run_with_envs(&wt_b, "task-b", Some("20261130-1000"), None, &envs, &unset);
    assert_ne!(id_a, id_b);

    // Neither worktree should get a `.b3/ship` runtime directory
    assert!(!wt_a.join(".b3/ship").exists());
    assert!(!wt_b.join(".b3/ship").exists());
    assert!(!main_repo.join(".b3/ship").exists());

    // Resolve each worktree's independent CURRENT pointer
    let dir_a = resolve_run_with_envs(&wt_a, None, None, &envs, &unset);
    assert!(
        dir_a.ends_with(&format!("/ship/runs/{id_a}")),
        "dir_a={dir_a}"
    );
    let dir_b = resolve_run_with_envs(&wt_b, None, None, &envs, &unset);
    assert!(
        dir_b.ends_with(&format!("/ship/runs/{id_b}")),
        "dir_b={dir_b}"
    );

    let run_a_path = Path::new(&dir_a);
    let run_b_path = Path::new(&dir_b);
    // Both share the exact same <repo-key>/ship/runs parent!
    assert_eq!(run_a_path.parent(), run_b_path.parent());
    assert!(run_a_path.join("meta.json").is_file());
    assert!(run_b_path.join("meta.json").is_file());

    // 2. Full end-to-end guard workflow in wt-a using {RUN_DIR} in canonical state
    write_lf(&wt_a.join("feat_a.txt"), "hello from wt-a\n");
    write_lf(&run_a_path.join("progress.md"), "- run_status: PASS\n");
    let rec_a = format!("{dir_a}/evidence/T001.verify");
    let (vc, vout, verr) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--verify-cmd",
            "echo verify-wt-a",
            "--receipt-path",
            &rec_a,
            "--task-id",
            "T001",
            "--relevant-paths",
            "feat_a.txt",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(vc, 0, "verify-run failed: {vout}\n{verr}");
    assert!(Path::new(&rec_a).is_file());

    let (vcc, vcout, vcerr) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--receipt-path",
            &rec_a,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(vcc, 0, "verify-check failed: {vcout}\n{vcerr}");

    git_in(&wt_a, &["add", "feat_a.txt"]);
    let (pcc, pcout, pcerr) = run_b3_env(
        &[
            "guard",
            "precommit",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--allowed-paths",
            "feat_a.txt",
            "--require-verify-receipt",
            &rec_a,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(pcc, 0, "precommit failed: {pcout}\n{pcerr}");

    let ledger_a = format!("{dir_a}/review-ledger.md");
    let (lc, lout, lerr) = run_b3_env(
        &[
            "guard",
            "review-ledger",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--action",
            "init",
            "--ledger-path",
            &ledger_a,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(lc, 0, "review-ledger init failed: {lout}\n{lerr}");

    let cache_a = format!("{dir_a}/context-cache.txt");
    let (cc, cout, cerr) = run_b3_env(
        &[
            "guard",
            "context-cache",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--action",
            "record",
            "--cache-path",
            &cache_a,
            "--scope-id",
            "T001",
            "--anchor-paths",
            "src.txt",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(cc, 0, "context-cache failed: {cout}\n{cerr}");

    // 3. Multi-worktree prune safety: wt-a still exists with CURRENT=id_a (status PASS).
    // Running `prune --keep 0` from wt-b MUST NOT delete wt-a's active run!
    let (prc, prout, _) = run_b3_env(
        &[
            "guard",
            "prune",
            "--repo-root",
            wt_b.to_str().unwrap(),
            "--keep",
            "0",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(prc, 0, "{prout}");
    assert!(
        run_a_path.is_dir(),
        "active wt-a run must not be pruned while wt-a exists"
    );

    // 4. Delete wt-a (`git worktree remove --force`) -> wt-a's run & evidence SURVIVE!
    git_in(
        &main_repo,
        &["worktree", "remove", "--force", wt_a.to_str().unwrap()],
    );
    assert!(!wt_a.exists());
    assert!(run_a_path.is_dir());
    assert!(run_a_path.join("progress.md").is_file());
    assert!(Path::new(&rec_a).is_file());

    // Main repo sees BOTH id_b and deleted wt-a's id_a in `list-runs` and `resolve-run --run-id`
    let (mlc, mlout, _) = run_b3_env(
        &[
            "guard",
            "list-runs",
            "--repo-root",
            main_repo.to_str().unwrap(),
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(mlc, 0, "{mlout}");
    assert!(mlout.contains(&id_a), "list-runs={mlout}");
    assert!(mlout.contains(&id_b), "list-runs={mlout}");

    let resolved_from_main = resolve_run_with_envs(&main_repo, Some(&id_a), None, &envs, &unset);
    assert_eq!(resolved_from_main, dir_a);

    // 5. Security: another repo's state receipt must be rejected by my-project!
    let other_repo = tmp.path.join("other-repo");
    init_fresh_git_repo(&other_repo);
    let (ovc, _, over) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            other_repo.to_str().unwrap(),
            "--receipt-path",
            &rec_a,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(ovc, 1);
    assert!(
        over.contains("VERIFY_CORRUPT: invalid receipt_path"),
        "{over}"
    );

    // 6. Security: symlink/reparse B3_STATE_DIR fails closed
    let symlink_state = tmp.path.join("state-link");
    create_dir_link(&symlink_state, &state_dir);
    let (slc, _, slerr) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            main_repo.to_str().unwrap(),
            "--slug",
            "blocked",
        ],
        None,
        &[("B3_STATE_DIR", symlink_state.to_str().unwrap())],
        &[],
    );
    assert_eq!(slc, 1);
    assert!(slerr.contains("STATE_CONFIG_INVALID"), "{slerr}");
    remove_dir_link_only(&symlink_state);

    // 7. Strict canonical state isolation: repo-local `.b3/ship/runs/` is never discovered or resolved
    let local_id = "20261129-0900-localonly";
    write_lf(
        &main_repo.join(format!(".b3/ship/runs/{local_id}/progress.md")),
        "- run_status: PASS\n",
    );
    let (lfc, lfout, _) = run_b3_env(
        &[
            "guard",
            "list-runs",
            "--repo-root",
            main_repo.to_str().unwrap(),
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(lfc, 0);
    assert!(!lfout.contains(local_id), "{lfout}");
    let (lrc, _, lrer) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            main_repo.to_str().unwrap(),
            "--run-id",
            local_id,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(lrc, 1);
    assert!(lrer.contains("RESOLVE_FAIL: run not found"), "{lrer}");
}

#[test]
fn canonical_state_bare_repo_and_hooks() {
    let tmp = TempDirGuard::new("state-home-edge");
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();

    // 1. Bare repo with two worktrees must share the same `<bare-name>-<hash>` folder
    let seed = tmp.path.join("seed-src");
    init_fresh_git_repo(&seed);
    write_lf(&seed.join("f.txt"), "seed\n");
    git_in(&seed, &["add", "f.txt"]);
    git_in(&seed, &["commit", "-qm", "seed"]);

    let bare = tmp.path.join("bare-proj.git");
    git_in(
        &tmp.path,
        &[
            "clone",
            "--bare",
            seed.to_str().unwrap(),
            bare.to_str().unwrap(),
        ],
    );
    let wt1 = tmp.path.join("wt-alpha");
    let wt2 = tmp.path.join("wt-beta");
    add_worktree_branch(&bare, "b1", &wt1);
    add_worktree_branch(&bare, "b2", &wt2);

    let sd_str = state_dir.to_str().unwrap();
    let state_envs = [("B3_STATE_DIR", sd_str)];

    let _id1 = new_run_with_envs(&wt1, "one", None, None, &state_envs, &[]);
    let _id2 = new_run_with_envs(&wt2, "two", None, None, &state_envs, &[]);

    let p1 = resolve_run_with_envs(&wt1, None, None, &state_envs, &[]);
    let p2 = resolve_run_with_envs(&wt2, None, None, &state_envs, &[]);
    assert_eq!(Path::new(&p1).parent(), Path::new(&p2).parent());
    let shared_repo_dir = Path::new(&p1)
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let repo_folder = shared_repo_dir.file_name().unwrap().to_string_lossy();
    assert!(
        repo_folder.starts_with("bare-proj-"),
        "repo_folder={repo_folder}"
    );

    // Inject `.tmp.` file and traversal string into `current/`: `badid` must fail closed (`PRUNE_FAIL`),
    // then once removed, `.tmp.` file is safely ignored by `prune`.
    let current_dir = Path::new(&p1)
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("current");
    write_lf(&current_dir.join("deadbeef.tmp.1234"), "../bad-tmp\n");
    write_lf(&current_dir.join("badid"), "../escape\n");
    let (pc_bad, _, perr_bad) = run_b3_env(
        &[
            "guard",
            "prune",
            "--repo-root",
            wt1.to_str().unwrap(),
            "--keep",
            "0",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_eq!(pc_bad, 1, "{perr_bad}");
    assert!(
        perr_bad.contains("PRUNE_FAIL: corrupt current pointer"),
        "{perr_bad}"
    );
    fs::remove_file(current_dir.join("badid")).unwrap();

    let (pc, pout, perr) = run_b3_env(
        &[
            "guard",
            "prune",
            "--repo-root",
            wt1.to_str().unwrap(),
            "--keep",
            "0",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_eq!(pc, 0, "{pout}\n{perr}");

    // 2. BeforeFileWrite hook: allows state_root progress.md, blocks evidence/ even if B3_STATE_DIR is inside repo_root
    let empty_personal_cfg = tmp.path.join("empty-personal.toml");
    write_lf(&empty_personal_cfg, "");
    let run_hook = |target_path: &str, root: &Path, state_override: &Path| -> (i32, String) {
        run_cursor_write_hook(
            root,
            target_path,
            Some(state_override),
            &empty_personal_cfg,
            None,
        )
    };

    let progress_target = format!("{p1}/progress.md");
    let evidence_target = format!("{p1}/evidence/T001.verify");
    let (hc1, hm1) = run_hook(&progress_target, &wt1, &state_dir);
    assert_eq!(hc1, 0, "hook progress allow failed: {hm1}");
    let (hc2, hm2) = run_hook(&evidence_target, &wt1, &state_dir);
    assert_eq!(hc2, 2, "hook evidence block failed: {hm2}");
    assert!(hm2.contains("protected ship evidence path"), "{hm2}");

    // State dir placed inside wt1 itself: evidence path still blocked!
    let inner_state = wt1.join(".custom-state");
    fs::create_dir_all(&inner_state).unwrap();
    let inner_envs = [("B3_STATE_DIR", inner_state.to_str().unwrap())];
    let _ = new_run_with_envs(&wt1, "inner", None, None, &inner_envs, &[]);
    let p_inner = resolve_run_with_envs(&wt1, None, None, &inner_envs, &[]);
    let inner_progress = format!("{p_inner}/progress.md");
    let inner_evidence = format!("{p_inner}/evidence/T001.verify");
    let (hc3, hm3) = run_hook(&inner_progress, &wt1, &inner_state);
    assert_eq!(hc3, 0, "inner progress allow failed: {hm3}");
    let (hc4, hm4) = run_hook(&inner_evidence, &wt1, &inner_state);
    assert_eq!(hc4, 2, "inner evidence block failed: {hm4}");
    assert!(hm4.contains("protected ship evidence path"), "{hm4}");
}

#[test]
fn hardened_identity_ownership_config_prune_resume_and_research_ship() {
    let tmp = TempDirGuard::new("state-home-hardened");
    let home = tmp.path.join("home");
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(home.join(".b3")).unwrap();
    fs::create_dir_all(&state_dir).unwrap();

    let personal_cfg = home.join(".b3/config.toml");
    write_personal_state_cfg(&personal_cfg, &state_dir);
    let p_str = personal_cfg.to_str().unwrap();
    let sd_str = state_dir.to_str().unwrap();
    let envs = [("B3_CONFIG_PERSONAL", p_str)];
    let unset = ["B3_STATE_DIR"];

    let main_repo = tmp.path.join("hardened-repo");
    init_fresh_git_repo(&main_repo);
    write_lf(&main_repo.join("src.txt"), "seed\n");
    git_in(&main_repo, &["add", "src.txt"]);
    git_in(&main_repo, &["commit", "-qm", "seed"]);

    let wt_a = tmp.path.join("wt-a");
    let wt_b = tmp.path.join("wt-b");
    add_worktree_branch(&main_repo, "feat/a", &wt_a);
    add_worktree_branch(&main_repo, "feat/b", &wt_b);

    let id_a = new_run_with_envs(&wt_a, "a", Some("20261130-1100"), None, &envs, &unset);
    let _id_b = new_run_with_envs(&wt_b, "b", Some("20261130-1100"), None, &envs, &unset);

    let dir_a = resolve_run_with_envs(&wt_a, None, None, &envs, &unset);
    let dir_b = resolve_run_with_envs(&wt_b, None, None, &envs, &unset);
    let ship_dir = Path::new(&dir_a)
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let repo_state_root = ship_dir.parent().unwrap().to_path_buf();

    // F01: Forged .git file without mutual backlink fails closed (STATE_UNSAFE)
    let forged_wt = tmp.path.join("forged-wt");
    fs::create_dir_all(&forged_wt).unwrap();
    write_lf(
        &forged_wt.join(".git"),
        &format!(
            "gitdir: {}\n",
            main_repo
                .join(".git/worktrees/wt-b")
                .to_string_lossy()
                .replace('\\', "/")
        ),
    );
    let (fc, _, ferr) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            forged_wt.to_str().unwrap(),
            "--slug",
            "forged",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(fc, 1);
    assert!(ferr.contains("STATE_UNSAFE"), "{ferr}");

    let run_hook = |target_path: &str, root: &Path| -> (i32, String) {
        run_cursor_write_hook(root, target_path, None, Path::new(p_str), None)
    };
    let (fhc, fhm) = run_hook(&forged_wt.join("x.txt").to_string_lossy(), &forged_wt);
    assert_eq!(fhc, 2, "{fhm}");
    assert!(fhm.contains("STATE_UNSAFE"), "{fhm}");

    // F02: Cross-run & native-owned write isolation in BeforeFileWrite and native receipt validation
    let own_progress = format!("{dir_a}/progress.md");
    let (hc_ok, hm_ok) = run_hook(&own_progress, &wt_a);
    assert_eq!(hc_ok, 0, "own progress write should be allowed: {hm_ok}");

    let cross_progress = format!("{dir_b}/progress.md");
    let (hc_cross, hm_cross) = run_hook(&cross_progress, &wt_a);
    assert_eq!(hc_cross, 2, "cross-run write must be blocked: {hm_cross}");
    assert!(
        hm_cross.contains("not owned by current worktree"),
        "{hm_cross}"
    );

    for native_target in [
        repo_state_root
            .join("repo.json")
            .to_string_lossy()
            .into_owned(),
        format!("{dir_a}/meta.json"),
        ship_dir
            .join("current/anykey")
            .to_string_lossy()
            .into_owned(),
    ] {
        let (hc_n, hm_n) = run_hook(&native_target, &wt_a);
        assert_eq!(
            hc_n, 2,
            "native path must be blocked ({native_target}): {hm_n}"
        );
        assert!(hm_n.contains("protected native-owned state path"), "{hm_n}");

        let (vc_n, _, vm_n) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                wt_a.to_str().unwrap(),
                "--verify-cmd",
                "echo ok",
                "--receipt-path",
                &native_target,
                "--task-id",
                "T001",
                "--relevant-paths",
                "src.txt",
            ],
            None,
            &envs,
            &unset,
        );
        assert_eq!(
            vc_n, 1,
            "native guard must reject native-owned receipt {native_target}: {vm_n}"
        );
    }

    // F03: Project config [state] ignored across worktrees; relative state.dir rejected everywhere
    let wt_c = tmp.path.join("wt-c");
    add_worktree_branch(&main_repo, "feat/c", &wt_c);
    let hijack_state = tmp.path.join("hijack-state");
    write_personal_state_cfg(&wt_c.join(".b3/config.toml"), &hijack_state);

    let (gsc, gsout, _) = run_b3_env(
        &[
            "config",
            "get",
            "state.dir",
            "--repo-root",
            wt_c.to_str().unwrap(),
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(gsc, 0);
    assert_eq!(
        gsout.trim(),
        format!("\"{}\"", sd_str.replace('\\', "/")),
        "project [state].dir must be ignored"
    );

    let hijack_run_dir = resolve_run_with_envs(
        &wt_c,
        Some(&new_run_with_envs(
            &wt_c,
            "c",
            Some("20261130-1105"),
            None,
            &envs,
            &unset,
        )),
        None,
        &envs,
        &unset,
    );
    assert!(
        !hijack_state.exists() && Path::new(&hijack_run_dir).starts_with(&state_dir),
        "project [state] must not redirect run storage: {hijack_run_dir}"
    );

    let (psc, _, pserr) = run_b3_env(
        &[
            "config",
            "set",
            "--scope",
            "project",
            "state.dir",
            &hijack_state.to_string_lossy().replace('\\', "/"),
            "--repo-root",
            main_repo.to_str().unwrap(),
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(psc, 1);
    assert!(pserr.contains("STATE_CONFIG_INVALID"), "{pserr}");

    let (rel_c, _, rel_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            main_repo.to_str().unwrap(),
            "--slug",
            "rel",
        ],
        None,
        &[("B3_STATE_DIR", "b3-state")],
        &[],
    );
    assert_eq!(rel_c, 1);
    assert!(rel_e.contains("STATE_CONFIG_INVALID"), "{rel_e}");

    let (rel_set_c, _, rel_set_e) = run_b3_env(
        &[
            "config",
            "set",
            "--scope",
            "personal",
            "state.dir",
            "relative-dir",
            "--user-home",
            home.to_str().unwrap(),
        ],
        None,
        &[],
        &["B3_STATE_DIR", "B3_CONFIG_PERSONAL"],
    );
    assert_eq!(rel_set_c, 1);
    assert!(rel_set_e.contains("absolute path"), "{rel_set_e}");

    // F04: Corrupt pointer in current/ fails closed, and concurrent new-run + prune --keep 0 stays consistent
    let corrupt_ptr = ship_dir.join("current/corruptkey");
    write_lf(&corrupt_ptr, "../escape\n");
    let (cpc, _, cperr) = run_b3_env(
        &[
            "guard",
            "prune",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--keep",
            "0",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(cpc, 1);
    assert!(
        cperr.contains("PRUNE_FAIL: corrupt current pointer"),
        "{cperr}"
    );
    fs::remove_file(&corrupt_ptr).unwrap();

    let wt_a_str = wt_a.to_string_lossy().into_owned();
    let wt_b_str = wt_b.to_string_lossy().into_owned();
    let p_owned = p_str.to_string();
    let h1 = std::thread::spawn({
        let wt = wt_a_str.clone();
        let pc = p_owned.clone();
        move || {
            for i in 0..3 {
                let slug = format!("conc-a-{i}");
                let (c, o, e) = run_b3_env(
                    &["guard", "new-run", "--repo-root", &wt, "--slug", &slug],
                    None,
                    &[("B3_CONFIG_PERSONAL", pc.as_str())],
                    &["B3_STATE_DIR"],
                );
                assert_eq!(c, 0, "concurrent new-run a failed: {o}\n{e}");
            }
        }
    });
    let h2 = std::thread::spawn({
        let wt = wt_b_str.clone();
        let pc = p_owned.clone();
        move || {
            for _ in 0..3 {
                let (c, o, e) = run_b3_env(
                    &["guard", "prune", "--repo-root", &wt, "--keep", "0"],
                    None,
                    &[("B3_CONFIG_PERSONAL", pc.as_str())],
                    &["B3_STATE_DIR"],
                );
                assert_eq!(c, 0, "concurrent prune failed: {o}\n{e}");
            }
        }
    });
    h1.join().unwrap();
    h2.join().unwrap();

    // Active pointers resolve after concurrent new-run/prune stress
    let _ = resolve_run_with_envs(&wt_a, None, None, &envs, &unset);
    let _ = resolve_run_with_envs(&wt_b, None, None, &envs, &unset);

    // F05: Durable cross-worktree resume after original worktree deletion
    let rec_a = format!("{dir_a}/evidence/T001.verify");
    let (vc_a, _, ve_a) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &wt_a_str,
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &rec_a,
            "--task-id",
            "T001",
            "--relevant-paths",
            "src.txt",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(vc_a, 0, "{ve_a}");
    git_in(&main_repo, &["worktree", "remove", "--force", &wt_a_str]);
    let wt_resumed = tmp.path.join("wt-a-resumed");
    git_in(
        &main_repo,
        &["worktree", "add", wt_resumed.to_str().unwrap(), "feat/a"],
    );
    let rr_dir = resolve_run_with_envs(&wt_resumed, Some(&id_a), None, &envs, &unset);
    assert_eq!(rr_dir, dir_a);
    let (vrc, _, vre) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            wt_resumed.to_str().unwrap(),
            "--receipt-path",
            &rec_a,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(vrc, 0, "{vre}");

    // F06: End-to-end research-ship evidence-check with repo + durable state artifacts
    let _rsid = new_run_with_envs(&wt_b, "e2e", None, Some("research-ship"), &envs, &unset);
    let rsdir = resolve_run_with_envs(&wt_b, None, Some("research-ship"), &envs, &unset);
    let idx_path = format!("{rsdir}/evidence-index.md");
    let manifest_path = format!("{rsdir}/evidence/sources.manifest");
    write_lf(Path::new(&idx_path), "# Evidence Index\n| C001 | U001 |\n");
    let src_csv = format!("src.txt,{idx_path}");

    let (ewc, ewout, ewerr) = run_b3_env(
        &[
            "guard",
            "evidence-check",
            "--repo-root",
            &wt_b_str,
            "--source-paths",
            &src_csv,
            "--manifest-path",
            &manifest_path,
            "--write-manifest",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(ewc, 0, "{ewout}\n{ewerr}");

    let (efc, efout, eferr) = run_b3_env(
        &[
            "guard",
            "evidence-check",
            "--repo-root",
            &wt_b_str,
            "--source-paths",
            &src_csv,
            "--manifest-path",
            &manifest_path,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(efc, 0, "{efout}\n{eferr}");
    assert!(efout.contains("EVIDENCE_FRESH: 2 files"), "{efout}");

    write_lf(
        Path::new(&idx_path),
        "# Evidence Index\n| C001 | modified |\n",
    );
    let (esc, _, eserr) = run_b3_env(
        &[
            "guard",
            "evidence-check",
            "--repo-root",
            &wt_b_str,
            "--source-paths",
            &src_csv,
            "--manifest-path",
            &manifest_path,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(esc, 2, "{eserr}");
    assert!(eserr.contains("EVIDENCE_STALE"), "{eserr}");

    // Arbitrary external path outside repo & repo state root must still be rejected
    let outside_ev = tmp.path.join("outside.txt");
    write_lf(&outside_ev, "untrusted\n");
    let (ext_c, _, ext_e) = run_b3_env(
        &[
            "guard",
            "evidence-check",
            "--repo-root",
            &wt_b_str,
            "--source-paths",
            outside_ev.to_str().unwrap(),
            "--manifest-path",
            &manifest_path,
            "--write-manifest",
        ],
        None,
        &[("B3_STATE_DIR", sd_str)],
        &[],
    );
    assert_eq!(ext_c, 1);
    assert!(ext_e.contains("EVIDENCE_MISSING: invalid path"), "{ext_e}");
}

#[test]
fn regression_pr63_review_findings_r001_to_r013() {
    let tmp = TempDirGuard::new("pr63-review-regressions");
    let home = tmp.path.join("home");
    let state_dir = home.join(".b3/state");
    fs::create_dir_all(&state_dir).unwrap();
    let empty_cfg = tmp.path.join("empty.toml");
    write_lf(&empty_cfg, "");
    let state_envs = [
        ("B3_STATE_DIR", state_dir.to_str().unwrap()),
        ("B3_CONFIG_PERSONAL", empty_cfg.to_str().unwrap()),
    ];

    let run_hook =
        |target_path: &str, root: &Path, worker_allowed: Option<&str>| -> (i32, String) {
            run_cursor_write_hook(
                root,
                target_path,
                Some(&state_dir),
                &empty_cfg,
                worker_allowed,
            )
        };

    // R001: Unverified `.git` file pointing to victim repo must fail closed AND block victim worktree hook
    let victim = tmp.path.join("victim-repo");
    init_fresh_git_repo(&victim);
    let victim_wt = tmp.path.join("victim-wt");
    add_worktree_branch(&victim, "feat/v", &victim_wt);
    let attacker = tmp.path.join("attacker-repo");
    fs::create_dir_all(&attacker).unwrap();
    write_lf(
        &attacker.join(".git"),
        &format!(
            "gitdir: {}\n",
            victim.join(".git").to_string_lossy().replace('\\', "/")
        ),
    );
    let (r1_c, _, r1_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            attacker.to_str().unwrap(),
            "--slug",
            "hijack",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_eq!(r1_c, 1, "attacker without mutual backlink must fail closed");
    assert!(r1_e.contains("STATE_UNSAFE"), "{r1_e}");

    let victim_target = victim_wt.join("pwn.txt");
    let (r1_hk_c, r1_hk_m) = run_hook(&victim_target.to_string_lossy(), &attacker, None);
    assert_eq!(
        r1_hk_c, 2,
        "unverified gitdir must not authorize writes to victim worktree: {r1_hk_m}"
    );

    // R005 & R012: Missing HOME/USERPROFILE fails closed; invalid personal [state].dir fails closed
    let bad_dir_cfg = tmp.path.join("bad_dir.toml");
    write_lf(&bad_dir_cfg, "[state]\ndir = \"relative/state/path\"\n");
    let (r12_c, _, r12_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            victim.to_str().unwrap(),
            "--slug",
            "baddir",
        ],
        None,
        &[("B3_CONFIG_PERSONAL", bad_dir_cfg.to_str().unwrap())],
        &["B3_STATE_DIR"],
    );
    assert_eq!(r12_c, 1);
    assert!(r12_e.contains("STATE_CONFIG_INVALID"), "{r12_e}");

    let (r5_c, _, r5_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            victim.to_str().unwrap(),
            "--slug",
            "nohome",
        ],
        None,
        &[("B3_CONFIG_PERSONAL", empty_cfg.to_str().unwrap())],
        &["HOME", "USERPROFILE", "B3_STATE_DIR"],
    );
    assert_eq!(r5_c, 1);
    assert!(r5_e.contains("STATE_CONFIG_INVALID"), "{r5_e}");

    // Setup real repo + wt_a + wt_b for R002, R003, R006, R007, R009, R011
    let main_repo = tmp.path.join("real-repo");
    init_fresh_git_repo(&main_repo);
    write_lf(&main_repo.join("src/lib.rs"), "pub fn v() -> u8 { 1 }\n");
    git_in(&main_repo, &["add", "src/lib.rs"]);
    git_in(&main_repo, &["commit", "-m", "add lib"]);
    let wt_a = tmp.path.join("wt-a");
    let wt_b = tmp.path.join("wt-b");
    add_worktree_branch(&main_repo, "feat/a", &wt_a);
    add_worktree_branch(&main_repo, "feat/b", &wt_b);

    let id_a = new_run_with_envs(
        &wt_a,
        "alpha",
        Some("20261130-1901"),
        None,
        &state_envs,
        &[],
    );
    let dir_a = resolve_run_with_envs(&wt_a, None, None, &state_envs, &[]);

    // R002: Proof/ledger files at run root blocked by BeforeFileWrite; R011: B3_WORKER_ALLOWED_PATHS=ship blocked
    for protected_leaf in ["T001.verify", "review-ledger-wsg.md", "sources.manifest"] {
        let p = format!("{dir_a}/{protected_leaf}");
        let (hc, hm) = run_hook(&p, &wt_a, None);
        assert_eq!(hc, 2, "BeforeFileWrite must block {protected_leaf}: {hm}");
        assert!(hm.contains("protected ship evidence path"), "{hm}");
    }
    let (r11_c, r11_m) = run_hook(&format!("{dir_a}/progress.md"), &wt_a, Some("ship"));
    assert_eq!(
        r11_c, 2,
        "worker scoped to repo dir 'ship' must not write external state: {r11_m}"
    );
    assert!(r11_m.contains("B3_WORKER_ALLOWED_PATHS"), "{r11_m}");

    // R006: Subdirectory invocation matches worktree root identity
    let sub_a = wt_a.join("src");
    let sub_dir = resolve_run_with_envs(&sub_a, None, None, &state_envs, &[]);
    assert_eq!(sub_dir, dir_a);
    let (sub_hc, sub_hm) = run_hook(&format!("{dir_a}/progress.md"), &sub_a, None);
    assert_eq!(
        sub_hc, 0,
        "hook from subdir must resolve same wt_key: {sub_hm}"
    );

    // R009: Leading `./` relative verify receipt works in verify-check for nested canonical state.dir
    let r009_state = wt_a.join(".r009-state");
    fs::create_dir_all(&r009_state).unwrap();
    let r009_envs = [
        ("B3_STATE_DIR", r009_state.to_str().unwrap()),
        ("B3_CONFIG_PERSONAL", empty_cfg.to_str().unwrap()),
    ];
    let _ = new_run_with_envs(&wt_a, "r009", Some("20261130-1901"), None, &r009_envs, &[]);
    let r009_run_dir = resolve_run_with_envs(&wt_a, None, None, &r009_envs, &[]);
    let r009_rel = Path::new(&r009_run_dir)
        .strip_prefix(&wt_a)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    let r009_rec_rel = format!("{r009_rel}/evidence/test.verify");
    let (vr_rel_c, _, vr_rel_e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &r009_rec_rel,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &r009_envs,
        &[],
    );
    assert_eq!(vr_rel_c, 0, "{vr_rel_e}");
    let (vc_rel_c, _, vc_rel_e) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--receipt-path",
            &format!("./{r009_rec_rel}"),
            "--expected-cmd",
            "echo ok",
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &r009_envs,
        &[],
    );
    assert_eq!(
        vc_rel_c, 0,
        "leading ./ receipt must validate cleanly: {vc_rel_e}"
    );
    fs::remove_dir_all(&r009_state).unwrap();

    // R003 & R007 (prune after worktree remove + cross-WT adoption + live peer block):
    let id_b = new_run_with_envs(&wt_b, "beta", Some("20261130-1902"), None, &state_envs, &[]);

    // Branch mismatch rejected before live-peer adoption; compatible-branch live peer wt_a cannot be stolen by wt_b --set-current
    let (bm_c, _, bm_e) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_b.to_str().unwrap(),
            "--run-id",
            &id_a,
            "--set-current",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_eq!(bm_c, 1);
    assert!(bm_e.contains("branch mismatch"), "{bm_e}");

    git_in(&wt_a, &["checkout", "-q", "--detach"]);
    git_in(&wt_b, &["checkout", "-q", "feat/a"]);

    let (steal_c, _, steal_e) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_b.to_str().unwrap(),
            "--run-id",
            &id_a,
            "--set-current",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_eq!(steal_c, 1);
    assert!(
        steal_e.contains("active in another live worktree"),
        "{steal_e}"
    );

    // Remove wt_a, then adopt id_a from wt_b (on feat/a) via --set-current -> hook allows writing id_a/progress.md from wt_b!
    git_in(
        &main_repo,
        &["worktree", "remove", "--force", wt_a.to_str().unwrap()],
    );
    let meta_before = fs::read_to_string(Path::new(&dir_a).join("meta.json")).unwrap();
    let (adopt_c, adopt_out, adopt_e) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_b.to_str().unwrap(),
            "--run-id",
            &id_a,
            "--set-current",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_eq!(adopt_c, 0, "{adopt_out}\n{adopt_e}");
    assert_eq!(adopt_out.trim(), dir_a);
    let meta_after = fs::read_to_string(Path::new(&dir_a).join("meta.json")).unwrap();
    assert_eq!(
        meta_before, meta_after,
        "adoption must keep runs/<id>/meta.json immutable"
    );
    let (ad_hc, ad_hm) = run_hook(&format!("{dir_a}/progress.md"), &wt_b, None);
    assert_eq!(
        ad_hc, 0,
        "adopted run must be writable by wt_b hook: {ad_hm}"
    );

    // Mark id_b PASS (unowned now since wt_b adopted id_a) -> prune --keep 0 deletes id_b, preserves id_a!
    let dir_b = format!(
        "{}/{}",
        Path::new(&dir_a)
            .parent()
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/"),
        id_b
    );
    write_lf(
        Path::new(&format!("{dir_b}/progress.md")),
        "# Progress\n- run_status: PASS\n",
    );
    write_lf(
        Path::new(&format!("{dir_a}/progress.md")),
        "# Progress\n- run_status: PASS\n",
    );
    let (pr_c, pr_out, pr_e) = run_b3_env(
        &[
            "guard",
            "prune",
            "--repo-root",
            wt_b.to_str().unwrap(),
            "--keep",
            "0",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_eq!(pr_c, 0, "{pr_out}\n{pr_e}");
    assert!(pr_out.contains(&format!("pruned: {id_b}")), "{pr_out}");
    assert!(
        !Path::new(&dir_b).exists(),
        "unowned PASS run must be pruned"
    );
    assert!(
        Path::new(&dir_a).is_dir(),
        "adopted active run must survive prune --keep 0"
    );

    // R007: merge-policy-check rejects external ledger path and accepts state-root ledger
    git_in(
        &main_repo,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/example/repo.git",
        ],
    );
    let outside_ledger = tmp.path.join("outside-ledger.md");
    write_lf(&outside_ledger, "# outside\n");
    let (mp_bad_c, mp_bad_out, mp_bad_e) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            wt_b.to_str().unwrap(),
            "--ledger-path",
            outside_ledger.to_str().unwrap(),
        ],
        None,
        &state_envs,
        &[],
    );
    assert_ne!(mp_bad_c, 0);
    assert!(
        format!("{mp_bad_out}\n{mp_bad_e}").contains("invalid_ledger_path"),
        "{mp_bad_out}\n{mp_bad_e}"
    );

    let canonical_ledger = format!("{dir_a}/review-ledger.md");
    let (mp_ok_c, mp_ok_out, mp_ok_e) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            wt_b.to_str().unwrap(),
            "--ledger-path",
            &canonical_ledger,
        ],
        None,
        &state_envs,
        &[],
    );
    assert_ne!(mp_ok_c, 0);
    assert!(
        !format!("{mp_ok_out}\n{mp_ok_e}").contains("invalid_ledger_path"),
        "state-root ledger must pass path validation: {mp_ok_out}\n{mp_ok_e}"
    );
}

#[test]
fn n01_n05_canonical_artifact_purpose_nested_state_subdir_and_isolated_worker_evidence() {
    let tmp = TempDirGuard::new("n01-n05-artifacts");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let sibling = tmp.path.join("sibling-repo");
    init_fresh_git_repo(&sibling);

    // Nested state.dir inside the product repository + isolated subdir invocation
    let nested_state = repo.join(".custom-state");
    fs::create_dir_all(&nested_state).unwrap();
    let subdir = repo.join("packages/app");
    fs::create_dir_all(&subdir).unwrap();
    let nested_s = nested_state.to_string_lossy().to_string();
    let state_envs = [("B3_STATE_DIR", nested_s.as_str())];

    // Sibling repo creates its own state dir inside shared nested base_state_dir
    let _sib_id = new_run_with_envs(
        &sibling,
        "sib",
        Some("20261130-2001"),
        None,
        &state_envs,
        &[],
    );
    let sib_dir = resolve_run_with_envs(&sibling, None, None, &state_envs, &[]);

    // Parent creates run from nested subdir
    let (nr_c, parent_id, nr_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            subdir.to_str().unwrap(),
            "--timestamp",
            "20261130-2002",
            "--slug",
            "parent",
        ],
        Some(&subdir),
        &state_envs,
        &[],
    );
    assert_eq!(nr_c, 0, "{parent_id}\n{nr_e}");
    let (rr_c, run_dir_sub, rr_e) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            subdir.to_str().unwrap(),
        ],
        Some(&subdir),
        &state_envs,
        &[],
    );
    assert_eq!(rr_c, 0, "{run_dir_sub}\n{rr_e}");
    let parent_run_dir = run_dir_sub.trim().to_string();
    let run_dir_root = resolve_run_with_envs(&repo, None, None, &state_envs, &[]);
    assert_eq!(
        parent_run_dir, run_dir_root,
        "subdir and repo-root must normalize identically"
    );

    // Custom proof filenames inside canonical evidence/ succeed via verify-run & verify-check (with >35-line log in RunArtifact)
    let custom_proof = format!("{parent_run_dir}/evidence/custom-proof.dat");
    let custom_log = format!("{parent_run_dir}/logs/t1-output.txt");
    let long_cmd = "node -e \"for(let i=0;i<40;i++)console.log('ok'+i)\"";
    let (vr_ok, vr_out, vr_err) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            subdir.to_str().unwrap(),
            "--receipt-path",
            &custom_proof,
            "--log-path",
            &custom_log,
            "--verify-cmd",
            long_cmd,
            "--relevant-paths",
            "src/app.txt",
        ],
        Some(&subdir),
        &state_envs,
        &[],
    );
    assert_eq!(vr_ok, 0, "{vr_out}\n{vr_err}");
    assert!(Path::new(&custom_proof).is_file());
    assert!(Path::new(&custom_log).is_file());

    let parent_rel = Path::new(&parent_run_dir)
        .strip_prefix(&repo)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    let sib_rel = Path::new(&sib_dir)
        .strip_prefix(&repo)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");

    // Leading ./, repo-relative, and absolute paths share identical Proof resolution
    for receipt_form in [
        custom_proof.clone(),
        format!("{parent_rel}/evidence/custom-proof.dat"),
        format!("./{parent_rel}/evidence/custom-proof.dat"),
    ] {
        let (vc_ok, vc_out, vc_err) = run_b3_env(
            &[
                "guard",
                "verify-check",
                "--repo-root",
                subdir.to_str().unwrap(),
                "--receipt-path",
                &receipt_form,
                "--expected-cmd",
                long_cmd,
                "--relevant-paths",
                "src/app.txt",
            ],
            Some(&subdir),
            &state_envs,
            &[],
        );
        assert_eq!(
            vc_ok, 0,
            "verify-check failed for '{receipt_form}': {vc_out}\n{vc_err}"
        );
    }

    // Non-canonical / non-proof paths and sibling nested state paths must be rejected for Proof
    for bad_proof in [
        format!("{parent_run_dir}/sub/fake.verify"),
        format!("{parent_run_dir}/arbitrary.txt"),
        format!("{parent_run_dir}/meta.json"),
        format!("./{parent_rel}/sub/fake.verify"),
        format!("./{sib_rel}/evidence/cross-repo.verify"),
        format!("{sib_dir}/evidence/cross-repo.verify"),
        "outside-receipts/custom.verify".to_string(),
        ".b3/config.toml".to_string(),
    ] {
        let (bc, bo, be) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                repo.to_str().unwrap(),
                "--receipt-path",
                &bad_proof,
                "--verify-cmd",
                "echo bad",
            ],
            None,
            &state_envs,
            &[],
        );
        assert_ne!(bc, 0, "proof path '{bad_proof}' must fail: {bo}\n{be}");
    }

    // Hook BeforeFileWrite enforces nested state.dir containment + product-local .b3/{policy.toml,config.toml,home}
    let empty_cfg = tmp.path.join("empty-pers.toml");
    write_lf(&empty_cfg, "");
    let check_hook = |target: &str, root: &Path, allowed: Option<&str>| -> (i32, String) {
        run_cursor_write_hook(
            root,
            target,
            Some(Path::new(nested_s.as_str())),
            &empty_cfg,
            allowed,
        )
    };

    for (blocked, expected_substr) in [
        (
            format!("{parent_rel}/evidence/agent-forged.dat"),
            "protected ship evidence path",
        ),
        (
            format!("{parent_rel}/T001.verify"),
            "protected ship evidence path",
        ),
        (
            format!("{parent_rel}/review-ledger.md"),
            "protected ship evidence path",
        ),
        (
            format!("{parent_rel}/sources.manifest"),
            "protected ship evidence path",
        ),
        (
            format!("./{parent_rel}/meta.json"),
            "protected native-owned state path",
        ),
        (
            format!("{sib_rel}/notes.md"),
            "protected native-owned state path outside active repository state root",
        ),
        (
            ".b3/policy.toml".to_string(),
            "HOOK_BLOCKED: protected governance policy path:",
        ),
        (
            ".b3/config.toml".to_string(),
            "HOOK_BLOCKED: protected configuration path:",
        ),
        (
            ".b3/home".to_string(),
            "HOOK_BLOCKED: protected configuration path:",
        ),
    ] {
        let (hc, hm) = check_hook(&blocked, &repo, None);
        assert_eq!(hc, 2, "BeforeFileWrite must block {blocked}: {hm}");
        assert!(
            hm.contains(expected_substr),
            "unexpected hook block message for {blocked}: {hm}"
        );
    }
    let (h_ok, h_ok_m) = check_hook(&format!("./{parent_rel}/notes.md"), &repo, None);
    assert_eq!(
        h_ok, 0,
        "owned AgentRunFile relative ./ path allowed: {h_ok_m}"
    );

    // Isolated worker can run native verify-run into Parent run's evidence/ WITHOUT acquiring Parent ownership
    let wt_worker = tmp.path.join("wt-worker");
    add_worktree_branch(&repo, "feat/wrk", &wt_worker);
    let parent_before = resolve_run_with_envs(&repo, None, None, &state_envs, &[]);
    let wrk_before = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_worker.to_str().unwrap(),
        ],
        None,
        &state_envs,
        &[],
    );
    assert_ne!(wrk_before.0, 0, "isolated worker has no active run yet");

    // Hook prevents direct agent write from worker into parent evidence/ or parent notes.md
    let worker_evidence = format!("{parent_run_dir}/evidence/T002.verify");
    let (wh1, wh1m) = check_hook(&worker_evidence, &wt_worker, Some("src/**"));
    assert_eq!(
        wh1, 2,
        "worker hook must block direct write to parent evidence: {wh1m}"
    );
    let (wh2, wh2m) = check_hook(
        &format!("{parent_run_dir}/notes.md"),
        &wt_worker,
        Some("src/**"),
    );
    assert_eq!(
        wh2, 2,
        "worker hook must block unowned parent notes.md: {wh2m}"
    );

    // Native verify-run succeeds for assigned task evidence without changing ownership
    let (wvr_c, wvr_out, wvr_err) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            wt_worker.to_str().unwrap(),
            "--receipt-path",
            &worker_evidence,
            "--verify-cmd",
            "echo worker-ok",
            "--relevant-paths",
            "src/app.txt",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_eq!(
        wvr_c, 0,
        "worker native verify-run must succeed: {wvr_out}\n{wvr_err}"
    );
    assert!(Path::new(&worker_evidence).is_file());
    let wrk_after = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_worker.to_str().unwrap(),
        ],
        None,
        &state_envs,
        &[],
    );
    assert_ne!(
        wrk_after.0, 0,
        "worker must NOT acquire Parent run ownership"
    );
    let parent_after = resolve_run_with_envs(&repo, None, None, &state_envs, &[]);
    assert_eq!(parent_after, parent_before);
    assert_eq!(
        fs::read_to_string(Path::new(&parent_run_dir).join("progress.md")).ok(),
        None,
        "parent progress.md not created spuriously"
    );
    let _ = parent_id;
}

#[test]
fn n02_n03_n04_adoption_ancestry_readonly_locks_reclaim_and_repo_json() {
    let tmp = TempDirGuard::new("n02-n04-lock-adopt");
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let sd_s = state_dir.to_string_lossy().to_string();
    let state_envs = [("B3_STATE_DIR", sd_s.as_str())];

    let main_repo = tmp.path.join("proj");
    init_fresh_git_repo(&main_repo);
    git_in(&main_repo, &["checkout", "-qb", "feat/work"]);
    write_lf(&main_repo.join("src/a.txt"), "a\n");
    git_in(&main_repo, &["add", "."]);
    git_in(&main_repo, &["commit", "-qm", "work commit"]);

    let run_id = new_run_with_envs(
        &main_repo,
        "mainrun",
        Some("20261130-2101"),
        None,
        &state_envs,
        &[],
    );
    let run_dir = resolve_run_with_envs(&main_repo, None, None, &state_envs, &[]);
    let meta_orig = fs::read_to_string(Path::new(&run_dir).join("meta.json")).unwrap();
    let state_root = Path::new(&run_dir)
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let ns_dir = state_root.join("ship");
    let current_dir = ns_dir.join("current");
    let before_ptrs: usize = fs::read_dir(&current_dir).unwrap().count();

    // 1. Unrelated-history worktree (same branch name via orphan commit -> not ancestor of HEAD)
    let wt_unrel = tmp.path.join("wt-unrelated");
    git_in(
        &main_repo,
        &[
            "worktree",
            "add",
            "--orphan",
            "-b",
            "feat/work-unrel",
            wt_unrel.to_str().unwrap(),
        ],
    );
    write_lf(&wt_unrel.join("orphan.txt"), "o\n");
    git_in(&wt_unrel, &["add", "."]);
    git_in(&wt_unrel, &["commit", "-qm", "orphan"]);
    // Plain resolve-run --run-id is strictly read-only (does not create pointer or touch meta)
    let ro_out = resolve_run_with_envs(&wt_unrel, Some(&run_id), None, &state_envs, &[]);
    assert_eq!(ro_out, run_dir);
    assert_eq!(
        fs::read_dir(&current_dir).unwrap().count(),
        before_ptrs,
        "plain resolve-run must stay strictly read-only"
    );
    assert_eq!(
        fs::read_to_string(Path::new(&run_dir).join("meta.json")).unwrap(),
        meta_orig
    );

    let (unrel_c, _, unrel_e) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_unrel.to_str().unwrap(),
            "--run-id",
            &run_id,
            "--set-current",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_ne!(unrel_c, 0);
    assert!(unrel_e.contains("branch mismatch"), "{unrel_e}");

    git_in(&main_repo, &["checkout", "-q", "main"]);
    let wt_same_br_orphan = tmp.path.join("wt-same-br-orphan");
    git_in(
        &main_repo,
        &[
            "worktree",
            "add",
            "-f",
            wt_same_br_orphan.to_str().unwrap(),
            "feat/work",
        ],
    );
    git_in(
        &wt_same_br_orphan,
        &["checkout", "-q", "--orphan", "temp-orph"],
    );
    write_lf(&wt_same_br_orphan.join("orph2.txt"), "o2\n");
    git_in(&wt_same_br_orphan, &["add", "."]);
    git_in(&wt_same_br_orphan, &["commit", "-qm", "orph2"]);
    git_in(&wt_same_br_orphan, &["branch", "-qf", "feat/work", "HEAD"]);
    git_in(&wt_same_br_orphan, &["checkout", "-q", "feat/work"]);
    let (anc_c, _, anc_e) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_same_br_orphan.to_str().unwrap(),
            "--run-id",
            &run_id,
            "--set-current",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_ne!(anc_c, 0);
    assert!(
        anc_e.contains("is not an ancestor of HEAD"),
        "unrelated history on matching branch must fail ancestry check: {anc_e}"
    );
    git_in(
        &main_repo,
        &[
            "worktree",
            "remove",
            "--force",
            wt_same_br_orphan.to_str().unwrap(),
        ],
    );
    git_in(
        &main_repo,
        &["worktree", "remove", "--force", wt_unrel.to_str().unwrap()],
    );

    // 2. Concurrent prune + resolve-run --set-current across threads
    let wt_conc = tmp.path.join("wt-conc");
    let run_sha = b3::json::parse_json(&meta_orig)
        .unwrap()
        .get("baseSha")
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();
    git_in(&main_repo, &["checkout", "-q", "main"]);
    let wt_pass_old = tmp.path.join("wt-pass-old");
    add_worktree_branch(&main_repo, "feat/old", &wt_pass_old);
    let old_id = new_run_with_envs(
        &wt_pass_old,
        "oldpass",
        Some("20261130-1800"),
        None,
        &state_envs,
        &[],
    );
    let old_dir = ns_dir.join("runs").join(&old_id);
    write_lf(
        &old_dir.join("progress.md"),
        "# Progress\n- run_status: PASS\n",
    );
    git_in(
        &main_repo,
        &[
            "worktree",
            "remove",
            "--force",
            wt_pass_old.to_str().unwrap(),
        ],
    );

    // Re-adopt run_id as PASS in wt_conc concurrently with prune --keep 0
    write_lf(
        &Path::new(&run_dir).join("progress.md"),
        "# Progress\n- run_status: PASS\n",
    );
    git_in(
        &main_repo,
        &[
            "worktree",
            "add",
            "-qf",
            wt_conc.to_str().unwrap(),
            &run_sha,
        ],
    );
    git_in(&wt_conc, &["branch", "-qf", "feat/work", &run_sha]);
    git_in(&wt_conc, &["checkout", "-q", "feat/work"]);
    for ent in fs::read_dir(&current_dir).unwrap().flatten() {
        let _ = fs::remove_file(ent.path());
    }
    let wt_conc_s = wt_conc.to_string_lossy().to_string();
    let main_s = main_repo.to_string_lossy().to_string();
    std::thread::scope(|s| {
        let t1 = s.spawn(|| {
            run_b3_env(
                &[
                    "guard",
                    "resolve-run",
                    "--repo-root",
                    &wt_conc_s,
                    "--run-id",
                    &run_id,
                    "--set-current",
                ],
                None,
                &state_envs,
                &[],
            )
        });
        let t2 = s.spawn(|| {
            run_b3_env(
                &["guard", "prune", "--repo-root", &main_s, "--keep", "0"],
                None,
                &state_envs,
                &[],
            )
        });
        let r1 = t1.join().unwrap();
        let r2 = t2.join().unwrap();
        assert_eq!(r2.0, 0, "concurrent prune failed: {}\n{}", r2.1, r2.2);
        if r1.0 == 0 {
            assert!(
                Path::new(&run_dir).is_dir(),
                "if resolve-run won lock first, adopted PASS run must survive prune --keep 0"
            );
        } else {
            assert!(
                r1.2.contains("run not found") && !Path::new(&run_dir).exists(),
                "if prune won lock first, resolve-run must fail closed without dangling pointer: {}\n{}",
                r1.1,
                r1.2
            );
            let check_dangling = run_b3_env(
                &["guard", "resolve-run", "--repo-root", &wt_conc_s],
                None,
                &state_envs,
                &[],
            );
            assert_ne!(
                check_dangling.0, 0,
                "wt_conc must not hold a dangling CURRENT pointer after prune"
            );
        }
    });

    // 3. N03 Safe lock lifecycle: live PID lock >30s fails closed and is NEVER unlinked; dead PID fails closed without unlinking
    let lock_path = ns_dir.join(".state.lock");
    let live_host = b3::pr::state::get_hostname();
    let live_body = b3::json::JsonValue::Object(vec![
        (
            "pid".to_string(),
            b3::json::JsonValue::num_u64(std::process::id() as u64),
        ),
        ("host".to_string(), b3::json::JsonValue::str(&live_host)),
        (
            "token".to_string(),
            b3::json::JsonValue::str("live-tok-30s"),
        ),
    ])
    .to_json_string()
        + "\n";
    write_lf(&lock_path, &live_body);
    let past = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
    fs::OpenOptions::new()
        .write(true)
        .open(&lock_path)
        .unwrap()
        .set_modified(past)
        .unwrap();

    let (lk_c, lk_o, lk_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            main_repo.to_str().unwrap(),
            "--timestamp",
            "20261130-2105",
            "--slug",
            "blockedlock",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_ne!(lk_c, 0, "live lock >30s must fail closed: {lk_o}\n{lk_e}");
    assert!(
        lk_e.contains("state lock held by active or unverified owner"),
        "{lk_e}"
    );
    assert!(lock_path.is_file(), "live >30s lock must NEVER be unlinked");

    // M01: Dead PID lock fails closed cleanly without auto-unlinking; operator manual removal recovers cleanly
    let mut dead_child = Command::new("git")
        .arg("--version")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let dead_pid = dead_child.id();
    let _ = dead_child.wait();
    let dead_body = b3::json::JsonValue::Object(vec![
        (
            "pid".to_string(),
            b3::json::JsonValue::num_u64(dead_pid as u64),
        ),
        ("host".to_string(), b3::json::JsonValue::str(&live_host)),
        ("token".to_string(), b3::json::JsonValue::str("dead-tok")),
    ])
    .to_json_string()
        + "\n";
    write_lf(&lock_path, &dead_body);
    let (dl_c, dl_o, dl_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            main_repo.to_str().unwrap(),
            "--timestamp",
            "20261130-2106",
            "--slug",
            "reclaimed",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_ne!(
        dl_c, 0,
        "M01: dead PID lock must fail closed without unlinking: {dl_o}\n{dl_e}"
    );
    assert!(
        dl_e.contains("state=DEAD"),
        "diagnostic owner state must report DEAD: {dl_e}"
    );
    assert!(
        lock_path.is_file(),
        "M01: .state.lock must NEVER be auto-unlinked on contention"
    );
    fs::remove_file(&lock_path).unwrap();
    let _rec_id = new_run_with_envs(
        &main_repo,
        "recovered",
        Some("20261130-2106"),
        None,
        &state_envs,
        &[],
    );
    assert!(!lock_path.exists());

    // 4. N04 Strict repo.json validation
    let repo_json = state_root.join("repo.json");
    let orig_repo_json = fs::read_to_string(&repo_json).unwrap();
    assert_repo_json_rejected(
        &main_repo,
        &repo_json,
        &[
            "{malformed",
            "{\"repoName\":\"proj\"}\n",
            "{\"repoName\":\"proj\",\"gitCommonDir\":\"/wrong/path/.git\"}\n",
            "{\"repoName\":\"proj\",\"gitCommonDir\":null}\n",
        ],
        &state_envs,
        &[],
    );
    // Symlinked repo.json rejected
    let _ = fs::remove_file(&repo_json);
    let decoy = tmp.path.join("decoy.json");
    write_lf(&decoy, &orig_repo_json);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&decoy, &repo_json).unwrap();
    #[cfg(windows)]
    let _ = std::os::windows::fs::symlink_file(&decoy, &repo_json);
    if fs::symlink_metadata(&repo_json).is_ok() {
        let (sl_c, _, sl_e) = run_b3_env(
            &[
                "guard",
                "list-runs",
                "--repo-root",
                main_repo.to_str().unwrap(),
            ],
            None,
            &state_envs,
            &[],
        );
        assert_ne!(sl_c, 0);
        assert!(sl_e.contains("STATE_UNSAFE"), "{sl_e}");
        let _ = fs::remove_file(&repo_json);
    }
    write_lf(&repo_json, &orig_repo_json);

    // 5. Security regressions (SEC-01 / A1 / F2 / SEC-02 / F3):
    // 5a. STATE_UNSAFE malformed repo.json with nested state.dir must FAIL CLOSED for canonical RunArtifact/Proof paths
    let nested_repo = tmp.path.join("nested-unsafe");
    init_fresh_git_repo(&nested_repo);
    let nstate = nested_repo.join(".custom-state");
    fs::create_dir_all(&nstate).unwrap();
    let ns_s = nstate.to_string_lossy().to_string();
    let n_envs = [("B3_STATE_DIR", ns_s.as_str())];
    let _ = new_run_with_envs(
        &nested_repo,
        "sec",
        Some("20261130-2130"),
        None,
        &n_envs,
        &[],
    );
    let n_run_dir = resolve_run_with_envs(&nested_repo, None, None, &n_envs, &[]);
    let n_state_root = Path::new(&n_run_dir)
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    write_lf(&n_state_root.join("repo.json"), "{corrupt-json");
    let (fail_closed_vr, _, fail_closed_ve) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            nested_repo.to_str().unwrap(),
            "--receipt-path",
            &format!("{n_run_dir}/evidence/t1.verify"),
            "--log-path",
            ".custom-state/secret.log",
            "--verify-cmd",
            "echo x",
        ],
        None,
        &n_envs,
        &[],
    );
    assert_ne!(
        fail_closed_vr, 0,
        "STATE_UNSAFE must fail closed in resolve_artifact_path: {fail_closed_ve}"
    );

    // 5b. SEC-01 parity: BeforeFileWrite blocks all canonical state proof/native locations and product-local .b3/{policy.toml,config.toml,home}
    let cur_main_run_dir = resolve_run_with_envs(&main_repo, None, None, &state_envs, &[]);
    let _rship_id = new_run_with_envs(
        &main_repo,
        "rship-sec01",
        Some("20261130-2132"),
        Some("research-ship"),
        &state_envs,
        &[],
    );
    let cur_rship_dir =
        resolve_run_with_envs(&main_repo, None, Some("research-ship"), &state_envs, &[]);
    let empty_sec01_cfg = tmp.path.join("empty-sec01.toml");
    write_lf(&empty_sec01_cfg, "");
    let run_hook_sec01 = |target: &str| -> (i32, String) {
        run_cursor_write_hook(&main_repo, target, Some(&state_dir), &empty_sec01_cfg, None)
    };
    for (blocked_target, expected_substr) in [
        (
            format!("{cur_main_run_dir}/evidence/fake.verify"),
            "protected ship evidence path",
        ),
        (
            format!("{cur_main_run_dir}/T001.verify"),
            "protected ship evidence path",
        ),
        (
            format!("{cur_main_run_dir}/review-ledger.md"),
            "protected ship evidence path",
        ),
        (
            format!("{cur_main_run_dir}/sources.manifest"),
            "protected ship evidence path",
        ),
        (
            format!("{cur_main_run_dir}/meta.json"),
            "protected native-owned state path",
        ),
        (
            repo_json.to_string_lossy().into_owned(),
            "protected native-owned state path",
        ),
        (
            format!("{cur_rship_dir}/evidence/custom.dat"),
            "protected ship evidence path",
        ),
        (
            format!("{cur_rship_dir}/sources.manifest"),
            "protected ship evidence path",
        ),
        (
            ".b3/policy.toml".to_string(),
            "HOOK_BLOCKED: protected governance policy path:",
        ),
        (
            ".b3/config.toml".to_string(),
            "HOOK_BLOCKED: protected configuration path:",
        ),
        (
            ".b3/home".to_string(),
            "HOOK_BLOCKED: protected configuration path:",
        ),
    ] {
        let (hc, hm) = run_hook_sec01(&blocked_target);
        assert_eq!(
            hc, 2,
            "SEC-01: BeforeFileWrite must block {blocked_target}: {hm}"
        );
        assert!(
            hm.contains(expected_substr),
            "SEC-01: unexpected message for {blocked_target}: {hm}"
        );
    }
    let (ok_c, ok_m) = run_hook_sec01(&format!("{cur_main_run_dir}/progress.md"));
    assert_eq!(
        ok_c, 0,
        "owned canonical run progress.md stays agent-writable: {ok_m}"
    );

    // 5c. F3: Direct bare-repo --repo-root shares the same canonical state root as its linked worktrees
    let bare_src = tmp.path.join("bare-direct-src");
    init_fresh_git_repo(&bare_src);
    let bare_repo = tmp.path.join("bare-direct.git");
    git_in(
        &tmp.path,
        &[
            "clone",
            "--bare",
            bare_src.to_str().unwrap(),
            bare_repo.to_str().unwrap(),
        ],
    );
    let bare_wt = tmp.path.join("bare-direct-wt");
    add_worktree_branch(&bare_repo, "wt1", &bare_wt);
    let b_id = new_run_with_envs(
        &bare_repo,
        "baredirect",
        Some("20261130-2135"),
        None,
        &state_envs,
        &[],
    );
    let _b_wt_dir = resolve_run_with_envs(&bare_wt, Some(&b_id), None, &state_envs, &[]);
}

#[test]
fn m02_m03_m04_subdir_hook_canonical_git_identity_and_repo_json_guarantees() {
    let tmp = TempDirGuard::new("m02-m04-regressions");
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let sd_s = state_dir.to_string_lossy().to_string();
    let empty_cfg = tmp.path.join("empty-m02.toml");
    write_lf(&empty_cfg, "");
    let state_envs = [
        ("B3_STATE_DIR", sd_s.as_str()),
        ("B3_CONFIG_PERSONAL", empty_cfg.to_str().unwrap()),
    ];

    // M02: Subdirectory invocations preserve host-relative paths while normalizing against canonical repo root
    let repo = tmp.path.join("m02-repo");
    init_fresh_git_repo(&repo);
    let dot_b3 = repo.join(".b3");
    let pkg_sub = repo.join("packages/app");
    fs::create_dir_all(&dot_b3).unwrap();
    fs::create_dir_all(pkg_sub.join("src")).unwrap();

    let run_id = new_run_with_envs(&repo, "m03", Some("20261130-2201"), None, &state_envs, &[]);
    let run_dir =
        std::path::PathBuf::from(resolve_run_with_envs(&repo, None, None, &state_envs, &[]));
    let state_root = run_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap();

    let run_hook_subdir =
        |hook_root: &Path, target: &str, allowed: Option<&str>| -> (i32, String) {
            run_cursor_write_hook(hook_root, target, Some(&state_dir), &empty_cfg, allowed)
        };

    for (sub_root, target_rel, expected_substr) in [
        (
            &dot_b3,
            "policy.toml".to_string(),
            "HOOK_BLOCKED: protected governance policy path:",
        ),
        (
            &dot_b3,
            "config.toml".to_string(),
            "HOOK_BLOCKED: protected configuration path:",
        ),
        (
            &dot_b3,
            "home".to_string(),
            "HOOK_BLOCKED: protected configuration path:",
        ),
        (
            &pkg_sub,
            run_dir
                .join("evidence/x.dat")
                .to_string_lossy()
                .into_owned(),
            "protected ship evidence path",
        ),
        (
            &pkg_sub,
            run_dir.join("T001.verify").to_string_lossy().into_owned(),
            "protected ship evidence path",
        ),
        (
            &pkg_sub,
            run_dir.join("meta.json").to_string_lossy().into_owned(),
            "protected native-owned state path",
        ),
        (
            &dot_b3,
            state_root.join("repo.json").to_string_lossy().into_owned(),
            "protected native-owned state path",
        ),
    ] {
        let (hc, hm) = run_hook_subdir(sub_root, &target_rel, None);
        assert_eq!(
            hc,
            2,
            "M02: subdir hook at {} must block {target_rel}: {hm}",
            sub_root.display()
        );
        assert!(
            hm.contains(expected_substr),
            "M02: unexpected message for {target_rel}: {hm}"
        );
    }

    let (sub_prog_c, sub_prog_m) = run_hook_subdir(
        &pkg_sub,
        &run_dir.join("progress.md").to_string_lossy(),
        None,
    );
    assert_eq!(
        sub_prog_c, 0,
        "M02: subdir hook must allow owned canonical progress.md: {sub_prog_m}"
    );

    // Host-relative write under packages/app stays allowed when worker scope includes canonical packages/app/src
    let (ok_c, ok_m) = run_hook_subdir(&pkg_sub, "src/ok.rs", Some("packages/app/src"));
    assert_eq!(
        ok_c, 0,
        "M02: host-relative file inside worker scope allowed: {ok_m}"
    );
    let (blk_c, blk_m) = run_hook_subdir(&pkg_sub, "src/ok.rs", Some("other"));
    assert_eq!(
        blk_c, 2,
        "M02: host-relative file outside canonical worker scope blocked: {blk_m}"
    );

    // M03: Strict Git-backed adoption metadata + failed git check + supported unborn & non-Git cases
    let meta_path = run_dir.join("meta.json");
    let orig_meta = fs::read_to_string(&meta_path).unwrap();
    let parsed_orig = b3::json::parse_json(&orig_meta).unwrap();
    let orig_wt = parsed_orig
        .get("worktreeRoot")
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();
    let orig_br = parsed_orig
        .get("branch")
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();
    let orig_sha = parsed_orig
        .get("baseSha")
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();

    // Stripped/incomplete meta.json on committed Git repo must fail closed during adoption
    for bad_meta in [
        format!(
            "{{\"runId\":\"{run_id}\",\"namespace\":\"ship\",\"worktreeRoot\":{},\"branch\":null,\"baseSha\":null}}\n",
            b3::json::JsonValue::str(&orig_wt).to_json_string()
        ),
        format!(
            "{{\"runId\":\"{run_id}\",\"namespace\":\"ship\",\"worktreeRoot\":{},\"branch\":\"{orig_br}\",\"baseSha\":null}}\n",
            b3::json::JsonValue::str(&orig_wt).to_json_string()
        ),
        format!(
            "{{\"runId\":\"{run_id}\",\"namespace\":\"ship\",\"worktreeRoot\":{},\"branch\":null,\"baseSha\":\"{orig_sha}\"}}\n",
            b3::json::JsonValue::str(&orig_wt).to_json_string()
        ),
        format!(
            "{{\"runId\":\"{run_id}\",\"namespace\":\"ship\",\"worktreeRoot\":{}}}\n",
            b3::json::JsonValue::str(&orig_wt).to_json_string()
        ),
    ] {
        write_lf(&meta_path, &bad_meta);
        let (ac, ao, ae) = run_b3_env(
            &[
                "guard",
                "resolve-run",
                "--repo-root",
                repo.to_str().unwrap(),
                "--run-id",
                &run_id,
                "--set-current",
            ],
            None,
            &state_envs,
            &[],
        );
        assert_ne!(ac, 0, "M03: incomplete meta must reject adoption: {ao}\n{ae}");
    }
    write_lf(&meta_path, &orig_meta);

    // Failed Git identity check (missing git binary in PATH) rejects new-run and resolve-run --set-current
    let no_git_envs = [
        ("B3_STATE_DIR", sd_s.as_str()),
        ("B3_CONFIG_PERSONAL", empty_cfg.to_str().unwrap()),
        ("PATH", ""),
    ];
    let (ng_nr, ng_no, ng_ne) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            repo.to_str().unwrap(),
            "--timestamp",
            "20261130-2202",
            "--slug",
            "nogit",
        ],
        None,
        &no_git_envs,
        &[],
    );
    assert_ne!(
        ng_nr, 0,
        "M03: missing git binary must fail new-run: {ng_no}\n{ng_ne}"
    );
    let (ng_ad, ng_ao, ng_ae) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            repo.to_str().unwrap(),
            "--run-id",
            &run_id,
            "--set-current",
        ],
        None,
        &no_git_envs,
        &[],
    );
    assert_ne!(
        ng_ad, 0,
        "M03: failed git identity check must fail adoption: {ng_ao}\n{ng_ae}"
    );

    // Supported unborn-branch repo: stores branch with null baseSha, adopts same unborn branch, rejects mismatch
    let unborn_repo = tmp.path.join("unborn-repo");
    fs::create_dir_all(&unborn_repo).unwrap();
    let git_init_out = Command::new("git")
        .args(["init", unborn_repo.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(git_init_out.status.success());
    git_in(
        &unborn_repo,
        &["symbolic-ref", "HEAD", "refs/heads/feat/unborn"],
    );
    let ub_id = new_run_with_envs(
        &unborn_repo,
        "unborn",
        Some("20261130-2203"),
        None,
        &state_envs,
        &[],
    );
    let ub_dir = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            unborn_repo.to_str().unwrap(),
            "--run-id",
            &ub_id,
            "--set-current",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_eq!(
        ub_dir.0, 0,
        "matching unborn branch adopts cleanly: {}\n{}",
        ub_dir.1, ub_dir.2
    );
    git_in(
        &unborn_repo,
        &["symbolic-ref", "HEAD", "refs/heads/feat/other-unborn"],
    );
    let ub_mismatch = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            unborn_repo.to_str().unwrap(),
            "--run-id",
            &ub_id,
            "--set-current",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_ne!(
        ub_mismatch.0, 0,
        "mismatched unborn branch must be rejected: {}\n{}",
        ub_mismatch.1, ub_mismatch.2
    );

    // Supported non-Git directory: stores null branch/baseSha and allows clean adoption
    let non_git = tmp.path.join("non-git-proj");
    fs::create_dir_all(&non_git).unwrap();
    let ng2_id = new_run_with_envs(
        &non_git,
        "nongit",
        Some("20261130-2204"),
        None,
        &state_envs,
        &[],
    );
    let (ng2_ad, ng2_ao, ng2_ae) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            non_git.to_str().unwrap(),
            "--run-id",
            &ng2_id,
            "--set-current",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_eq!(ng2_ad, 0, "non-git adoption succeeds: {ng2_ao}\n{ng2_ae}");

    // M04: Deleting repo.json in existing non-empty state_root fails closed everywhere; write error propagates
    let saved_repo_json = fs::read_to_string(state_root.join("repo.json")).unwrap();
    fs::remove_file(state_root.join("repo.json")).unwrap();
    let (miss_lr, miss_lo, miss_le) = run_b3_env(
        &["guard", "list-runs", "--repo-root", repo.to_str().unwrap()],
        None,
        &state_envs,
        &[],
    );
    assert_ne!(
        miss_lr, 0,
        "M04: missing repo.json must fail list-runs: {miss_lo}\n{miss_le}"
    );
    assert!(
        miss_le.contains("STATE_UNSAFE: existing state directory missing repo.json"),
        "{miss_le}"
    );
    let (miss_rr, _, miss_re) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            repo.to_str().unwrap(),
        ],
        None,
        &state_envs,
        &[],
    );
    assert_ne!(miss_rr, 0);
    assert!(miss_re.contains("STATE_UNSAFE"), "{miss_re}");
    write_lf(&state_root.join("repo.json"), &saved_repo_json);

    // Collision preventing repo.json directory creation propagates failure on new-run
    let blocking_file = tmp.path.join("state-as-file");
    write_lf(&blocking_file, "not a directory\n");
    let blocked_envs = [
        ("B3_STATE_DIR", blocking_file.to_str().unwrap()),
        ("B3_CONFIG_PERSONAL", empty_cfg.to_str().unwrap()),
    ];
    let (wf_c, wf_o, wf_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            repo.to_str().unwrap(),
            "--timestamp",
            "20261130-2205",
            "--slug",
            "writefail",
        ],
        None,
        &blocked_envs,
        &[],
    );
    assert_ne!(
        wf_c, 0,
        "M04: repo.json creation failure must propagate: {wf_o}\n{wf_e}"
    );
}

#[test]
fn legacy_repo_local_b3_ship_paths_rejected_by_all_guards() {
    let tmp = TempDirGuard::new("legacy-b3-ship-rejected");
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let state_envs = [("B3_STATE_DIR", state_dir.to_str().unwrap())];

    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    git_in(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/example/legacy-reject.git",
        ],
    );
    let repo_s = repo.to_string_lossy().into_owned();

    let _ = new_run_with_envs(
        &repo,
        "legacy",
        Some("20261130-2300"),
        None,
        &state_envs,
        &[],
    );
    let run_dir = resolve_run_with_envs(&repo, None, None, &state_envs, &[]);

    // 1. verify-run rejects legacy repo-local .b3/ship receipt paths and legacy --log-path
    for legacy_receipt in [
        ".b3/ship/runs/20261130-2300-legacy/evidence/T001.verify",
        "./.b3/ship/runs/20261130-2300-legacy/evidence/T001.verify",
        ".b3/ship/verify/T001.verify",
    ] {
        let (c, out, err) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &repo_s,
                "--verify-cmd",
                "echo ok",
                "--receipt-path",
                legacy_receipt,
                "--relevant-paths",
                "src/app.txt",
            ],
            None,
            &state_envs,
            &[],
        );
        assert_ne!(
            c, 0,
            "verify-run must reject {legacy_receipt}: {out}\n{err}"
        );
        assert!(
            err.contains("VERIFY_RUN_FAIL: invalid receipt_path"),
            "verify-run error for {legacy_receipt}: {err}"
        );
    }
    let (log_c, log_out, log_err) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &repo_s,
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &format!("{run_dir}/evidence/T001.verify"),
            "--log-path",
            ".b3/ship/runs/20261130-2300-legacy/logs/t1.log",
            "--relevant-paths",
            "src/app.txt",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_ne!(
        log_c, 0,
        "verify-run must reject legacy --log-path: {log_out}\n{log_err}"
    );
    assert!(
        log_err.contains("VERIFY_RUN_FAIL: invalid log_path"),
        "verify-run --log-path error: {log_err}"
    );

    // 2. review-ledger rejects legacy repo-local .b3/ship ledger paths
    for legacy_ledger in [
        ".b3/ship/runs/20261130-2300-legacy/review-ledger.md",
        "./.b3/ship/ledger.md",
    ] {
        let (c, out, err) = run_b3_env(
            &[
                "guard",
                "review-ledger",
                "--repo-root",
                &repo_s,
                "--action",
                "init",
                "--ledger-path",
                legacy_ledger,
            ],
            None,
            &state_envs,
            &[],
        );
        assert_ne!(
            c, 0,
            "review-ledger must reject {legacy_ledger}: {out}\n{err}"
        );
        assert!(
            err.contains("LEDGER_FAIL: invalid --ledger-path"),
            "review-ledger error for {legacy_ledger}: {err}"
        );
    }

    // 3. evidence-check --manifest-path rejects legacy repo-local .b3/ship manifest paths
    for legacy_manifest in [
        ".b3/ship/runs/20261130-2300-legacy/evidence/sources.manifest",
        "./.b3/ship/evidence/sources.manifest",
    ] {
        let (wc, wout, werr) = run_b3_env(
            &[
                "guard",
                "evidence-check",
                "--repo-root",
                &repo_s,
                "--source-paths",
                "src/app.txt",
                "--manifest-path",
                legacy_manifest,
                "--write-manifest",
            ],
            None,
            &state_envs,
            &[],
        );
        assert_ne!(
            wc, 0,
            "evidence-check --write-manifest must reject {legacy_manifest}: {wout}\n{werr}"
        );
        assert!(
            werr.contains("EVIDENCE_MISSING: invalid manifest path"),
            "evidence-check error for {legacy_manifest}: {werr}"
        );

        let (cc, cout, cerr) = run_b3_env(
            &[
                "guard",
                "evidence-check",
                "--repo-root",
                &repo_s,
                "--source-paths",
                "src/app.txt",
                "--manifest-path",
                legacy_manifest,
            ],
            None,
            &state_envs,
            &[],
        );
        assert_ne!(
            cc, 0,
            "evidence-check must reject {legacy_manifest}: {cout}\n{cerr}"
        );
        assert!(
            cerr.contains("EVIDENCE_MISSING: invalid manifest path"),
            "evidence-check error for {legacy_manifest}: {cerr}"
        );
    }

    // 4. context-cache rejects legacy repo-local .b3/ship checkpoint paths
    for legacy_cache in [
        ".b3/ship/runs/20261130-2300-legacy/context-cache.txt",
        "./.b3/ship/context-cache.txt",
    ] {
        let (rc, rout, rerr) = run_b3_env(
            &[
                "guard",
                "context-cache",
                "--repo-root",
                &repo_s,
                "--action",
                "record",
                "--cache-path",
                legacy_cache,
                "--scope-id",
                "T001",
                "--anchor-paths",
                "src/app.txt",
            ],
            None,
            &state_envs,
            &[],
        );
        assert_ne!(
            rc, 0,
            "context-cache record must reject {legacy_cache}: {rout}\n{rerr}"
        );
        assert!(
            rerr.contains("CONTEXT_ERROR: invalid cache_path"),
            "context-cache record error for {legacy_cache}: {rerr}"
        );

        let (cc, cout, cerr) = run_b3_env(
            &[
                "guard",
                "context-cache",
                "--repo-root",
                &repo_s,
                "--action",
                "check",
                "--cache-path",
                legacy_cache,
            ],
            None,
            &state_envs,
            &[],
        );
        assert_ne!(
            cc, 0,
            "context-cache check must reject {legacy_cache}: {cout}\n{cerr}"
        );
        assert!(
            cerr.contains("CONTEXT_ERROR: invalid cache_path"),
            "context-cache check error for {legacy_cache}: {cerr}"
        );
    }

    // 5. merge-policy-check rejects legacy repo-local .b3/ship ledger & receipt paths
    let (ml_c, ml_out, ml_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            &repo_s,
            "--ledger-path",
            ".b3/ship/runs/20261130-2300-legacy/review-ledger.md",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_ne!(
        ml_c, 0,
        "merge-policy-check must reject legacy ledger: {ml_out}\n{ml_err}"
    );
    assert!(
        format!("{ml_out}\n{ml_err}").contains("MERGE_BLOCKED: invalid_ledger_path"),
        "merge-policy-check ledger error: {ml_out}\n{ml_err}"
    );

    let (mr_c, mr_out, mr_err) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            &repo_s,
            "--receipt-path",
            ".b3/ship/runs/20261130-2300-legacy/evidence/T001.verify",
        ],
        None,
        &state_envs,
        &[],
    );
    assert_ne!(
        mr_c, 0,
        "merge-policy-check must reject legacy receipt: {mr_out}\n{mr_err}"
    );
    assert!(
        format!("{mr_out}\n{mr_err}").contains("VERIFY_CORRUPT: invalid receipt_path"),
        "merge-policy-check receipt error: {mr_out}\n{mr_err}"
    );

    assert!(
        !repo.join(".b3/ship").exists(),
        "rejected legacy paths must never materialize .b3/ship"
    );
}
