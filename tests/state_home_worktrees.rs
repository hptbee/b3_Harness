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
        &home_envs,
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
        &home_envs,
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
        &home_envs,
        &[],
    );
    assert_eq!(adopt_c, 0, "{adopt_out}\n{adopt_e}");
    assert_eq!(adopt_out.trim(), dir_a);
    let meta_after = fs::read_to_string(Path::new(&dir_a).join("meta.json")).unwrap();
    assert_eq!(
        meta_before, meta_after,
        "adoption must keep runs/<id>/meta.json immutable"
    );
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
    let home_envs = [
        ("B3_STATE_LOCATION", "home"),
        ("B3_STATE_DIR", nested_s.as_str()),
    ];

    // Sibling repo creates its own state dir inside shared nested base_state_dir
    let (sib_c, sib_id, sib_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            sibling.to_str().unwrap(),
            "--timestamp",
            "20261130-2001",
            "--slug",
            "sib",
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(sib_c, 0, "{sib_id}\n{sib_e}");
    let (sib_rc, sib_dir, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            sibling.to_str().unwrap(),
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(sib_rc, 0);
    let sib_dir = sib_dir.trim().to_string();

    // Parent creates run from nested subdir in home mode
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
        &home_envs,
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
        &home_envs,
        &[],
    );
    assert_eq!(rr_c, 0, "{run_dir_sub}\n{rr_e}");
    let parent_run_dir = run_dir_sub.trim().to_string();
    let (rr_root_c, run_dir_root, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            repo.to_str().unwrap(),
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(rr_root_c, 0);
    assert_eq!(
        parent_run_dir,
        run_dir_root.trim(),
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
        &home_envs,
        &[],
    );
    assert_eq!(vr_ok, 0, "{vr_out}\n{vr_err}");
    assert!(Path::new(&custom_proof).is_file());
    assert!(Path::new(&custom_log).is_file());

    let (vc_ok, vc_out, vc_err) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            subdir.to_str().unwrap(),
            "--receipt-path",
            &custom_proof,
            "--expected-cmd",
            long_cmd,
            "--relevant-paths",
            "src/app.txt",
        ],
        Some(&subdir),
        &home_envs,
        &[],
    );
    assert_eq!(vc_ok, 0, "{vc_out}\n{vc_err}");

    // Non-canonical / non-proof paths and sibling nested state paths must be rejected for Proof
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
            &home_envs,
            &[],
        );
        assert_ne!(bc, 0, "proof path '{bad_proof}' must fail: {bo}\n{be}");
    }

    // Hook BeforeFileWrite enforces nested state.dir containment identically via relative and absolute paths
    let empty_cfg = tmp.path.join("empty-pers.toml");
    write_lf(&empty_cfg, "");
    let check_hook = |target: &str, root: &Path, allowed: Option<&str>| -> (i32, String) {
        let payload = format!(
            "{{\"hook_event_name\":\"preToolUse\",\"tool_name\":\"Write\",\"tool_input\":{{\"file_path\":{}}},\"cwd\":{}}}",
            b3::json::JsonValue::str(target.replace('\\', "/")).to_json_string(),
            b3::json::JsonValue::str(root.to_string_lossy().replace('\\', "/")).to_json_string(),
        );
        let mut envs = vec![
            ("B3_HOOK_MODE", "enforce"),
            ("B3_STATE_LOCATION", "home"),
            ("B3_STATE_DIR", nested_s.as_str()),
            ("B3_CONFIG_PERSONAL", empty_cfg.to_str().unwrap()),
        ];
        if let Some(ap) = allowed {
            envs.push(("B3_WORKER_ALLOWED_PATHS", ap));
        }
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
        ]);
        cmd.current_dir(root);
        cmd.env_remove("B3_HOOK_ACTIVE");
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.code().unwrap_or(-1), combined)
    };

    for blocked in [
        format!("{parent_rel}/evidence/agent-forged.dat"),
        format!("./{parent_rel}/meta.json"),
        format!("{sib_rel}/notes.md"),
        ".b3/ship/runs/20261130-2002-parent/evidence/custom.dat".to_string(),
        ".b3/ship/runs/20261130-2002-parent/meta.json".to_string(),
        ".b3/ship/CURRENT".to_string(),
    ] {
        let (hc, hm) = check_hook(&blocked, &repo, None);
        assert_eq!(hc, 2, "BeforeFileWrite must block {blocked}: {hm}");
    }
    let (h_ok, h_ok_m) = check_hook(&format!("./{parent_rel}/notes.md"), &repo, None);
    assert_eq!(
        h_ok, 0,
        "owned AgentRunFile relative ./ path allowed: {h_ok_m}"
    );

    // Isolated worker can run native verify-run into Parent run's evidence/ WITHOUT acquiring Parent ownership
    let wt_worker = tmp.path.join("wt-worker");
    git_in(
        &repo,
        &[
            "worktree",
            "add",
            "-b",
            "feat/wrk",
            wt_worker.to_str().unwrap(),
        ],
    );
    let parent_before = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            repo.to_str().unwrap(),
        ],
        None,
        &home_envs,
        &[],
    );
    let wrk_before = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_worker.to_str().unwrap(),
        ],
        None,
        &home_envs,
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
        &home_envs,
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
        &home_envs,
        &[],
    );
    assert_ne!(
        wrk_after.0, 0,
        "worker must NOT acquire Parent run ownership"
    );
    let parent_after = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            repo.to_str().unwrap(),
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(parent_after.1.trim(), parent_before.1.trim());
    assert_eq!(
        fs::read_to_string(Path::new(&parent_run_dir).join("progress.md")).ok(),
        None,
        "parent progress.md not created spuriously"
    );

    // Leading ./ vs relative vs absolute in repo mode share identical rules
    let repo_mode = tmp.path.join("repo-mode-proof");
    init_fresh_git_repo(&repo_mode);
    let repo_proof_rel = ".b3/ship/runs/20261130-2003-r/evidence/custom-repo.dat";
    let (rm_vr, rm_out, rm_err) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            repo_mode.to_str().unwrap(),
            "--receipt-path",
            &format!("./{repo_proof_rel}"),
            "--verify-cmd",
            "echo repo-mode",
            "--relevant-paths",
            "src/app.txt",
        ],
        None,
        &[("B3_STATE_LOCATION", "repo")],
        &[],
    );
    assert_eq!(rm_vr, 0, "{rm_out}\n{rm_err}");
    let abs_proof = repo_mode.join(repo_proof_rel);
    let (rm_vc, rm_vc_o, rm_vc_e) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            repo_mode.to_str().unwrap(),
            "--receipt-path",
            abs_proof.to_str().unwrap(),
        ],
        None,
        &[("B3_STATE_LOCATION", "repo")],
        &[],
    );
    assert_eq!(rm_vc, 0, "{rm_vc_o}\n{rm_vc_e}");
    let (rm_bad, _, _) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            repo_mode.to_str().unwrap(),
            "--receipt-path",
            "./.b3/ship/runs/20261130-2003-r/sub/fake.verify",
            "--verify-cmd",
            "echo no",
        ],
        None,
        &[("B3_STATE_LOCATION", "repo")],
        &[],
    );
    assert_ne!(
        rm_bad, 0,
        "repo mode must reject non-evidence sub/fake.verify"
    );
    let _ = parent_id;
}

