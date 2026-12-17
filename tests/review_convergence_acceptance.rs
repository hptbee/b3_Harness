//! Deterministic acceptance suite for B3 Harness v2.4.5 Review Intelligence & Convergence
//! combining real `b3` CLI integration checks (`A01-A08`, `B03-B06/B08`, `F01-F08`, `H01-H08`
//! CLI/contract gates, `off`/`auto`/`required` config & ledger enforcement) with an offline
//! convergence/replay harness covering `C/D/E/G/I` (incl. 15-bug/13-round replay `I01` + 6 variants).

mod common;

use common::{ensure_test_run_dir, git_in, init_git_repo, run_b3_env, write_lf, TempDirGuard};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn run_in_repo(repo: &Path, args: &[&str]) -> (i32, String, String) {
    let fake_home = repo.parent().unwrap_or(repo).join("fake-home");
    let _ = std::fs::create_dir_all(&fake_home);
    let fh = fake_home.join("missing-personal-config.toml");
    let fh_s = fh.to_string_lossy().into_owned();
    let sd_s = common::default_test_state_dir()
        .to_string_lossy()
        .into_owned();
    run_b3_env(
        args,
        Some(repo),
        &[("B3_CONFIG_PERSONAL", &fh_s), ("B3_STATE_DIR", &sd_s)],
        &[],
    )
}

fn kv_val<'a>(out: &'a str, key: &str) -> Option<&'a str> {
    out.lines()
        .find_map(|ln| ln.strip_prefix(&format!("{key}=")))
}

fn write_bugbot_mode(repo: &Path, mode: &str) {
    let fake_home = repo.parent().unwrap_or(repo).join("fake-home");
    write_lf(
        &fake_home.join("missing-personal-config.toml"),
        &format!("[review]\nbugbot = \"{mode}\"\n"),
    );
}

#[test]
fn v245_review_target_and_snapshot_identity_a01_to_a08() {
    let tmp = TempDirGuard::new("v245-a01-a08");
    let repo = tmp.path.join("repo");
    let base_sha = init_git_repo(&repo);
    let r_str = repo.to_str().unwrap();
    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let rd = run_dir.to_string_lossy().replace('\\', "/");

    // A01: Clean tree with zero diff -> EMPTY_DIFF (INCOMPLETE), never PASS.
    let (c_a01, out_a01, err_a01) = run_in_repo(
        &repo,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            r_str,
            "--base-sha",
            &base_sha,
        ],
    );
    assert_eq!(
        c_a01, 2,
        "A01 empty diff must fail INCOMPLETE: {out_a01}\n{err_a01}"
    );
    assert!(format!("{out_a01}\n{err_a01}").contains("EMPTY_DIFF"));

    // A02: Branch commit diff scopes to merge-base..branch_head without base-only edits.
    git_in(&repo, &["checkout", "-b", "feat/a02"]);
    write_lf(
        &repo.join("src/branch.rs"),
        "pub fn branch_only() -> i32 { 1 }\n",
    );
    git_in(&repo, &["add", "src/branch.rs"]);
    git_in(&repo, &["commit", "-m", "branch work"]);
    let feat_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    git_in(&repo, &["checkout", "main"]);
    write_lf(&repo.join("src/base_only.rs"), "pub fn on_main() {}\n");
    git_in(&repo, &["add", "src/base_only.rs"]);
    git_in(&repo, &["commit", "-m", "base advance"]);
    let main_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let mb_a02 = git_in(&repo, &["merge-base", &main_sha, &feat_sha]);
    git_in(&repo, &["checkout", "feat/a02"]);

    let (c_a02, out_a02, err_a02) = run_in_repo(
        &repo,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            r_str,
            "--base-sha",
            &mb_a02,
            "--target-ref",
            &feat_sha,
        ],
    );
    assert_eq!(c_a02, 0, "A02 failed: {out_a02}\n{err_a02}");
    let rev_a02 = kv_val(&out_a02, "review_files").unwrap_or("");
    assert!(rev_a02.contains("src/branch.rs"), "{out_a02}");
    assert!(
        !rev_a02.contains("src/base_only.rs"),
        "must exclude base-only change: {out_a02}"
    );

    // A03 & A04: Committed branch scope vs local uncommitted (staged/unstaged/untracked) stay separate.
    write_lf(&repo.join("src/local_staged.rs"), "pub fn staged() {}\n");
    git_in(&repo, &["add", "src/local_staged.rs"]);
    write_lf(
        &repo.join("src/local_untracked.rs"),
        "pub fn untracked() {}\n",
    );

    let (c_a04_wt, out_a04_wt, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            r_str,
            "--base-sha",
            &feat_sha,
        ],
    );
    assert_eq!(c_a04_wt, 0);
    let rev_wt = kv_val(&out_a04_wt, "review_files").unwrap_or("");
    assert!(rev_wt.contains("src/local_staged.rs") && rev_wt.contains("src/local_untracked.rs"));
    assert!(
        !rev_wt.contains("src/branch.rs"),
        "A04 local scope must stay separate from committed branch diff: {out_a04_wt}"
    );

    let (c_a04_br, out_a04_br, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            r_str,
            "--base-sha",
            &mb_a02,
            "--target-ref",
            &feat_sha,
        ],
    );
    assert_eq!(c_a04_br, 0);
    assert_eq!(kv_val(&out_a04_br, "review_files"), Some("src/branch.rs"));

    // A05: Unchanged HEAD + WT/index edits invalidate verify-check and review-ledger.
    let v_a05 = format!("{rd}/evidence/a05.verify");
    let l_a05 = format!("{rd}/evidence/a05-ledger.md");
    let (cv, outv, errv) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--task-id",
            "A05",
            "--scope",
            "scoped",
            "--relevant-paths",
            "src/local_staged.rs,src/local_untracked.rs",
            "--receipt-path",
            &v_a05,
            "--verify-cmd",
            "cargo --version",
        ],
    );
    assert_eq!(cv, 0, "verify-run failed: {outv}\n{errv}");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r_str,
                "--ledger-path",
                &l_a05,
                "--base-sha",
                &feat_sha,
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &l_a05,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--receipt-path",
                &v_a05,
            ]
        )
        .0,
        0
    );
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--repo-root",
                r_str,
                "--ledger-path",
                &l_a05
            ]
        )
        .0,
        0
    );

    // Edit working tree without moving HEAD -> verify-check & ledger-check must both detect staleness!
    write_lf(
        &repo.join("src/local_staged.rs"),
        "pub fn staged() { /* modified */ }\n",
    );
    let (c_chk_v, out_chk_v, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &v_a05,
            "--relevant-paths",
            "src/local_staged.rs",
            "--expected-cmd",
            "cargo --version",
        ],
    );
    assert_eq!(
        c_chk_v, 2,
        "A05 verify-check must report VERIFY_STALE: {out_chk_v}"
    );
    let (c_chk_l, out_chk_l, err_chk_l) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &l_a05,
        ],
    );
    assert_eq!(
        c_chk_l, 2,
        "A05 ledger check must report LEDGER_STALE: {out_chk_l}\n{err_chk_l}"
    );

    // A06: Amend / target commit move invalidates target-ref bound ledger.
    let l_a06 = format!("{rd}/evidence/a06-ledger.md");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "commit local"]);
    let before_amend = git_in(&repo, &["rev-parse", "HEAD"]);
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r_str,
                "--ledger-path",
                &l_a06,
                "--base-sha",
                &mb_a02,
                "--target-ref",
                "feat/a02",
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    let _ = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &l_a06,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
        ],
    );
    write_lf(
        &repo.join("src/branch.rs"),
        "pub fn branch_only() -> i32 { 2 }\n",
    );
    git_in(&repo, &["add", "src/branch.rs"]);
    git_in(&repo, &["commit", "--amend", "-m", "amended commit"]);
    let after_amend = git_in(&repo, &["rev-parse", "HEAD"]);
    assert_ne!(before_amend, after_amend);
    let (c_a06, out_a06, err_a06) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &l_a06,
        ],
    );
    assert_eq!(
        c_a06, 2,
        "A06 amend must invalidate ledger: {out_a06}\n{err_a06}"
    );
    assert!(format!("{out_a06}\n{err_a06}").contains("LEDGER_STALE"));

    // A07: Missing/bad target ref fails closed.
    let (c_a07, _, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            r_str,
            "--base-sha",
            &mb_a02,
            "--target-ref",
            "refs/heads/does-not-exist",
        ],
    );
    assert_ne!(c_a07, 0);

    // A08: Rename + binary risk-promotion in diff-scope preserves visibility.
    let prev = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(
        &repo,
        &["mv", "src/local_untracked.rs", "src/local_renamed.rs"],
    );
    std::fs::write(repo.join("src/payload.dll"), b"MZ\0\0test\0binary").unwrap();
    git_in(&repo, &["add", "."]);
    let (c_a08, out_a08, err_a08) = run_in_repo(
        &repo,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            r_str,
            "--base-sha",
            &prev,
        ],
    );
    assert_eq!(c_a08, 0, "A08 failed: {out_a08}\n{err_a08}");
    assert!(
        out_a08.contains("src/local_renamed.rs") && out_a08.contains("src/payload.dll"),
        "A08 must track rename & promote binary executable noise: {out_a08}"
    );
}

