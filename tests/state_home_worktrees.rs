//! Integration tests for relocated canonical runtime state under `~/.b3/state/<repo-key>/`.

mod common;

#[path = "reliability/state_backup_recovery.rs"]
mod state_backup_recovery;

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
    let mut full_envs = vec![("B3_HOOK_MODE", "enforce")];
    if clear_path {
        full_envs.push(("PATH", ""));
    }
    full_envs.extend_from_slice(envs);
    let (code, out, err) = common::run_b3_stdin(
        &[
            "hook",
            "run",
            "--host",
            "claude",
            "--event",
            "PreToolUse",
            "--repo-root",
            &r,
        ],
        None,
        &payload,
        &full_envs,
        &["B3_HOOK_ACTIVE"],
    );
    (code, format!("{out}\n{err}"))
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
fn v298_nested_bare_state_and_context_use_verified_identity() {
    let tmp = TempDirGuard::new("v298-bare-state");
    let personal = tmp.path.join("personal.toml");
    let home = tmp.path.join("home");
    fs::create_dir_all(&home).unwrap();
    let home_str = home.to_string_lossy();
    let personal_str = personal.to_string_lossy();
    for kind in ["valid", "placeholder", "plain"] {
        let parent = tmp.path.join(kind);
        fs::create_dir_all(&parent).unwrap();
        if kind == "valid" {
            init_fresh_git_repo(&parent);
        } else if kind == "placeholder" {
            write_lf(&parent.join(".git"), "placeholder\n");
        }
        let bare = parent.join("bare.git");
        git_in(&parent, &["init", "--bare", "-q", bare.to_str().unwrap()]);
        write_lf(&parent.join("AGENTS.md"), "parent control\n");
        write_lf(&bare.join("AGENTS.md"), "bare control\n");
        let common = git_in(
            &bare,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        );
        assert_eq!(
            git_in(&bare, &["rev-parse", "--is-bare-repository"]),
            "true"
        );
        assert_eq!(
            git_in(
                &bare.join("objects"),
                &["rev-parse", "--path-format=absolute", "--git-common-dir"]
            ),
            common,
        );
        let canon = fs::canonicalize(Path::new(&common)).unwrap();
        assert_eq!(canon, fs::canonicalize(&bare).unwrap());
        let mut key_input = canon.to_string_lossy().replace('\\', "/");
        if cfg!(windows) {
            key_input = key_input
                .strip_prefix("//?/")
                .unwrap_or(&key_input)
                .to_ascii_lowercase();
        }
        let expected = format!(
            "bare-{}",
            &b3::fs::sha256_bytes_hex(key_input.as_bytes())[..16]
        );
        let state = tmp.path.join(format!("state-{kind}"));
        let state_str = state.to_string_lossy();
        let env = [
            ("HOME", home_str.as_ref()),
            ("USERPROFILE", home_str.as_ref()),
            ("B3_CONFIG_PERSONAL", personal_str.as_ref()),
            ("B3_STATE_DIR", state_str.as_ref()),
            ("PATH", ""),
        ];
        let bare_str = bare.to_str().unwrap();
        let (rc, id, err) = run_b3_env(
            &["guard", "new-run", "--repo-root", bare_str, "--slug", "f02"],
            None,
            &env,
            &[],
        );
        assert_eq!(rc, 0, "{kind}: {err}");
        let actual = fs::read_dir(&state)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        // Exactly the Git common-dir key; no parent state was created.
        assert_eq!(actual, vec![expected.clone()], "{kind}: {id}");
        let objects = bare.join("objects");
        let (rc, run, err) = run_b3_env(
            &[
                "guard",
                "resolve-run",
                "--repo-root",
                objects.to_str().unwrap(),
            ],
            None,
            &env,
            &[],
        );
        assert_eq!(rc, 0, "{kind}: {err}");
        assert_eq!(
            fs::canonicalize(Path::new(run.trim())).unwrap(),
            fs::canonicalize(state.join(&expected).join("ship/runs").join(id.trim())).unwrap(),
            "{kind}: wrong worktree identity",
        );
        // Both shared zero-Git consumers use the same discovered bare root.
        let (rc, out, err) = run_b3_env(&["config", "show", "--json"], Some(&objects), &env, &[]);
        assert_eq!(rc, 0, "{kind}: {err}");
        let cfg = b3::json::parse_json(&out).unwrap();
        let project = cfg.get("project_path").and_then(|v| v.as_str()).unwrap();
        assert!(
            b3::fs::paths_equal_fs(
                &project.replace('\\', "/"),
                &bare
                    .join(".b3")
                    .join("config.toml")
                    .to_string_lossy()
                    .replace('\\', "/"),
                cfg!(windows)
            ),
            "{kind}: {project}"
        );
        let (rc, out, err) = run_b3_env(
            &[
                "context",
                "resolve",
                "--repo-root",
                bare_str,
                "--paths",
                "HEAD",
                "--format",
                "json",
            ],
            None,
            &env,
            &[],
        );
        assert_eq!(rc, 0, "{kind}: {err}");
        let ctx = b3::json::parse_json(&out).unwrap();
        let root = ctx
            .get("root_instructions")
            .and_then(|v| v.as_array())
            .unwrap();
        let local = ctx
            .get("local_instructions")
            .and_then(|v| v.as_array())
            .unwrap();
        assert_eq!(root.len(), 1, "{kind}: {out}");
        assert_eq!(root[0].as_str(), Some("AGENTS.md"), "{kind}: {out}");
        assert!(local.is_empty(), "{kind}: {out}");
        assert!(out.contains("zero_git"));
        assert!(!parent.join(".b3").exists(), "{kind}: parent mutated");
        if kind == "placeholder" {
            let (rc, _, err) = run_b3_env(
                &[
                    "guard",
                    "new-run",
                    "--repo-root",
                    parent.to_str().unwrap(),
                    "--slug",
                    "invalid",
                ],
                None,
                &env,
                &[],
            );
            assert_ne!(rc, 0, "{err}");
            assert!(err.contains("STATE_UNSAFE"), "{err}");
            let (rc, _, err) = run_b3_env(
                &[
                    "context",
                    "resolve",
                    "--repo-root",
                    parent.to_str().unwrap(),
                    "--paths",
                    "AGENTS.md",
                ],
                None,
                &env,
                &[],
            );
            assert_ne!(rc, 0, "{err}");
            assert!(
                err.contains("invalid, spoofed, or symlinked enclosing .git"),
                "{err}"
            );
            assert_eq!(fs::read_dir(&state).unwrap().count(), 1);
        }
    }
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
            &format!("{peer_dir}/evidence/hijack.verify"),
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(pc, 0);
    assert!(pe.contains("STATE_OWNERSHIP"), "{pe}");

    let mixed_peer_dir = peer_dir.replacen("/runs/", "/RUNS/", 1);
    let (mc, _, me) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &format!("{mixed_peer_dir}/evidence/hijack-case.verify"),
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(mc, 0);
    if cfg!(target_os = "linux") {
        assert!(me.contains("STATE_RUN_MISSING"), "{me}");
        assert!(!std::path::Path::new(&mixed_peer_dir).exists());
    } else {
        assert!(me.contains("STATE_OWNERSHIP"), "{me}");
    }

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

#[test]
fn regression_worker_verify_orphan_resume_and_artifact_types() {
    let tmp = TempDirGuard::new("state-reg4");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("src/lib.rs"), "pub fn f() -> i32 { 1 }\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "init"]);

    let worker_wt = tmp.path.join("worker-wt");
    git_in(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "worker-b",
            worker_wt.to_str().unwrap(),
        ],
    );
    let worker2_wt = tmp.path.join("worker2-wt");
    git_in(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "worker2-b",
            worker2_wt.to_str().unwrap(),
        ],
    );
    let peer_wt = tmp.path.join("peer-wt");
    git_in(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "peer-b",
            peer_wt.to_str().unwrap(),
        ],
    );

    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let sd_str = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", sd_str.as_str())];

    let r_str = repo.to_string_lossy().into_owned();
    let w_str = worker_wt.to_string_lossy().into_owned();
    let w2_str = worker2_wt.to_string_lossy().into_owned();
    let p_str = peer_wt.to_string_lossy().into_owned();

    // Parent owns run1; peer_wt owns peer_run; worker_wt & worker2_wt have NO active run pointer.
    let (c1, parent_id_raw, e1) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            &r_str,
            "--slug",
            "parent",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(c1, 0, "{e1}");
    let parent_id = parent_id_raw.trim().to_string();
    let (c2, _, e2) = run_b3_env(
        &["guard", "new-run", "--repo-root", &p_str, "--slug", "peer"],
        None,
        &envs,
        &[],
    );
    assert_eq!(c2, 0, "{e2}");
    let parent_dir = run_b3_env(
        &["guard", "resolve-run", "--repo-root", &r_str],
        None,
        &envs,
        &[],
    )
    .1
    .trim()
    .to_string();

    // --- P1: Unassigned worker cannot write verification receipts into parent run ---
    let w_rec = format!("{parent_dir}/evidence/T001.verify");
    let w_log = format!("{parent_dir}/logs/T001.log");
    let (un_c, _, un_e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &w_str,
            "--task-id",
            "T001",
            "--verify-cmd",
            "echo worker-ok",
            "--receipt-path",
            &w_rec,
            "--log-path",
            &w_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(un_c, 0, "unassigned worker must be blocked");
    assert!(un_e.contains("STATE_OWNERSHIP"), "{un_e}");

    // Assign T001 -> worker_wt (in_progress), T002 -> worker2_wt (in_progress), T003 -> worker_wt (completed)
    write_lf(
        &std::path::Path::new(&parent_dir).join("progress.md"),
        &format!(
            "# Progress\n- run_id: {parent_id}\n- run_status: running\n\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T001 | in_progress | ISOLATED_WRITES | {w_str} | HEAD | src/lib.rs | | | | pending | impl-1 | 1 | fp1 |\n| T002 | in_progress | ISOLATED_WRITES | {w2_str} | HEAD | src/lib.rs | | | | pending | impl-2 | 1 | fp2 |\n| T003 | completed | ISOLATED_WRITES | {w_str} | HEAD | src/lib.rs | | PASS | PASS | integrated | impl-1 | 1 | fp3 |\n"
        ),
    );

    // Assigned worker writes own task receipt & log; second worker writes its own task receipt
    let (vw_c, vw_o, vw_e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &w_str,
            "--task-id",
            "T001",
            "--verify-cmd",
            "echo worker-ok",
            "--receipt-path",
            &w_rec,
            "--log-path",
            &w_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        vw_c, 0,
        "assigned worker must write T001 receipt: {vw_o}\n{vw_e}"
    );
    assert!(std::path::Path::new(&w_rec).is_file());

    let w2_rec = format!("{parent_dir}/evidence/T002.verify");
    let (vw2_c, vw2_o, vw2_e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &w2_str,
            "--task-id",
            "T002",
            "--verify-cmd",
            "echo worker2-ok",
            "--receipt-path",
            &w2_rec,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        vw2_c, 0,
        "second assigned worker must write T002 receipt: {vw2_o}\n{vw2_e}"
    );

    // Failing verify-run from worker must persist its assigned task log into parent run
    let fail_cmd = if cfg!(windows) {
        "cmd /c exit 1"
    } else {
        "false"
    };
    let w_fail_rec = format!("{parent_dir}/evidence/T001-fail.verify");
    let (fw_c, fw_o, fw_e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &w_str,
            "--task-id",
            "T001",
            "--verify-cmd",
            fail_cmd,
            "--receipt-path",
            &w_fail_rec,
            "--log-path",
            &w_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        fw_c, 1,
        "failing worker verify-run must still exit 1 normally: {fw_o}\n{fw_e}"
    );
    assert!(std::path::Path::new(&w_log).is_file());

    // Cross-worker / parent / completed overwrite attempts from worker_wt must fail closed (STATE_OWNERSHIP)
    for (task_arg, bad_rec, bad_log, why) in [
        (
            "T001",
            format!("{parent_dir}/evidence/T002.verify"),
            format!("{parent_dir}/logs/T001.log"),
            "peer worker receipt filename",
        ),
        (
            "T002",
            format!("{parent_dir}/evidence/T002.verify"),
            format!("{parent_dir}/logs/T002.log"),
            "spoofed peer --task-id",
        ),
        (
            "T001",
            format!("{parent_dir}/evidence/T001-alt.verify"),
            format!("{parent_dir}/logs/T002.log"),
            "peer worker log filename",
        ),
        (
            "T001",
            format!("{parent_dir}/evidence/T0010.verify"),
            format!("{parent_dir}/logs/T001.log"),
            "prefix collision T001 vs T0010",
        ),
        (
            "T001",
            format!("{parent_dir}/evidence/batch.verify"),
            format!("{parent_dir}/logs/T001.log"),
            "parent batch receipt",
        ),
        (
            "T003",
            format!("{parent_dir}/evidence/T003.verify"),
            format!("{parent_dir}/logs/T003.log"),
            "completed task no longer in_progress",
        ),
    ] {
        let (xc, _, xe) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &w_str,
                "--task-id",
                task_arg,
                "--verify-cmd",
                "echo hijack",
                "--receipt-path",
                &bad_rec,
                "--log-path",
                &bad_log,
                "--relevant-paths",
                "src/lib.rs",
            ],
            None,
            &envs,
            &[],
        );
        assert_ne!(xc, 0, "must block {why}");
        assert!(xe.contains("STATE_OWNERSHIP"), "{why}: {xe}");
    }

    // Research Ship `## Units` assignment scoping works symmetrically
    let (rc_new, rs_id_raw, rc_err) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            &r_str,
            "--slug",
            "rship",
            "--namespace",
            "research-ship",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(rc_new, 0, "{rc_err}");
    let rs_dir = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &r_str,
            "--namespace",
            "research-ship",
        ],
        None,
        &envs,
        &[],
    )
    .1
    .trim()
    .to_string();
    write_lf(
        &std::path::Path::new(&rs_dir).join("progress.md"),
        &format!(
            "# Research Ship Progress\n- run_id: {}\n- run_status: running\n\n## Units\n| id | status | exec_mode | worker_root | base_sha | scope | integration | readiness | evidence_manifest | subagent_id | notes |\n|---|---|---|---|---|---|---|---|---|---|---|\n| U001 | in_progress | ISOLATED_WRITES | {w_str} | HEAD | src/lib.rs | pending | ready | evidence/sources.manifest | s1 | |\n| U002 | in_progress | ISOLATED_WRITES | {w2_str} | HEAD | src/lib.rs | pending | ready | evidence/sources.manifest | s2 | |\n",
            rs_id_raw.trim()
        ),
    );
    let (ru1_c, ru1_o, ru1_e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &w_str,
            "--task-id",
            "U001",
            "--verify-cmd",
            "echo u1",
            "--receipt-path",
            &format!("{rs_dir}/evidence/U001.verify"),
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(ru1_c, 0, "{ru1_o}\n{ru1_e}");
    let (ru2_c, _, ru2_e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &w_str,
            "--task-id",
            "U001",
            "--verify-cmd",
            "echo u2",
            "--receipt-path",
            &format!("{rs_dir}/evidence/U002.verify"),
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(ru2_c, 0);
    assert!(ru2_e.contains("STATE_OWNERSHIP"), "{ru2_e}");

    let (vc_c, vc_o, vc_e) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            &w_str,
            "--receipt-path",
            &w_rec,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(vc_c, 0, "{vc_o}\n{vc_e}");

    // Worker still cannot write parent checkpoint files via BeforeFileWrite
    let (hk_c, hk_m) = run_hook_json(
        &worker_wt,
        &format!("{parent_dir}/progress.md"),
        &envs,
        true,
    );
    assert_ne!(
        hk_c, 0,
        "worker hook must still block parent progress.md: {hk_m}"
    );

    // Worker still cannot overwrite parent ledger, evidence manifest, or context cache
    write_lf(&worker_wt.join("src/lib.rs"), "pub fn f() -> i32 { 2 }\n");
    let (wl_c, _, wl_e) = run_b3_env(
        &[
            "guard",
            "review-ledger",
            "--repo-root",
            &w_str,
            "--action",
            "init",
            "--ledger-path",
            &format!("{parent_dir}/evidence/review-ledger.md"),
            "--base-sha",
            "HEAD",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(wl_c, 0);
    assert!(wl_e.contains("STATE_OWNERSHIP"), "{wl_e}");

    let (we_c, _, we_e) = run_b3_env(
        &[
            "guard",
            "evidence-check",
            "--repo-root",
            &w_str,
            "--manifest-path",
            &format!("{parent_dir}/evidence/sources.manifest"),
            "--source-paths",
            "src/lib.rs",
            "--write-manifest",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(we_c, 0);
    assert!(we_e.contains("STATE_OWNERSHIP"), "{we_e}");

    let (wc_c, _, wc_e) = run_b3_env(
        &[
            "guard",
            "context-cache",
            "--action",
            "record",
            "--repo-root",
            &w_str,
            "--cache-path",
            &format!("{parent_dir}/ctx/w.ctx"),
            "--scope-id",
            "T001",
            "--anchor-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(wc_c, 0);
    assert!(wc_e.contains("STATE_OWNERSHIP"), "{wc_e}");

    // Peer worktree WITH its own active run still cannot write verify artifacts into parent run
    let (pv_c, _, pv_e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &p_str,
            "--verify-cmd",
            "echo peer",
            "--receipt-path",
            &format!("{parent_dir}/evidence/peer-hijack.verify"),
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(pv_c, 0);
    assert!(pv_e.contains("STATE_OWNERSHIP"), "{pv_e}");

    // S1: Corrupt current/<own_key> pointer fails closed even on VerifyArtifact (verify-run)
    let cur_dir = std::path::Path::new(&parent_dir)
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("current");
    let peer_ptr = fs::read_dir(&cur_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            fs::read_to_string(p)
                .map(|s| !s.starts_with(&parent_id))
                .unwrap_or(false)
        })
        .expect("peer pointer file");
    let orig_ptr = fs::read_to_string(&peer_ptr).unwrap();
    write_lf(&peer_ptr, "../evil\n");
    let (cp_c, _, cp_e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &p_str,
            "--verify-cmd",
            "echo peer",
            "--receipt-path",
            &format!("{parent_dir}/evidence/corrupt-ptr.verify"),
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    write_lf(&peer_ptr, &orig_ptr);
    assert_ne!(cp_c, 0);
    assert!(cp_e.contains("corrupt or unreadable"), "{cp_e}");
}

struct ParentStateFixture {
    _tmp: TempDirGuard,
    repo: std::path::PathBuf,
    r_str: String,
    w_str: String,
    state_dir_str: String,
    parent_id: String,
    parent_dir: String,
    state_ns_runs: String,
}

fn setup_parent_state_fixture(tag: &str, with_worker: bool) -> ParentStateFixture {
    let tmp = TempDirGuard::new(tag);
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("src/lib.rs"), "pub fn f() -> i32 { 1 }\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "init"]);

    let worker_wt = tmp.path.join("worker-wt");
    if with_worker {
        git_in(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "worker-b",
                worker_wt.to_str().unwrap(),
            ],
        );
    }

    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let state_dir_str = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", state_dir_str.as_str())];
    let r_str = repo.to_string_lossy().into_owned();
    let w_str = worker_wt.to_string_lossy().into_owned();

    let (c1, parent_id_raw, e1) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            &r_str,
            "--slug",
            "parent",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(c1, 0, "{e1}");
    let parent_id = parent_id_raw.trim().to_string();
    let parent_dir = run_b3_env(
        &["guard", "resolve-run", "--repo-root", &r_str],
        None,
        &envs,
        &[],
    )
    .1
    .trim()
    .to_string();
    let state_ns_runs = Path::new(&parent_dir)
        .parent()
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");

    ParentStateFixture {
        _tmp: tmp,
        repo,
        r_str,
        w_str,
        state_dir_str,
        parent_id,
        parent_dir,
        state_ns_runs,
    }
}

#[test]
fn pr101sol_assigned_worker_must_not_publish_unknown_owner() {
    let fx = setup_parent_state_fixture("pr101sol-owner", true);
    let dir = &fx.parent_dir;
    let worker = &fx.w_str;
    let id = &fx.parent_id;
    write_lf(
        &Path::new(dir).join("progress.md"),
        &format!(
            "# Progress\n- run_id: {id}\n- run_status: running\n\n## Tasks\n\
             | id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n\
             |---|---|---|---|---|---|---|---|---|---|---|---|---|\n\
             | T001 | in_progress | ISOLATED_WRITES | {worker} | HEAD | src/lib.rs | | | | pending | impl-1 | 1 | fp1 |\n"
        ),
    );
    let receipt = format!("{dir}/evidence/T001.verify");
    let log = format!("{dir}/logs/T001.log");
    let verify = |explicit: bool| {
        let mut args = vec![
            "guard",
            "verify-run",
            "--repo-root",
            worker.as_str(),
            "--verify-cmd",
            "echo worker-ok",
            "--receipt-path",
            &receipt,
            "--log-path",
            &log,
            "--relevant-paths",
            "src/lib.rs",
        ];
        if explicit {
            args.extend(["--task-id", "T001"]);
        }
        run_b3_env(
            &args,
            None,
            &[("B3_STATE_DIR", fx.state_dir_str.as_str())],
            &[],
        )
    };
    let owned = || {
        fs::read_to_string(&receipt)
            .unwrap()
            .lines()
            .any(|s| s.trim() == "task_id=T001")
    };
    let (first, out, err) = verify(false);
    if first == 0 {
        assert!(owned() && Path::new(&log).is_file(), "{out}\n{err}");
    } else {
        assert!(
            !Path::new(&receipt).exists() && !Path::new(&log).exists(),
            "{out}\n{err}"
        );
    }
    let (retry, out, err) = verify(true);
    assert_eq!(retry, 0, "{out}\n{err}");
    assert!(owned());
}

#[test]
fn regression_orphan_runs_fail_closed() {
    let fx = setup_parent_state_fixture("state-orphan", true);
    let r_str = fx.r_str;
    let w_str = fx.w_str;
    let state_ns_runs = fx.state_ns_runs;
    let envs = [("B3_STATE_DIR", fx.state_dir_str.as_str())];

    // --- P2 (Orphan runs): native writers fail closed with STATE_RUN_MISSING if run dir doesn't exist ---
    let orphan_id = "20261201-9999-orphan";
    let orphan_dir = format!("{state_ns_runs}/{orphan_id}");
    for (args, label) in [
        (
            vec![
                "guard",
                "verify-run",
                "--repo-root",
                &w_str,
                "--verify-cmd",
                "echo o",
                "--receipt-path",
                &format!("{orphan_dir}/evidence/o.verify"),
                "--relevant-paths",
                "src/lib.rs",
            ],
            "verify-run",
        ),
        (
            vec![
                "guard",
                "review-ledger",
                "--repo-root",
                &r_str,
                "--action",
                "init",
                "--ledger-path",
                &format!("{orphan_dir}/evidence/review-ledger.md"),
                "--base-sha",
                "HEAD",
            ],
            "review-ledger",
        ),
        (
            vec![
                "guard",
                "evidence-check",
                "--repo-root",
                &r_str,
                "--manifest-path",
                &format!("{orphan_dir}/evidence/sources.manifest"),
                "--source-paths",
                "src/lib.rs",
                "--write-manifest",
            ],
            "evidence-check",
        ),
        (
            vec![
                "guard",
                "context-cache",
                "--action",
                "record",
                "--repo-root",
                &r_str,
                "--cache-path",
                &format!("{orphan_dir}/ctx/o.ctx"),
                "--scope-id",
                "T001",
                "--anchor-paths",
                "src/lib.rs",
            ],
            "context-cache",
        ),
    ] {
        let (oc, oo, oe) = run_b3_env(&args, None, &envs, &[]);
        assert_ne!(oc, 0, "{label} must reject orphan run: {oo}\n{oe}");
        assert!(
            oe.contains("STATE_RUN_MISSING"),
            "{label} expected STATE_RUN_MISSING: {oe}"
        );
    }
    assert!(
        !std::path::Path::new(&orphan_dir).exists(),
        "orphan run dir must never be created"
    );
}

#[test]
fn regression_resume_read_only_vs_set_current() {
    let fx = setup_parent_state_fixture("state-resume-order", true);
    let repo = fx.repo;
    let r_str = fx.r_str;
    let w_str = fx.w_str;
    let parent_id = fx.parent_id;
    let parent_dir = fx.parent_dir;
    let envs = [("B3_STATE_DIR", fx.state_dir_str.as_str())];

    // --- P2 (Resume ordering): read-only resolve-run leaves current/<wt-key> untouched; only --set-current mutates ---
    let (co, other_id_raw, ce) = run_b3_env(
        &["guard", "new-run", "--repo-root", &w_str, "--slug", "other"],
        None,
        &envs,
        &[],
    );
    assert_eq!(co, 0, "{ce}");
    let other_id = other_id_raw.trim().to_string();
    // Free `other_id` from `worker_wt` by removing worker_wt or creating third run; remove worker_wt for stale reclaim check.
    git_in(&repo, &["worktree", "remove", "--force", &w_str]);

    let (ro_c, ro_o, ro_e) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &r_str,
            "--run-id",
            &other_id,
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(ro_c, 0, "{ro_e}");
    let other_dir = ro_o.trim().to_string();
    let still_active = run_b3_env(
        &["guard", "resolve-run", "--repo-root", &r_str],
        None,
        &envs,
        &[],
    )
    .1;
    assert_eq!(
        still_active.trim(),
        parent_dir,
        "read-only resolve-run must not mutate current pointer"
    );

    let (sc_c, sc_o, sc_e) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &r_str,
            "--run-id",
            &other_id,
            "--set-current",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(sc_c, 0, "{sc_o}\n{sc_e}");
    let switched_active = run_b3_env(
        &["guard", "resolve-run", "--repo-root", &r_str],
        None,
        &envs,
        &[],
    )
    .1;
    assert_eq!(switched_active.trim(), other_dir);
    // Switch back to parent_id so subsequent artifact-type tests target parent_dir
    assert_eq!(
        run_b3_env(
            &[
                "guard",
                "resolve-run",
                "--repo-root",
                &r_str,
                "--run-id",
                &parent_id,
                "--set-current"
            ],
            None,
            &envs,
            &[]
        )
        .0,
        0
    );

    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for resume_doc in [
        "workflows/references/ship-resume.md",
        "workflows/references/research-ship-resume.md",
    ] {
        let doc_txt = fs::read_to_string(repo_root.join(resume_doc)).unwrap();
        let ro_idx = doc_txt
            .find("read-only")
            .unwrap_or_else(|| panic!("{resume_doc} missing read-only step"));
        let verify_idx = doc_txt
            .find("git merge-base --is-ancestor")
            .unwrap_or_else(|| panic!("{resume_doc} missing ancestry verification"));
        let adopt_idx = doc_txt
            .find("--set-current`")
            .unwrap_or_else(|| panic!("{resume_doc} missing adoption --set-current step"));
        assert!(
            ro_idx < verify_idx && verify_idx < adopt_idx,
            "{resume_doc} must order read-only -> verify -> --set-current"
        );
    }
}

#[test]
fn regression_artifact_type_protection() {
    let fx = setup_parent_state_fixture("state-artifact-types", false);
    let repo = fx.repo;
    let r_str = fx.r_str;
    let parent_dir = fx.parent_dir;
    let envs = [("B3_STATE_DIR", fx.state_dir_str.as_str())];

    // --- P2 (Artifact type protection): writers accept ONLY their intended artifact types ---
    write_lf(&repo.join("src/lib.rs"), "pub fn f() -> i32 { 3 }\n");
    for bad_receipt in [
        format!("{parent_dir}/evidence/wrong.md"),
        format!("{parent_dir}/evidence/wrong.manifest"),
        format!("{parent_dir}/approach/T001.verify"),
    ] {
        let (rc, _, _) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &r_str,
                "--verify-cmd",
                "echo ok",
                "--receipt-path",
                &bad_receipt,
                "--relevant-paths",
                "src/lib.rs",
            ],
            None,
            &envs,
            &[],
        );
        assert_ne!(rc, 0, "verify-run must reject bad receipt {bad_receipt}");
    }
    for bad_log in [
        format!("{parent_dir}/research-plan.md"),
        format!("{parent_dir}/approach/T001.md"),
        format!("{parent_dir}/evidence/ok.verify"),
    ] {
        let (rc, _, _) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &r_str,
                "--verify-cmd",
                "echo ok",
                "--receipt-path",
                &format!("{parent_dir}/evidence/type-check.verify"),
                "--log-path",
                &bad_log,
                "--relevant-paths",
                "src/lib.rs",
            ],
            None,
            &envs,
            &[],
        );
        assert_ne!(rc, 0, "verify-run must reject bad log {bad_log}");
    }
    for bad_ledger in [
        format!("{parent_dir}/evidence/bad.verify"),
        format!("{parent_dir}/evidence/bad.manifest"),
        format!("{parent_dir}/approach/T001.md"),
    ] {
        let (rc, _, _) = run_b3_env(
            &[
                "guard",
                "review-ledger",
                "--repo-root",
                &r_str,
                "--action",
                "init",
                "--ledger-path",
                &bad_ledger,
                "--base-sha",
                "HEAD",
            ],
            None,
            &envs,
            &[],
        );
        assert_ne!(rc, 0, "review-ledger must reject {bad_ledger}");
    }
    for bad_manifest in [
        format!("{parent_dir}/evidence/bad.verify"),
        format!("{parent_dir}/evidence/bad.md"),
        format!("{parent_dir}/logs/sources.manifest"),
    ] {
        let (rc, _, _) = run_b3_env(
            &[
                "guard",
                "evidence-check",
                "--repo-root",
                &r_str,
                "--manifest-path",
                &bad_manifest,
                "--source-paths",
                "src/lib.rs",
                "--write-manifest",
            ],
            None,
            &envs,
            &[],
        );
        assert_ne!(rc, 0, "evidence-check must reject {bad_manifest}");
    }
    for bad_cache in [
        format!("{parent_dir}/research-plan.md"),
        format!("{parent_dir}/approach/T001.md"),
        format!("{parent_dir}/evidence/bad.verify"),
        format!("{parent_dir}/logs/run.log"),
        format!("{parent_dir}/evidence/sources.manifest"),
    ] {
        let (rc, _, _) = run_b3_env(
            &[
                "guard",
                "context-cache",
                "--action",
                "record",
                "--repo-root",
                &r_str,
                "--cache-path",
                &bad_cache,
                "--scope-id",
                "T001",
                "--anchor-paths",
                "src/lib.rs",
            ],
            None,
            &envs,
            &[],
        );
        assert_ne!(rc, 0, "context-cache must reject {bad_cache}");
    }

    // context-cache allows .ctx and can read a run-local .md via --summary-ref
    let sum_md = std::path::Path::new(&parent_dir).join("summary.md");
    write_lf(&sum_md, "# Summary\n");
    let (ok_c, ok_o, ok_e) = run_b3_env(
        &[
            "guard",
            "context-cache",
            "--action",
            "record",
            "--repo-root",
            &r_str,
            "--cache-path",
            &format!("{parent_dir}/ctx/unit1.ctx"),
            "--scope-id",
            "T001",
            "--anchor-paths",
            "src/lib.rs",
            "--summary-ref",
            &sum_md.to_string_lossy().replace('\\', "/"),
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(ok_c, 0, "{ok_o}\n{ok_e}");
}

#[test]
fn ephemeral_sandbox_resume_and_identity_mismatch_fail_closed() {
    use b3::json::{parse_json, JsonValue};

    let tmp = TempDirGuard::new("state-sandbox-resume");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join(".gitignore"), ".b3/\n");
    write_lf(&repo.join("src/lib.rs"), "pub fn v() -> i32 { 1 }\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "init"]);

    let other_repo = tmp.path.join("other-repo");
    init_fresh_git_repo(&other_repo);
    write_lf(&other_repo.join("src/lib.rs"), "pub fn v() -> i32 { 2 }\n");
    git_in(&other_repo, &["add", "."]);
    git_in(&other_repo, &["commit", "-qm", "other init"]);

    let other_b3 = tmp.path.join("other-b3");
    fs::create_dir_all(other_b3.join("skills")).unwrap();
    fs::create_dir_all(other_b3.join("commands")).unwrap();
    write_lf(&other_b3.join("AGENTS.md"), "# Other B3\n");

    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let sd_str = state_dir.to_string_lossy().into_owned();
    let b3_home = common::repo_root().to_string_lossy().into_owned();
    let b3_home_fwd = b3_home.replace('\\', "/");

    let envs = [
        ("B3_STATE_DIR", sd_str.as_str()),
        ("B3_HOME", b3_home.as_str()),
    ];
    let unset = [
        "HOME",
        "USERPROFILE",
        "B3_CONFIG_PERSONAL",
        "B3_CONTEXT_MODE",
    ];

    let r_str = repo.to_string_lossy().into_owned();
    let r_fwd = r_str.replace('\\', "/");
    let (nc, nout, nerr) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            &r_str,
            "--slug",
            "sandbox",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(nc, 0, "new-run failed: {nout}\n{nerr}");
    let run_id = nout.trim().to_string();

    let (rc, rout, rerr) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &r_str,
            "--run-id",
            &run_id,
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(rc, 0, "resolve-run failed: {rout}\n{rerr}");
    let run_dir = std::path::PathBuf::from(rout.trim());

    let plan_md = "# Sandbox Resume Plan\n- plan_id: sandbox-plan\n- version: 1\n\n## Original requirements\n- REQ1: Resume interrupted sandbox run\n\n## Invariants\n- INV1: Reject stale identity\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/t1.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: task 1\n- verification: echo ok_t1\n\n### T002\n- depends_on: [T001@integrated]\n- scope: src/t2.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: task 2\n- verification: echo ok_t2\n";
    let plan_path = run_dir.join("master-plan.md");
    write_lf(&plan_path, plan_md);
    let plan_s = plan_path.to_string_lossy().into_owned();

    let fp_for = |tid: &str| -> String {
        let (fc, fo, fe) = run_b3_env(
            &[
                "guard",
                "plan-check",
                "--repo-root",
                &r_str,
                "--plan-path",
                &plan_s,
            ],
            None,
            &envs,
            &unset,
        );
        assert_eq!(fc, 0, "plan-check {tid} failed: {fo}\n{fe}");
        let prefix = format!("task|{tid}|fp=");
        fo.lines()
            .find_map(|ln| {
                ln.strip_prefix(&prefix)
                    .and_then(|rest| rest.split('|').next())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| panic!("missing fp for {tid} in:\n{fo}"))
    };
    let fp1 = fp_for("T001");
    let fp2 = fp_for("T002");

    let base_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    write_lf(&repo.join("src/t1.rs"), "pub fn t1() {}\n");
    git_in(&repo, &["add", "src/t1.rs"]);
    git_in(&repo, &["commit", "-qm", "T001"]);
    let c1 = git_in(&repo, &["rev-parse", "HEAD"]);

    let rcpt1 = format!(
        "{}/evidence/T001.verify",
        run_dir.to_string_lossy().replace('\\', "/")
    );
    let (vc, vo, ve) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T001",
            "--verify-cmd",
            "echo ok_t1",
            "--receipt-path",
            &rcpt1,
            "--relevant-paths",
            "src/t1.rs",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(vc, 0, "verify-run failed: {vo}\n{ve}");

    let common_dir = |wt: &Path| -> String {
        let raw = git_in(wt, &["rev-parse", "--git-common-dir"]);
        let p = Path::new(raw.trim());
        let abs = if p.is_absolute() {
            p.to_path_buf()
        } else {
            wt.join(p)
        };
        let canon = fs::canonicalize(&abs).unwrap_or(abs);
        let s = canon.to_string_lossy();
        s.strip_prefix(r"\\?\").unwrap_or(&s).replace('\\', "/")
    };
    let own_common = common_dir(&repo);
    let other_common = common_dir(&other_repo);
    let branch = git_in(&repo, &["symbolic-ref", "--short", "-q", "HEAD"]);

    let build_progress = |pr: &str, cd: &str, bh: &str| -> String {
        format!(
            "# Progress\n- run_id: {run_id}\n- mode: standard\n- b3_home: {bh}\n- product_root: {pr}\n- repo_common_dir: {cd}\n- branch: {branch}\n- plan_id: sandbox-plan\n- plan_version: 1\n- run_base_sha: {base_sha}\n- run_status: running\n\n## Tasks\n| id | status | phase | mode | worker_root | task_base | scope | commit_shas | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T001 | completed | execution | SHARED_DISJOINT_WRITES | {r_fwd} | {base_sha} | src/t1.rs | {c1} | {rcpt1} | PASS | integrated | {fp1} | none | a1 | 1 | {fp1} |\n| T002 | pending | execution | SHARED_DISJOINT_WRITES | {r_fwd} | {c1} | src/t2.rs | none | none | pending | pending | {fp2} | none | none | none | none |\n"
        )
    };

    // 1. Validated resume in the same ephemeral B3_STATE_DIR sandbox succeeds
    write_lf(
        &run_dir.join("progress.md"),
        &build_progress(&r_fwd, &own_common, &b3_home_fwd),
    );
    let (ok_c, ok_out, ok_err) = run_b3_env(
        &[
            "guard",
            "run-check",
            "--repo-root",
            &r_str,
            "--namespace",
            "ship",
            "--resume-packet",
            "--format",
            "json",
        ],
        None,
        &envs,
        &unset,
    );
    assert_eq!(ok_c, 0, "valid sandbox resume failed: {ok_out}\n{ok_err}");
    let j_ok = parse_json(&ok_out).unwrap();
    assert_eq!(
        j_ok.get("status").and_then(JsonValue::as_str),
        Some("RESUME_OK")
    );
    assert_eq!(
        j_ok.get("can_adopt").and_then(JsonValue::as_bool),
        Some(true)
    );
    let eligible: Vec<&str> = j_ok
        .get("eligible")
        .and_then(JsonValue::as_array)
        .unwrap()
        .iter()
        .filter_map(JsonValue::as_str)
        .collect();
    assert_eq!(eligible, vec!["T002"]);

    // 2. Mismatched product_root, repo_common_dir, or b3_home must fail closed (exit 2, RESUME_BLOCKED)
    let other_r_fwd = other_repo.to_string_lossy().replace('\\', "/");
    let other_b3_fwd = other_b3.to_string_lossy().replace('\\', "/");
    for (label, pr, cd, bh, expected_blocker) in [
        (
            "product_root",
            other_r_fwd.as_str(),
            own_common.as_str(),
            b3_home_fwd.as_str(),
            "product_root_mismatch",
        ),
        (
            "repo_common_dir",
            r_fwd.as_str(),
            other_common.as_str(),
            b3_home_fwd.as_str(),
            "common_dir_mismatch(",
        ),
        (
            "b3_home",
            r_fwd.as_str(),
            own_common.as_str(),
            other_b3_fwd.as_str(),
            "b3_home_mismatch",
        ),
    ] {
        write_lf(&run_dir.join("progress.md"), &build_progress(pr, cd, bh));
        let (mc, mout, merr) = run_b3_env(
            &[
                "guard",
                "run-check",
                "--repo-root",
                &r_str,
                "--namespace",
                "ship",
                "--resume-packet",
                "--format",
                "json",
            ],
            None,
            &envs,
            &unset,
        );
        assert_eq!(mc, 2, "{label} mismatch must fail closed: {mout}\n{merr}");
        let j_m = parse_json(&mout).unwrap();
        assert_eq!(
            j_m.get("status").and_then(JsonValue::as_str),
            Some("RESUME_BLOCKED"),
            "{label}: {mout}"
        );
        assert_eq!(
            j_m.get("can_adopt").and_then(JsonValue::as_bool),
            Some(false),
            "{label}: {mout}"
        );
        assert_eq!(
            j_m.get("next_action").and_then(JsonValue::as_str),
            Some("resolve_blockers"),
            "{label}: {mout}"
        );
        let id_blockers = j_m
            .get("blockers")
            .and_then(|b| b.get("identity_blockers"))
            .and_then(JsonValue::as_array)
            .expect("identity_blockers array");
        assert!(
            id_blockers
                .iter()
                .filter_map(JsonValue::as_str)
                .any(|s| s.starts_with(expected_blocker)),
            "{label} missing expected blocker '{expected_blocker}': {id_blockers:?}"
        );
    }

    assert!(!repo.join(".b3/state").exists());
    assert!(!repo.join(".b3/config.toml").exists());
}

#[test]
fn r03_prefix_suffix_task_ids_block_cross_worker_fresh_and_reuse_replacement() {
    let tmp = TempDirGuard::new("r03-prefix-suffix");
    let repo = tmp.path.join("repo");
    let wt1 = tmp.path.join("wt1");
    let state = tmp.path.join("state");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::create_dir_all(&state).unwrap();
    git_in(&repo, &["init", "-b", "main"]);
    git_in(&repo, &["config", "user.email", "b3@example.com"]);
    git_in(&repo, &["config", "user.name", "b3"]);
    fs::write(repo.join("src/lib.rs"), "pub fn r03() -> i32 { 1 }\n").unwrap();
    git_in(&repo, &["add", "src/lib.rs"]);
    git_in(&repo, &["commit", "-m", "init"]);
    git_in(
        &repo,
        &["worktree", "add", "-b", "feat-t1", wt1.to_str().unwrap()],
    );
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    let r_str = repo.to_string_lossy().replace('\\', "/");
    let w1_str = wt1.to_string_lossy().replace('\\', "/");
    let s_str = state.to_string_lossy().replace('\\', "/");
    let envs = [("B3_STATE_DIR", s_str.as_str())];

    let (nc, rid_raw, ne) = run_b3_env(
        &["guard", "new-run", "--repo-root", &r_str, "--slug", "r03"],
        None,
        &envs,
        &[],
    );
    assert_eq!(nc, 0, "{ne}");
    let run_id = rid_raw.trim().to_string();
    let run_dir = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &r_str,
            "--run-id",
            &run_id,
            "--set-current",
        ],
        None,
        &envs,
        &[],
    )
    .1
    .trim()
    .to_string();

    let ev_dir = std::path::PathBuf::from(&run_dir).join("evidence");
    let log_dir = std::path::PathBuf::from(&run_dir).join("logs");
    fs::create_dir_all(&ev_dir).unwrap();
    fs::create_dir_all(&log_dir).unwrap();

    // Seed parent progress with concurrently assigned T1 (wt1) and peer suffix IDs (repo).
    let prog = format!(
        "# Progress\n- run_id: {run_id}\n- mode: standard\n- product_root: {r_str}\n- run_base_sha: {base}\n- run_status: running\n\n## Tasks\n| id | status | phase | mode | worker_root | task_base | scope | commit_shas | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T1 | in_progress | execution | ISOLATED_WRITES | {w1_str} | {base} | src/lib.rs | none | pending | pending | pending | fp1 | none | w1 | 1 | fp1 |\n| T1-a | in_progress | execution | ISOLATED_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp2 | none | w2 | 1 | fp2 |\n| T1_b | in_progress | execution | ISOLATED_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp3 | none | w3 | 1 | fp3 |\n| T1.c | in_progress | execution | ISOLATED_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp4 | none | w4 | 1 | fp4 |\n"
    );
    fs::write(std::path::PathBuf::from(&run_dir).join("progress.md"), prog).unwrap();

    // Seed valid receipts + logs for every peer task.
    // On case-insensitive filesystems (Windows), `t1.verify` and `T1.verify` cannot coexist,
    // so seed `t1` separately below as a case-variant check.
    let mut peer_snaps = Vec::new();
    for peer in ["T1-a", "T1_b", "T1.c"] {
        let rec = format!("{run_dir}/evidence/{peer}.verify");
        let log = format!("{run_dir}/logs/{peer}.log");
        let (vc, vo, ve) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &r_str,
                "--task-id",
                peer,
                "--verify-cmd",
                "echo ok",
                "--receipt-path",
                &rec,
                "--log-path",
                &log,
                "--relevant-paths",
                "src/lib.rs",
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(vc, 0, "seed {peer} failed: {vo}\n{ve}");
        fs::write(&log, format!("peer-log-{peer}\n")).unwrap();
        peer_snaps.push((
            peer,
            rec.clone(),
            log.clone(),
            fs::read(&rec).unwrap(),
            fs::read(&log).unwrap(),
        ));
    }

    // Also seed a valid T1 receipt for reuse checks.
    let t1_rec = format!("{run_dir}/evidence/T1.verify");
    let t1_log = format!("{run_dir}/logs/T1.log");
    let (t1c, t1o, t1e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &w1_str,
            "--task-id",
            "T1",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &t1_rec,
            "--log-path",
            &t1_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(t1c, 0, "seed T1 failed: {t1o}\n{t1e}");

    // From worker wt1 (assigned ONLY T1), every attempt to target a peer's receipt or log —
    // fresh, failing fresh, reuse auto, reuse self, or omitted --task-id — MUST fail closed
    // and leave EVERY peer receipt and log byte-identical.
    for (peer, rec, log, orig_rec, orig_log) in &peer_snaps {
        for (label, tid_opt, cmd, reuse_opt) in [
            ("fresh_pass", Some("T1"), "echo hijack", None),
            ("fresh_fail", Some("T1"), "false", None),
            ("omitted_tid_fresh", None, "echo hijack", None),
            ("reuse_auto", Some("T1"), "echo ok", Some("auto")),
            ("reuse_self", Some("T1"), "echo ok", Some("self")),
            ("omitted_tid_reuse", None, "echo ok", Some("auto")),
        ] {
            let mut args = vec![
                "guard",
                "verify-run",
                "--repo-root",
                &w1_str,
                "--verify-cmd",
                cmd,
                "--receipt-path",
                rec,
                "--log-path",
                &t1_log,
                "--relevant-paths",
                "src/lib.rs",
            ];
            if let Some(tid) = tid_opt {
                args.push("--task-id");
                args.push(tid);
            }
            if let Some(rf) = reuse_opt {
                args.push("--reuse-from");
                args.push(rf);
            }
            let (xc, xo, xe) = run_b3_env(&args, None, &envs, &[]);
            assert_ne!(xc, 0, "R03 must block peer={peer} case={label}: {xo}\n{xe}");
            assert_eq!(
                &fs::read(rec).unwrap(),
                orig_rec,
                "peer receipt mutated: peer={peer} case={label}"
            );
            assert_eq!(
                &fs::read(log).unwrap(),
                orig_log,
                "peer log mutated: peer={peer} case={label}"
            );
        }

        // Targeting peer log from T1's own receipt path must also fail closed.
        let (xl, xlo, xle) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &w1_str,
                "--task-id",
                "T1",
                "--verify-cmd",
                "echo hijack",
                "--receipt-path",
                &t1_rec,
                "--log-path",
                log,
                "--relevant-paths",
                "src/lib.rs",
            ],
            None,
            &envs,
            &[],
        );
        assert_ne!(xl, 0, "R03 must block peer log={peer}: {xlo}\n{xle}");
        assert_eq!(
            &fs::read(log).unwrap(),
            orig_log,
            "peer log mutated via --log-path: peer={peer}"
        );
    }

    // Positive controls: T1 can still retry T1.verify and use unambiguous suffix T1-retry.verify.
    for own_rec in [
        t1_rec.clone(),
        format!("{run_dir}/evidence/T1-retry.verify"),
    ] {
        let (oc, oo, oe) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &w1_str,
                "--task-id",
                "T1",
                "--verify-cmd",
                "echo ok",
                "--receipt-path",
                &own_rec,
                "--log-path",
                &t1_log,
                "--relevant-paths",
                "src/lib.rs",
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(oc, 0, "positive control failed for {own_rec}: {oo}\n{oe}");
    }

    // Case-variant negative control (F2): registering peer `t1` blocks worker `T1` from targeting
    // `t1.verify`/`t1.log` (and on case-insensitive FS also blocks colliding `T1.verify`/`T1.log`).
    let prog_case = format!(
        "# Progress\n- run_id: {run_id}\n- mode: standard\n- product_root: {r_str}\n- run_base_sha: {base}\n- run_status: running\n\n## Tasks\n| id | status | phase | mode | worker_root | task_base | scope | commit_shas | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T1 | in_progress | execution | ISOLATED_WRITES | {w1_str} | {base} | src/lib.rs | none | pending | pending | pending | fp1 | none | w1 | 1 | fp1 |\n| t1 | in_progress | execution | ISOLATED_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp5 | none | w5 | 1 | fp5 |\n"
    );
    fs::write(
        std::path::PathBuf::from(&run_dir).join("progress.md"),
        prog_case,
    )
    .unwrap();
    let t1_orig = fs::read(&t1_rec).unwrap();
    let (cc, co, ce) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &w1_str,
            "--task-id",
            "T1",
            "--verify-cmd",
            "echo hijack",
            "--receipt-path",
            &format!("{run_dir}/evidence/t1.verify"),
            "--log-path",
            &format!("{run_dir}/logs/t1.log"),
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(cc, 0, "R03 must block case-variant t1.verify: {co}\n{ce}");
    assert_eq!(fs::read(&t1_rec).unwrap(), t1_orig);
}

#[test]
fn f2_receipt_and_log_ownership_across_owner_nested_and_run_root() {
    let tmp = TempDirGuard::new("f2-owner-nested");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::create_dir_all(&state).unwrap();
    git_in(&repo, &["init", "-b", "main"]);
    git_in(&repo, &["config", "user.email", "b3@example.com"]);
    git_in(&repo, &["config", "user.name", "b3"]);
    fs::write(repo.join("src/lib.rs"), "pub fn f2() -> i32 { 1 }\n").unwrap();
    git_in(&repo, &["add", "src/lib.rs"]);
    git_in(&repo, &["commit", "-m", "init"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    let r_str = repo.to_string_lossy().replace('\\', "/");
    let s_str = state.to_string_lossy().replace('\\', "/");
    let envs = [("B3_STATE_DIR", s_str.as_str())];

    let (nc, rid_raw, ne) = run_b3_env(
        &["guard", "new-run", "--repo-root", &r_str, "--slug", "f2"],
        None,
        &envs,
        &[],
    );
    assert_eq!(nc, 0, "{ne}");
    let run_id = rid_raw.trim().to_string();
    let run_dir = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &r_str,
            "--run-id",
            &run_id,
            "--set-current",
        ],
        None,
        &envs,
        &[],
    )
    .1
    .trim()
    .to_string();

    let run_root = std::path::PathBuf::from(&run_dir);
    let nested_ev = run_root.join("evidence/a/b");
    fs::create_dir_all(&nested_ev).unwrap();

    // Owner-only worktree (no live peer) with prefix-colliding T1 and T10 registered.
    let prog = format!(
        "# Progress\n- run_id: {run_id}\n- mode: standard\n- product_root: {r_str}\n- run_base_sha: {base}\n- run_status: running\n\n## Tasks\n| id | status | phase | mode | worker_root | task_base | scope | commit_shas | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T1 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp1 | none | w1 | 1 | fp1 |\n| T10 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp10 | none | w10 | 1 | fp10 |\n"
    );
    fs::write(run_root.join("progress.md"), prog).unwrap();

    // Seed valid nested and run-root artifacts for T10.
    let t10_nested_rec = format!("{run_dir}/evidence/a/b/T10.verify");
    let t10_nested_log = format!("{run_dir}/evidence/a/b/T10.verify.log");
    let t10_root_rec = format!("{run_dir}/T10.verify");
    let t10_root_log = format!("{run_dir}/T10.verify.log");
    for (rec, log) in [
        (&t10_nested_rec, &t10_nested_log),
        (&t10_root_rec, &t10_root_log),
    ] {
        let (vc, vo, ve) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &r_str,
                "--task-id",
                "T10",
                "--verify-cmd",
                "echo ok_t10",
                "--receipt-path",
                rec,
                "--log-path",
                log,
                "--relevant-paths",
                "src/lib.rs",
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(vc, 0, "seed {rec} failed: {vo}\n{ve}");
        fs::write(log, "t10-original-log\n").unwrap();
    }
    let nested_rec_bytes = fs::read(&t10_nested_rec).unwrap();
    let nested_log_bytes = fs::read(&t10_nested_log).unwrap();
    let root_rec_bytes = fs::read(&t10_root_rec).unwrap();
    let root_log_bytes = fs::read(&t10_root_log).unwrap();

    let fail_cmd = if cfg!(windows) {
        "Write-Output 'fail'; exit 1"
    } else {
        "echo fail; exit 1"
    };
    let verbose_cmd = if cfg!(windows) {
        "1..60 | ForEach-Object { Write-Output \"line-$_\" }"
    } else {
        "seq 1 60"
    };

    // 1. Fresh, failure, verbose, reuse, and omitted task ID from T1 must NOT overwrite T10
    //    in either nested evidence/a/b/ or run-root.
    for (label, task_arg, cmd, reuse_arg, rec, log) in [
        (
            "nested-fresh-prefix",
            "T1",
            "echo hijack",
            "",
            &t10_nested_rec,
            &t10_nested_log,
        ),
        (
            "nested-fail-prefix",
            "T1",
            fail_cmd,
            "",
            &t10_nested_rec,
            &t10_nested_log,
        ),
        (
            "nested-verbose-prefix",
            "T1",
            verbose_cmd,
            "",
            &t10_nested_rec,
            &t10_nested_log,
        ),
        (
            "nested-reuse-prefix",
            "T1",
            "echo ok_t10",
            t10_nested_rec.as_str(),
            &t10_nested_rec,
            &t10_nested_log,
        ),
        (
            "nested-omitted-task",
            "",
            "echo hijack",
            "",
            &t10_nested_rec,
            &t10_nested_log,
        ),
        (
            "root-fresh-prefix",
            "T1",
            "echo hijack",
            "",
            &t10_root_rec,
            &t10_root_log,
        ),
        (
            "root-omitted-task",
            "",
            "echo hijack",
            "",
            &t10_root_rec,
            &t10_root_log,
        ),
    ] {
        let mut args = vec![
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--verify-cmd",
            cmd,
            "--receipt-path",
            rec,
            "--log-path",
            log,
            "--relevant-paths",
            "src/lib.rs",
        ];
        if !task_arg.is_empty() {
            args.push("--task-id");
            args.push(task_arg);
        }
        if !reuse_arg.is_empty() {
            args.push("--reuse-from");
            args.push(reuse_arg);
        }
        let (c, o, e) = run_b3_env(&args, None, &envs, &[]);
        assert_ne!(c, 0, "{label} must be rejected: {o}\n{e}");
    }

    // Peer artifacts must remain preserved byte-for-byte.
    assert_eq!(fs::read(&t10_nested_rec).unwrap(), nested_rec_bytes);
    assert_eq!(fs::read(&t10_nested_log).unwrap(), nested_log_bytes);
    assert_eq!(fs::read(&t10_root_rec).unwrap(), root_rec_bytes);
    assert_eq!(fs::read(&t10_root_log).unwrap(), root_log_bytes);
}

#[test]
fn f2_independent_log_ownership_blocks_foreign_log_with_own_receipt() {
    let tmp = TempDirGuard::new("f2-indep-log-owner");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::create_dir_all(&state).unwrap();
    git_in(&repo, &["init", "-b", "main"]);
    git_in(&repo, &["config", "user.email", "b3@example.com"]);
    git_in(&repo, &["config", "user.name", "b3"]);
    fs::write(repo.join("src/lib.rs"), "pub fn f2log() -> i32 { 1 }\n").unwrap();
    git_in(&repo, &["add", "src/lib.rs"]);
    git_in(&repo, &["commit", "-m", "init"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    let r_str = repo.to_string_lossy().replace('\\', "/");
    let s_str = state.to_string_lossy().replace('\\', "/");
    let envs = [("B3_STATE_DIR", s_str.as_str())];

    let (nc, rid_raw, ne) = run_b3_env(
        &["guard", "new-run", "--repo-root", &r_str, "--slug", "f2log"],
        None,
        &envs,
        &[],
    );
    assert_eq!(nc, 0, "{ne}");
    let run_id = rid_raw.trim().to_string();
    let run_dir = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &r_str,
            "--run-id",
            &run_id,
            "--set-current",
        ],
        None,
        &envs,
        &[],
    )
    .1
    .trim()
    .to_string();

    let run_root = std::path::PathBuf::from(&run_dir);
    let nested_ev = run_root.join("evidence/a/b");
    fs::create_dir_all(&nested_ev).unwrap();

    let prog = format!(
        "# Progress\n- run_id: {run_id}\n- mode: standard\n- product_root: {r_str}\n- run_base_sha: {base}\n- run_status: running\n\n## Tasks\n| id | status | phase | mode | worker_root | task_base | scope | commit_shas | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T1 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp1 | none | w1 | 1 | fp1 |\n| T1-a | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp1a | none | w1a | 1 | fp1a |\n| T10 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp10 | none | w10 | 1 | fp10 |\n"
    );
    fs::write(run_root.join("progress.md"), prog).unwrap();

    // T10 owns a custom shared-name log referenced by its nested receipt (verbose output forces log_path).
    let verbose_cmd = if cfg!(windows) {
        "1..60 | ForEach-Object { Write-Output \"line-$_\" }"
    } else {
        "seq 1 60"
    };
    let t10_rec = format!("{run_dir}/evidence/a/b/T10.verify");
    let foreign_log = format!("{run_dir}/evidence/shared-custom.log");
    let (sc, so, se) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &t10_rec,
            "--log-path",
            &foreign_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(sc, 0, "seed T10 failed: {so}\n{se}");
    fs::write(&foreign_log, "foreign-t10-log-bytes\n").unwrap();
    let t10_rec_bytes = fs::read(&t10_rec).unwrap();
    let foreign_log_bytes = fs::read(&foreign_log).unwrap();

    // T1 also has its own valid receipt.
    let t1_rec = format!("{run_dir}/evidence/a/b/T1.verify");
    let t1_own_log = format!("{run_dir}/evidence/a/b/T1.verify.log");
    let (sc1, so1, se1) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T1",
            "--verify-cmd",
            "echo ok_t1",
            "--receipt-path",
            &t1_rec,
            "--log-path",
            &t1_own_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(sc1, 0, "seed T1 failed: {so1}\n{se1}");
    let t1_rec_bytes = fs::read(&t1_rec).unwrap();

    let fail_cmd = if cfg!(windows) {
        "Write-Output 'fail'; exit 1"
    } else {
        "echo fail; exit 1"
    };

    // Valid own receipt (T1.verify) + ONLY foreign custom log destination must fail closed
    // before deleting T1.verify or overwriting shared-custom.log.
    for (label, cmd) in [("fail", fail_cmd), ("verbose", verbose_cmd)] {
        let (rc, o, e) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &r_str,
                "--task-id",
                "T1",
                "--verify-cmd",
                cmd,
                "--receipt-path",
                &t1_rec,
                "--log-path",
                &foreign_log,
                "--relevant-paths",
                "src/lib.rs",
            ],
            None,
            &envs,
            &[],
        );
        assert_ne!(rc, 0, "{label} must reject foreign log: {o}\n{e}");
        assert!(
            format!("{o}\n{e}").contains("VERIFY_RUN_FAIL")
                && format!("{o}\n{e}").contains("owned by task T10"),
            "{label} must fail on ownership, not command exit: {o}\n{e}"
        );
        assert_eq!(fs::read(&t10_rec).unwrap(), t10_rec_bytes);
        assert_eq!(fs::read(&foreign_log).unwrap(), foreign_log_bytes);
        assert_eq!(
            fs::read(&t1_rec).unwrap(),
            t1_rec_bytes,
            "own receipt must not be deleted when foreign log check fails ({label})"
        );
    }

    // Prefix-colliding T1 attempting to write T1-a.verify.log must also fail closed.
    let (cp, op, ep) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T1",
            "--verify-cmd",
            fail_cmd,
            "--receipt-path",
            &t1_rec,
            "--log-path",
            &format!("{run_dir}/evidence/a/b/T1-a.verify.log"),
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(cp, 0, "T1 must not write T1-a.verify.log: {op}\n{ep}");

    // Case-variant task `t10` must also be rejected from overwriting `T10`'s custom log (R1).
    let t10_lower_rec = format!("{run_dir}/evidence/a/b/lower-alt.verify");
    let (ccv, ocv, ecv) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "t10",
            "--verify-cmd",
            fail_cmd,
            "--receipt-path",
            &t10_lower_rec,
            "--log-path",
            &foreign_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        ccv, 0,
        "case-variant t10 must not overwrite T10 log: {ocv}\n{ecv}"
    );
    assert!(
        format!("{ocv}\n{ecv}").contains("owned by task T10"),
        "expected ownership rejection for case-variant t10: {ocv}\n{ecv}"
    );
    assert_eq!(fs::read(&foreign_log).unwrap(), foreign_log_bytes);

    // Legitimate retry by T10 with its own receipt and log must succeed.
    let (cr, or, er) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            "echo ok_t10_retry",
            "--receipt-path",
            &t10_rec,
            "--log-path",
            &foreign_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(cr, 0, "T10 retry on own log must succeed: {or}\n{er}");
}

#[test]
fn f2a_nested_review_loop_receipt_and_malformed_receipt_block_log_overwrite() {
    let tmp = TempDirGuard::new("f2a-nested-rl");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::create_dir_all(&state).unwrap();
    git_in(&repo, &["init", "-b", "main"]);
    git_in(&repo, &["config", "user.email", "b3@example.com"]);
    git_in(&repo, &["config", "user.name", "b3"]);
    fs::write(repo.join("src/lib.rs"), "pub fn f2a() -> i32 { 1 }\n").unwrap();
    git_in(&repo, &["add", "src/lib.rs"]);
    git_in(&repo, &["commit", "-m", "init"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    let r_str = repo.to_string_lossy().replace('\\', "/");
    let s_str = state.to_string_lossy().replace('\\', "/");
    let envs = [("B3_STATE_DIR", s_str.as_str())];

    let (_, rid_raw, _) = run_b3_env(
        &["guard", "new-run", "--repo-root", &r_str, "--slug", "f2a"],
        None,
        &envs,
        &[],
    );
    let run_id = rid_raw.trim().to_string();
    let run_dir = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &r_str,
            "--run-id",
            &run_id,
            "--set-current",
        ],
        None,
        &envs,
        &[],
    )
    .1
    .trim()
    .to_string();

    let run_root = std::path::PathBuf::from(&run_dir);
    let nested_rl = run_root.join("evidence/review-loop");
    fs::create_dir_all(&nested_rl).unwrap();
    let prog = format!(
        "# Progress\n- run_id: {run_id}\n- mode: standard\n- product_root: {r_str}\n- run_base_sha: {base}\n- run_status: running\n\n## Tasks\n| id | status | phase | mode | worker_root | task_base | scope | commit_shas | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T1 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp1 | none | w1 | 1 | fp1 |\n| T10 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp10 | none | w10 | 1 | fp10 |\n"
    );
    fs::write(run_root.join("progress.md"), prog).unwrap();

    let verbose_cmd = if cfg!(windows) {
        "1..60 | ForEach-Object { Write-Output \"line-$_\" }"
    } else {
        "seq 1 60"
    };
    let t10_rec = format!("{run_dir}/evidence/review-loop/T10.verify");
    let shared_log = format!("{run_dir}/evidence/shared-rl.log");
    let (sc, so, se) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &t10_rec,
            "--log-path",
            &shared_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(sc, 0, "seed nested review-loop receipt failed: {so}\n{se}");
    let log_bytes = fs::read(&shared_log).unwrap();

    // T1 must NOT overwrite T10's custom log referenced from evidence/review-loop/T10.verify.
    let (cb, ob, eb) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T1",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &format!("{run_dir}/evidence/T1.verify"),
            "--log-path",
            &shared_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        cb, 0,
        "nested review-loop receipt must block T1: {ob}\n{eb}"
    );
    assert!(
        format!("{ob}\n{eb}").contains("owned by task T10"),
        "expected ownership failure: {ob}\n{eb}"
    );
    assert_eq!(fs::read(&shared_log).unwrap(), log_bytes);

    // Malformed receipt inside evidence/ must cause incomplete log ownership scan failure
    // when an existing destination log could be overwritten.
    fs::write(
        run_root.join("evidence/corrupt.verify"),
        "not-a-valid-receipt\n",
    )
    .unwrap();
    let existing_t1_log = format!("{run_dir}/evidence/T1.log");
    fs::write(&existing_t1_log, "existing-log-bytes\n").unwrap();
    let (cm, om, em) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T1",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &format!("{run_dir}/evidence/T1.verify"),
            "--log-path",
            &existing_t1_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(cm, 0, "malformed receipt must fail closed: {om}\n{em}");
    assert!(
        format!("{om}\n{em}").contains("incomplete log ownership scan"),
        "expected incomplete scan error: {om}\n{em}"
    );
    assert_eq!(fs::read(&existing_t1_log).unwrap(), b"existing-log-bytes\n");
}