#[test]
fn n02_n03_n04_adoption_ancestry_readonly_locks_reclaim_and_repo_json() {
    let tmp = TempDirGuard::new("n02-n04-lock-adopt");
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let sd_s = state_dir.to_string_lossy().to_string();
    let home_envs = [
        ("B3_STATE_LOCATION", "home"),
        ("B3_STATE_DIR", sd_s.as_str()),
    ];

    let main_repo = tmp.path.join("proj");
    init_fresh_git_repo(&main_repo);
    git_in(&main_repo, &["checkout", "-qb", "feat/work"]);
    write_lf(&main_repo.join("src/a.txt"), "a\n");
    git_in(&main_repo, &["add", "."]);
    git_in(&main_repo, &["commit", "-qm", "work commit"]);

    let (nr_c, run_id, nr_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            main_repo.to_str().unwrap(),
            "--timestamp",
            "20261130-2101",
            "--slug",
            "mainrun",
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(nr_c, 0, "{run_id}\n{nr_e}");
    let run_id = run_id.trim().to_string();
    let run_dir = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            main_repo.to_str().unwrap(),
        ],
        None,
        &home_envs,
        &[],
    )
    .1
    .trim()
    .to_string();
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
    let (ro_c, ro_out, ro_e) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            wt_unrel.to_str().unwrap(),
            "--run-id",
            &run_id,
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(ro_c, 0, "{ro_out}\n{ro_e}");
    assert_eq!(
        fs::read_dir(&current_dir).unwrap().count(),
        before_ptrs,
        "plain resolve-run must stay strictly read-only"
    );
    assert_eq!(
        fs::read_to_string(Path::new(&run_dir).join("meta.json")).unwrap(),
        meta_orig
    );

    // Rename orphan branch to match `feat/work` temporarily? Can't check out same branch in 2 WTs; test detached orphan vs baseSha!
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
        &home_envs,
        &[],
    );
    assert_ne!(unrel_c, 0);
    assert!(unrel_e.contains("branch mismatch"), "{unrel_e}");

    // Now test same branch name `feat/work` after removing original worktree and resetting branch in a clone, or via detached meta branch:
    // Detach main_repo onto feat/work, create wt_unrel on `feat/work`? Better: detach main_repo (still owns pointer!), check out `feat/work` orphan in clone, OR create orphan commit in another WT with `feat/work` after main_repo resets to `main`!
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
    // Re-point feat/work in wt_same_br_orphan to an orphan commit via checkout --orphan + branch -f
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
        &home_envs,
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
    let run_head = git_in(&main_repo, &["rev-parse", "HEAD"]);
    let run_sha = b3::json::parse_json(&meta_orig)
        .unwrap()
        .get("baseSha")
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();
    git_in(&main_repo, &["checkout", "-q", "main"]);
    let wt_pass_old = tmp.path.join("wt-pass-old");
    git_in(
        &main_repo,
        &[
            "worktree",
            "add",
            "-qb",
            "feat/old",
            wt_pass_old.to_str().unwrap(),
        ],
    );
    let old_id = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            wt_pass_old.to_str().unwrap(),
            "--timestamp",
            "20261130-1800",
            "--slug",
            "oldpass",
        ],
        None,
        &home_envs,
        &[],
    )
    .1
    .trim()
    .to_string();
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
    // Clear main_repo pointer so wt_conc can adopt run_id legally while prune runs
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
                &home_envs,
                &[],
            )
        });
        let t2 = s.spawn(|| {
            run_b3_env(
                &["guard", "prune", "--repo-root", &main_s, "--keep", "0"],
                None,
                &home_envs,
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
                &home_envs,
                &[],
            );
            assert_ne!(
                check_dangling.0, 0,
                "wt_conc must not hold a dangling CURRENT pointer after prune"
            );
        }
    });
    let _ = run_head;

    // 3. N03 Safe lock lifecycle: live PID lock >30s fails closed and is NEVER unlinked; dead PID reclaimed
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
        &home_envs,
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
        &home_envs,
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
    let (rec_c, rec_o, rec_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            main_repo.to_str().unwrap(),
            "--timestamp",
            "20261130-2106",
            "--slug",
            "recovered",
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(
        rec_c, 0,
        "after manual lock removal new-run must succeed: {rec_o}\n{rec_e}"
    );
    assert!(!lock_path.exists());

    // 4. N04 Strict repo.json validation
    let repo_json = state_root.join("repo.json");
    let orig_repo_json = fs::read_to_string(&repo_json).unwrap();
    for bad_rj in [
        "{malformed",
        "{\"repoName\":\"proj\"}\n",
        "{\"repoName\":\"proj\",\"gitCommonDir\":\"/wrong/path/.git\"}\n",
        "{\"repoName\":\"proj\",\"gitCommonDir\":null}\n",
    ] {
        write_lf(&repo_json, bad_rj);
        let (rc_bad, ro_b, re_b) = run_b3_env(
            &[
                "guard",
                "list-runs",
                "--repo-root",
                main_repo.to_str().unwrap(),
            ],
            None,
            &home_envs,
            &[],
        );
        assert_ne!(rc_bad, 0, "bad repo.json must fail: {ro_b}\n{re_b}");
        assert!(re_b.contains("STATE_UNSAFE"), "{bad_rj}: {re_b}");
    }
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
            &home_envs,
            &[],
        );
        assert_ne!(sl_c, 0);
        assert!(sl_e.contains("STATE_UNSAFE"), "{sl_e}");
        let _ = fs::remove_file(&repo_json);
    }
    write_lf(&repo_json, &orig_repo_json);

    // 5. Security regressions (SEC-01 / A1 / F2 / SEC-02 / F3):
    // 5a. STATE_UNSAFE malformed repo.json with nested state.dir must FAIL CLOSED for RunArtifact paths
    let nested_repo = tmp.path.join("nested-unsafe");
    init_fresh_git_repo(&nested_repo);
    let nstate = nested_repo.join(".custom-state");
    fs::create_dir_all(&nstate).unwrap();
    let ns_s = nstate.to_string_lossy().to_string();
    let n_envs = [
        ("B3_STATE_LOCATION", "home"),
        ("B3_STATE_DIR", ns_s.as_str()),
    ];
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "new-run",
                "--repo-root",
                nested_repo.to_str().unwrap(),
                "--timestamp",
                "20261130-2130",
                "--slug",
                "sec"
            ],
            None,
            &n_envs,
            &[],
        )
        .0,
        0
    );
    let n_run_dir = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            nested_repo.to_str().unwrap(),
        ],
        None,
        &n_envs,
        &[],
    )
    .1
    .trim()
    .to_string();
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
            ".b3/ship/runs/20261130-2130-sec/evidence/t1.verify",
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

    // 5b. SEC-01 parity: BeforeFileWrite blocks all canonical repo-mode proof locations
    let run_hook_raw = |target: &str| -> i32 {
        let payload = format!(
            "{{\"hook_event_name\":\"preToolUse\",\"tool_name\":\"Write\",\"tool_input\":{{\"file_path\":{}}},\"cwd\":{}}}",
            b3::json::JsonValue::str(target).to_json_string(),
            b3::json::JsonValue::str(main_repo.to_string_lossy().replace('\\', "/").as_str())
                .to_json_string(),
        );
        let empty_cfg = tmp.path.join("empty-sec01.toml");
        write_lf(&empty_cfg, "");
        let mut child = Command::new(b3_bin())
            .args([
                "hook",
                "run",
                "--host",
                "cursor",
                "--event",
                "preToolUse",
                "--repo-root",
                main_repo.to_str().unwrap(),
                "--mode",
                "enforce",
            ])
            .env("B3_HOOK_MODE", "enforce")
            .env("B3_STATE_LOCATION", "repo")
            .env("B3_CONFIG_PERSONAL", &empty_cfg)
            .env_remove("B3_HOOK_ACTIVE")
            .env_remove("B3_STATE_DIR")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.as_bytes())
            .unwrap();
        child
            .wait_with_output()
            .unwrap()
            .status
            .code()
            .unwrap_or(-1)
    };
    for canonical_proof in [
        ".b3/ship/verify/fake.verify",
        ".b3/ship/ledger.md",
        ".b3/verify.json",
        ".b3/research-ship/runs/r1/evidence.manifest",
    ] {
        assert_eq!(
            run_hook_raw(canonical_proof),
            2,
            "SEC-01: BeforeFileWrite must block canonical proof {canonical_proof}"
        );
    }
    assert_eq!(
        run_hook_raw(".b3/ship/review-loop/demo/state.md"),
        0,
        "standalone review-loop state.md stays agent-writable"
    );

    // 5c. F3: Direct bare-repo --repo-root shares the same home state root as its linked worktrees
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
    git_in(
        &bare_repo,
        &["worktree", "add", "-b", "wt1", bare_wt.to_str().unwrap()],
    );
    let (b_nr, b_id, b_ne) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            bare_repo.to_str().unwrap(),
            "--timestamp",
            "20261130-2135",
            "--slug",
            "baredirect",
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(b_nr, 0, "{b_id}\n{b_ne}");
    let (b_wt_c, b_wt_dir, b_wt_e) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            bare_wt.to_str().unwrap(),
            "--run-id",
            b_id.trim(),
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(
        b_wt_c, 0,
        "linked WT must resolve bare-created run in shared state dir: {b_wt_dir}\n{b_wt_e}"
    );
}