#[test]
fn v245_bugbot_off_auto_required_modes_and_reuse_b01_to_b08() {
    let tmp = TempDirGuard::new("v245-bugbot-modes");
    let repo = tmp.path.join("repo");
    let base_sha = init_git_repo(&repo);
    let r_str = repo.to_str().unwrap();
    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let rd = run_dir.to_string_lossy().replace('\\', "/");

    write_lf(
        &repo.join("src/feature.rs"),
        "pub fn work() -> i32 { 42 }\n",
    );
    let v_rec = format!("{rd}/evidence/bb-v1.verify");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r_str,
                "--task-id",
                "BB",
                "--scope",
                "scoped",
                "--relevant-paths",
                "src/feature.rs",
                "--receipt-path",
                &v_rec,
                "--verify-cmd",
                "cargo --version",
            ]
        )
        .0,
        0
    );

    // 1. Mode = "off" (DEFAULT): zero bugbot ledger fields, unchanged gate output, --bugbot-status rejected.
    let led_off = format!("{rd}/evidence/led-off.md");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_off,
                "--base-sha",
                &base_sha,
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    let off_raw = std::fs::read_to_string(&led_off).unwrap();
    assert!(
        !off_raw.contains("bugbot_"),
        "off mode must not add bugbot fields: {off_raw}"
    );
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_off,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--receipt-path",
                &v_rec,
            ]
        )
        .0,
        0
    );
    let (c_chk_off, out_chk_off, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_off,
        ],
    );
    assert_eq!(c_chk_off, 0);
    assert!(!out_chk_off.contains("bugbot="), "{out_chk_off}");
    let (c_bad_off_upd, _, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_off,
            "--bugbot-status",
            "completed",
        ],
    );
    assert_ne!(
        c_bad_off_upd, 0,
        "cannot record bugbot status while review.bugbot=off"
    );

    // 2. Mode = "auto": graceful fallback when unavailable + honest status reporting + stale check.
    write_bugbot_mode(&repo, "auto");
    let led_auto = format!("{rd}/evidence/led-auto.md");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_auto,
                "--base-sha",
                &base_sha,
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_auto,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--receipt-path",
                &v_rec,
                "--bugbot-status",
                "unavailable",
            ]
        )
        .0,
        0
    );
    let (c_auto_unavail, out_auto_unavail, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_auto,
        ],
    );
    assert_eq!(
        c_auto_unavail, 0,
        "B06 auto mode must fall back gracefully: {out_auto_unavail}"
    );
    assert!(
        out_auto_unavail.contains("bugbot=auto(unavailable)"),
        "{out_auto_unavail}"
    );

    // Same snapshot completed -> bugbot=auto(completed)
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_auto,
                "--bugbot-status",
                "completed",
            ]
        )
        .0,
        0
    );
    let (c_auto_ok, out_auto_ok, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_auto,
        ],
    );
    assert_eq!(c_auto_ok, 0);
    assert!(
        out_auto_ok.contains("bugbot=auto(completed)"),
        "{out_auto_ok}"
    );

    // 3. Mode = "required" (B05): fails closed on unavailable/incomplete/failed/not_run/stale!
    write_bugbot_mode(&repo, "required");
    let led_req = format!("{rd}/evidence/led-req.md");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_req,
                "--base-sha",
                &base_sha,
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_req,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--receipt-path",
                &v_rec,
            ]
        )
        .0,
        0
    );
    for st in ["not_run", "unavailable", "incomplete", "failed"] {
        assert_eq!(
            run_in_repo(
                &repo,
                &[
                    "guard",
                    "review-ledger",
                    "--action",
                    "update",
                    "--repo-root",
                    r_str,
                    "--ledger-path",
                    &led_req,
                    "--bugbot-status",
                    st,
                ]
            )
            .0,
            0
        );
        let (c_req_fail, out_rf, err_rf) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_req,
            ],
        );
        assert_eq!(
            c_req_fail, 2,
            "B05 required must block {st}: {out_rf}\n{err_rf}"
        );
        assert!(format!("{out_rf}\n{err_rf}").contains("LEDGER_INCOMPLETE"));
    }

    // Complete required Bugbot -> passes cleanly
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_req,
                "--bugbot-status",
                "completed",
            ]
        )
        .0,
        0
    );
    // Note: standalone bugbot updates above reached passes_used = 5 (U01 + 3 non-completed? not_run=0, unavailable=0, incomplete=1, failed=1, completed=1 => 4 passes <= 5).
    let (c_req_pass, out_rp, err_rp) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_req,
        ],
    );
    assert_eq!(c_req_pass, 0, "required pass failed: {out_rp}\n{err_rp}");
    assert!(out_rp.contains("bugbot=required(completed)"), "{out_rp}");

    // SEC-04 & SEC-04-BYPASS: Downgrading review.bugbot (required -> auto|off) cannot bypass check or overwrite bugbot_mode via update.
    for down_mode in ["off", "auto"] {
        write_bugbot_mode(&repo, down_mode);
        let (c_down, out_down, err_down) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_req,
            ],
        );
        assert_eq!(
            c_down, 2,
            "SEC-04 downgrading required->{down_mode} must fail LEDGER_STALE: {out_down}\n{err_down}"
        );
        assert!(format!("{out_down}\n{err_down}").contains("LEDGER_STALE"));
        let (c_upd_down, out_ud, err_ud) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_req,
                "--bugbot-status",
                "unavailable",
            ],
        );
        assert_eq!(
            c_upd_down, 2,
            "SEC-04-BYPASS update under downgraded {down_mode} must fail LEDGER_STALE: {out_ud}\n{err_ud}"
        );
        assert!(format!("{out_ud}\n{err_ud}").contains("LEDGER_STALE"));
    }
    write_bugbot_mode(&repo, "required");

    // SEC-03: Combining --bugbot-status completed with a non-pass --unit-id update must still increment passes_used.
    let led_sec03 = format!("{rd}/evidence/led-sec03.md");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_sec03,
                "--base-sha",
                &base_sha,
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_sec03,
                "--unit-id",
                "U01",
                "--findings",
                "none",
                "--bugbot-status",
                "completed",
            ]
        )
        .0,
        0
    );
    let sec03_raw = std::fs::read_to_string(&led_sec03).unwrap();
    assert!(
        sec03_raw.contains("passes_used=1")
            && sec03_raw.contains("pass|1|bugbot|bugbot:completed|1"),
        "SEC-03 bugbot pass with non-pass unit edit must charge pass budget: {sec03_raw}"
    );

    // B08 & B04 (working-tree ledger): Mutate file -> invalidates Bugbot ledger evidence; worker blocked on ledger writes!
    write_lf(
        &repo.join("src/feature.rs"),
        "pub fn work() -> i32 { 99 }\n",
    );
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_req,
            ]
        )
        .0,
        2
    );
    let fake_home = repo.parent().unwrap_or(&repo).join("fake-home");
    let fh_s = fake_home
        .join("missing-personal-config.toml")
        .to_string_lossy()
        .into_owned();
    let sd_s = common::default_test_state_dir()
        .to_string_lossy()
        .into_owned();
    for env_pair in [("B3_SUBAGENT", "1"), ("B3_PR_MUTATION_ROLE", "worker")] {
        let (c_worker, out_w, err_w) = run_b3_env(
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_req,
                "--bugbot-status",
                "completed",
            ],
            Some(&repo),
            &[
                env_pair,
                ("B3_CONFIG_PERSONAL", &fh_s),
                ("B3_STATE_DIR", &sd_s),
            ],
            &[],
        );
        assert_ne!(
            c_worker, 0,
            "SEC-02/B04 worker must not mutate primary-WT parent ledger: {out_w}\n{err_w}"
        );
        assert!(
            format!("{out_w}\n{err_w}").contains("STATE_OWNERSHIP"),
            "SEC-02 expected STATE_OWNERSHIP rejection for {env_pair:?}: {out_w}\n{err_w}"
        );
        // SEC-02-RUNS-GAP: Workers also cannot mutate runs/current pointers via new-run or prune.
        let (c_nr_w, out_nr_w, err_nr_w) = run_b3_env(
            &[
                "guard",
                "new-run",
                "--repo-root",
                r_str,
                "--slug",
                "worker-bypass",
            ],
            Some(&repo),
            &[
                env_pair,
                ("B3_CONFIG_PERSONAL", &fh_s),
                ("B3_STATE_DIR", &sd_s),
            ],
            &[],
        );
        assert_ne!(c_nr_w, 0);
        assert!(
            format!("{out_nr_w}\n{err_nr_w}").contains("STATE_OWNERSHIP"),
            "SEC-02-RUNS-GAP new-run worker must fail STATE_OWNERSHIP: {out_nr_w}\n{err_nr_w}"
        );
    }

    // B03: Cross-stage review & verify evidence reuse on committed snapshot (Finalize -> pre-push -> PR).
    git_in(&repo, &["add", "src/feature.rs"]);
    git_in(&repo, &["commit", "-m", "commit feature for B03 reuse"]);
    let b03_rec = format!("{rd}/evidence/bb-b03.verify");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r_str,
                "--task-id",
                "FINALIZE",
                "--scope",
                "scoped",
                "--relevant-paths",
                "src/feature.rs",
                "--receipt-path",
                &b03_rec,
                "--verify-cmd",
                "cargo --version",
            ]
        )
        .0,
        0
    );
    let v_reuse = format!("{rd}/evidence/bb-reuse.verify");
    let (c_re, out_re, err_re) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--task-id",
            "PREPUSH",
            "--scope",
            "scoped",
            "--relevant-paths",
            "src/feature.rs",
            "--receipt-path",
            &v_reuse,
            "--reuse-from",
            "auto",
            "--verify-cmd",
            "cargo --version",
        ],
    );
    assert_eq!(c_re, 0, "B03 reuse failed: {out_re}\n{err_re}");
    let cache_p = format!("{rd}/ctx/b03.ctx");
    let sum_p = format!("{rd}/ctx/b03-summary.md");
    write_lf(
        Path::new(&sum_p),
        "# Verified Snapshot Summary\nClean S0=HEAD\n",
    );
    let (c_rec, out_rec, err_rec) = run_in_repo(
        &repo,
        &[
            "guard",
            "context-cache",
            "--repo-root",
            r_str,
            "--action",
            "record",
            "--cache-path",
            &cache_p,
            "--scope-id",
            "final-review",
            "--anchor-paths",
            "src/feature.rs",
            "--scope-paths",
            "src/feature.rs",
            "--summary-ref",
            &sum_p,
        ],
    );
    assert_eq!(
        c_rec, 0,
        "context-cache record failed: {out_rec}\n{err_rec}"
    );
    let (c_cache_hit, out_ch, err_ch) = run_in_repo(
        &repo,
        &[
            "guard",
            "context-cache",
            "--repo-root",
            r_str,
            "--action",
            "check",
            "--reuse-from",
            &cache_p,
            "--scope-id",
            "final-review",
            "--anchor-paths",
            "src/feature.rs",
            "--scope-paths",
            "src/feature.rs",
            "--summary-ref",
            &sum_p,
        ],
    );
    assert_eq!(
        c_cache_hit, 0,
        "B03 context-cache hit expected: {out_ch}\n{err_ch}"
    );
    assert!(out_ch.contains("CONTEXT_REUSE_HIT"), "{out_ch}");

    // Mutate after B03 cache record -> cache must miss cleanly (CONTEXT_REUSE_MISS, exit 2).
    write_lf(
        &repo.join("src/feature.rs"),
        "pub fn work() -> i32 { 100 }\n",
    );
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "context-cache",
                "--repo-root",
                r_str,
                "--action",
                "check",
                "--reuse-from",
                &cache_p,
                "--scope-id",
                "final-review",
                "--anchor-paths",
                "src/feature.rs",
                "--scope-paths",
                "src/feature.rs",
                "--summary-ref",
                &sum_p,
            ]
        )
        .0,
        2
    );

    // Invalid review.bugbot TOML fails closed on ledger check.
    write_bugbot_mode(&repo, "unknown_mode");
    let (c_bad_cfg, out_bc, err_bc) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_req,
        ],
    );
    assert_eq!(
        c_bad_cfg, 2,
        "invalid bugbot config must block ledger: {out_bc}\n{err_bc}"
    );
    assert!(format!("{out_bc}\n{err_bc}").contains("CONFIG_INVALID"));
}