#[test]
fn f2b_cross_task_reuse_preserves_original_owner_rerun_and_blocks_foreign_overwrite() {
    let tmp = TempDirGuard::new("f2b-reuse-log-owner");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::create_dir_all(&state).unwrap();
    git_in(&repo, &["init", "-b", "main"]);
    git_in(&repo, &["config", "user.email", "b3@example.com"]);
    git_in(&repo, &["config", "user.name", "b3"]);
    fs::write(repo.join("src/lib.rs"), "pub fn f2b() -> i32 { 1 }\n").unwrap();
    git_in(&repo, &["add", "src/lib.rs"]);
    git_in(&repo, &["commit", "-m", "init"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    let r_str = repo.to_string_lossy().replace('\\', "/");
    let s_str = state.to_string_lossy().replace('\\', "/");
    let envs = [("B3_STATE_DIR", s_str.as_str())];

    let (_, rid_raw, _) = run_b3_env(
        &["guard", "new-run", "--repo-root", &r_str, "--slug", "f2b"],
        None,
        &envs,
        &[],
    );
    let run_id = rid_raw.trim().to_string();
    let run_dir = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &r_str,
            "--run-id",
            &run_id,
            "--set-current",
        ],
        None,
        &envs,
        &[],
    )
    .1
    .trim()
    .to_string();

    let run_root = std::path::PathBuf::from(&run_dir);
    fs::create_dir_all(run_root.join("evidence")).unwrap();
    let prog = format!(
        "# Progress\n- run_id: {run_id}\n- mode: standard\n- product_root: {r_str}\n- run_base_sha: {base}\n- run_status: running\n\n## Tasks\n| id | status | phase | mode | worker_root | task_base | scope | commit_shas | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T1 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp1 | none | w1 | 1 | fp1 |\n| T10 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp10 | none | w10 | 1 | fp10 |\n"
    );
    fs::write(run_root.join("progress.md"), prog).unwrap();

    let verbose_cmd = if cfg!(windows) {
        "1..60 | ForEach-Object { Write-Output \"line-$_\" }"
    } else {
        "seq 1 60"
    };
    let t10_rec = format!("{run_dir}/evidence/T10.verify");
    let t10_log = format!("{run_dir}/evidence/T10.verify.log");
    let t1_rec = format!("{run_dir}/evidence/T1.verify");

    // 1. T10 produces a successful verbose verification with a log.
    let (c1, o1, e1) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &t10_rec,
            "--log-path",
            &t10_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(c1, 0, "T10 verbose verify failed: {o1}\n{e1}");

    // 2. T1 reuses T10 (explicit and auto).
    let (c2, o2, e2) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T1",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &t1_rec,
            "--relevant-paths",
            "src/lib.rs",
            "--reuse-from",
            &t10_rec,
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(c2, 0, "T1 explicit reuse failed: {o2}\n{e2}");
    assert!(o2.contains("VERIFY_REUSED"), "{o2}");
    assert!(
        fs::read_to_string(&t1_rec)
            .unwrap()
            .contains("log_owner=T10\n"),
        "reused receipt must preserve original log_owner=T10"
    );

    // 3. T10 performs legitimate fresh verification again -> MUST SUCCEED.
    let (c3, o3, e3) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &t10_rec,
            "--log-path",
            &t10_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        c3, 0,
        "T10 fresh rerun after T1 reuse must succeed: {o3}\n{e3}"
    );
    let t10_log_bytes = fs::read(&t10_log).unwrap();

    // 4. Both tasks retain valid evidence.
    assert!(fs::read_to_string(&t10_rec)
        .unwrap()
        .contains("status=PASS\n"));
    assert!(fs::read_to_string(&t1_rec)
        .unwrap()
        .contains("status=PASS\n"));

    // 5. Foreign fresh overwrite of T10's log by T1 remains blocked byte-for-byte.
    let (c5, o5, e5) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T1",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &t1_rec,
            "--log-path",
            &t10_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        c5, 0,
        "T1 must still be blocked from overwriting T10 log: {o5}\n{e5}"
    );
    assert_eq!(fs::read(&t10_log).unwrap(), t10_log_bytes);
}