#[test]
fn m02_m03_m04_subdir_hook_canonical_git_identity_and_repo_json_guarantees() {
    let tmp = TempDirGuard::new("m02-m04-regressions");
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let sd_s = state_dir.to_string_lossy().to_string();
    let empty_cfg = tmp.path.join("empty-m02.toml");
    write_lf(&empty_cfg, "");
    let home_envs = [
        ("B3_STATE_LOCATION", "home"),
        ("B3_STATE_DIR", sd_s.as_str()),
        ("B3_CONFIG_PERSONAL", empty_cfg.to_str().unwrap()),
    ];

    // M02: Subdirectory invocations preserve host-relative paths while normalizing against canonical repo root
    let repo = tmp.path.join("m02-repo");
    init_fresh_git_repo(&repo);
    let dot_b3 = repo.join(".b3");
    let ship_sub = dot_b3.join("ship");
    let rship_sub = dot_b3.join("research-ship");
    let pkg_sub = repo.join("packages/app");
    fs::create_dir_all(ship_sub.join("runs/r1/evidence")).unwrap();
    fs::create_dir_all(rship_sub.join("runs/r1")).unwrap();
    fs::create_dir_all(pkg_sub.join("src")).unwrap();

    let run_hook_subdir = |hook_root: &Path,
                           target: &str,
                           allowed: Option<&str>|
     -> (i32, String) {
        let payload = format!(
            "{{\"hook_event_name\":\"preToolUse\",\"tool_name\":\"Write\",\"tool_input\":{{\"file_path\":{}}},\"cwd\":{}}}",
            b3::json::JsonValue::str(target).to_json_string(),
            b3::json::JsonValue::str(hook_root.to_string_lossy().replace('\\', "/").as_str())
                .to_json_string(),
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
        .env("B3_STATE_LOCATION", "repo")
        .env("B3_CONFIG_PERSONAL", &empty_cfg)
        .env_remove("B3_HOOK_ACTIVE")
        .env_remove("B3_STATE_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        if let Some(ap) = allowed {
            cmd.env("B3_WORKER_ALLOWED_PATHS", ap);
        } else {
            cmd.env_remove("B3_WORKER_ALLOWED_PATHS");
        }
        let mut child = cmd.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        let txt = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.code().unwrap_or(-1), txt)
    };

    for (sub_root, target_rel) in [
        (&ship_sub, "verify/forged.verify"),
        (&ship_sub, "CURRENT"),
        (&ship_sub, "runs/r1/evidence/x.dat"),
        (&rship_sub, "runs/r1/evidence.manifest"),
        (&rship_sub, "CURRENT"),
        (&dot_b3, "policy.toml"),
        (&dot_b3, "config.toml"),
    ] {
        let (hc, hm) = run_hook_subdir(sub_root, target_rel, None);
        assert_eq!(
            hc,
            2,
            "M02: subdir hook at {} must block {target_rel}: {hm}",
            sub_root.display()
        );
    }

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
    let (nr_c, run_id, nr_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            repo.to_str().unwrap(),
            "--timestamp",
            "20261130-2201",
            "--slug",
            "m03",
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(nr_c, 0, "{run_id}\n{nr_e}");
    let run_id = run_id.trim().to_string();
    let run_dir = std::path::PathBuf::from(
        run_b3_env(
            &[
                "guard",
                "resolve-run",
                "--repo-root",
                repo.to_str().unwrap(),
            ],
            None,
            &home_envs,
            &[],
        )
        .1
        .trim(),
    );
    let state_root = run_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap();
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
            &home_envs,
            &[],
        );
        assert_ne!(ac, 0, "M03: incomplete meta must reject adoption: {ao}\n{ae}");
    }
    write_lf(&meta_path, &orig_meta);

    // Failed Git identity check (missing git binary in PATH) rejects new-run and resolve-run --set-current
    let no_git_envs = [
        ("B3_STATE_LOCATION", "home"),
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
    let (ub_c, ub_id, ub_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            unborn_repo.to_str().unwrap(),
            "--timestamp",
            "20261130-2203",
            "--slug",
            "unborn",
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(ub_c, 0, "unborn new-run failed: {ub_id}\n{ub_e}");
    let ub_id = ub_id.trim().to_string();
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
        &home_envs,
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
        &home_envs,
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
    let (ng2_c, ng2_id, ng2_e) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            non_git.to_str().unwrap(),
            "--timestamp",
            "20261130-2204",
            "--slug",
            "nongit",
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(ng2_c, 0, "non-git new-run failed: {ng2_id}\n{ng2_e}");
    let (ng2_ad, ng2_ao, ng2_ae) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            non_git.to_str().unwrap(),
            "--run-id",
            ng2_id.trim(),
            "--set-current",
        ],
        None,
        &home_envs,
        &[],
    );
    assert_eq!(ng2_ad, 0, "non-git adoption succeeds: {ng2_ao}\n{ng2_ae}");

    // M04: Deleting repo.json in existing non-empty state_root fails closed everywhere; write error propagates
    let saved_repo_json = fs::read_to_string(state_root.join("repo.json")).unwrap();
    fs::remove_file(state_root.join("repo.json")).unwrap();
    let (miss_lr, miss_lo, miss_le) = run_b3_env(
        &["guard", "list-runs", "--repo-root", repo.to_str().unwrap()],
        None,
        &home_envs,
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
        &home_envs,
        &[],
    );
    assert_ne!(miss_rr, 0);
    assert!(miss_re.contains("STATE_UNSAFE"), "{miss_re}");
    write_lf(&state_root.join("repo.json"), &saved_repo_json);

    // Collision preventing repo.json directory creation propagates failure on new-run
    let blocking_file = tmp.path.join("state-as-file");
    write_lf(&blocking_file, "not a directory\n");
    let blocked_envs = [
        ("B3_STATE_LOCATION", "home"),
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
