//! Integration tests for relocated canonical runtime state under `~/.b3/state/<repo-key>/`.

mod common;

use common::{
    create_dir_link, git_in, init_fresh_git_repo, run_b3_env_combined as run_b3_env, write_lf,
    TempDirGuard,
};
use std::fs;
use std::path::Path;

fn run_hook_json(
    repo: &Path,
    target_path: &str,
    envs: &[(&str, &str)],
    clear_path: bool,
) -> (i32, String) {
    let payload = format!(
        "{{\"hook_event_name\":\"PreToolUse\",\"tool_name\":\"Edit\",\"tool_input\":{{\"file_path\":\"{}\"}}}}",
        target_path.replace('\\', "\\\\")
    );
    let r = repo.to_string_lossy().into_owned();
    let mut cmd = std::process::Command::new(common::b3_bin());
    cmd.args([
        "hook",
        "run",
        "--host",
        "claude",
        "--event",
        "PreToolUse",
        "--repo-root",
        &r,
    ]);
    cmd.env("B3_HOOK_MODE", "enforce");
    cmd.env_remove("B3_HOOK_ACTIVE");
    if clear_path {
        cmd.env("PATH", "");
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().expect("spawn hook");
    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().expect("wait hook");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), combined)
}

#[test]
fn shared_canonical_state_across_worktrees_subdirs_and_namespaces() {
    let tmp = TempDirGuard::new("state-reloc-wt");
    let main_repo = tmp.path.join("product-repo");
    init_fresh_git_repo(&main_repo);
    write_lf(&main_repo.join("src/lib.rs"), "pub fn v() -> i32 { 1 }\n");
    git_in(&main_repo, &["add", "."]);
    git_in(&main_repo, &["commit", "-qm", "init"]);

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

    let fake_home = tmp.path.join("home");
    fs::create_dir_all(&fake_home).unwrap();
    let h_str = fake_home.to_string_lossy().into_owned();
    let envs = [("HOME", h_str.as_str()), ("USERPROFILE", h_str.as_str())];
    let unset = ["B3_STATE_DIR", "B3_CONFIG_PERSONAL"];

    let (ca, out_a, err_a) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--slug",
            "alpha",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(ca, 0, "{out_a}\n{err_a}");
    let id_a = out_a.trim().to_string();

    let (cb, out_b, err_b) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            wt_b.to_str().unwrap(),
            "--slug",
            "beta",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(cb, 0, "{out_b}\n{err_b}");
    let id_b = out_b.trim().to_string();
    assert_ne!(id_a, id_b);

    let resolve = |repo: &Path, ns: &str| {
        let (c, o, e) = run_b3_env(
            &[
                "guard",
                "resolve-run",
                "--repo-root",
                repo.to_str().unwrap(),
                "--namespace",
                ns,
            ],
            None,
            &envs,
            &unset,
        );
        assert_eq!(c, 0, "{o}\n{e}");
        o.trim().to_string()
    };

    let dir_a = resolve(&wt_a, "ship");
    let dir_b = resolve(&wt_b, "ship");
    let sub_a = wt_a.join("src");
    assert_eq!(resolve(&sub_a, "ship"), dir_a);
    assert!(
        std::path::Path::new(&dir_a).starts_with(fake_home.join(".b3/state")),
        "expected default ~/.b3/state/<repo-key>, got {dir_a}"
    );
    assert!(!wt_a.join(".b3/ship").exists());

    // Shared repo key across linked worktrees
    let repo_key_a = std::path::Path::new(&dir_a)
        .ancestors()
        .nth(3)
        .unwrap()
        .to_path_buf();
    let repo_key_b = std::path::Path::new(&dir_b)
        .ancestors()
        .nth(3)
        .unwrap()
        .to_path_buf();
    assert_eq!(repo_key_a, repo_key_b);

    // Research-ship namespace stays independent
    let (cr, out_r, err_r) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--slug",
            "res",
            "--namespace",
            "research-ship",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(cr, 0, "{out_r}\n{err_r}");
    let dir_r = resolve(&wt_a, "research-ship");
    assert_ne!(dir_a, dir_r);
    assert!(dir_r.contains("/research-ship/runs/"));

    // Evidence & run directory survive worktree removal
    let proof_a = format!("{dir_a}/evidence/t1.verify");
    let (vc, vo, ve) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            wt_a.to_str().unwrap(),
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &proof_a,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(vc, 0, "{vo}\n{ve}");
    git_in(
        &main_repo,
        &["worktree", "remove", "--force", wt_a.to_str().unwrap()],
    );
    assert!(std::path::Path::new(&proof_a).is_file());

    // Adopting an orphaned run from another worktree protects it from prune --keep 0
    write_lf(
        &std::path::Path::new(&dir_a).join("progress.md"),
        "# Progress\n- run_status: PASS\n",
    );
    let (ac, ao, ae) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            main_repo.to_str().unwrap(),
            "--run-id",
            &id_a,
            "--set-current",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(ac, 0, "{ao}\n{ae}");

    // Cannot adopt a run currently owned by another live worktree (`wt_b`)
    let (bc, _, be) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            main_repo.to_str().unwrap(),
            "--run-id",
            &id_b,
            "--set-current",
        ],
        None,
        &envs,
        &unset,
    );
    assert_ne!(bc, 0);
    assert!(be.contains("active in another live worktree"), "{be}");

    let (pc, po, pe) = run_b3_env(
        &[
            "guard",
            "prune",
            "--repo-root",
            main_repo.to_str().unwrap(),
            "--keep",
            "0",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(pc, 0, "{po}\n{pe}");
    assert!(std::path::Path::new(&dir_a).is_dir());
    assert!(std::path::Path::new(&dir_b).is_dir());

    // Bare repository initializes state cleanly too
    let bare = tmp.path.join("bare.git");
    git_in(&tmp.path, &["init", "--bare", "-q", bare.to_str().unwrap()]);
    let (cc, co, ce) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            bare.to_str().unwrap(),
            "--slug",
            "bare-run",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(cc, 0, "{co}\n{ce}");
}

#[test]
fn concurrent_first_init_adoption_prune_and_lock_semantics() {
    let tmp = TempDirGuard::new("state-conc");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("src/a.txt"), "a\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "init"]);

    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let sd_str = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", sd_str.as_str())];

    // 1. Concurrent first-time initialization creates distinct run IDs cleanly under .state.lock
    let r_str = repo.to_string_lossy().into_owned();
    let ids = std::thread::scope(|s| {
        let handles: Vec<_> = (0..4)
            .map(|i| {
                let rs = r_str.as_str();
                s.spawn(move || {
                    let slug = format!("w{i}");
                    let (c, o, e) = run_b3_env(
                        &[
                            "guard",
                            "new-run",
                            "--repo-root",
                            rs,
                            "--timestamp",
                            "20261201-0900",
                            "--slug",
                            "same",
                        ],
                        None,
                        &envs,
                        &[],
                    );
                    assert_eq!(c, 0, "concurrent new-run ({slug}) failed: {o}\n{e}");
                    o.trim().to_string()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    let uniq: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(uniq.len(), 4, "concurrent run IDs must be unique: {ids:?}");

    // 2. Active .state.lock fails closed and is never unlinked
    let (rc, rout, rerr) = run_b3_env(
        &["guard", "resolve-run", "--repo-root", &r_str],
        None,
        &envs,
        &[],
    );
    assert_eq!(rc, 0, "{rout}\n{rerr}");
    let ns_dir = std::path::Path::new(rout.trim())
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let lock_file = ns_dir.join(".state.lock");
    write_lf(&lock_file, "999999-foreign-token\n");
    let (lc, _, le) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            &r_str,
            "--slug",
            "blocked",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(lc, 0);
    assert!(le.contains("state lock held by another process"), "{le}");
    assert!(lock_file.is_file(), "foreign lock must remain intact");
    fs::remove_file(&lock_file).unwrap();

    // 3. Concurrent prune + adopt never leaves a dangling pointer
    let active_id = std::path::Path::new(rout.trim())
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    let run0 = ids
        .iter()
        .find(|id| id.as_str() != active_id)
        .expect("at least one non-active concurrent run");
    let run0_dir = std::path::Path::new(rout.trim())
        .parent()
        .unwrap()
        .join(run0);
    write_lf(
        &run0_dir.join("progress.md"),
        "# Progress\n- run_status: PASS\n",
    );
    let wt2 = tmp.path.join("wt2");
    git_in(
        &repo,
        &["worktree", "add", "-b", "feat/race", wt2.to_str().unwrap()],
    );
    let wt2_s = wt2.to_string_lossy().into_owned();
    std::thread::scope(|s| {
        let t_adopt = s.spawn(|| {
            run_b3_env(
                &[
                    "guard",
                    "resolve-run",
                    "--repo-root",
                    &wt2_s,
                    "--run-id",
                    run0,
                    "--set-current",
                ],
                None,
                &envs,
                &[],
            )
        });
        let t_prune = s.spawn(|| {
            run_b3_env(
                &["guard", "prune", "--repo-root", &r_str, "--keep", "0"],
                None,
                &envs,
                &[],
            )
        });
        let ra = t_adopt.join().unwrap();
        let rp = t_prune.join().unwrap();
        assert_eq!(rp.0, 0, "{}\n{}", rp.1, rp.2);
        if ra.0 == 0 {
            assert!(run0_dir.is_dir());
        } else {
            assert!(ra.2.contains("run not found"), "{}\n{}", ra.1, ra.2);
            let chk = run_b3_env(
                &["guard", "resolve-run", "--repo-root", &wt2_s],
                None,
                &envs,
                &[],
            );
            assert_ne!(chk.0, 0);
        }
    });
}

#[test]
fn security_guards_topology_zero_git_and_write_isolation() {
    let tmp = TempDirGuard::new("state-sec");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("src/lib.rs"), "pub fn f() -> i32 { 1 }\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "init"]);

    let wt_peer = tmp.path.join("wt-peer");
    git_in(
        &repo,
        &[
            "worktree",
            "add",
            "-b",
            "feat/peer",
            wt_peer.to_str().unwrap(),
        ],
    );

    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let sd_str = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", sd_str.as_str())];

    let r_str = repo.to_string_lossy().into_owned();
    let wp_str = wt_peer.to_string_lossy().into_owned();
    let (c1, _, _) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            &r_str,
            "--slug",
            "mainrun",
        ],
        None,
        &envs,
        &[],
    );
    let (c2, _, _) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            &wp_str,
            "--slug",
            "peerrun",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(c1, 0);
    assert_eq!(c2, 0);

    let main_dir = run_b3_env(
        &["guard", "resolve-run", "--repo-root", &r_str],
        None,
        &envs,
        &[],
    )
    .1;
    let main_dir = main_dir.trim();
    let peer_dir = run_b3_env(
        &["guard", "resolve-run", "--repo-root", &wp_str],
        None,
        &envs,
        &[],
    )
    .1;
    let peer_dir = peer_dir.trim();

    // 1. Tier-0 BeforeFileWrite uses 0 Git subprocesses (PATH="") and enforces isolation
    let (hc_ok, hm_ok) = run_hook_json(&repo, &format!("{main_dir}/progress.md"), &envs, true);
    assert_eq!(hc_ok, 0, "own run AgentRunFile must be allowed: {hm_ok}");

    for blocked in [
        format!("{main_dir}/evidence/t1.verify"),
        format!("{main_dir}/review-loop/unit1/ledger.md"),
        format!("{peer_dir}/progress.md"),
        format!(
            "{}/ship/current/0123456789ab",
            std::path::Path::new(main_dir)
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        ),
        format!("{sd_str}/other-repo-0123456789abcdef/ship/runs/20261201-0000-x/progress.md"),
    ] {
        let (hc, hm) = run_hook_json(&repo, &blocked, &envs, true);
        assert_ne!(hc, 0, "hook must block {blocked}: {hm}");
    }

    // 2. Native commands cannot overwrite checkpoints, proof files via --log-path/--cache-path, peer runs, or legacy paths
    for bad_log in [
        format!("{main_dir}/progress.md"),
        format!("{main_dir}/evidence/forged.verify"),
        format!("{peer_dir}/logs/cross.log"),
        ".b3/ship/logs/legacy.log".to_string(),
    ] {
        let (vc, vo, ve) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &r_str,
                "--verify-cmd",
                "echo ok",
                "--receipt-path",
                &format!("{main_dir}/evidence/ok.verify"),
                "--log-path",
                &bad_log,
                "--relevant-paths",
                "src/lib.rs",
            ],
            None,
            &envs,
            &[],
        );
        assert_ne!(
            vc, 0,
            "verify-run must reject log_path={bad_log}: {vo}\n{ve}"
        );
    }

    let (pc, _, pe) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &format!(
                "{}/evidence/hijack.verify",
                peer_dir.replacen("/runs/", "/RUNS/", 1)
            ),
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(pc, 0);
    assert!(
        pe.contains("STATE_OWNERSHIP") || pe.contains("active"),
        "{pe}"
    );

    write_lf(&repo.join("src/lib.rs"), "pub fn f() -> i32 { 2 }\n");
    let (rl_c, rl_o, rl_e) = run_b3_env(
        &[
            "guard",
            "review-ledger",
            "--repo-root",
            &r_str,
            "--action",
            "init",
            "--ledger-path",
            &format!("{main_dir}/review-loop/unit1/ledger.md"),
            "--base-sha",
            "HEAD",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        rl_c, 0,
        "review-loop ledger must resolve as Proof: {rl_o}\n{rl_e}"
    );
    write_lf(&repo.join("src/lib.rs"), "pub fn f() -> i32 { 1 }\n");

    let (cc, _, _) = run_b3_env(
        &[
            "guard",
            "context-cache",
            "--action",
            "record",
            "--repo-root",
            &r_str,
            "--cache-path",
            &format!("{main_dir}/progress.md"),
            "--scope-id",
            "T001",
            "--anchor-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(cc, 0, "context-cache must never overwrite progress.md");

    for bad_dir in ["relative/state", "\\\\server\\share\\state"] {
        let bad_envs = [("B3_STATE_DIR", bad_dir)];
        let (ec, _, ee) = run_b3_env(
            &["guard", "new-run", "--repo-root", &r_str, "--slug", "bad"],
            None,
            &bad_envs,
            &[],
        );
        assert_ne!(ec, 0, "must reject invalid B3_STATE_DIR={bad_dir}: {ee}");
    }

    // Unset HOME/USERPROFILE/B3_STATE_DIR must fail closed instead of creating ./.b3/state in CWD
    let (uhc, _, uhe) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            &r_str,
            "--slug",
            "nohome",
        ],
        Some(&repo),
        &[],
        &["B3_STATE_DIR", "HOME", "USERPROFILE"],
    );
    assert_ne!(uhc, 0, "unset home must fail closed: {uhe}");
    assert!(!repo.join(".b3/state").exists());

    // 3. Symlink/junction state root & unsupported `--separate-git-dir` topology fail closed
    let junc_target = tmp.path.join("decoy");
    fs::create_dir_all(&junc_target).unwrap();
    let junc_state = tmp.path.join("state-link");
    create_dir_link(&junc_state, &junc_target);
    let j_envs = [("B3_STATE_DIR", junc_state.to_str().unwrap())];
    let (jc, _, je) = run_b3_env(
        &["guard", "new-run", "--repo-root", &r_str, "--slug", "j"],
        None,
        &j_envs,
        &[],
    );
    assert_ne!(jc, 0);
    assert!(je.contains("STATE_UNSAFE"), "{je}");

    let sep_wt = tmp.path.join("sep-wt");
    let sep_git = tmp.path.join("sep-git-dir");
    git_in(
        &tmp.path,
        &[
            "init",
            "-q",
            "--separate-git-dir",
            sep_git.to_str().unwrap(),
            sep_wt.to_str().unwrap(),
        ],
    );
    let (sc, _, se) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            sep_wt.to_str().unwrap(),
            "--slug",
            "sep",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(sc, 0);
    assert!(se.contains("STATE_UNSAFE"), "{se}");

    let _ = fs::remove_dir(&junc_state);
}
