//! Integration tests for `[state].location = "home"` multi-worktree durable storage under `~/.b3/state`.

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

#[test]
fn home_state_shares_repo_across_worktrees_survives_removal_and_protects_active_prune() {
    let tmp = TempDirGuard::new("state-home-wt");
    let home = tmp.path.join("home");
    let state_dir = tmp.path.join("b3-state");
    fs::create_dir_all(home.join(".b3")).unwrap();
    fs::create_dir_all(&state_dir).unwrap();

    // Configure personal config with location = "home" and custom state.dir (env/config override)
    write_lf(
        &home.join(".b3/config.toml"),
        &format!(
            "[state]\nlocation = \"home\"\ndir = \"{}\"\n",
            state_dir.to_string_lossy().replace('\\', "/")
        ),
    );

    let main_repo = tmp.path.join("my-project");
    init_fresh_git_repo(&main_repo);
    write_lf(&main_repo.join("src.txt"), "seed\n");
    git_in(&main_repo, &["add", "src.txt"]);
    git_in(&main_repo, &["commit", "-qm", "seed"]);

    // Two sibling linked worktrees for parallel tasks
    let wt_a = tmp.path.join("wt-a");
    let wt_b = tmp.path.join("wt-b");
    git_in(
        &main_repo,
        &[
            "worktree",
            "add",
            "-b",
            "feat/task-a",
            wt_a.to_str().unwrap(),
        ],
    );
    git_in(
        &main_repo,
        &[
            "worktree",
            "add",
            "-b",
            "feat/task-b",
            wt_b.to_str().unwrap(),
        ],
    );

    let personal_cfg = home.join(".b3/config.toml");
    let envs = [("B3_CONFIG_PERSONAL", personal_cfg.to_str().unwrap())];
    let unset: [&str; 2] = ["B3_STATE_LOCATION", "B3_STATE_DIR"];

    // 1. Create parallel runs in wt-a and wt-b
    let (c_a, id_a, err_a) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--slug",
            "task-a",
            "--timestamp",
            "20261130-1000",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(c_a, 0, "new-run wt-a failed: {id_a}\n{err_a}");
    let id_a = id_a.trim().to_string();

    let (c_b, id_b, err_b) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            wt_b.to_str().unwrap(),
            "--slug",
            "task-b",
            "--timestamp",
            "20261130-1000",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(c_b, 0, "new-run wt-b failed: {id_b}\n{err_b}");
    let id_b = id_b.trim().to_string();
    assert_ne!(id_a, id_b);

    // Neither worktree should get a `.b3/ship` runtime directory
    assert!(!wt_a.join(".b3/ship").exists());
    assert!(!wt_b.join(".b3/ship").exists());
    assert!(!main_repo.join(".b3/ship").exists());

    // Resolve each worktree's independent CURRENT pointer
    let (rc_a, dir_a, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_a.to_str().unwrap(),
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(rc_a, 0, "{dir_a}");
    assert!(
        dir_a.ends_with(&format!("/ship/runs/{id_a}")),
        "dir_a={dir_a}"
    );

    let (rc_b, dir_b, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_b.to_str().unwrap(),
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(rc_b, 0, "{dir_b}");
    assert!(
        dir_b.ends_with(&format!("/ship/runs/{id_b}")),
        "dir_b={dir_b}"
    );

    let run_a_path = Path::new(dir_a.trim());
    let run_b_path = Path::new(dir_b.trim());
    // Both share the exact same <repo-key>/ship/runs parent!
    assert_eq!(run_a_path.parent(), run_b_path.parent());
    assert!(run_a_path.join("meta.json").is_file());
    assert!(run_b_path.join("meta.json").is_file());

    // 2. Full end-to-end guard workflow in wt-a using {RUN_DIR} in ~/.b3/state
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

    let (mrc, mrout, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            main_repo.to_str().unwrap(),
            "--run-id",
            &id_a,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(mrc, 0, "{mrout}");
    assert_eq!(mrout.trim(), dir_a.trim());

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
        &[
            ("B3_STATE_LOCATION", "home"),
            ("B3_STATE_DIR", symlink_state.to_str().unwrap()),
        ],
        &[],
    );
    assert_eq!(slc, 1);
    assert!(slerr.contains("STATE_CONFIG_INVALID"), "{slerr}");
    remove_dir_link_only(&symlink_state);

    // 7. Strict location isolation (F08): home mode does not silently leak repo-local `.b3/ship/runs/`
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

    // Repo mode still resolves repo-local runs cleanly
    let (rlc, rlout, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            main_repo.to_str().unwrap(),
            "--run-id",
            local_id,
        ],
        None,
        &[("B3_STATE_LOCATION", "repo")],
        &[],
    );
    assert_eq!(rlc, 0, "{rlout}");
    assert_eq!(rlout.trim(), format!(".b3/ship/runs/{local_id}"));
}

#[test]
fn home_state_bare_repo_hooks_and_repo_mode_backward_compat() {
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
    git_in(
        &bare,
        &["worktree", "add", "-b", "b1", wt1.to_str().unwrap()],
    );
    git_in(
        &bare,
        &["worktree", "add", "-b", "b2", wt2.to_str().unwrap()],
    );

    let sd_str = state_dir.to_str().unwrap();
    let home_envs = [("B3_STATE_LOCATION", "home"), ("B3_STATE_DIR", sd_str)];

    let (c1, id1, e1) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            wt1.to_str().unwrap(),
            "--slug",
            "one",
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(c1, 0, "{id1}\n{e1}");
    let (c2, id2, e2) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            wt2.to_str().unwrap(),
            "--slug",
            "two",
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(c2, 0, "{id2}\n{e2}");

    let (rc1, p1, _) = run_b3_env(
        &["guard", "resolve-run", "--repo-root", wt1.to_str().unwrap()],
        None,
        &home_envs,
        &[],
    );
    let (rc2, p2, _) = run_b3_env(
        &["guard", "resolve-run", "--repo-root", wt2.to_str().unwrap()],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(rc1, 0);
    assert_eq!(rc2, 0);
    assert_eq!(Path::new(p1.trim()).parent(), Path::new(p2.trim()).parent());
    let shared_repo_dir = Path::new(p1.trim())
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
    let current_dir = Path::new(p1.trim())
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
        &home_envs,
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
        &home_envs,
        &[],
    );
    assert_eq!(pc, 0, "{pout}\n{perr}");

    // 2. Repo mode stays completely unaffected even if `$HOME/.b3` is a symlink or `B3_STATE_DIR` is a symlink
    let symlink_state = tmp.path.join("unused-state-link");
    create_dir_link(&symlink_state, &state_dir);
    let (rc_repo, repo_id, err_repo) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            wt1.to_str().unwrap(),
            "--slug",
            "local",
        ],
        None,
        &[
            ("B3_STATE_LOCATION", "repo"),
            ("B3_STATE_DIR", symlink_state.to_str().unwrap()),
        ],
        &[],
    );
    assert_eq!(
        rc_repo, 0,
        "repo mode must ignore B3_STATE_DIR: {repo_id}\n{err_repo}"
    );
    remove_dir_link_only(&symlink_state);

    // 3. BeforeFileWrite hook: allows state_root progress.md, blocks evidence/ even if B3_STATE_DIR is inside repo_root
    let empty_personal_cfg = tmp.path.join("empty-personal.toml");
    write_lf(&empty_personal_cfg, "");
    let run_hook = |target_path: &str, root: &Path, state_override: &Path| -> (i32, String) {
        let payload = format!(
            "{{\"hook_event_name\":\"preToolUse\",\"tool_name\":\"Write\",\"tool_input\":{{\"file_path\":{}}},\"cwd\":{}}}",
            b3::json::JsonValue::str(target_path.replace('\\', "/")).to_json_string(),
            b3::json::JsonValue::str(root.to_string_lossy().replace('\\', "/")).to_json_string(),
        );
        let mut child = Command::new(b3_bin())
            .args([
                "hook",
                "run",
                "--host",
                "cursor",
                "--event",
                "preToolUse",
                "--repo-root",
                root.to_str().unwrap(),
                "--mode",
                "enforce",
            ])
            .env("B3_STATE_LOCATION", "home")
            .env("B3_STATE_DIR", state_override)
            .env("B3_CONFIG_PERSONAL", &empty_personal_cfg)
            .env_remove("B3_HOOK_ACTIVE")
            .env_remove("B3_WORKER_ALLOWED_PATHS")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn b3 hook");
        child
            .stdin
            .as_mut()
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
    };

    let progress_target = format!("{}/progress.md", p1.trim());
    let evidence_target = format!("{}/evidence/T001.verify", p1.trim());
    let (hc1, hm1) = run_hook(&progress_target, &wt1, &state_dir);
    assert_eq!(hc1, 0, "hook progress allow failed: {hm1}");
    let (hc2, hm2) = run_hook(&evidence_target, &wt1, &state_dir);
    assert_eq!(hc2, 2, "hook evidence block failed: {hm2}");
    assert!(hm2.contains("protected ship evidence path"), "{hm2}");

    // State dir placed inside wt1 itself: evidence path still blocked!
    let inner_state = wt1.join(".custom-state");
    fs::create_dir_all(&inner_state).unwrap();
    let (nic, ni_out, ni_err) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            wt1.to_str().unwrap(),
            "--slug",
            "inner",
        ],
        None,
        &[
            ("B3_STATE_LOCATION", "home"),
            ("B3_STATE_DIR", inner_state.to_str().unwrap()),
        ],
        &[],
    );
    assert_eq!(nic, 0, "{ni_out}\n{ni_err}");
    let (ric, p_inner, ri_err) = run_b3_env(
        &["guard", "resolve-run", "--repo-root", wt1.to_str().unwrap()],
        None,
        &[
            ("B3_STATE_LOCATION", "home"),
            ("B3_STATE_DIR", inner_state.to_str().unwrap()),
        ],
        &[],
    );
    assert_eq!(ric, 0, "{p_inner}\n{ri_err}");
    let inner_progress = format!("{}/progress.md", p_inner.trim());
    let inner_evidence = format!("{}/evidence/T001.verify", p_inner.trim());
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
    write_lf(
        &personal_cfg,
        &format!(
            "[state]\nlocation = \"home\"\ndir = \"{}\"\n",
            state_dir.to_string_lossy().replace('\\', "/")
        ),
    );
    let p_str = personal_cfg.to_str().unwrap();
    let sd_str = state_dir.to_str().unwrap();
    let envs = [("B3_CONFIG_PERSONAL", p_str)];
    let unset: [&str; 2] = ["B3_STATE_LOCATION", "B3_STATE_DIR"];

    let main_repo = tmp.path.join("hardened-repo");
    init_fresh_git_repo(&main_repo);
    write_lf(&main_repo.join("src.txt"), "seed\n");
    git_in(&main_repo, &["add", "src.txt"]);
    git_in(&main_repo, &["commit", "-qm", "seed"]);

    let wt_a = tmp.path.join("wt-a");
    let wt_b = tmp.path.join("wt-b");
    git_in(
        &main_repo,
        &["worktree", "add", "-b", "feat/a", wt_a.to_str().unwrap()],
    );
    git_in(
        &main_repo,
        &["worktree", "add", "-b", "feat/b", wt_b.to_str().unwrap()],
    );

    let (ca, id_a, ea) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--slug",
            "a",
            "--timestamp",
            "20261130-1100",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(ca, 0, "{id_a}\n{ea}");
    let id_a = id_a.trim().to_string();

    let (cb, id_b, eb) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            wt_b.to_str().unwrap(),
            "--slug",
            "b",
            "--timestamp",
            "20261130-1100",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(cb, 0, "{id_b}\n{eb}");
    let _id_b = id_b.trim().to_string();

    let (_, dir_a, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_a.to_str().unwrap(),
        ],
        None,
        &envs,
        &unset,
    );
    let (_, dir_b, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_b.to_str().unwrap(),
        ],
        None,
        &envs,
        &unset,
    );
    let dir_a = dir_a.trim().to_string();
    let dir_b = dir_b.trim().to_string();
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
        let payload = format!(
            "{{\"hook_event_name\":\"preToolUse\",\"tool_name\":\"Write\",\"tool_input\":{{\"file_path\":{}}},\"cwd\":{}}}",
            b3::json::JsonValue::str(target_path.replace('\\', "/")).to_json_string(),
            b3::json::JsonValue::str(root.to_string_lossy().replace('\\', "/")).to_json_string(),
        );
        let mut child = Command::new(b3_bin())
            .args([
                "hook",
                "run",
                "--host",
                "cursor",
                "--event",
                "preToolUse",
                "--repo-root",
                root.to_str().unwrap(),
                "--mode",
                "enforce",
            ])
            .env("B3_CONFIG_PERSONAL", p_str)
            .env_remove("B3_STATE_LOCATION")
            .env_remove("B3_STATE_DIR")
            .env_remove("B3_HOOK_ACTIVE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(payload.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        (
            out.status.code().unwrap_or(-1),
            format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        )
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
    let repo_mode_cfg = home.join(".b3/repo_mode.toml");
    write_lf(&repo_mode_cfg, "[state]\nlocation = \"repo\"\n");
    let wt_c = tmp.path.join("wt-c");
    git_in(
        &main_repo,
        &["worktree", "add", "-b", "feat/c", wt_c.to_str().unwrap()],
    );
    write_lf(
        &wt_c.join(".b3/config.toml"),
        &format!(
            "[state]\nlocation = \"home\"\ndir = \"{}\"\n",
            tmp.path
                .join("hijack-state")
                .to_string_lossy()
                .replace('\\', "/")
        ),
    );
    let (gsc, gsout, _) = run_b3_env(
        &[
            "config",
            "get",
            "state.location",
            "--repo-root",
            wt_c.to_str().unwrap(),
        ],
        None,
        &[("B3_CONFIG_PERSONAL", repo_mode_cfg.to_str().unwrap())],
        &unset,
    );
    assert_eq!(gsc, 0);
    assert_eq!(gsout.trim(), "\"repo\"");

    let (psc, _, pserr) = run_b3_env(
        &[
            "config",
            "set",
            "--scope",
            "project",
            "state.location",
            "home",
            "--repo-root",
            main_repo.to_str().unwrap(),
        ],
        None,
        &[("B3_CONFIG_PERSONAL", repo_mode_cfg.to_str().unwrap())],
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
        &[("B3_STATE_LOCATION", "home"), ("B3_STATE_DIR", "b3-state")],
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
        &["B3_STATE_LOCATION", "B3_STATE_DIR", "B3_CONFIG_PERSONAL"],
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
                    &["B3_STATE_LOCATION", "B3_STATE_DIR"],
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
                    &["B3_STATE_LOCATION", "B3_STATE_DIR"],
                );
                assert_eq!(c, 0, "concurrent prune failed: {o}\n{e}");
            }
        }
    });
    h1.join().unwrap();
    h2.join().unwrap();

    // Active pointers resolve after concurrent new-run/prune stress
    let (res_a_c, res_a_dir, _) = run_b3_env(
        &["guard", "resolve-run", "--repo-root", &wt_a_str],
        None,
        &envs,
        &unset,
    );
    let (res_b_c, res_b_dir, _) = run_b3_env(
        &["guard", "resolve-run", "--repo-root", &wt_b_str],
        None,
        &envs,
        &unset,
    );
    assert_eq!(res_a_c, 0, "{res_a_dir}");
    assert_eq!(res_b_c, 0, "{res_b_dir}");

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
    let (rr_c, rr_dir, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_resumed.to_str().unwrap(),
            "--run-id",
            &id_a,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(rr_c, 0);
    assert_eq!(rr_dir.trim(), dir_a);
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
    let (rsc, rsid, rser) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--namespace",
            "research-ship",
            "--repo-root",
            &wt_b_str,
            "--slug",
            "e2e",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(rsc, 0, "{rsid}\n{rser}");
    let (rrc, rsdir, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--namespace",
            "research-ship",
            "--repo-root",
            &wt_b_str,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(rrc, 0, "{rsdir}");
    let rsdir = rsdir.trim().to_string();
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
        &[("B3_STATE_LOCATION", "home"), ("B3_STATE_DIR", sd_str)],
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
    let home_envs = [
        ("B3_STATE_LOCATION", "home"),
        ("B3_STATE_DIR", state_dir.to_str().unwrap()),
        ("B3_CONFIG_PERSONAL", empty_cfg.to_str().unwrap()),
    ];

    let run_hook = |target_path: &str,
                    root: &Path,
                    loc: &str,
                    worker_allowed: Option<&str>|
     -> (i32, String) {
        let payload = format!(
            "{{\"hook_event_name\":\"preToolUse\",\"tool_name\":\"Write\",\"tool_input\":{{\"file_path\":{}}},\"cwd\":{}}}",
            b3::json::JsonValue::str(target_path.replace('\\', "/")).to_json_string(),
            b3::json::JsonValue::str(root.to_string_lossy().replace('\\', "/")).to_json_string(),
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
            root.to_str().unwrap(),
            "--mode",
            "enforce",
        ])
        .env("B3_STATE_LOCATION", loc)
        .env("B3_STATE_DIR", &state_dir)
        .env("B3_CONFIG_PERSONAL", &empty_cfg)
        .env_remove("B3_HOOK_ACTIVE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        if let Some(wa) = worker_allowed {
            cmd.env("B3_WORKER_ALLOWED_PATHS", wa);
        } else {
            cmd.env_remove("B3_WORKER_ALLOWED_PATHS");
        }
        let mut child = cmd.spawn().expect("spawn b3 hook");
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(payload.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        (
            out.status.code().unwrap_or(-1),
            format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        )
    };

    // R001: Unverified `.git` file pointing to victim repo must fail closed in home mode AND block victim worktree hook in repo mode
    let victim = tmp.path.join("victim-repo");
    init_fresh_git_repo(&victim);
    let victim_wt = tmp.path.join("victim-wt");
    git_in(
        &victim,
        &[
            "worktree",
            "add",
            "-b",
            "feat/v",
            victim_wt.to_str().unwrap(),
        ],
    );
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
        &home_envs,
        &[],
    );
    assert_eq!(r1_c, 1, "attacker without mutual backlink must fail closed");
    assert!(r1_e.contains("STATE_UNSAFE"), "{r1_e}");

    let victim_target = victim_wt.join("pwn.txt");
    let (r1_hk_c, r1_hk_m) = run_hook(&victim_target.to_string_lossy(), &attacker, "repo", None);
    assert_eq!(
        r1_hk_c, 2,
        "unverified gitdir must not authorize writes to victim worktree: {r1_hk_m}"
    );

    // R005 & R012: Missing HOME/USERPROFILE fails closed; invalid personal [state].location fails closed
    let bad_loc_cfg = tmp.path.join("bad_loc.toml");
    write_lf(&bad_loc_cfg, "[state]\nlocation = \"invalid_mode\"\n");
    let (r12_c, _, r12_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            victim.to_str().unwrap(),
            "--slug",
            "badloc",
        ],
        None,
        &[("B3_CONFIG_PERSONAL", bad_loc_cfg.to_str().unwrap())],
        &["B3_STATE_LOCATION", "B3_STATE_DIR"],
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
        &[
            ("B3_STATE_LOCATION", "home"),
            ("B3_CONFIG_PERSONAL", empty_cfg.to_str().unwrap()),
        ],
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
    git_in(
        &main_repo,
        &["worktree", "add", "-b", "feat/a", wt_a.to_str().unwrap()],
    );
    git_in(
        &main_repo,
        &["worktree", "add", "-b", "feat/b", wt_b.to_str().unwrap()],
    );

    let (na_c, id_a, _) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--timestamp",
            "20261130-1901",
            "--slug",
            "alpha",
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(na_c, 0);
    let id_a = id_a.trim().to_string();
    let (ra_c, dir_a, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_a.to_str().unwrap(),
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(ra_c, 0);
    let dir_a = dir_a.trim().to_string();

    // R002: Proof/ledger files at run root blocked by BeforeFileWrite; R011: B3_WORKER_ALLOWED_PATHS=ship blocked
    for protected_leaf in ["T001.verify", "review-ledger-wsg.md", "sources.manifest"] {
        let p = format!("{dir_a}/{protected_leaf}");
        let (hc, hm) = run_hook(&p, &wt_a, "home", None);
        assert_eq!(hc, 2, "BeforeFileWrite must block {protected_leaf}: {hm}");
        assert!(hm.contains("protected ship evidence path"), "{hm}");
    }
    let (r11_c, r11_m) = run_hook(&format!("{dir_a}/progress.md"), &wt_a, "home", Some("ship"));
    assert_eq!(
        r11_c, 2,
        "worker scoped to repo dir 'ship' must not write external state: {r11_m}"
    );
    assert!(r11_m.contains("B3_WORKER_ALLOWED_PATHS"), "{r11_m}");

    // R006: Subdirectory invocation matches worktree root identity
    let sub_a = wt_a.join("src");
    let (sub_c, sub_dir, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            sub_a.to_str().unwrap(),
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(sub_c, 0);
    assert_eq!(sub_dir.trim(), dir_a);
    let (sub_hc, sub_hm) = run_hook(&format!("{dir_a}/progress.md"), &sub_a, "home", None);
    assert_eq!(
        sub_hc, 0,
        "hook from subdir must resolve same wt_key: {sub_hm}"
    );

    // R009: `./.b3/...` relative verify receipt works in verify-check
    let (vr_rel_c, _, vr_rel_e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            ".b3/ship/test.verify",
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &[],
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
            "./.b3/ship/test.verify",
            "--expected-cmd",
            "echo ok",
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &[],
        &[],
    );
    assert_eq!(
        vc_rel_c, 0,
        "leading ./ receipt must validate cleanly: {vc_rel_e}"
    );

    // R003 & R007 (prune after worktree remove + cross-WT adoption + live peer block):
    let (nb_c, id_b, _) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            wt_b.to_str().unwrap(),
            "--timestamp",
            "20261130-1902",
            "--slug",
            "beta",
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(nb_c, 0);
    let id_b = id_b.trim().to_string();

    // Live peer wt_a cannot be stolen by wt_b --set-current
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
        &home_envs,
        &[],
    );
    assert_eq!(steal_c, 1);
    assert!(
        steal_e.contains("active in another live worktree"),
        "{steal_e}"
    );

    // Remove wt_a, then adopt id_a from wt_b via --set-current -> hook allows writing id_a/progress.md from wt_b!
    git_in(
        &main_repo,
        &["worktree", "remove", "--force", wt_a.to_str().unwrap()],
    );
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
        &home_envs,
        &[],
    );
    assert_eq!(adopt_c, 0, "{adopt_out}\n{adopt_e}");
    assert_eq!(adopt_out.trim(), dir_a);
    let (ad_hc, ad_hm) = run_hook(&format!("{dir_a}/progress.md"), &wt_b, "home", None);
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
        &home_envs,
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

    // R007: merge-policy-check in home mode rejects external ledger path and accepts state-root ledger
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
        &home_envs,
        &[],
    );
    assert_ne!(mp_bad_c, 0);
    assert!(
        format!("{mp_bad_out}\n{mp_bad_e}").contains("invalid_ledger_path"),
        "{mp_bad_out}\n{mp_bad_e}"
    );

    let home_ledger = format!("{dir_a}/review-ledger.md");
    let (mp_ok_c, mp_ok_out, mp_ok_e) = run_b3_env(
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            wt_b.to_str().unwrap(),
            "--ledger-path",
            &home_ledger,
        ],
        None,
        &home_envs,
        &[],
    );
    assert_ne!(mp_ok_c, 0);
    assert!(
        !format!("{mp_ok_out}\n{mp_ok_e}").contains("invalid_ledger_path"),
        "state-root ledger must pass path validation: {mp_ok_out}\n{mp_ok_e}"
    );
}
