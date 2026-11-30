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

    // 7. Legacy fallback: old run in `<main_repo>/.b3/ship/runs/<legacy_id>` still lists & resolves
    let legacy_id = "20261129-0900-legacy";
    write_lf(
        &main_repo.join(format!(".b3/ship/runs/{legacy_id}/progress.md")),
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
    assert!(lfout.contains(legacy_id), "{lfout}");
    let (lrc, lrout, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            main_repo.to_str().unwrap(),
            "--run-id",
            legacy_id,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(lrc, 0, "{lrout}");
    assert_eq!(lrout.trim(), format!(".b3/ship/runs/{legacy_id}"));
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

    // Inject `.tmp.` file and traversal string into `current/` and verify `prune` ignores both
    let current_dir = Path::new(p1.trim())
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("current");
    write_lf(
        &current_dir.join("deadbeef.tmp.1234"),
        &format!("{}\n", id1.trim()),
    );
    write_lf(&current_dir.join("badid"), "../escape\n");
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
            .env_remove("B3_HOOK_ACTIVE")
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
    let (_, _, _) = run_b3_env(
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
    let (_, p_inner, _) = run_b3_env(
        &["guard", "resolve-run", "--repo-root", wt1.to_str().unwrap()],
        None,
        &[
            ("B3_STATE_LOCATION", "home"),
            ("B3_STATE_DIR", inner_state.to_str().unwrap()),
        ],
        &[],
    );
    let inner_progress = format!("{}/progress.md", p_inner.trim());
    let inner_evidence = format!("{}/evidence/T001.verify", p_inner.trim());
    let (hc3, hm3) = run_hook(&inner_progress, &wt1, &inner_state);
    assert_eq!(hc3, 0, "inner progress allow failed: {hm3}");
    let (hc4, hm4) = run_hook(&inner_evidence, &wt1, &inner_state);
    assert_eq!(hc4, 2, "inner evidence block failed: {hm4}");
    assert!(hm4.contains("protected ship evidence path"), "{hm4}");
}