#[test]
fn r4_f2_f3_f4_top_level_dirs_missing_log_and_legacy_v281_reuse() {
    let tmp = TempDirGuard::new("r4-f2-f3-f4");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::create_dir_all(&state).unwrap();
    git_in(&repo, &["init", "-b", "main"]);
    git_in(&repo, &["config", "user.email", "b3@example.com"]);
    git_in(&repo, &["config", "user.name", "b3"]);
    fs::write(repo.join("src/lib.rs"), "pub fn r4() -> i32 { 1 }\n").unwrap();
    git_in(&repo, &["add", "src/lib.rs"]);
    git_in(&repo, &["commit", "-m", "init"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    let r_str = repo.to_string_lossy().replace('\\', "/");
    let s_str = state.to_string_lossy().replace('\\', "/");
    let envs = [("B3_STATE_DIR", s_str.as_str())];

    let (_, rid_raw, _) = run_b3_env(
        &["guard", "new-run", "--repo-root", &r_str, "--slug", "r4"],
        None,
        &envs,
        &[],
    );
    let run_id = rid_raw.trim().to_string();
    let run_dir = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &r_str,
            "--run-id",
            &run_id,
            "--set-current",
        ],
        None,
        &envs,
        &[],
    )
    .1
    .trim()
    .to_string();

    let run_root = std::path::PathBuf::from(&run_dir);
    fs::create_dir_all(run_root.join("evidence")).unwrap();
    fs::create_dir_all(run_root.join("review-loop")).unwrap();
    fs::create_dir_all(run_root.join("dispatches")).unwrap();
    let prog = format!(
        "# Progress\n- run_id: {run_id}\n- mode: standard\n- product_root: {r_str}\n- run_base_sha: {base}\n- run_status: running\n\n## Tasks\n| id | status | phase | mode | worker_root | task_base | scope | commit_shas | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T1 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp1 | none | w1 | 1 | fp1 |\n| T10 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp10 | none | w10 | 1 | fp10 |\n"
    );
    fs::write(run_root.join("progress.md"), prog).unwrap();

    let verbose_cmd = if cfg!(windows) {
        "1..60 | ForEach-Object { Write-Output \"line-$_\" }"
    } else {
        "seq 1 60"
    };

    // F2 + F3: Top-level review-loop/ and dispatches/ receipts protect custom logs even when log is missing!
    for (dir_name, log_name) in [
        ("review-loop", "top-rl.log"),
        ("dispatches", "top-disp.log"),
    ] {
        let t10_rec = format!("{run_dir}/{dir_name}/T10.verify");
        let custom_log = format!("{run_dir}/evidence/{log_name}");
        let (sc, so, se) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &r_str,
                "--task-id",
                "T10",
                "--verify-cmd",
                verbose_cmd,
                "--receipt-path",
                &t10_rec,
                "--log-path",
                &custom_log,
                "--relevant-paths",
                "src/lib.rs",
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(sc, 0, "seed {dir_name}/T10.verify failed: {so}\n{se}");

        // Delete the log file (F3: missing destination log must NOT bypass claim!).
        fs::remove_file(&custom_log).unwrap();
        assert!(!std::path::Path::new(&custom_log).exists());

        let (cb, ob, eb) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &r_str,
                "--task-id",
                "T1",
                "--verify-cmd",
                verbose_cmd,
                "--receipt-path",
                &format!("{run_dir}/evidence/T1.verify"),
                "--log-path",
                &custom_log,
                "--relevant-paths",
                "src/lib.rs",
            ],
            None,
            &envs,
            &[],
        );
        assert_ne!(
            cb, 0,
            "{dir_name} receipt with missing log must block T1: {ob}\n{eb}"
        );
        assert!(
            format!("{ob}\n{eb}").contains("owned by task T10"),
            "expected ownership error for {dir_name}: {ob}\n{eb}"
        );
        assert!(
            !std::path::Path::new(&custom_log).exists(),
            "missing foreign log must not be recreated"
        );
        // Clean up so next scenario starts fresh.
        fs::remove_file(&t10_rec).unwrap();
    }

    // F4: Legacy v2.8.1 cross-task reused receipt (no `log_owner`, `duration_ms=0`, matching provenance)
    //     must still allow original owner T10 to rerun while blocking T1.
    let orig_rec = format!("{run_dir}/evidence/T10.verify");
    let orig_log = format!("{run_dir}/evidence/T10.verify.log");
    let (c0, o0, e0) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &orig_rec,
            "--log-path",
            &orig_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(c0, 0, "seed legacy T10 failed: {o0}\n{e0}");
    let mut orig_text = fs::read_to_string(&orig_rec).unwrap();
    if orig_text.contains("duration_ms=0\n") {
        orig_text = orig_text.replace("duration_ms=0\n", "duration_ms=42\n");
        fs::write(&orig_rec, &orig_text).unwrap();
    }
    // Synthesize a legacy v2.8.1 reused copy for T1 (task_id=T1, duration_ms=0, NO log_owner).
    let legacy_copy = orig_text
        .lines()
        .filter(|l| !l.starts_with("log_owner="))
        .map(|l| {
            if l.starts_with("task_id=") {
                "task_id=T1".to_string()
            } else if l.starts_with("duration_ms=") {
                "duration_ms=0".to_string()
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let t1_rec = format!("{run_dir}/evidence/T1.verify");
    fs::write(&t1_rec, &legacy_copy).unwrap();

    // Original owner T10 rerun MUST succeed.
    let (c_ok, o_ok, e_ok) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &orig_rec,
            "--log-path",
            &orig_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        c_ok, 0,
        "original owner T10 must be allowed to rerun with legacy v2.8.1 reuse copy: {o_ok}\n{e_ok}"
    );

    // Now make ownership genuinely ambiguous (two duration_ms=0 legacy receipts, no log_owner) -> fail closed.
    let orig_zero = orig_text
        .lines()
        .filter(|l| !l.starts_with("log_owner="))
        .map(|l| {
            if l.starts_with("duration_ms=") {
                "duration_ms=0".to_string()
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(&orig_rec, &orig_zero).unwrap();
    let t10_alt_rec = format!("{run_dir}/evidence/T10-alt.verify");
    let (c_amb, o_amb, e_amb) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &t10_alt_rec,
            "--log-path",
            &orig_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        c_amb, 0,
        "ambiguous legacy receipts must fail closed: {o_amb}\n{e_amb}"
    );
    assert!(
        format!("{o_amb}\n{e_amb}").contains("ambiguous log ownership"),
        "expected ambiguous ownership error: {o_amb}\n{e_amb}"
    );
}

#[test]
fn r5_reuse_chain_repeated_retries_and_consistent_malformed_check() {
    let tmp = TempDirGuard::new("r5-ownership-lifecycle");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::create_dir_all(&state).unwrap();
    git_in(&repo, &["init", "-b", "main"]);
    git_in(&repo, &["config", "user.email", "b3@example.com"]);
    git_in(&repo, &["config", "user.name", "b3"]);
    fs::write(repo.join("src/lib.rs"), "pub fn r5() -> i32 { 1 }\n").unwrap();
    git_in(&repo, &["add", "src/lib.rs"]);
    git_in(&repo, &["commit", "-m", "init"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    let r_str = repo.to_string_lossy().replace('\\', "/");
    let s_str = state.to_string_lossy().replace('\\', "/");
    let envs = [("B3_STATE_DIR", s_str.as_str())];

    let (_, rid_raw, _) = run_b3_env(
        &["guard", "new-run", "--repo-root", &r_str, "--slug", "r5"],
        None,
        &envs,
        &[],
    );
    let run_id = rid_raw.trim().to_string();
    let run_dir = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &r_str,
            "--run-id",
            &run_id,
            "--set-current",
        ],
        None,
        &envs,
        &[],
    )
    .1
    .trim()
    .to_string();

    let run_root = std::path::PathBuf::from(&run_dir);
    fs::create_dir_all(run_root.join("evidence")).unwrap();
    let prog = format!(
        "# Progress\n- run_id: {run_id}\n- mode: standard\n- product_root: {r_str}\n- run_base_sha: {base}\n- run_status: running\n\n## Tasks\n| id | status | phase | mode | worker_root | task_base | scope | commit_shas | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T1 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp1 | none | w1 | 1 | fp1 |\n| T2 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp2 | none | w2 | 1 | fp2 |\n| T10 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp10 | none | w10 | 1 | fp10 |\n"
    );
    fs::write(run_root.join("progress.md"), prog).unwrap();

    let verbose_cmd = if cfg!(windows) {
        "1..60 | ForEach-Object { Write-Output \"line-$_\" }"
    } else {
        "seq 1 60"
    };

    // 1. Seed T10 original legacy receipt (no log_owner, non-zero duration_ms) + custom log.
    let t10_rec = format!("{run_dir}/evidence/T10.verify");
    let t10_log = format!("{run_dir}/evidence/custom-t10.log");
    let (c0, o0, e0) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &t10_rec,
            "--log-path",
            &t10_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(c0, 0, "seed T10 failed: {o0}\n{e0}");
    let legacy_t10 = fs::read_to_string(&t10_rec)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with("log_owner="))
        .map(|l| {
            if l.starts_with("duration_ms=") {
                "duration_ms=42".to_string()
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(&t10_rec, &legacy_t10).unwrap();

    // Synthesize T1 legacy reuse copy (no log_owner, duration_ms=0, matching provenance).
    let t1_rec = format!("{run_dir}/evidence/T1.verify");
    let legacy_t1 = legacy_t10
        .lines()
        .map(|l| {
            if l.starts_with("task_id=") {
                "task_id=T1".to_string()
            } else if l.starts_with("duration_ms=") {
                "duration_ms=0".to_string()
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(&t1_rec, &legacy_t1).unwrap();

    // R5-01: T10 reuses from T1 legacy copy into T10-chain.verify -> log_owner MUST be T10, NOT T1!
    let t10_chain = format!("{run_dir}/evidence/T10-chain.verify");
    let (cr, or, er) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &t10_chain,
            "--relevant-paths",
            "src/lib.rs",
            "--reuse-from",
            &t1_rec,
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(cr, 0, "R5-01 reuse chain failed: {or}\n{er}");
    let chain_body = fs::read_to_string(&t10_chain).unwrap();
    assert!(
        chain_body.contains("log_owner=T10\n"),
        "R5-01: T1 must never acquire log ownership in chain: {chain_body}"
    );
    assert!(
        !chain_body.contains("log_owner=T1\n"),
        "R5-01: found wrong log_owner=T1: {chain_body}"
    );

    // R5-02: Two consecutive fresh retries by original owner T10 with different timestamps MUST succeed.
    for (i, ts) in [(1, "2026-12-19T00:00:01Z"), (2, "2026-12-19T00:00:02Z")] {
        let (ci, oi, ei) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &r_str,
                "--task-id",
                "T10",
                "--verify-cmd",
                verbose_cmd,
                "--receipt-path",
                &t10_rec,
                "--log-path",
                &t10_log,
                "--relevant-paths",
                "src/lib.rs",
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(ci, 0, "R5-02 retry #{i} by T10 failed: {oi}\n{ei}");
        // Force deterministic distinct timestamp on T10.verify before retry #2.
        let updated = fs::read_to_string(&t10_rec)
            .unwrap()
            .lines()
            .map(|l| {
                if l.starts_with("timestamp_utc=") {
                    format!("timestamp_utc={ts}")
                } else {
                    l.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        assert!(
            updated.contains("log_owner=T10\n"),
            "fresh retry #{i} must record explicit log_owner=T10: {updated}"
        );
        fs::write(&t10_rec, updated).unwrap();
    }
    let t10_log_bytes = fs::read(&t10_log).unwrap();

    // T1 attempting fresh overwrite of T10's custom log must still be blocked.
    let (cb, ob, eb) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T1",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &t1_rec,
            "--log-path",
            &t10_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        cb, 0,
        "T1 must still be blocked from overwriting T10 log: {ob}\n{eb}"
    );
    assert_eq!(fs::read(&t10_log).unwrap(), t10_log_bytes);

    // R5-03: Unrelated malformed receipt must NOT cause partial publication when destination log
    //        transitions from absent to present during a fresh verbose run.
    fs::write(
        run_root.join("evidence/000-unrelated.verify"),
        "corrupt_non_kv_garbage\n",
    )
    .unwrap();
    let t2_rec = format!("{run_dir}/evidence/T2.verify");
    let t2_log = format!("{run_dir}/evidence/T2-new.log");
    assert!(!std::path::Path::new(&t2_log).exists());
    let (c2, o2, e2) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T2",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &t2_rec,
            "--log-path",
            &t2_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        c2, 0,
        "R5-03: unrelated malformed receipt must not cause partial publication: {o2}\n{e2}"
    );
    assert!(std::path::Path::new(&t2_log).exists());
    assert!(fs::read_to_string(&t2_rec)
        .unwrap()
        .contains("status=PASS\n"));
}

#[test]
fn r6_orphan_legacy_log_and_cross_run_log_ownership() {
    let tmp = TempDirGuard::new("r6-orphan-cross-run");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::create_dir_all(&state).unwrap();
    git_in(&repo, &["init", "-b", "main"]);
    git_in(&repo, &["config", "user.email", "b3@example.com"]);
    git_in(&repo, &["config", "user.name", "b3"]);
    fs::write(repo.join("src/lib.rs"), "pub fn r6() -> i32 { 1 }\n").unwrap();
    git_in(&repo, &["add", "src/lib.rs"]);
    git_in(&repo, &["commit", "-m", "init"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    let r_str = repo.to_string_lossy().replace('\\', "/");
    let s_str = state.to_string_lossy().replace('\\', "/");
    let envs = [("B3_STATE_DIR", s_str.as_str())];

    // Create Run A (registered tasks T1, T10) and Run B (unregistered / different namespace).
    let (_, rid_a_raw, _) = run_b3_env(
        &["guard", "new-run", "--repo-root", &r_str, "--slug", "r6a"],
        None,
        &envs,
        &[],
    );
    let run_id_a = rid_a_raw.trim().to_string();
    let run_dir_a = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &r_str,
            "--run-id",
            &run_id_a,
            "--set-current",
        ],
        None,
        &envs,
        &[],
    )
    .1
    .trim()
    .to_string();
    let run_root_a = std::path::PathBuf::from(&run_dir_a);
    fs::create_dir_all(run_root_a.join("evidence")).unwrap();
    let (cb, rid_b_raw, eb) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--namespace",
            "research-ship",
            "--repo-root",
            &r_str,
            "--slug",
            "r6b",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(cb, 0, "new-run r6b failed: {rid_b_raw}\n{eb}");
    let run_id_b = rid_b_raw.trim().to_string();
    let run_dir_b = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--namespace",
            "research-ship",
            "--repo-root",
            &r_str,
            "--run-id",
            &run_id_b,
        ],
        None,
        &envs,
        &[],
    )
    .1
    .trim()
    .to_string();
    fs::create_dir_all(std::path::PathBuf::from(&run_dir_b).join("evidence")).unwrap();
    let prog_a = format!(
        "# Progress\n- run_id: {run_id_a}\n- mode: standard\n- product_root: {r_str}\n- run_base_sha: {base}\n- run_status: running\n\n## Tasks\n| id | status | phase | mode | worker_root | task_base | scope | commit_shas | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T1 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp1 | none | w1 | 1 | fp1 |\n| T10 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp10 | none | w10 | 1 | fp10 |\n"
    );
    fs::write(run_root_a.join("progress.md"), prog_a).unwrap();

    let verbose_cmd = if cfg!(windows) {
        "1..60 | ForEach-Object { Write-Output \"line-$_\" }"
    } else {
        "seq 1 60"
    };

    // --- R6-01: Legacy orphan duration_ms=0 reuse receipt must NOT acquire ownership
    //            after original producer refreshes with log_path=none.
    let t10_rec = format!("{run_dir_a}/evidence/T10.verify");
    let t10_log = format!("{run_dir_a}/evidence/custom-r6.log");
    let (c0, o0, e0) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &t10_rec,
            "--log-path",
            &t10_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(c0, 0, "seed T10 failed: {o0}\n{e0}");
    let t10_log_bytes = fs::read(&t10_log).unwrap();

    // Synthesize a sole legacy duration_ms=0 reuse receipt for T1 (NO log_owner).
    let t1_rec = format!("{run_dir_a}/evidence/T1.verify");
    let legacy_t1 = fs::read_to_string(&t10_rec)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with("log_owner="))
        .map(|l| {
            if l.starts_with("task_id=") {
                "task_id=T1".to_string()
            } else if l.starts_with("duration_ms=") {
                "duration_ms=0".to_string()
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(&t1_rec, &legacy_t1).unwrap();

    // Original producer T10 refreshes with a quiet short PASS (`log_path=none`).
    let (cq, oq, eq) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            "echo quiet_ok",
            "--receipt-path",
            &t10_rec,
            "--log-path",
            &t10_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(cq, 0, "quiet refresh by T10 must succeed: {oq}\n{eq}");
    assert!(fs::read_to_string(&t10_rec)
        .unwrap()
        .contains("log_path=none\n"));

    // Now T1's sole legacy duration_ms=0 receipt must NOT acquire ownership of custom-r6.log!
    let (co, oo, eo) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T1",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &t1_rec,
            "--log-path",
            &t10_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        co, 0,
        "R6-01: sole legacy duration_ms=0 receipt must NOT acquire ownership: {oo}\n{eo}"
    );
    assert!(
        format!("{oo}\n{eo}").contains("ambiguous log ownership"),
        "expected ambiguous ownership error: {oo}\n{eo}"
    );
    assert_eq!(fs::read(&t10_log).unwrap(), t10_log_bytes);

    // --- R6-02: Cross-run / cross-namespace write from unregistered Run B into Run A's log
    //            must be blocked independently of Run B's receipt registration!
    let run_a_rec = format!("{run_dir_a}/evidence/T10-owned.verify");
    let run_a_log = format!("{run_dir_a}/evidence/T10-owned.log");
    let (ca, oa, ea) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &run_a_rec,
            "--log-path",
            &run_a_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(ca, 0, "seed Run A owned log failed: {oa}\n{ea}");
    let run_a_log_bytes = fs::read(&run_a_log).unwrap();

    let run_b_rec = format!("{run_dir_b}/evidence/X.verify");
    let (cx, ox, ex) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "X",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &run_b_rec,
            "--log-path",
            &run_a_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        cx, 0,
        "R6-02: cross-run/cross-namespace write into Run A log must fail: {ox}\n{ex}"
    );
    assert_eq!(fs::read(&run_a_log).unwrap(), run_a_log_bytes);

    // Legitimate read-only cross-run reuse from Run A into Run B MUST still succeed.
    let (cre, ore, ere) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "X",
            "--verify-cmd",
            verbose_cmd,
            "--receipt-path",
            &run_b_rec,
            "--relevant-paths",
            "src/lib.rs",
            "--reuse-from",
            &run_a_rec,
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        cre, 0,
        "read-only cross-run reuse must still succeed: {ore}\n{ere}"
    );
    assert!(ore.contains("VERIFY_REUSED"), "{ore}");
    assert_eq!(fs::read(&run_a_log).unwrap(), run_a_log_bytes);
}

#[test]
fn r7_same_run_fresh_receipt_and_log_enforcement() {
    let tmp = TempDirGuard::new("r7-same-run");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::create_dir_all(&state).unwrap();
    git_in(&repo, &["init", "-b", "main"]);
    git_in(&repo, &["config", "user.email", "b3@example.com"]);
    git_in(&repo, &["config", "user.name", "b3"]);
    fs::write(repo.join("src/lib.rs"), "pub fn r7() -> i32 { 1 }\n").unwrap();
    git_in(&repo, &["add", "src/lib.rs"]);
    git_in(&repo, &["commit", "-m", "init"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    let r_str = repo.to_string_lossy().replace('\\', "/");
    let s_str = state.to_string_lossy().replace('\\', "/");
    let envs = [("B3_STATE_DIR", s_str.as_str())];

    let mk_run = |ns: &str, slug: &str| -> (String, String) {
        let (cn, rid_raw, en) = run_b3_env(
            &[
                "guard",
                "new-run",
                "--namespace",
                ns,
                "--repo-root",
                &r_str,
                "--slug",
                slug,
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(cn, 0, "new-run {slug} failed: {rid_raw}\n{en}");
        let rid = rid_raw.trim().to_string();
        let rdir = run_b3_env(
            &[
                "guard",
                "resolve-run",
                "--namespace",
                ns,
                "--repo-root",
                &r_str,
                "--run-id",
                &rid,
            ],
            None,
            &envs,
            &[],
        )
        .1
        .trim()
        .to_string();
        fs::create_dir_all(std::path::PathBuf::from(&rdir).join("evidence")).unwrap();
        (rid, rdir)
    };

    let (rid_a, run_a) = mk_run("ship", "r7a");
    let (rid_b, run_b) = mk_run("research-ship", "r7b");
    for (rid, rdir) in [(&rid_a, &run_a), (&rid_b, &run_b)] {
        let prog = format!(
            "# Progress\n- run_id: {rid}\n- mode: standard\n- product_root: {r_str}\n- run_base_sha: {base}\n- run_status: running\n\n## Tasks\n| id | status | phase | mode | worker_root | task_base | scope | commit_shas | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T10 | in_progress | execution | SHARED_DISJOINT_WRITES | {r_str} | {base} | src/lib.rs | none | pending | pending | pending | fp10 | none | w10 | 1 | fp10 |\n"
        );
        fs::write(std::path::PathBuf::from(rdir).join("progress.md"), prog).unwrap();
    }

    let verbose_a = if cfg!(windows) {
        "1..60 | ForEach-Object { Write-Output \"run-a-$_\" }"
    } else {
        "seq -f 'run-a-%g' 1 60"
    };
    let verbose_b = if cfg!(windows) {
        "1..60 | ForEach-Object { Write-Output \"run-b-$_\" }"
    } else {
        "seq -f 'run-b-%g' 1 60"
    };

    // Seed Run A with task T10 and a neutral custom log filename.
    let a_rec = format!("{run_a}/evidence/neutral-a.verify");
    let a_log = format!("{run_a}/evidence/neutral-shared.log");
    let (ca, oa, ea) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_a,
            "--receipt-path",
            &a_rec,
            "--log-path",
            &a_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(ca, 0, "seed Run A failed: {oa}\n{ea}");
    let a_rec_bytes = fs::read(&a_rec).unwrap();
    let a_log_bytes = fs::read(&a_log).unwrap();

    // 1. Identical task ID `T10` in Run B (different namespace) MUST NOT overwrite Run A's log!
    let b_rec = format!("{run_b}/evidence/neutral-b.verify");
    let (cb, ob, eb) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_b,
            "--receipt-path",
            &b_rec,
            "--log-path",
            &a_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        cb, 0,
        "identical task_id T10 in Run B must NOT overwrite Run A log: {ob}\n{eb}"
    );
    assert!(
        format!("{ob}\n{eb}").contains("same canonical run"),
        "expected same canonical run error: {ob}\n{eb}"
    );
    assert_eq!(fs::read(&a_rec).unwrap(), a_rec_bytes);
    assert_eq!(fs::read(&a_log).unwrap(), a_log_bytes);

    // 2. Unclaimed new log in Run A with receipt in Run B MUST also be rejected (prevents ownership loss).
    let a_new_log = format!("{run_a}/evidence/neutral-new.log");
    let (cn, on, en) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_b,
            "--receipt-path",
            &b_rec,
            "--log-path",
            &a_new_log,
            "--relevant-paths",
            "src/lib.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        cn, 0,
        "cross-run new log in Run A with receipt in Run B must fail: {on}\n{en}"
    );
    assert!(
        !std::path::Path::new(&a_new_log).exists(),
        "rejected cross-run log must not be created"
    );

    // 3. Fresh fallback after unsuccessful cross-run reuse must also reject mismatched run log.
    let (cf, of, ef) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_b,
            "--receipt-path",
            &b_rec,
            "--log-path",
            &a_new_log,
            "--relevant-paths",
            "src/lib.rs",
            "--reuse-from",
            &a_rec,
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        cf, 0,
        "fresh fallback after failed cross-run reuse must reject mismatched log run: {of}\n{ef}"
    );
    assert!(!std::path::Path::new(&a_new_log).exists());

    // 4. Legitimate read-only cross-run reuse (writing only Run B's receipt) MUST succeed.
    let b_log = format!("{run_b}/evidence/neutral-b.log");
    let (cr, or, er) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r_str,
            "--task-id",
            "T10",
            "--verify-cmd",
            verbose_a,
            "--receipt-path",
            &b_rec,
            "--log-path",
            &b_log,
            "--relevant-paths",
            "src/lib.rs",
            "--reuse-from",
            &a_rec,
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(cr, 0, "read-only cross-run reuse must succeed: {or}\n{er}");
    assert!(or.contains("VERIFY_REUSED"), "{or}");
    assert_eq!(fs::read(&a_rec).unwrap(), a_rec_bytes);
    assert_eq!(fs::read(&a_log).unwrap(), a_log_bytes);
}

#[test]
fn v298_unsupported_nested_admin_never_uses_parent_state() {
    let tmp = TempDirGuard::new("v298-bare-unsupported");
    let parent = tmp.path.join("parent");
    init_fresh_git_repo(&parent);
    let home = tmp.path.join("home");
    fs::create_dir_all(&home).unwrap();
    let personal = tmp.path.join("personal.toml");
    let state = tmp.path.join("state");
    let env = [
        ("HOME", home.to_str().unwrap()),
        ("USERPROFILE", home.to_str().unwrap()),
        ("B3_CONFIG_PERSONAL", personal.to_str().unwrap()),
        ("B3_STATE_DIR", state.to_str().unwrap()),
        ("PATH", ""),
    ];
    let bare = parent.join("inner.git");
    git_in(&parent, &["init", "--bare", "-q", bare.to_str().unwrap()]);
    let objects = bare.join("objects");
    for value in ["invalid", "false"] {
        write_lf(&bare.join("config"), &format!("[core]\nbare = {value}\n"));
        let (rc, out, _) = common::git_in_status(
            &bare,
            &["rev-parse", "--is-bare-repository", "--git-common-dir"],
        );
        if value == "invalid" {
            assert_ne!(rc, 0);
        } else {
            assert_eq!(rc, 0);
            assert_eq!(out.lines().next(), Some("false"));
            let common = git_in(
                &bare,
                &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            );
            assert_eq!(
                fs::canonicalize(common).unwrap(),
                fs::canonicalize(&bare).unwrap()
            );
        }
        for start in [&bare, &objects] {
            let path = start.to_str().unwrap();
            let (rc, _, err) = run_b3_env(
                &[
                    "guard",
                    "new-run",
                    "--repo-root",
                    path,
                    "--slug",
                    "f02-negative",
                ],
                None,
                &env,
                &[],
            );
            assert_eq!(rc, 1, "{value} {path}: {err}");
            assert!(err.contains("STATE_UNSAFE"), "{value} {path}: {err}");
            let (rc, _, err) = run_b3_env(
                &[
                    "context",
                    "resolve",
                    "--repo-root",
                    path,
                    "--format",
                    "json",
                ],
                None,
                &env,
                &[],
            );
            assert_eq!(rc, 1, "{value} {path}: {err}");
            assert!(
                err.contains("CONTEXT_RESOLVE_FAIL"),
                "{value} {path}: {err}"
            );
            assert!(!state.exists() || fs::read_dir(&state).unwrap().next().is_none());
            assert!(!parent.join(".b3").exists());
            assert!(!bare.join(".b3").exists());
        }
    }
}

#[test]
fn v298_r01_opaque_inner_admin_blocks_parent_identity() {
    let tmp = TempDirGuard::new("v298-r01-boundary");
    let home = tmp.path.join("home");
    fs::create_dir_all(&home).unwrap();
    let personal = tmp.path.join("personal.toml");
    let cases = ["empty-ref", "opaque-head", "head-link", "objects-link"];
    for kind in cases {
        #[cfg(not(unix))]
        if kind != "empty-ref" && kind != "opaque-head" {
            continue;
        }
        let parent = tmp.path.join(kind);
        init_fresh_git_repo(&parent);
        let inner = parent.join("inner.git");
        git_in(&parent, &["init", "--bare", "-q", inner.to_str().unwrap()]);
        write_lf(&parent.join("AGENTS.md"), "parent control\n");
        write_lf(&inner.join("AGENTS.md"), "inner control\n");
        match kind {
            "empty-ref" => write_lf(&inner.join("HEAD"), "ref: refs/\n"),
            "opaque-head" => fs::write(inner.join("HEAD"), b"ref: refs/heads/\xff\n").unwrap(),
            #[cfg(unix)]
            "head-link" => {
                fs::remove_file(inner.join("HEAD")).unwrap();
                std::os::unix::fs::symlink("refs/heads/main", inner.join("HEAD")).unwrap();
            }
            #[cfg(unix)]
            "objects-link" => {
                let other = tmp.path.join("linked-objects");
                fs::rename(inner.join("objects"), &other).unwrap();
                std::os::unix::fs::symlink(other, inner.join("objects")).unwrap();
            }
            _ => unreachable!(),
        }
        // These are Git administrative boundaries; unsupported representations
        // must be rejected without consulting the enclosing repository.
        #[cfg(unix)]
        let must_discover = true;
        #[cfg(not(unix))]
        let must_discover = kind == "empty-ref";
        if must_discover {
            let common = git_in(
                &inner,
                &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            );
            assert_eq!(
                fs::canonicalize(common).unwrap(),
                fs::canonicalize(&inner).unwrap()
            );
        }
        let state = tmp.path.join(format!("state-{kind}"));
        let env = [
            ("HOME", home.to_str().unwrap()),
            ("USERPROFILE", home.to_str().unwrap()),
            ("B3_CONFIG_PERSONAL", personal.to_str().unwrap()),
            ("B3_STATE_DIR", state.to_str().unwrap()),
            ("PATH", ""),
        ];
        let refs = inner.join("refs");
        for start in [&inner, &refs] {
            let root = start.to_str().unwrap();
            let (rc, _, err) = run_b3_env(
                &["guard", "new-run", "--repo-root", root, "--slug", "r01"],
                None,
                &env,
                &[],
            );
            assert_eq!(rc, 1, "{kind} {root}: {err}");
            assert!(err.contains("STATE_UNSAFE"), "{kind} {root}: {err}");
            let (rc, _, err) = run_b3_env(
                &[
                    "context",
                    "resolve",
                    "--repo-root",
                    root,
                    "--paths",
                    "AGENTS.md",
                    "--format",
                    "json",
                ],
                None,
                &env,
                &[],
            );
            assert_eq!(rc, 1, "{kind} {root}: {err}");
            assert!(err.contains("CONTEXT_RESOLVE_FAIL"), "{kind} {root}: {err}");
            // Ordinary preference discovery allows non-Git scopes, but must
            // never redirect this inner preference path to its parent.
            let (rc, out, err) = run_b3_env(&["config", "show", "--json"], Some(start), &env, &[]);
            assert_eq!(rc, 0, "{kind} {root}: {err}");
            let cfg = b3::json::parse_json(&out).unwrap();
            let project = cfg.get("project_path").and_then(|v| v.as_str()).unwrap();
            assert!(
                b3::fs::paths_equal_fs(
                    &project.replace('\\', "/"),
                    &inner
                        .join(".b3/config.toml")
                        .to_string_lossy()
                        .replace('\\', "/"),
                    cfg!(windows),
                ),
                "{kind} {root}: {project}"
            );
            // Implicit run-context routing requires verified Git topology.
            let (rc, out, err) = run_b3_env(
                &[
                    "config",
                    "get",
                    "--route",
                    "b3-reviewer",
                    "--run-id",
                    "20261216-0800-test",
                    "--namespace",
                    "ship",
                    "--user-home",
                    home.to_str().unwrap(),
                ],
                Some(start),
                &env,
                &[],
            );
            assert_ne!(rc, 0, "{kind} {root}: {out}\n{err}");
            assert!(format!("{out}\n{err}")
                .contains("requires a Git repository or explicit --repo-root"));
            assert!(!state.exists() || fs::read_dir(&state).unwrap().next().is_none());
            assert!(!parent.join(".b3").exists());
            assert!(!inner.join(".b3").exists());
        }
    }
}