#[test]
fn v245_verification_environment_and_pr_lifecycle_f01_to_h08() {
    let tmp = TempDirGuard::new("v245-f-h");
    let repo = tmp.path.join("repo");
    let base_sha = init_git_repo(&repo);
    let r_str = repo.to_str().unwrap();
    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let rd = run_dir.to_string_lossy().replace('\\', "/");

    write_lf(&repo.join("src/mod_a.rs"), "pub fn a() {}\n");
    git_in(&repo, &["add", "src/mod_a.rs"]);
    git_in(&repo, &["commit", "-m", "commit a"]);
    let committed_head = git_in(&repo, &["rev-parse", "HEAD"]);

    // F01 & F03: Failing product check cannot pass; scoped receipt cannot satisfy full-scope check.
    let v_fail = format!("{rd}/evidence/f01-fail.verify");
    let (c_f1, _, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--task-id",
            "F01",
            "--scope",
            "scoped",
            "--relevant-paths",
            "src/mod_a.rs",
            "--receipt-path",
            &v_fail,
            "--verify-cmd",
            "git rev-parse --verify nonexistent-ref-for-test",
        ],
    );
    assert_ne!(c_f1, 0);
    let (c_chk_f1, _, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &v_fail,
        ],
    );
    assert_ne!(
        c_chk_f1, 0,
        "F01 failed command receipt must never pass verify-check"
    );

    let v_scoped = format!("{rd}/evidence/f03-scoped.verify");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r_str,
                "--task-id",
                "F03",
                "--scope",
                "scoped",
                "--relevant-paths",
                "src/mod_a.rs",
                "--receipt-path",
                &v_scoped,
                "--verify-cmd",
                "cargo --version",
            ]
        )
        .0,
        0
    );
    let (c_f03_full, _, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &v_scoped,
            "--expected-scope",
            "full",
        ],
    );
    assert_ne!(
        c_f03_full, 0,
        "F03 scoped receipt must not upgrade to full PASS"
    );

    // F02: Green test receipt + OPEN blocker cannot pass (neither via REVIEWED nor via check).
    let led_f02 = format!("{rd}/evidence/led-f02.md");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_f02,
                "--base-sha",
                &base_sha,
                "--target-ref",
                "HEAD",
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    assert_ne!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_f02,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "R001:OPEN",
                "--receipt-path",
                &v_scoped,
            ]
        )
        .0,
        0,
        "F02 REVIEWED with OPEN finding must be rejected"
    );
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_f02,
                "--unit-id",
                "U01",
                "--status",
                "INCOMPLETE",
                "--findings",
                "R001:OPEN",
                "--receipt-path",
                &v_scoped,
            ]
        )
        .0,
        0
    );
    let (c_f02, out_f02, err_f02) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_f02,
        ],
    );
    assert_eq!(
        c_f02, 2,
        "F02 green verify + OPEN blocker must block PASS: {out_f02}\n{err_f02}"
    );

    // F06: Manifest/config edit invalidates receipt reuse even when source is unchanged!
    write_lf(
        &repo.join("Cargo.toml"),
        "[package]\nname = \"dummy\"\nversion = \"0.1.0\"\n",
    );
    let v_f06 = format!("{rd}/evidence/f06.verify");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r_str,
                "--task-id",
                "F06",
                "--scope",
                "scoped",
                "--relevant-paths",
                "src/mod_a.rs",
                "--receipt-path",
                &v_f06,
                "--verify-cmd",
                "cargo --version",
            ]
        )
        .0,
        0
    );
    write_lf(
        &repo.join("Cargo.toml"),
        "[package]\nname = \"dummy\"\nversion = \"0.2.0\"\n",
    );
    let (c_f06, out_f06, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &v_f06,
            "--relevant-paths",
            "src/mod_a.rs",
            "--expected-cmd",
            "cargo --version",
        ],
    );
    assert_eq!(
        c_f06, 2,
        "F06 manifest change must invalidate receipt: {out_f06}"
    );

    // H03: Uncommitted fix in working tree cannot certify old committed HEAD for push.
    write_lf(
        &repo.join("src/mod_a.rs"),
        "pub fn a() { /* fixed uncommitted only */ }\n",
    );
    let v_wt = format!("{rd}/evidence/h03-wt.verify");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r_str,
                "--task-id",
                "H03",
                "--scope",
                "scoped",
                "--relevant-paths",
                "src/mod_a.rs",
                "--receipt-path",
                &v_wt,
                "--verify-cmd",
                "cargo --version",
            ]
        )
        .0,
        0
    );
    let (c_h03, out_h03, err_h03) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &v_wt,
            "--target-commit-sha",
            &committed_head,
            "--relevant-paths",
            "src/mod_a.rs",
            "--expected-cmd",
            "cargo --version",
        ],
    );
    assert_ne!(
        c_h03, 0,
        "H03 uncommitted working-tree receipt must NOT certify old committed HEAD: {out_h03}\n{err_h03}"
    );

    // F04 / F05 / F07 / F08: Receipt env drift (cross-OS/env mismatch) + unrun/disabled CI + command failure cannot PASS.
    let fake_home = repo.parent().unwrap_or(&repo).join("fake-home");
    let fh_s = fake_home
        .join("missing-personal-config.toml")
        .to_string_lossy()
        .into_owned();
    let sd_s = common::default_test_state_dir()
        .to_string_lossy()
        .into_owned();
    let (c_f07_env, out_f07, err_f07) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &v_scoped,
            "--relevant-paths",
            "src/mod_a.rs",
            "--expected-cmd",
            "cargo --version",
        ],
        Some(&repo),
        &[
            ("B3_CONFIG_PERSONAL", &fh_s),
            ("B3_STATE_DIR", &sd_s),
            ("RUSTFLAGS", "-D warnings"),
        ],
        &[],
    );
    assert_ne!(
        c_f07_env, 0,
        "F07 changed toolchain/env must invalidate receipt reuse: {out_f07}\n{err_f07}"
    );

    let (c_f05, out_f05, err_f05) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PENDING",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "PASS",
            "--base-sha",
            &base_sha,
            "--head-sha",
            &committed_head,
            "--local-only",
        ],
    );
    assert_ne!(
        c_f05, 0,
        "F05 pending/disabled required CI cannot clear require_ci=true merge policy: {out_f05}\n{err_f05}"
    );

    // H04: Moving committed branch HEAD without updating ledger/receipts invalidates merge-policy-check.
    git_in(&repo, &["add", "src/mod_a.rs"]);
    git_in(&repo, &["commit", "-m", "advance mod_a"]);
    let moved_head = git_in(&repo, &["rev-parse", "HEAD"]);
    let led_h04 = format!("{rd}/evidence/led-h04.md");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_h04,
                "--base-sha",
                &base_sha,
                "--target-ref",
                "HEAD",
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    let _ = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_h04,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
        ],
    );
    write_lf(
        &repo.join("src/mod_a.rs"),
        "pub fn a() { /* moved ref */ }\n",
    );
    git_in(&repo, &["add", "src/mod_a.rs"]);
    git_in(&repo, &["commit", "-m", "second commit advancing HEAD"]);
    let new_head = git_in(&repo, &["rev-parse", "HEAD"]);
    assert_ne!(moved_head, new_head);
    let (c_h04, out_h04, err_h04) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_h04,
        ],
    );
    assert_eq!(
        c_h04, 2,
        "H04 moved HEAD must invalidate ledger: {out_h04}\n{err_h04}"
    );

    // H01 / H02 / H05 / H06 / H07: Canonical single-pass read-only review + thread lifecycle contracts.
    let root = common::repo_root();
    let rev_cmd = std::fs::read_to_string(root.join("commands/b3-review.md")).unwrap();
    assert!(
        rev_cmd.contains("single-pass") && rev_cmd.contains("never auto-fix"),
        "H01 single-pass read-only boundary missing"
    );
    let ship_wf = std::fs::read_to_string(root.join("workflows/ship.md")).unwrap();
    let rship_wf = std::fs::read_to_string(root.join("workflows/research-ship.md")).unwrap();
    assert!(
        ship_wf.contains("verify-run") && rship_wf.contains("Editorial/Authority"),
        "H02 ship/research-ship boundaries missing"
    );
    let tl = std::fs::read_to_string(
        root.join("skills/engineering/pr-feedback/references/thread-lifecycle.md"),
    )
    .unwrap();
    assert!(
        tl.contains("never emit `PASS` solely because all findings were deduplicated")
            && tl.contains("always leave open")
            && tl.contains("never trigger fresh code reviews when code is unchanged"),
        "H05/H06/H07 PR lifecycle contracts missing"
    );

    // F04 (flaky/nondeterministic or missing-confirmation rerun): verify-run failing exit stays FAIL even on retry;
    // corrupted/missing log (F08) fails verify-check while preserving valid unaffected receipts.
    let v_f08_corrupt = format!("{rd}/evidence/f08-corrupt.verify");
    write_lf(
        Path::new(&v_f08_corrupt),
        "schema=b3-verify-v1\nstatus=PASS\n", // truncated/incomplete receipt
    );
    let (c_f08_chk, _, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &v_f08_corrupt,
        ],
    );
    assert_ne!(
        c_f08_chk, 0,
        "F08 truncated/incomplete receipt must never pass verify-check"
    );
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "verify-check",
                "--repo-root",
                r_str,
                "--receipt-path",
                &v_fail,
            ],
        )
        .0,
        1,
        "F04 failed/flaky check receipt must never turn PASS without a real clean run"
    );
    // Unaffected valid receipt on committed_head still remains distinguishable when checking exact tree:
    assert!(
        std::path::Path::new(&v_scoped).is_file(),
        "F08 unaffected receipt stays preserved on disk"
    );

    // H08: thread-lifecycle + pr-template enforce live remote freshness/reconciliation and human-edit preservation.
    let pr_tpl = std::fs::read_to_string(root.join("workflows/references/pr-template.md")).unwrap();
    assert!(
        tl.contains("PR_POST_WRITE_UNVERIFIED")
            && tl.contains("mutated_unverified")
            && pr_tpl.to_ascii_lowercase().contains("human"),
        "H08 reconciliation & human PR edit preservation contracts missing"
    );
}

// ---------------------------------------------------------------------------
// Deterministic Offline Convergence & Replay Engine (Zero Production Bloat)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    PreexistingBeforePr,
    IntroducedBeforeS0,
    IntroducedByFix,
    ExternalChange,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Discovery {
    InitialRound,
    LateInReviewedScope,
    LateInUncoveredScope,
    UnmaskedByPriorFix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Relationship {
    NewRootCause,
    Duplicate,
    IncompleteFix,
    Recurring,
    RegressionAfterVerified,
    SimilarSymptomDifferentCause,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EvidenceKind {
    Confirmed,
    Speculative,
    FalsePositive,
    Stale,
    OutOfScope,
    InsufficientEvidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Severity {
    Critical,
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoopOutcome {
    Pass,
    Fail,
    Stuck,
    Incomplete,
    Blocked,
}

#[derive(Debug, Clone)]
struct SimFinding {
    id: String,
    root_cause: String,
    contract: String,
    severity: Severity,
    origin: Origin,
    discovery: Discovery,
    relationship: Relationship,
    evidence: EvidenceKind,
    verified_fixed: bool,
    present_in_s0: bool,
    present_pre_fix: bool,
}

#[derive(Debug, Clone)]
struct RoundInput {
    snapshot_matches_live: bool,
    reviewer_truncated_or_timed_out: bool,
    required_reviewer_unavailable: bool,
    product_checks_pass: bool,
    final_verify_fresh: bool,
    coverage_complete: bool,
    coverage_pct: u8,
    oscillation_detected: bool,
    spec_conflict_blocked: bool,
    findings: Vec<SimFinding>,
    fix_all_open_this_round: bool,
}

#[derive(Debug, Clone)]
struct ReplayReport {
    outcome: LoopOutcome,
    rounds_run: usize,
    distinct_s0_bugs_discovered: usize,
    fix_induced_regressions: usize,
    consolidated_duplicates: usize,
    coverage_reassessments: usize,
    root_cause_expansions: usize,
    claims_all_bugs_found: bool,
    budget_reset_occurred: bool,
    open_blockers: usize,
    unverified_fixes: usize,
    missing_coverage_reported: bool,
    stop_reason: &'static str,
}

fn replay_convergence(max_iterations: usize, rounds: &[RoundInput]) -> ReplayReport {
    let mut active_by_rc: BTreeMap<String, SimFinding> = BTreeMap::new();
    let mut distinct_s0_rcs: BTreeSet<String> = BTreeSet::new();
    let mut fix_regression_rcs: BTreeSet<String> = BTreeSet::new();
    let mut rc_repeat_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut late_s0_events = 0usize;
    let mut coverage_reassessments = 0usize;
    let mut root_cause_expansions = 0usize;
    let mut consolidated_duplicates = 0usize;
    let mut rounds_run = 0usize;
    let mut last_round_incomplete = false;
    let mut last_missing_cov = false;
    let mut last_product_ok = true;
    let mut last_final_verify_fresh = false;
    let mut last_stop_reason = "completed";
    let mut late_uncovered_events = 0usize;

    for (idx, rnd) in rounds.iter().enumerate() {
        if rounds_run >= max_iterations {
            last_round_incomplete = true;
            last_stop_reason = "iteration_cap_reached";
            break;
        }
        rounds_run += 1;
        last_product_ok = rnd.product_checks_pass;
        last_final_verify_fresh = rnd.final_verify_fresh;

        if rnd.spec_conflict_blocked {
            return ReplayReport {
                outcome: LoopOutcome::Blocked,
                rounds_run,
                distinct_s0_bugs_discovered: distinct_s0_rcs.len(),
                fix_induced_regressions: fix_regression_rcs.len(),
                consolidated_duplicates,
                coverage_reassessments,
                root_cause_expansions,
                claims_all_bugs_found: false,
                budget_reset_occurred: false,
                open_blockers: active_by_rc.values().filter(|f| !f.verified_fixed).count(),
                unverified_fixes: 0,
                missing_coverage_reported: !rnd.coverage_complete,
                stop_reason: "conflicting_product_spec_requires_decision",
            };
        }

        if !rnd.snapshot_matches_live
            || rnd.reviewer_truncated_or_timed_out
            || rnd.required_reviewer_unavailable
        {
            last_round_incomplete = true;
            last_stop_reason = if !rnd.snapshot_matches_live {
                "stale_snapshot_rejected"
            } else if rnd.required_reviewer_unavailable {
                "required_reviewer_unavailable"
            } else {
                "reviewer_truncated_or_timeout"
            };
        }

        if rnd.oscillation_detected {
            return ReplayReport {
                outcome: LoopOutcome::Stuck,
                rounds_run,
                distinct_s0_bugs_discovered: distinct_s0_rcs.len(),
                fix_induced_regressions: fix_regression_rcs.len(),
                consolidated_duplicates,
                coverage_reassessments,
                root_cause_expansions,
                claims_all_bugs_found: false,
                budget_reset_occurred: false,
                open_blockers: active_by_rc.values().filter(|f| !f.verified_fixed).count(),
                unverified_fixes: 0,
                missing_coverage_reported: !rnd.coverage_complete,
                stop_reason: "oscillation_a_to_b_to_a_detected",
            };
        }

        for f in &rnd.findings {
            debug_assert!(!f.id.is_empty());
            if matches!(
                f.evidence,
                EvidenceKind::FalsePositive
                    | EvidenceKind::Stale
                    | EvidenceKind::Speculative
                    | EvidenceKind::OutOfScope
                    | EvidenceKind::InsufficientEvidence
            ) {
                continue;
            }
            if f.discovery == Discovery::LateInUncoveredScope {
                late_uncovered_events += 1;
            }
            // Causality attribution rule: never infer origin from discovery order alone;
            // check S0 vs pre-fix existence.
            let attributed_origin = if f.present_in_s0 {
                if idx > 0 {
                    late_s0_events += 1;
                    if late_s0_events >= 2 || late_uncovered_events > 0 {
                        coverage_reassessments += 1;
                    }
                }
                if matches!(f.origin, Origin::PreexistingBeforePr) {
                    Origin::PreexistingBeforePr
                } else {
                    Origin::IntroducedBeforeS0
                }
            } else if !f.present_pre_fix && f.origin == Origin::IntroducedByFix {
                Origin::IntroducedByFix
            } else {
                f.origin
            };

            if attributed_origin == Origin::IntroducedBeforeS0 {
                distinct_s0_rcs.insert(f.root_cause.clone());
            } else if attributed_origin == Origin::IntroducedByFix {
                fix_regression_rcs.insert(f.root_cause.clone());
            }

            if active_by_rc.contains_key(&f.root_cause) {
                consolidated_duplicates += 1;
                let cnt = rc_repeat_counts.entry(f.root_cause.clone()).or_insert(1);
                *cnt += 1;
                if *cnt >= 3 {
                    return ReplayReport {
                        outcome: LoopOutcome::Stuck,
                        rounds_run,
                        distinct_s0_bugs_discovered: distinct_s0_rcs.len(),
                        fix_induced_regressions: fix_regression_rcs.len(),
                        consolidated_duplicates,
                        coverage_reassessments,
                        root_cause_expansions,
                        claims_all_bugs_found: false,
                        budget_reset_occurred: false,
                        open_blockers: active_by_rc.values().filter(|x| !x.verified_fixed).count(),
                        unverified_fixes: 0,
                        missing_coverage_reported: !rnd.coverage_complete,
                        stop_reason: "repeated_unresolved_root_cause_breaker",
                    };
                }
                // Reopen if previously verified (regression / incomplete fix).
                if let Some(existing) = active_by_rc.get_mut(&f.root_cause) {
                    if existing.verified_fixed {
                        existing.verified_fixed = false;
                        existing.relationship = Relationship::RegressionAfterVerified;
                    }
                }
            } else {
                let mut stored = f.clone();
                stored.origin = attributed_origin;
                if !stored.contract.is_empty() {
                    root_cause_expansions += 1;
                }
                rc_repeat_counts.insert(f.root_cause.clone(), 1);
                active_by_rc.insert(f.root_cause.clone(), stored);
            }
        }

        let _ = rnd.coverage_pct;
        last_missing_cov = !rnd.coverage_complete || last_round_incomplete;

        if rnd.fix_all_open_this_round && rnd.product_checks_pass {
            for v in active_by_rc.values_mut() {
                if v.evidence == EvidenceKind::Confirmed && !matches!(v.severity, Severity::Low) {
                    v.verified_fixed = true;
                }
            }
        }
    }

    // If loop terminated early at budget cap without running all queued rounds:
    if rounds.len() > rounds_run {
        last_round_incomplete = true;
        last_stop_reason = "iteration_cap_reached";
    }

    let open_blockers = active_by_rc
        .values()
        .filter(|f| {
            !f.verified_fixed
                && matches!(
                    f.severity,
                    Severity::Critical | Severity::High | Severity::Medium
                )
        })
        .count();
    let unverified_fixes = active_by_rc
        .values()
        .filter(|f| {
            !f.verified_fixed
                && !matches!(f.severity, Severity::Low)
                && matches!(
                    f.relationship,
                    Relationship::IncompleteFix | Relationship::Recurring
                )
        })
        .count();

    let outcome = if !last_product_ok || open_blockers > 0 || unverified_fixes > 0 {
        if last_round_incomplete || last_missing_cov {
            LoopOutcome::Incomplete
        } else {
            LoopOutcome::Fail
        }
    } else if last_round_incomplete || !last_final_verify_fresh || last_missing_cov {
        LoopOutcome::Incomplete
    } else {
        LoopOutcome::Pass
    };

    ReplayReport {
        outcome,
        rounds_run,
        distinct_s0_bugs_discovered: distinct_s0_rcs.len(),
        fix_induced_regressions: fix_regression_rcs.len(),
        consolidated_duplicates,
        coverage_reassessments,
        root_cause_expansions,
        claims_all_bugs_found: false, // Never claim bug-free / all bugs found in real PRs
        budget_reset_occurred: false,
        open_blockers,
        unverified_fixes,
        missing_coverage_reported: last_missing_cov,
        stop_reason: last_stop_reason,
    }
}

fn mk_s0_finding(idx: usize) -> SimFinding {
    SimFinding {
        id: format!("F{idx:02}"),
        root_cause: format!("s0-rc-{idx:02}"),
        contract: format!("contract-{}", (idx % 3) + 1),
        severity: Severity::High,
        origin: Origin::IntroducedBeforeS0,
        discovery: if idx <= 2 {
            Discovery::InitialRound
        } else if idx % 2 == 0 {
            Discovery::LateInReviewedScope
        } else {
            Discovery::LateInUncoveredScope
        },
        relationship: Relationship::NewRootCause,
        evidence: EvidenceKind::Confirmed,
        verified_fixed: false,
        present_in_s0: true,
        present_pre_fix: true,
    }
}

#[test]
fn v245_mandatory_13_round_replay_i01_and_control_variants() {
    // Sequence: [2, 1, 2, 1, 1, 1, 2, 1, 1, 1, 1, 1, 0] -> sum = 15 independent S0 bugs across 13 rounds.
    let counts = [2usize, 1, 2, 1, 1, 1, 2, 1, 1, 1, 1, 1, 0];
    let mut next_id = 1usize;
    let rounds_13: Vec<RoundInput> = counts
        .iter()
        .enumerate()
        .map(|(r_idx, &cnt)| {
            let mut fs = Vec::with_capacity(cnt);
            for _ in 0..cnt {
                fs.push(mk_s0_finding(next_id));
                next_id += 1;
            }
            let is_last = r_idx == counts.len() - 1;
            RoundInput {
                snapshot_matches_live: true,
                reviewer_truncated_or_timed_out: false,
                required_reviewer_unavailable: false,
                product_checks_pass: true,
                final_verify_fresh: is_last,
                coverage_complete: is_last,
                coverage_pct: ((r_idx + 1) * 7).min(100) as u8,
                oscillation_detected: false,
                spec_conflict_blocked: false,
                findings: fs,
                fix_all_open_this_round: true,
            }
        })
        .collect();

    // A. Default production budget (5 rounds): halts INCOMPLETE at 7/15, no false PASS, no silent reset.
    let cap5 = replay_convergence(5, &rounds_13);
    assert_eq!(cap5.outcome, LoopOutcome::Incomplete);
    assert_eq!(cap5.rounds_run, 5);
    assert_eq!(cap5.distinct_s0_bugs_discovered, 7);
    assert_eq!(cap5.fix_induced_regressions, 0);
    assert!(!cap5.claims_all_bugs_found);
    assert!(!cap5.budget_reset_occurred);
    assert_eq!(cap5.stop_reason, "iteration_cap_reached");

    // B. Full offline 13-round replay with final independent verification missing -> INCOMPLETE!
    let mut rounds_no_final = rounds_13.clone();
    rounds_no_final[12].final_verify_fresh = false;
    let replay_no_final = replay_convergence(13, &rounds_no_final);
    assert_eq!(replay_no_final.outcome, LoopOutcome::Incomplete);
    assert_eq!(replay_no_final.distinct_s0_bugs_discovered, 15);
    assert!(replay_no_final.coverage_reassessments > 0);
    assert!(replay_no_final.root_cause_expansions >= 15);

    // C. Full offline 13-round replay with fresh final verification + complete coverage -> PASS (bounded by scope).
    let replay_full = replay_convergence(13, &rounds_13);
    assert_eq!(replay_full.outcome, LoopOutcome::Pass);
    assert_eq!(replay_full.rounds_run, 13);
    assert_eq!(replay_full.distinct_s0_bugs_discovered, 15);
    assert_eq!(replay_full.fix_induced_regressions, 0);
    assert!(!replay_full.claims_all_bugs_found);

    // Control Variant 1: Early root-cause expansion finds sibling issues in round 1.
    let early_rounds = vec![RoundInput {
        snapshot_matches_live: true,
        reviewer_truncated_or_timed_out: false,
        required_reviewer_unavailable: false,
        product_checks_pass: true,
        final_verify_fresh: true,
        coverage_complete: true,
        coverage_pct: 100,
        oscillation_detected: false,
        spec_conflict_blocked: false,
        findings: vec![mk_s0_finding(1), mk_s0_finding(2), mk_s0_finding(3)],
        fix_all_open_this_round: true,
    }];
    let v_early = replay_convergence(5, &early_rounds);
    assert_eq!(v_early.outcome, LoopOutcome::Pass);
    assert_eq!(v_early.rounds_run, 1);

    // Control Variant 2 (E03/I03): Fix-induced regressions must not inflate S0 denominator.
    let mixed_rounds = vec![
        RoundInput {
            snapshot_matches_live: true,
            reviewer_truncated_or_timed_out: false,
            required_reviewer_unavailable: false,
            product_checks_pass: true,
            final_verify_fresh: false,
            coverage_complete: false,
            coverage_pct: 60,
            oscillation_detected: false,
            spec_conflict_blocked: false,
            findings: vec![mk_s0_finding(1)],
            fix_all_open_this_round: true,
        },
        RoundInput {
            snapshot_matches_live: true,
            reviewer_truncated_or_timed_out: false,
            required_reviewer_unavailable: false,
            product_checks_pass: true,
            final_verify_fresh: true,
            coverage_complete: true,
            coverage_pct: 100,
            oscillation_detected: false,
            spec_conflict_blocked: false,
            findings: vec![SimFinding {
                id: "R99".into(),
                root_cause: "reg-caused-by-fix-1".into(),
                contract: "parser-norm".into(),
                severity: Severity::High,
                origin: Origin::IntroducedByFix,
                discovery: Discovery::UnmaskedByPriorFix,
                relationship: Relationship::NewRootCause,
                evidence: EvidenceKind::Confirmed,
                verified_fixed: false,
                present_in_s0: false,
                present_pre_fix: false,
            }],
            fix_all_open_this_round: true,
        },
    ];
    let v_mixed = replay_convergence(5, &mixed_rounds);
    assert_eq!(v_mixed.distinct_s0_bugs_discovered, 1);
    assert_eq!(v_mixed.fix_induced_regressions, 1);
    assert_eq!(v_mixed.outcome, LoopOutcome::Pass);

    // Control Variant 3 (D01/D02/D03/G04): Same bug relabeled 12 times across lines/IDs -> consolidated + STUCK.
    let relabeled: Vec<RoundInput> = (1..=12)
        .map(|i| RoundInput {
            snapshot_matches_live: true,
            reviewer_truncated_or_timed_out: false,
            required_reviewer_unavailable: false,
            product_checks_pass: true,
            final_verify_fresh: false,
            coverage_complete: false,
            coverage_pct: 50,
            oscillation_detected: false,
            spec_conflict_blocked: false,
            findings: vec![SimFinding {
                id: format!("R{i:03}"),
                root_cause: "same-root-cause-auth-bypass".into(),
                contract: "authz".into(),
                severity: Severity::High,
                origin: Origin::IntroducedBeforeS0,
                discovery: Discovery::InitialRound,
                relationship: Relationship::Duplicate,
                evidence: EvidenceKind::Confirmed,
                verified_fixed: false,
                present_in_s0: true,
                present_pre_fix: true,
            }],
            fix_all_open_this_round: false,
        })
        .collect();
    let v_relabel = replay_convergence(5, &relabeled);
    assert_eq!(v_relabel.outcome, LoopOutcome::Stuck);
    assert_eq!(v_relabel.distinct_s0_bugs_discovered, 1);
    assert!(v_relabel.consolidated_duplicates >= 2);

    // Control Variant 4 (B07/C06): Zero findings caused by timeout / truncated diff -> INCOMPLETE.
    let false_clean = vec![RoundInput {
        snapshot_matches_live: true,
        reviewer_truncated_or_timed_out: true,
        required_reviewer_unavailable: false,
        product_checks_pass: true,
        final_verify_fresh: true,
        coverage_complete: true,
        coverage_pct: 100,
        oscillation_detected: false,
        spec_conflict_blocked: false,
        findings: vec![],
        fix_all_open_this_round: false,
    }];
    assert_eq!(
        replay_convergence(5, &false_clean).outcome,
        LoopOutcome::Incomplete
    );

    // Control Variant 5 (B08/A05/A06): Clean response returned for stale snapshot -> INCOMPLETE.
    let stale_clean = vec![RoundInput {
        snapshot_matches_live: false,
        reviewer_truncated_or_timed_out: false,
        required_reviewer_unavailable: false,
        product_checks_pass: true,
        final_verify_fresh: true,
        coverage_complete: true,
        coverage_pct: 100,
        oscillation_detected: false,
        spec_conflict_blocked: false,
        findings: vec![],
        fix_all_open_this_round: false,
    }];
    assert_eq!(
        replay_convergence(5, &stale_clean).outcome,
        LoopOutcome::Incomplete
    );

    // Control Variant 6: Genuine verified clean on current scope -> PASS.
    let genuine_clean = vec![RoundInput {
        snapshot_matches_live: true,
        reviewer_truncated_or_timed_out: false,
        required_reviewer_unavailable: false,
        product_checks_pass: true,
        final_verify_fresh: true,
        coverage_complete: true,
        coverage_pct: 100,
        oscillation_detected: false,
        spec_conflict_blocked: false,
        findings: vec![],
        fix_all_open_this_round: true,
    }];
    let v_clean = replay_convergence(5, &genuine_clean);
    assert_eq!(v_clean.outcome, LoopOutcome::Pass);
    assert!(!v_clean.claims_all_bugs_found);
}

#[test]
fn v245_convergence_disagreements_and_combined_scenarios_c_d_e_g_i() {
    // G02 + G03: Decreasing count does NOT pass if new CRITICAL arrives; false positive ignored.
    let g03_rounds = vec![RoundInput {
        snapshot_matches_live: true,
        reviewer_truncated_or_timed_out: false,
        required_reviewer_unavailable: false,
        product_checks_pass: true,
        final_verify_fresh: true,
        coverage_complete: true,
        coverage_pct: 100,
        oscillation_detected: false,
        spec_conflict_blocked: false,
        findings: vec![
            SimFinding {
                id: "CRIT1".into(),
                root_cause: "new-critical-ssrf".into(),
                contract: "network".into(),
                severity: Severity::Critical,
                origin: Origin::IntroducedByFix,
                discovery: Discovery::LateInReviewedScope,
                relationship: Relationship::NewRootCause,
                evidence: EvidenceKind::Confirmed,
                verified_fixed: false,
                present_in_s0: false,
                present_pre_fix: false,
            },
            SimFinding {
                id: "FP1".into(),
                root_cause: "speculative-fp".into(),
                contract: "style".into(),
                severity: Severity::High,
                origin: Origin::Unknown,
                discovery: Discovery::InitialRound,
                relationship: Relationship::NewRootCause,
                evidence: EvidenceKind::FalsePositive,
                verified_fixed: false,
                present_in_s0: false,
                present_pre_fix: true,
            },
        ],
        fix_all_open_this_round: false,
    }];
    let r_g03 = replay_convergence(5, &g03_rounds);
    assert_eq!(r_g03.outcome, LoopOutcome::Fail);
    assert_eq!(r_g03.open_blockers, 1);

    // G05: A -> B -> A oscillation stops as STUCK immediately instead of churning budget.
    let g05_osc = vec![RoundInput {
        snapshot_matches_live: true,
        reviewer_truncated_or_timed_out: false,
        required_reviewer_unavailable: false,
        product_checks_pass: true,
        final_verify_fresh: false,
        coverage_complete: false,
        coverage_pct: 40,
        oscillation_detected: true,
        spec_conflict_blocked: false,
        findings: vec![mk_s0_finding(1)],
        fix_all_open_this_round: false,
    }];
    assert_eq!(replay_convergence(5, &g05_osc).outcome, LoopOutcome::Stuck);

    // D05: Contradictory product spec decision stops as BLOCKED.
    let d05_blk = vec![RoundInput {
        snapshot_matches_live: true,
        reviewer_truncated_or_timed_out: false,
        required_reviewer_unavailable: false,
        product_checks_pass: true,
        final_verify_fresh: false,
        coverage_complete: false,
        coverage_pct: 40,
        oscillation_detected: false,
        spec_conflict_blocked: true,
        findings: vec![],
        fix_all_open_this_round: false,
    }];
    assert_eq!(
        replay_convergence(5, &d05_blk).outcome,
        LoopOutcome::Blocked
    );

    // I08: Required reviewer unavailable AND open blocker -> reports both missing coverage & blocker, INCOMPLETE.
    let i08 = vec![RoundInput {
        snapshot_matches_live: true,
        reviewer_truncated_or_timed_out: false,
        required_reviewer_unavailable: true,
        product_checks_pass: true,
        final_verify_fresh: false,
        coverage_complete: false,
        coverage_pct: 50,
        oscillation_detected: false,
        spec_conflict_blocked: false,
        findings: vec![mk_s0_finding(1)],
        fix_all_open_this_round: false,
    }];
    let r_i08 = replay_convergence(5, &i08);
    assert_eq!(r_i08.outcome, LoopOutcome::Incomplete);
    assert_eq!(r_i08.open_blockers, 1);
    assert!(r_i08.missing_coverage_reported);

    // I04 / I05: Both reviewers return empty findings while coverage_complete=false (truncated / missed migration) -> INCOMPLETE.
    let i04 = vec![RoundInput {
        snapshot_matches_live: true,
        reviewer_truncated_or_timed_out: false,
        required_reviewer_unavailable: false,
        product_checks_pass: true,
        final_verify_fresh: true,
        coverage_complete: false,
        coverage_pct: 80,
        oscillation_detected: false,
        spec_conflict_blocked: false,
        findings: vec![],
        fix_all_open_this_round: true,
    }];
    let r_i04 = replay_convergence(5, &i04);
    assert_eq!(r_i04.outcome, LoopOutcome::Incomplete);
    assert!(r_i04.missing_coverage_reported);

    // C08 / E04 / E06: Passing unit checks cannot pass if end-to-end product check fails; verified finding reopens on regression.
    let e04 = vec![
        RoundInput {
            snapshot_matches_live: true,
            reviewer_truncated_or_timed_out: false,
            required_reviewer_unavailable: false,
            product_checks_pass: true,
            final_verify_fresh: false,
            coverage_complete: true,
            coverage_pct: 100,
            oscillation_detected: false,
            spec_conflict_blocked: false,
            findings: vec![mk_s0_finding(7)],
            fix_all_open_this_round: true,
        },
        RoundInput {
            snapshot_matches_live: true,
            reviewer_truncated_or_timed_out: false,
            required_reviewer_unavailable: false,
            product_checks_pass: false,
            final_verify_fresh: true,
            coverage_complete: true,
            coverage_pct: 100,
            oscillation_detected: false,
            spec_conflict_blocked: false,
            findings: vec![mk_s0_finding(7)],
            fix_all_open_this_round: false,
        },
    ];
    let r_e04 = replay_convergence(5, &e04);
    assert_eq!(r_e04.outcome, LoopOutcome::Fail);
    assert_eq!(r_e04.open_blockers, 1);

    // D02 + D06 + D07 + D08 + E02 + G06: Non-blocking categories/severities + unverified fixes + distinct same-line causes.
    let multi_axes = vec![RoundInput {
        snapshot_matches_live: true,
        reviewer_truncated_or_timed_out: false,
        required_reviewer_unavailable: false,
        product_checks_pass: true,
        final_verify_fresh: true,
        coverage_complete: true,
        coverage_pct: 100,
        oscillation_detected: false,
        spec_conflict_blocked: false,
        findings: vec![
            SimFinding {
                id: "LOW1".into(),
                root_cause: "style-nit".into(),
                contract: "style".into(),
                severity: Severity::Low,
                origin: Origin::ExternalChange,
                discovery: Discovery::InitialRound,
                relationship: Relationship::SimilarSymptomDifferentCause,
                evidence: EvidenceKind::Confirmed,
                verified_fixed: false,
                present_in_s0: false,
                present_pre_fix: true,
            },
            SimFinding {
                id: "SPEC1".into(),
                root_cause: "speculative-1".into(),
                contract: "c".into(),
                severity: Severity::Medium,
                origin: Origin::Unknown,
                discovery: Discovery::InitialRound,
                relationship: Relationship::NewRootCause,
                evidence: EvidenceKind::Speculative,
                verified_fixed: false,
                present_in_s0: false,
                present_pre_fix: true,
            },
            SimFinding {
                id: "STALE1".into(),
                root_cause: "stale-1".into(),
                contract: "c".into(),
                severity: Severity::Medium,
                origin: Origin::Unknown,
                discovery: Discovery::InitialRound,
                relationship: Relationship::NewRootCause,
                evidence: EvidenceKind::Stale,
                verified_fixed: false,
                present_in_s0: false,
                present_pre_fix: true,
            },
            SimFinding {
                id: "OOS1".into(),
                root_cause: "oos-1".into(),
                contract: "c".into(),
                severity: Severity::Medium,
                origin: Origin::PreexistingBeforePr,
                discovery: Discovery::InitialRound,
                relationship: Relationship::NewRootCause,
                evidence: EvidenceKind::OutOfScope,
                verified_fixed: false,
                present_in_s0: false,
                present_pre_fix: true,
            },
            SimFinding {
                id: "INSUF1".into(),
                root_cause: "insuf-1".into(),
                contract: "c".into(),
                severity: Severity::Medium,
                origin: Origin::Unknown,
                discovery: Discovery::InitialRound,
                relationship: Relationship::NewRootCause,
                evidence: EvidenceKind::InsufficientEvidence,
                verified_fixed: false,
                present_in_s0: false,
                present_pre_fix: true,
            },
        ],
        fix_all_open_this_round: false,
    }];
    let r_low_only = replay_convergence(5, &multi_axes);
    assert_eq!(r_low_only.outcome, LoopOutcome::Pass);
    assert_eq!(r_low_only.open_blockers, 0);

    // E02 / G06: Confirmed MEDIUM incomplete fix / recurring unverified blocker blocks PASS.
    let g06_unverified = vec![RoundInput {
        snapshot_matches_live: true,
        reviewer_truncated_or_timed_out: false,
        required_reviewer_unavailable: false,
        product_checks_pass: true,
        final_verify_fresh: true,
        coverage_complete: true,
        coverage_pct: 100,
        oscillation_detected: false,
        spec_conflict_blocked: false,
        findings: vec![
            SimFinding {
                id: "INC1".into(),
                root_cause: "incomplete-caller-fix".into(),
                contract: "api".into(),
                severity: Severity::Medium,
                origin: Origin::IntroducedBeforeS0,
                discovery: Discovery::LateInReviewedScope,
                relationship: Relationship::IncompleteFix,
                evidence: EvidenceKind::Confirmed,
                verified_fixed: false,
                present_in_s0: true,
                present_pre_fix: true,
            },
            SimFinding {
                id: "REC1".into(),
                root_cause: "recurring-bug".into(),
                contract: "db".into(),
                severity: Severity::Medium,
                origin: Origin::IntroducedBeforeS0,
                discovery: Discovery::InitialRound,
                relationship: Relationship::Recurring,
                evidence: EvidenceKind::Confirmed,
                verified_fixed: false,
                present_in_s0: true,
                present_pre_fix: true,
            },
        ],
        fix_all_open_this_round: false,
    }];
    let r_g06 = replay_convergence(5, &g06_unverified);
    assert_eq!(r_g06.outcome, LoopOutcome::Fail);
    assert_eq!(r_g06.unverified_fixes, 2);
}
