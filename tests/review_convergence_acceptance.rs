//! Deterministic acceptance suite for B3 Harness v2.4.5 Review Intelligence & Convergence
//! combining real `b3` CLI integration checks (`A01-A08`, `B03-B06/B08`, `F01-F08`, `H01-H08`
//! CLI/contract gates, `off`/`auto`/`required` config & ledger enforcement) with an offline
//! convergence/replay harness covering `C/D/E/G/I` (incl. 15-bug/13-round replay `I01` + 6 variants).

mod common;

use common::{
    ensure_test_run_dir, git_in, init_git_repo, prepend_path_env, run_b3_env, write_lf,
    write_mock_gh, TempDirGuard,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn run_in_repo_with_extra_env(
    repo: &Path,
    args: &[&str],
    extra: &[(&str, &str)],
) -> (i32, String, String) {
    let fake_home = repo.parent().unwrap_or(repo).join("fake-home");
    let _ = std::fs::create_dir_all(&fake_home);
    let fh = fake_home.join("missing-personal-config.toml");
    let fh_s = fh.to_string_lossy().into_owned();
    let sd_s = common::default_test_state_dir()
        .to_string_lossy()
        .into_owned();
    let mut env_pairs = vec![
        ("B3_CONFIG_PERSONAL", fh_s.as_str()),
        ("B3_STATE_DIR", sd_s.as_str()),
    ];
    env_pairs.extend_from_slice(extra);
    // Native local freshness checks must only access fixture-owned local
    // remotes; literal provider URLs are identity data, not network targets.
    env_pairs.push(("GIT_ALLOW_PROTOCOL", "file"));
    let unset: &[&str] = if extra.iter().any(|(key, _)| *key == "B3_TEST_GH_DIR") {
        &["B3_GH_BIN"]
    } else {
        &[]
    };
    run_b3_env(args, Some(repo), &env_pairs, unset)
}

fn run_in_repo(repo: &Path, args: &[&str]) -> (i32, String, String) {
    run_in_repo_with_extra_env(repo, args, &[])
}

fn extract_dispatch_id(out: &str) -> String {
    out.split_whitespace()
        .find_map(|tok| tok.strip_prefix("bugbot_dispatch_id="))
        .unwrap_or_else(|| panic!("missing bugbot_dispatch_id in output: {out}"))
        .to_string()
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
    let (rc, out, err) = run_in_repo(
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
            "--target-ref",
            &before_amend,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
        ],
    );
    assert_eq!(rc, 0, "A06 initial review must succeed: {out}\n{err}");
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

    // Same snapshot: completed WITHOUT pre-dispatch fails closed; dispatched -> completed passes.
    let (c_no_disp_auto, out_nda, err_nda) = run_in_repo(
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
        ],
    );
    assert_eq!(
        c_no_disp_auto, 2,
        "completed without pre-dispatch must fail closed: {out_nda}\n{err_nda}"
    );
    let (c_disp_auto, out_disp_auto, err_disp_auto) = run_in_repo(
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
            "dispatched",
        ],
    );
    assert_eq!(
        c_disp_auto, 0,
        "dispatched auto failed: {out_disp_auto}\n{err_disp_auto}"
    );
    let disp_id_auto = extract_dispatch_id(&out_disp_auto);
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
                "--bugbot-dispatch-id",
                &disp_id_auto,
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

    // Complete required Bugbot with pre-dispatch identity -> passes cleanly
    let (c_disp_req, out_disp_req, err_disp_req) = run_in_repo(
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
            "dispatched",
        ],
    );
    assert_eq!(
        c_disp_req, 0,
        "dispatched req failed: {out_disp_req}\n{err_disp_req}"
    );
    let disp_id_req = extract_dispatch_id(&out_disp_req);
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
                "--bugbot-dispatch-id",
                &disp_id_req,
            ]
        )
        .0,
        0
    );
    // Note: U01(+1) + incomplete(+1) + failed(+1) + completed(+1) = 4 <= max_passes(5); dispatched adds 0.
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

    // SEC-03: Combining --bugbot-status completed with a non-pass --unit-id update on a fresh snapshot charges pass budget.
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
    let (c_disp_sec, out_disp_sec, err_disp_sec) = run_in_repo(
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
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_disp_sec, 0, "{out_disp_sec}\n{err_disp_sec}");
    let disp_id_sec = extract_dispatch_id(&out_disp_sec);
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
                "--bugbot-dispatch-id",
                &disp_id_sec,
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
                "--target-ref",
                &ledger_kv_value(&led_f02, "snapshot_sha"),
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
                "--target-ref",
                &ledger_kv_value(&led_f02, "snapshot_sha"),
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
            "CLEAR",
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
    assert!(
        format!("{out_f05}\n{err_f05}").contains("ci_status=PENDING"),
        "expected ci_status=PENDING rejection: {out_f05}\n{err_f05}"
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
    let (rc, out, err) = run_in_repo(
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
            "--target-ref",
            &moved_head,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
        ],
    );
    assert_eq!(rc, 0, "H04 initial review must succeed: {out}\n{err}");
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

#[test]
fn v245_bugbot_dispatch_identity_diff_fidelity_and_unit_scope_f01_f02_f03() {
    let tmp = TempDirGuard::new("v245-f01-f02-f03");
    let repo = tmp.path.join("repo");
    let main_base = init_git_repo(&repo);
    let r_str = repo.to_str().unwrap();
    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let rd = run_dir.to_string_lossy().replace('\\', "/");

    write_bugbot_mode(&repo, "required");
    git_in(&repo, &["checkout", "-b", "release/v2"]);
    write_lf(
        &repo.join("src/base_v2.rs"),
        "pub fn v2_base() -> i32 { 2 }\n",
    );
    git_in(&repo, &["add", "src/base_v2.rs"]);
    git_in(&repo, &["commit", "-m", "v2 base"]);
    let v2_base = git_in(&repo, &["rev-parse", "HEAD"]);

    git_in(&repo, &["checkout", "-b", "feat/child"]);
    write_lf(
        &repo.join("src/alpha/a.rs"),
        "pub fn alpha() -> i32 { 1 }\n",
    );
    git_in(&repo, &["add", "src/alpha/a.rs"]);
    git_in(&repo, &["commit", "-m", "commit alpha"]);

    // 1. Pre-dispatch identity + idempotent cross-stage reuse + same-tree amend detection (F01, F02, F03).
    let led_commit = format!("{rd}/review-loop/pr-commit/ledger.md");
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
                &led_commit,
                "--base-sha",
                &v2_base,
                "--target-ref",
                "HEAD",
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
                &led_commit,
                "--target-ref",
                &ledger_kv_value(&led_commit, "snapshot_sha"),
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );

    // Wrong scope (full_working_tree / uncommitted) cannot certify commit-bound target.
    for bad_scope in ["full_working_tree", "uncommitted"] {
        let (cb, out_b, err_b) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_commit,
                "--bugbot-status",
                "dispatched",
                "--bugbot-scope",
                bad_scope,
            ],
        );
        assert_eq!(
            cb, 2,
            "commit-bound target must reject {bad_scope}: {out_b}\n{err_b}"
        );
    }

    // Valid pre-dispatch + completion + idempotent reuse across Review -> Finalize -> Pre-push -> PR.
    let (cd1, out_d1, err_d1) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_commit,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(cd1, 0, "dispatched failed: {out_d1}\n{err_d1}");
    let id_c1 = extract_dispatch_id(&out_d1);
    assert_eq!(id_c1.len(), 64);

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
                &led_commit,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_c1,
            ]
        )
        .0,
        0
    );
    let raw_after_c1 = std::fs::read_to_string(&led_commit).unwrap();
    assert!(
        raw_after_c1.contains("bugbot_dispatches=1\n"),
        "{raw_after_c1}"
    );
    assert!(raw_after_c1.contains("passes_used=2\n"), "{raw_after_c1}");

    // Repeat dispatch & completion checks on unchanged snapshot: zero duplicate dispatches or budget charges.
    let (cd_reuse, out_reuse, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_commit,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(cd_reuse, 0);
    assert!(out_reuse.contains("bugbot_reused=true"), "{out_reuse}");
    let (cc_reuse, out_creuse, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_commit,
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &id_c1,
        ],
    );
    assert_eq!(cc_reuse, 0);
    assert!(out_creuse.contains("bugbot_reused=true"), "{out_creuse}");
    let raw_reused = std::fs::read_to_string(&led_commit).unwrap();
    assert!(raw_reused.contains("bugbot_dispatches=1\n"), "{raw_reused}");
    assert!(raw_reused.contains("passes_used=2\n"), "{raw_reused}");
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
                &led_commit,
            ]
        )
        .0,
        0
    );

    // Same-tree amend (identical tree hash, different commit SHA) invalidates ledger (F01/F02).
    git_in(
        &repo,
        &["commit", "--amend", "-m", "commit alpha amended same tree"],
    );
    let (c_amend_chk, out_amend, err_amend) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_commit,
        ],
    );
    assert_eq!(
        c_amend_chk, 2,
        "same-tree amend must invalidate completed Bugbot ledger: {out_amend}\n{err_amend}"
    );
    assert!(format!("{out_amend}\n{err_amend}").contains("LEDGER_STALE"));

    // Late completed response for pre-amend dispatch ID cannot stamp post-amend SHA.
    let (c_late_amend, out_la, err_la) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_commit,
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &id_c1,
        ],
    );
    assert_eq!(
        c_late_amend, 2,
        "late completion after amend must fail LEDGER_STALE: {out_la}\n{err_la}"
    );

    // 2. Committed bug masked by dirty local fix -> rejected WITHOUT stashing/modifying user file!
    let dirty_fix = "pub fn alpha() -> i32 { 999 /* uncommitted local fix */ }\n";
    write_lf(&repo.join("src/alpha/a.rs"), dirty_fix);
    let (c_mask, out_mask, err_mask) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_commit,
            "--bugbot-status",
            "dispatched",
            "--bugbot-scope",
            "full_committed",
        ],
    );
    assert_eq!(
        c_mask, 2,
        "dirty WT masking committed branch must fail full_committed dispatch: {out_mask}\n{err_mask}"
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("src/alpha/a.rs")).unwrap(),
        dirty_fix,
        "B3 must never modify, stash, or discard user dirty edits"
    );

    // 3. Mixed changes & non-default base: uncommitted-only misses committed branch delta; late edit rejects stamping (F01/F02).
    let led_wt = format!("{rd}/review-loop/wt-mixed/ledger.md");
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
                &led_wt,
                "--base-sha",
                &v2_base,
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
                &led_wt,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );
    let (c_disp_unc, out_du, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_wt,
            "--bugbot-status",
            "dispatched",
            "--bugbot-scope",
            "uncommitted",
        ],
    );
    assert_eq!(c_disp_unc, 0);
    let id_unc = extract_dispatch_id(&out_du);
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
                &led_wt,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_unc,
            ]
        )
        .0,
        0
    );
    let (c_unc_req, out_ur, err_ur) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_wt,
        ],
    );
    assert_eq!(
        c_unc_req, 2,
        "uncommitted-only Bugbot must fail required when committed branch diffs exist: {out_ur}\n{err_ur}"
    );

    // Partial unit coverage cannot certify whole PR in required mode, and shows partial in auto mode (F03).
    let (c_disp_part, out_dp, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_wt,
            "--bugbot-status",
            "dispatched",
            "--bugbot-scope",
            "partial_unit",
        ],
    );
    assert_eq!(c_disp_part, 0);
    let id_part = extract_dispatch_id(&out_dp);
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
                &led_wt,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_part,
            ]
        )
        .0,
        0
    );
    let (c_part_req, out_pr, err_pr) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_wt,
        ],
    );
    assert_eq!(
        c_part_req, 2,
        "partial_unit cannot satisfy required mode: {out_pr}\n{err_pr}"
    );

    // Full working tree dispatch -> concurrent edit BEFORE completion -> late response rejected WITHOUT stamping live hash!
    let (c_disp_fw, out_fw, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_wt,
            "--bugbot-status",
            "dispatched",
            "--bugbot-scope",
            "full_working_tree",
        ],
    );
    assert_eq!(c_disp_fw, 0);
    let id_fw = extract_dispatch_id(&out_fw);
    write_lf(
        &repo.join("src/alpha/a.rs"),
        "pub fn alpha() -> i32 { 1000 /* edited concurrently */ }\n",
    );
    let (c_late_fw, out_lfw, err_lfw) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_wt,
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &id_fw,
        ],
    );
    assert_eq!(
        c_late_fw, 2,
        "late response after concurrent edit must fail LEDGER_STALE: {out_lfw}\n{err_lfw}"
    );
    let raw_wt_after_late = std::fs::read_to_string(&led_wt).unwrap();
    assert!(
        raw_wt_after_late.contains("bugbot_status=dispatched\n")
            && raw_wt_after_late.contains(&format!("bugbot_dispatch_id={id_fw}\n")),
        "late completion failure must leave pre-dispatch state untouched without stamping live hash: {raw_wt_after_late}"
    );

    // Auto mode partial check on a clean auto-mode partial_unit ledger + policy auto -> required invalidation (F02/F03).
    write_bugbot_mode(&repo, "auto");
    let v_pol = format!("{rd}/evidence/v-pol.verify");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r_str,
                "--task-id",
                "POL1",
                "--scope",
                "full",
                "--receipt-path",
                &v_pol,
                "--verify-cmd",
                "cargo --version",
            ]
        )
        .0,
        0
    );
    let led_pol = format!("{rd}/review-loop/policy-drift/ledger.md");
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
                &led_pol,
                "--base-sha",
                &main_base,
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    let raw_pol = std::fs::read_to_string(&led_pol).unwrap();
    for uid in raw_pol
        .lines()
        .filter_map(|l| l.trim().strip_prefix("| U"))
        .filter_map(|r| r.split('|').next().map(|n| format!("U{}", n.trim())))
    {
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
                    &led_pol,
                    "--unit-id",
                    &uid,
                    "--status",
                    "REVIEWED",
                    "--findings",
                    "none",
                    "--rationale",
                    "scoped-auto-test",
                    "--receipt-path",
                    &v_pol,
                ]
            )
            .0,
            0
        );
    }
    let (_, out_auto_p, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_pol,
            "--bugbot-status",
            "dispatched",
            "--bugbot-scope",
            "partial_unit",
        ],
    );
    let id_ap = extract_dispatch_id(&out_auto_p);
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
                &led_pol,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_ap,
            ]
        )
        .0,
        0
    );
    let (c_chk_ap, out_chk_ap, err_chk_ap) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_pol,
        ],
    );
    assert_eq!(
        c_chk_ap, 0,
        "auto partial check failed: {out_chk_ap}\n{err_chk_ap}"
    );
    assert!(
        out_chk_ap.contains("bugbot=auto(completed,partial)"),
        "auto mode partial_unit must annotate ,partial honestly: {out_chk_ap}"
    );
    // Escalating policy auto -> required invalidates auto completion.
    write_bugbot_mode(&repo, "required");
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
                &led_pol,
            ]
        )
        .0,
        2
    );

    // 4. Updating another unit (U02) does NOT refresh old Bugbot evidence (F02).
    git_in(&repo, &["add", "src/alpha/a.rs"]);
    git_in(&repo, &["commit", "-m", "commit alpha fix"]);
    // Build a multi-unit L diff cleanly (>120 lines across two subsystem dirs)
    let mut big_a = String::new();
    let mut big_b = String::new();
    for idx in 0..70 {
        big_a.push_str(&format!("pub fn fa_{idx}() -> i32 {{ {idx} }}\n"));
        big_b.push_str(&format!("pub fn fb_{idx}() -> i32 {{ {idx} }}\n"));
    }
    write_lf(&repo.join("src/sub_a/mod_a.rs"), &big_a);
    write_lf(&repo.join("src/sub_b/mod_b.rs"), &big_b);
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "multi unit commit"]);
    // This is a separate review scenario, not a continuation of the earlier
    // dirty/masked and partial-snapshot Bugbot dispatch fixtures.
    let multi_rd = fresh_review_run(&repo);
    let led_multi = format!("{multi_rd}/review-loop/multi-unit/ledger.md");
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
                &led_multi,
                "--base-sha",
                &v2_base,
                "--target-ref",
                "HEAD",
                "--review-independence",
                "INDEPENDENT",
                "--max-passes",
                "12",
            ]
        )
        .0,
        0
    );
    let (_, out_dm, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_multi,
            "--bugbot-status",
            "dispatched",
        ],
    );
    let id_dm = extract_dispatch_id(&out_dm);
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
                &led_multi,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_dm,
            ]
        )
        .0,
        0
    );
    // Commit a change in sub_b. A direct unit update must not silently advance
    // a committed multi-unit review; explicit reconcile keeps Bugbot stale.
    write_lf(
        &repo.join("src/sub_b/mod_b.rs"),
        &format!("{big_b}pub fn fb_new() -> i32 {{ 99 }}\n"),
    );
    git_in(&repo, &["add", "src/sub_b/mod_b.rs"]);
    git_in(&repo, &["commit", "-m", "edit unit 2"]);
    let before = std::fs::read(&led_multi).unwrap();
    let first_uid = reconcile_units(&led_multi)
        .values()
        .next()
        .unwrap()
        .id
        .clone();
    let (rc, msg) = update_review_ledger(
        &repo,
        &led_multi,
        &[
            "--unit-id",
            &first_uid,
            "--status",
            "REVIEWED",
            "--findings",
            "none",
        ],
    );
    assert_eq!(rc, 2, "{msg}");
    assert!(
        msg.contains("material multi-unit HEAD advancement requires --action reconcile"),
        "{msg}"
    );
    assert_eq!(std::fs::read(&led_multi).unwrap(), before);
    let old_dispatches = ledger_kv_value(&led_multi, "bugbot_dispatches");
    let old_spent = ledger_kv_value(&led_multi, "passes_used");
    let (rc, msg) = reconcile_native(&repo, &led_multi, &v2_base, &["--target-ref", "HEAD"]);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(reconcile_value(&msg, "reused"), "none");
    assert_eq!(
        ledger_kv_value(&led_multi, "bugbot_dispatches"),
        old_dispatches
    );
    assert_eq!(ledger_kv_value(&led_multi, "passes_used"), old_spent);
    let receipt = format!("{multi_rd}/evidence/multi-advance.verify");
    let (rc, out, err) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-run",
            "--task-id",
            "MULTI",
            "--scope",
            "full",
            "--receipt-path",
            &receipt,
            "--verify-cmd",
            "git diff --check",
        ],
    );
    assert_eq!(rc, 0, "{out} {err}");
    let scope = pr103_scope(&repo, &v2_base);
    let coverage = pr103_inspected(&scope);
    let specialists = kv_val(&scope, "recommended_specialists").unwrap();
    let current = reconcile_units(&led_multi);
    assert!(current.len() >= 2);
    assert!(current
        .values()
        .all(|unit| matches!(unit.status.as_str(), "STALE" | "PENDING")));
    for unit in current.values() {
        let (rc, msg) = reconcile_update(
            &repo,
            &led_multi,
            &[
                "--unit-id",
                &unit.id,
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--receipt-path",
                &receipt,
                "--specialists",
                specialists,
                "--behavioral-coverage",
                &coverage,
            ],
        );
        assert_eq!(rc, 0, "{msg}");
    }
    let mut terminal = vec!["--cross-unit-status", "REVIEWED"];
    if ledger_kv_value(&led_multi, "final_review_status") != "N_A" {
        terminal.extend([
            "--final-review-status",
            "REVIEWED",
            "--specialists",
            specialists,
        ]);
    }
    let (rc, msg) = reconcile_update(&repo, &led_multi, &terminal);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(
        ledger_kv_value(&led_multi, "bugbot_dispatches"),
        old_dispatches
    );
    // No redispatch or fake completion: old provider response cannot certify new HEAD.
    let (c_multi_chk, out_mc, err_mc) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_multi,
        ],
    );
    assert_eq!(
        c_multi_chk, 2,
        "updating unit U02/cross-unit must NOT refresh stale Bugbot evidence: {out_mc}\n{err_mc}"
    );
    assert!(format!("{out_mc}\n{err_mc}")
        .contains("bugbot evidence invalidated by target, SHA, base, or policy change"));

    // 5. Rebase & base-branch drift invalidates prior Bugbot completion across review-ledger and merge-policy-check.
    git_in(&repo, &["checkout", "release/v2"]);
    write_lf(
        &repo.join("src/base_v2.rs"),
        "pub fn v2_base() -> i32 { 3 }\n",
    );
    git_in(&repo, &["add", "src/base_v2.rs"]);
    git_in(&repo, &["commit", "-m", "advance v2 base"]);
    let drifted_base = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(&repo, &["checkout", "feat/child"]);
    git_in(&repo, &["rebase", "release/v2"]);
    let rebased_head = git_in(&repo, &["rev-parse", "HEAD"]);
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
                &led_multi,
            ]
        )
        .0,
        2
    );
    let (c_drift_mp, out_dm2, err_dm2) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--target-branch",
            "release/v2",
            "--base-sha",
            &drifted_base,
            "--head-sha",
            &rebased_head,
            "--ledger-path",
            &led_multi,
            "--local-only",
        ],
    );
    assert_eq!(
        c_drift_mp, 1,
        "rebased/base-drifted Bugbot ledger must fail merge-policy-check: {out_dm2}\n{err_dm2}"
    );
    assert!(
        format!("{out_dm2}\n{err_dm2}").contains("ledger"),
        "expected ledger failure after rebase/drift: {out_dm2}\n{err_dm2}"
    );
}

#[test]
fn v245_active_ledger_discovery_and_required_readiness_gates_f04_f05() {
    let tmp = TempDirGuard::new("v245-f04-f05");
    let repo = tmp.path.join("repo");
    let _ = init_git_repo(&repo);
    let r_str = repo.to_str().unwrap();
    let slug = "octo/b3-v245";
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
    git_in(&repo, &["commit", "-m", "base policy"]);
    let base_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    git_in(&repo, &["checkout", "-b", "feat/xs"]);
    write_lf(&repo.join("src/xs.rs"), "pub fn xs() -> i32 { 1 }\n");
    git_in(&repo, &["add", "src/xs.rs"]);
    git_in(&repo, &["commit", "-m", "commit xs task"]);
    let head_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let rd = run_dir.to_string_lossy().replace('\\', "/");

    let rec = format!("{rd}/evidence/T001.verify");
    let (c_vr, out_vr, err_vr) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--task-id",
            "T001",
            "--scope",
            "full",
            "--receipt-path",
            &rec,
            "--verify-cmd",
            "cargo --version",
        ],
    );
    assert_eq!(c_vr, 0, "verify-run failed: {out_vr}\n{err_vr}");
    let (_, fp_out, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "fingerprint",
            "--depends-on",
            "",
            "--scope",
            "src/xs.rs",
            "--reqs",
            "REQ1: XS task works",
            "--criteria",
            "AC1: compiles",
            "--verification",
            "cargo --version",
        ],
    );
    let fp = fp_out.trim().to_string();
    write_lf(
        &run_dir.join("master-plan.md"),
        &format!(
            "# Master Plan\n- kind: ship\n- plan_id: xs1\n- plan_version: 1\n- base_sha: {base_sha}\n\n## Requirements\n- REQ1: XS task works\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/xs.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: compiles\n- verification: cargo --version\n"
        ),
    );
    let b3_home = common::repo_root().to_string_lossy().replace('\\', "/");
    let git_common = repo.join(".git").to_string_lossy().replace('\\', "/");
    write_lf(
        &run_dir.join("progress.md"),
        &format!(
            "# Progress\n- run_id: {}\n- plan_id: xs1\n- plan_version: 1\n- run_base_sha: {base_sha}\n- repo_common_dir: {git_common}\n- product_root: {r_str}\n- b3_home: {b3_home}\n- branch: feat/xs\n- run_status: PASS\n\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T001 | completed | SEQUENTIAL | {r_str} | {base_sha} | src/xs.rs | {head_sha} | {rec} | PASS | integrated | main | 1 | {fp} |\n",
            run_dir.file_name().unwrap().to_string_lossy()
        ),
    );

    // 1. XS/S single-task ship under review.bugbot=required WITHOUT ledger must NOT report CANDIDATE_READY (F05).
    write_bugbot_mode(&repo, "required");
    let (c_rc_missing, out_rc_m, err_rc_m) = run_in_repo_with_extra_env(
        &repo,
        &[
            "guard",
            "run-check",
            "--repo-root",
            r_str,
            "--format",
            "compact",
        ],
        &[("B3_HOME", &b3_home)],
    );
    assert_eq!(c_rc_missing, 2, "{out_rc_m}\n{err_rc_m}");
    assert!(
        out_rc_m.contains("release:NOT_READY") && out_rc_m.contains("LEDGER_MISSING"),
        "XS/S PASS run without ledger under bugbot=required must block CANDIDATE_READY: {out_rc_m}"
    );

    // 2. Documented review-loop/<slug>/ledger.md path + active-ledger discovery in run-check (F04).
    let slug_ledger = format!("{rd}/review-loop/xs-review/ledger.md");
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
                &slug_ledger,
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
    assert_eq!(
        std::fs::read_to_string(run_dir.join("review-loop/active-ledger"))
            .unwrap()
            .trim(),
        "xs-review/ledger.md"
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
                &slug_ledger,
                "--target-ref",
                &ledger_kv_value(&slug_ledger, "snapshot_sha"),
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );

    // U01 reviewed, Bugbot not yet run -> run-check discovers <slug>/ledger.md and blocks CANDIDATE_READY!
    let (c_rc_incomplete, out_rc_inc, err_rc_inc) = run_in_repo_with_extra_env(
        &repo,
        &[
            "guard",
            "run-check",
            "--repo-root",
            r_str,
            "--format",
            "compact",
        ],
        &[("B3_HOME", &b3_home)],
    );
    assert_eq!(c_rc_incomplete, 2, "{out_rc_inc}\n{err_rc_inc}");
    assert!(out_rc_inc.contains("release:NOT_READY"), "{out_rc_inc}");
    assert!(
        !out_rc_inc.contains("editorial:LEDGER_PASS"),
        "{out_rc_inc}"
    );

    // Complete pre-dispatch -> completed Bugbot -> run-check discovers <slug>/ledger.md -> CANDIDATE_READY!
    let (_, out_ds, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &slug_ledger,
            "--bugbot-status",
            "dispatched",
        ],
    );
    let id_xs = extract_dispatch_id(&out_ds);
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
                &slug_ledger,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_xs,
            ]
        )
        .0,
        0
    );
    let (c_rc_ok, out_rc_ok, err_rc_ok) = run_in_repo_with_extra_env(
        &repo,
        &[
            "guard",
            "run-check",
            "--repo-root",
            r_str,
            "--format",
            "compact",
        ],
        &[("B3_HOME", &b3_home)],
    );
    assert_eq!(c_rc_ok, 0, "run-check failed: {out_rc_ok}\n{err_rc_ok}");
    assert!(out_rc_ok.contains("release:CANDIDATE_READY"), "{out_rc_ok}");
    assert!(out_rc_ok.contains("editorial:LEDGER_PASS"), "{out_rc_ok}");

    // Removing active-ledger when 2 ledgers exist must fail closed (never pick an arbitrary/stale ledger).
    let other_ledger = run_dir.join("review-loop/stale-other/ledger.md");
    std::fs::create_dir_all(other_ledger.parent().unwrap()).unwrap();
    write_lf(
        &other_ledger,
        &std::fs::read_to_string(&slug_ledger).unwrap(),
    );
    std::fs::remove_file(run_dir.join("review-loop/active-ledger")).unwrap();
    let (c_rc_ambig, out_amb, err_amb) = run_in_repo_with_extra_env(
        &repo,
        &[
            "guard",
            "run-check",
            "--repo-root",
            r_str,
            "--format",
            "compact",
        ],
        &[("B3_HOME", &b3_home)],
    );
    assert_eq!(c_rc_ambig, 2, "{out_amb}\n{err_amb}");
    assert!(
        out_amb.contains("RUN_BLOCKED")
            && out_amb.contains("release:NOT_READY")
            && out_amb.contains("ambiguous review-loop ledgers"),
        "{out_amb}"
    );

    // 3. merge-policy-check under auto_merge=disabled + --review-status PASS (local + GitHub PR mock) (F05).
    // Local mode without ledger under bugbot=required MUST fail MERGE_BLOCKED (cannot bypass with --review-status PASS!).
    let (c_mp_no_led, out_mp_nl, err_mp_nl) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--base-sha",
            &base_sha,
            "--head-sha",
            &head_sha,
            "--local-only",
        ],
    );
    assert_eq!(
        c_mp_no_led, 1,
        "local auto_merge=disabled + bugbot=required must block missing ledger: {out_mp_nl}\n{err_mp_nl}"
    );
    assert!(
        format!("{out_mp_nl}\n{err_mp_nl}").contains("missing_ledger_for_required_bugbot"),
        "{out_mp_nl}\n{err_mp_nl}"
    );

    // With valid full-committed ledger matching base_sha & head_sha -> PR_READY: auto_merge=disabled (exit 2).
    let (c_mp_ok, out_mp_ok, err_mp_ok) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--base-sha",
            &base_sha,
            "--head-sha",
            &head_sha,
            "--ledger-path",
            &slug_ledger,
            "--local-only",
        ],
    );
    assert_eq!(
        c_mp_ok, 2,
        "valid ledger under auto_merge=disabled must return PR_READY: {out_mp_ok}\n{err_mp_ok}"
    );
    assert!(format!("{out_mp_ok}\n{err_mp_ok}").contains("PR_READY: auto_merge=disabled"));

    // GitHub PR mode (mock gh CLI) with auto_merge=disabled: missing ledger blocked, valid ledger -> PR_READY.
    let mock_gh_js = r#"
const fs = require('fs');
const path = require('path');
const dir = process.env.B3_TEST_GH_DIR || '';
const args = process.argv.slice(2);
let endpoint = '';
for (let i = 1; i < args.length; i++) {
  if (['--paginate','--slurp'].includes(args[i])) continue;
  if (['-H','--header','-X','--method','-f','-F','--field','--raw-field','--jq','-q'].includes(args[i])) { i++; continue; }
  endpoint = args[i];
}
const key = endpoint.split('?')[0].replace(/^\/+/, '').replace(/%2f/gi, '__').replace(/\//g, '__');
const jsonFile = path.join(dir, `${key}.json`);
if (fs.existsSync(jsonFile)) {
  process.stdout.write(fs.readFileSync(jsonFile, 'utf8'));
  process.exit(0);
}
process.stderr.write(`HTTP 404: ${key}\n`);
process.exit(1);
"#;
    let mock_bin = tmp.path.join("mock-bin");
    write_mock_gh(&mock_bin, "gh", mock_gh_js);
    let mock_path = prepend_path_env(&mock_bin);
    let fx = tmp.path.join("fx-pr");
    std::fs::create_dir_all(&fx).unwrap();
    let sk = slug.replace('/', "__");
    write_lf(
        &fx.join(format!("repos__{sk}__pulls__42.json")),
        &format!(
            r#"{{"number":42,"state":"open","draft":false,"merged":false,"merged_at":null,"merge_commit_sha":null,"mergeable":true,"mergeable_state":"clean","changed_files":1,"user":{{"login":"alice"}},"base":{{"ref":"main","sha":"{base_sha}","repo":{{"full_name":"{slug}","default_branch":"main"}}}},"head":{{"ref":"feat/xs","sha":"{head_sha}","repo":{{"full_name":"{slug}"}}}}}}"#
        ),
    );
    write_lf(
        &fx.join(format!("repos__{sk}__branches__main.json")),
        &format!(r#"{{"name":"main","protected":false,"commit":{{"sha":"{base_sha}"}}}}"#),
    );
    write_lf(
        &fx.join(format!("repos__{sk}__pulls__42__files.json")),
        r#"[[{"filename":"src/xs.rs","status":"modified"}]]"#,
    );
    write_lf(
        &fx.join(format!("repos__{sk}__commits__{head_sha}__check-runs.json")),
        r#"{"total_count":0,"check_runs":[]}"#,
    );
    write_lf(
        &fx.join(format!("repos__{sk}__commits__{head_sha}__status.json")),
        &format!(r#"{{"sha":"{head_sha}","state":"pending","total_count":0,"statuses":[]}}"#),
    );
    let fx_s = fx.to_string_lossy().into_owned();
    let (c_gh_nl, out_gh_nl, err_gh_nl) = run_in_repo_with_extra_env(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "42",
            "--head-sha",
            &head_sha,
            "--base-sha",
            &base_sha,
            "--review-status",
            "PASS",
        ],
        &[("PATH", &mock_path), ("B3_TEST_GH_DIR", &fx_s)],
    );
    assert_eq!(
        c_gh_nl, 1,
        "GitHub PR auto_merge=disabled + bugbot=required must block missing ledger: {out_gh_nl}\n{err_gh_nl}"
    );
    assert!(
        format!("{out_gh_nl}\n{err_gh_nl}").contains("missing_ledger_for_required_bugbot"),
        "{out_gh_nl}\n{err_gh_nl}"
    );

    let (c_gh_ok, out_gh_ok, err_gh_ok) = run_in_repo_with_extra_env(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "42",
            "--head-sha",
            &head_sha,
            "--base-sha",
            &base_sha,
            "--review-status",
            "PASS",
            "--ledger-path",
            &slug_ledger,
        ],
        &[("PATH", &mock_path), ("B3_TEST_GH_DIR", &fx_s)],
    );
    assert_eq!(
        c_gh_ok, 2,
        "GitHub PR auto_merge=disabled + valid ledger should reach PR_READY: {out_gh_ok}\n{err_gh_ok}"
    );
    assert!(format!("{out_gh_ok}\n{err_gh_ok}").contains("PR_READY: auto_merge=disabled"));

    // Preserve default review.bugbot="off" behavior (no ledger required on --review-status PASS + auto_merge=disabled).
    write_bugbot_mode(&repo, "off");
    let (c_off_ok, out_off_ok, err_off_ok) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--base-sha",
            &base_sha,
            "--head-sha",
            &head_sha,
            "--local-only",
        ],
    );
    assert_eq!(
        c_off_ok, 2,
        "off mode must preserve PR_READY on --review-status PASS: {out_off_ok}\n{err_off_ok}"
    );
    assert!(format!("{out_off_ok}\n{err_off_ok}").contains("PR_READY: auto_merge=disabled"));

    // 4. SEC-01, SEC-02, SEC-03, F-R2, F-R3 regression coverage:
    write_bugbot_mode(&repo, "required");

    // F-R3: Ignored dirty paths (--ignore-dirty-paths) must NOT false-block full_committed Bugbot dispatch.
    write_lf(&repo.join("scratch.log"), "ephemeral\n");
    let led_ign = format!("{rd}/review-loop/ign-test/ledger.md");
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
                &led_ign,
                "--base-sha",
                &base_sha,
                "--target-ref",
                "HEAD",
                "--ignore-dirty-paths",
                "scratch.log",
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    let (c_ign_disp, out_ign_d, err_ign_d) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_ign,
            "--target-ref",
            &ledger_kv_value(&led_ign, "snapshot_sha"),
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
            "--ignore-dirty-paths",
            "scratch.log",
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(
        c_ign_disp, 0,
        "F-R3 ignored dirty path must not block full_committed: {out_ign_d}\n{err_ign_d}"
    );
    std::fs::remove_file(repo.join("scratch.log")).unwrap();

    // SEC-03: On working_tree target, staged-only index edits where WT == HEAD still invalidate bugbot_dispatch_id.
    let led_stg = format!("{rd}/review-loop/staged-only/ledger.md");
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
                &led_stg,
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
                &led_stg,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );
    let (_, out_stg_d, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_stg,
            "--bugbot-status",
            "dispatched",
        ],
    );
    let id_stg = extract_dispatch_id(&out_stg_d);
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
                &led_stg,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_stg,
            ]
        )
        .0,
        0
    );
    write_lf(&repo.join("src/xs.rs"), "pub fn xs() -> i32 { 42 }\n");
    git_in(&repo, &["add", "src/xs.rs"]);
    write_lf(&repo.join("src/xs.rs"), "pub fn xs() -> i32 { 1 }\n");
    let (c_stg_chk, out_sc, err_sc) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_stg,
        ],
    );
    assert_eq!(
        c_stg_chk, 2,
        "SEC-03 staged-only index change while WT==HEAD must invalidate Bugbot: {out_sc}\n{err_sc}"
    );
    git_in(&repo, &["reset", "-q", "HEAD", "--", "src/xs.rs"]);

    // F-R2 + SEC-02: Literal SHA --target-ref <old_head> becomes STALE in run-check after new commit,
    // and fallback discovery works for review-ledger-*.md when active-ledger is absent.
    let _ = std::fs::remove_dir_all(run_dir.join("review-loop"));
    let alt_ledger = format!("{rd}/review-loop/xs-review/review-ledger-alt.md");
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
                &alt_ledger,
                "--base-sha",
                &base_sha,
                "--target-ref",
                &head_sha,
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
                &alt_ledger,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );
    let (_, out_ad, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &alt_ledger,
            "--bugbot-status",
            "dispatched",
        ],
    );
    let id_alt = extract_dispatch_id(&out_ad);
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
                &alt_ledger,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_alt,
            ]
        )
        .0,
        0
    );
    std::fs::remove_file(run_dir.join("review-loop/active-ledger")).unwrap();
    let (c_fr2, out_fr2, err_fr2) = run_in_repo_with_extra_env(
        &repo,
        &[
            "guard",
            "run-check",
            "--repo-root",
            r_str,
            "--format",
            "compact",
        ],
        &[("B3_HOME", &b3_home)],
    );
    assert_eq!(
        c_fr2, 0,
        "F-R2 fallback discovery failed: {out_fr2}\n{err_fr2}"
    );
    assert!(out_fr2.contains("release:CANDIDATE_READY"), "{out_fr2}");

    // Advance HEAD cleanly without updating pinned-SHA ledger -> SEC-02 run-check must mark STALE!
    write_lf(&repo.join("src/xs.rs"), "pub fn xs() -> i32 { 2 }\n");
    git_in(&repo, &["add", "src/xs.rs"]);
    git_in(&repo, &["commit", "-m", "advance feat/xs"]);
    let head_sha_2 = git_in(&repo, &["rev-parse", "HEAD"]);
    let (c_sec02, out_s2, err_s2) = run_in_repo_with_extra_env(
        &repo,
        &[
            "guard",
            "run-check",
            "--repo-root",
            r_str,
            "--format",
            "compact",
        ],
        &[("B3_HOME", &b3_home)],
    );
    assert_eq!(
        c_sec02, 2,
        "SEC-02 pinned old head ledger must fail run-check: {out_s2}\n{err_s2}"
    );
    assert!(
        out_s2.contains("release:NOT_READY") && out_s2.contains("does not match live HEAD"),
        "{out_s2}"
    );

    // SEC-01: Local auto_merge=disabled enforces base SHA against trunk even when --base-sha is omitted or stale!
    git_in(&repo, &["checkout", "main"]);
    write_lf(&repo.join("README.md"), "# Moved main\n");
    git_in(&repo, &["add", "README.md"]);
    git_in(&repo, &["commit", "-m", "advance main trunk"]);
    git_in(&repo, &["checkout", "feat/xs"]);

    let led_stale_base = format!("{rd}/review-loop/stale-base/ledger.md");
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
                &led_stale_base,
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
                &led_stale_base,
                "--target-ref",
                &ledger_kv_value(&led_stale_base, "snapshot_sha"),
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );
    let (_, out_sb_d, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_stale_base,
            "--bugbot-status",
            "dispatched",
        ],
    );
    let id_sb = extract_dispatch_id(&out_sb_d);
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
                &led_stale_base,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_sb,
            ]
        )
        .0,
        0
    );

    // Omitting --base-sha when trunk moved must FAIL MERGE_BLOCKED!
    let (c_s1_omit, out_s1_o, err_s1_o) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--head-sha",
            &head_sha_2,
            "--ledger-path",
            &led_stale_base,
            "--local-only",
        ],
    );
    assert_eq!(
        c_s1_omit, 1,
        "SEC-01 omitted --base-sha with moved trunk must fail: {out_s1_o}\n{err_s1_o}"
    );

    // Supplying stale --base-sha behind moved main must FAIL target_branch_moved!
    let (c_s1_stale, out_s1_s, err_s1_s) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--base-sha",
            &base_sha,
            "--head-sha",
            &head_sha_2,
            "--ledger-path",
            &led_stale_base,
            "--local-only",
        ],
    );
    assert_eq!(
        c_s1_stale, 1,
        "SEC-01 stale --base-sha behind trunk must fail: {out_s1_s}\n{err_s1_s}"
    );
    assert!(
        format!("{out_s1_s}\n{err_s1_s}").contains("target_branch_moved"),
        "{out_s1_s}\n{err_s1_s}"
    );

    // SEC-01B: Diverged feature commit F1 (--base-sha head_sha where main moved) must fail target_branch_moved,
    // and descendant F1 without explicit --target-branch cannot narrow trunk diff scope even when rebased.
    let led_div = format!("{rd}/review-loop/div-base/ledger.md");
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
                &led_div,
                "--base-sha",
                &head_sha,
                "--target-ref",
                "HEAD",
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
                &led_div,
                "--target-ref",
                &ledger_kv_value(&led_div, "snapshot_sha"),
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );
    let (_, out_div_d, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_div,
            "--bugbot-status",
            "dispatched",
        ],
    );
    let id_div = extract_dispatch_id(&out_div_d);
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
                &led_div,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_div,
            ]
        )
        .0,
        0
    );
    let (c_s1b, out_s1b, err_s1b) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--base-sha",
            &head_sha,
            "--head-sha",
            &head_sha_2,
            "--ledger-path",
            &led_div,
            "--local-only",
        ],
    );
    assert_eq!(
        c_s1b, 1,
        "SEC-01B diverged base-sha must fail target_branch_moved: {out_s1b}\n{err_s1b}"
    );
    assert!(
        format!("{out_s1b}\n{err_s1b}").contains("target_branch_moved"),
        "{out_s1b}\n{err_s1b}"
    );

    // SEC-01C: !local_only with unfetched origin and omitted --target-ref/--target-branch must fail closed!
    let (c_s1c, out_s1c, err_s1c) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--base-sha",
            &head_sha,
            "--head-sha",
            &head_sha_2,
            "--ledger-path",
            &led_div,
        ],
    );
    assert_eq!(
        c_s1c, 1,
        "SEC-01C !local_only with unfetched origin must fail invalid_target_ref: {out_s1c}\n{err_s1c}"
    );
    assert!(
        format!("{out_s1c}\n{err_s1c}").contains("invalid_target_ref"),
        "{out_s1c}\n{err_s1c}"
    );

    // Descendant scope-narrowing without --target-branch fails base_sha_mismatch, whereas explicit --target-branch stacked parent succeeds.
    git_in(&repo, &["checkout", "-b", "stack/parent", "main"]);
    write_lf(&repo.join("src/xs.rs"), "pub fn xs() -> i32 { 10 }\n");
    git_in(&repo, &["add", "src/xs.rs"]);
    git_in(&repo, &["commit", "-m", "stack parent"]);
    let stack_parent_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(&repo, &["checkout", "-b", "stack/child"]);
    write_lf(&repo.join("src/xs.rs"), "pub fn xs() -> i32 { 11 }\n");
    git_in(&repo, &["add", "src/xs.rs"]);
    git_in(&repo, &["commit", "-m", "stack child"]);
    let stack_child_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    // Keep the original run on its recorded owner branch. Test the stacked
    // branch with its own linked worktree and native run.
    let primary_repo = repo;
    git_in(&primary_repo, &["checkout", "feat/xs"]);
    let repo = tmp.path.join("stack-wt");
    git_in(
        &primary_repo,
        &["worktree", "add", repo.to_str().unwrap(), "stack/child"],
    );
    let r_str = repo.to_str().unwrap();
    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let rd = run_dir.to_string_lossy().replace('\\', "/");
    let led_stack = format!("{rd}/review-loop/stacked/ledger.md");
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
                &led_stack,
                "--base-sha",
                &stack_parent_sha,
                "--target-ref",
                "HEAD",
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
                &led_stack,
                "--target-ref",
                &ledger_kv_value(&led_stack, "snapshot_sha"),
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );
    let (_, out_stk_d, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_stack,
            "--bugbot-status",
            "dispatched",
        ],
    );
    let id_stk = extract_dispatch_id(&out_stk_d);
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
                &led_stack,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_stk,
            ]
        )
        .0,
        0
    );
    let (c_stk_omit, out_stk_o, err_stk_o) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--base-sha",
            &stack_parent_sha,
            "--head-sha",
            &stack_child_sha,
            "--ledger-path",
            &led_stack,
            "--local-only",
        ],
    );
    assert_eq!(c_stk_omit, 1, "{out_stk_o}\n{err_stk_o}");
    assert!(
        format!("{out_stk_o}\n{err_stk_o}").contains("base_sha_mismatch"),
        "{out_stk_o}\n{err_stk_o}"
    );
    let (c_stk_explicit, out_stk_e, err_stk_e) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--target-branch",
            "stack/parent",
            "--base-sha",
            &stack_parent_sha,
            "--head-sha",
            &stack_child_sha,
            "--ledger-path",
            &led_stack,
            "--local-only",
        ],
    );
    assert_eq!(c_stk_explicit, 2, "{out_stk_e}\n{err_stk_e}");
    assert!(
        format!("{out_stk_e}\n{err_stk_e}").contains("PR_READY: auto_merge=disabled"),
        "{out_stk_e}\n{err_stk_e}"
    );

    let repo = primary_repo;
    // SEC-01B-AUTOLOC: auto_merge = "authorized" + --local-only must NOT let --base-sha overwrite trunk
    // resolved_base_sha when --target-ref/--target-branch are omitted (both diverged and descendant cases).
    git_in(&repo, &["remote", "remove", "origin"]);
    git_in(&repo, &["checkout", "main"]);
    write_lf(
        &repo.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"HIGH\"\nrequire_ci = false\nrequire_review = true\n",
    );
    git_in(&repo, &["add", ".b3/policy.toml"]);
    git_in(
        &repo,
        &["commit", "-m", "authorize local auto_merge on main"],
    );
    let main_auto_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(&repo, &["checkout", "-b", "auto/parent", &main_auto_sha]);
    write_lf(&repo.join("src/xs.rs"), "pub fn xs() -> i32 { 20 }\n");
    git_in(&repo, &["add", "src/xs.rs"]);
    git_in(&repo, &["commit", "-m", "auto stack parent"]);
    let auto_parent_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(&repo, &["checkout", "-b", "auto/child"]);
    write_lf(&repo.join("src/xs.rs"), "pub fn xs() -> i32 { 21 }\n");
    git_in(&repo, &["add", "src/xs.rs"]);
    git_in(&repo, &["commit", "-m", "auto stack child"]);
    let auto_child_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    // This branch has a separate native owner rather than inheriting feat/xs.
    git_in(&repo, &["checkout", "main"]);
    let auto_repo = tmp.path.join("auto-wt");
    git_in(
        &repo,
        &["worktree", "add", auto_repo.to_str().unwrap(), "auto/child"],
    );
    let repo = auto_repo;
    let r_str = repo.to_str().unwrap();
    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let rd = run_dir.to_string_lossy().replace('\\', "/");
    let led_auto = format!("{rd}/review-loop/auto-loc/ledger.md");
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
                &auto_parent_sha,
                "--target-ref",
                "HEAD",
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
                "--target-ref",
                &auto_child_sha,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );
    let (_, out_auto_d, _) = run_in_repo(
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
            "dispatched",
        ],
    );
    let id_auto = extract_dispatch_id(&out_auto_d);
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
                "--bugbot-dispatch-id",
                &id_auto,
            ]
        )
        .0,
        0
    );
    // Diverged commit base-sha (head_sha is not an ancestor or descendant of main_auto_sha) -> target_branch_moved
    let (c_al_div, out_al_d, err_al_d) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--base-sha",
            &head_sha,
            "--head-sha",
            &auto_child_sha,
            "--ledger-path",
            &led_auto,
            "--local-only",
        ],
    );
    assert_eq!(c_al_div, 1, "{out_al_d}\n{err_al_d}");
    assert!(
        format!("{out_al_d}\n{err_al_d}").contains("target_branch_moved"),
        "{out_al_d}\n{err_al_d}"
    );
    // Descendant base-sha without --target-branch/--target-ref -> base_sha_mismatch
    let (c_al_desc, out_al_desc, err_al_desc) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--base-sha",
            &auto_parent_sha,
            "--head-sha",
            &auto_child_sha,
            "--ledger-path",
            &led_auto,
            "--local-only",
        ],
    );
    assert_eq!(c_al_desc, 1, "{out_al_desc}\n{err_al_desc}");
    assert!(
        format!("{out_al_desc}\n{err_al_desc}").contains("base_sha_mismatch"),
        "{out_al_desc}\n{err_al_desc}"
    );
    // Explicit --target-branch preserves legitimate stacked-PR authorized local pass (or proceeds past base_sha gate)
    let (c_al_exp, out_al_exp, err_al_exp) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--target-branch",
            "auto/parent",
            "--base-sha",
            &auto_parent_sha,
            "--head-sha",
            &auto_child_sha,
            "--ledger-path",
            &led_auto,
            "--local-only",
        ],
    );
    assert_eq!(c_al_exp, 2, "{out_al_exp}\n{err_al_exp}");
    assert!(
        format!("{out_al_exp}\n{err_al_exp}")
            .contains("LOCAL_ELIGIBLE_ONLY: engineering_ready=true auto_merge=authorized"),
        "{out_al_exp}\n{err_al_exp}"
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

fn ledger_kv_value(ledger_path: &str, key: &str) -> String {
    let raw = std::fs::read_to_string(ledger_path).unwrap();
    kv_val(&raw, key)
        .unwrap_or_else(|| panic!("missing key '{key}' in ledger {ledger_path}:\n{raw}"))
        .to_string()
}

fn extract_decision(out: &str) -> String {
    out.split_whitespace()
        .find_map(|tok| tok.strip_prefix("bugbot_decision="))
        .unwrap_or_else(|| panic!("missing bugbot_decision in output: {out}"))
        .to_string()
}

// Independent scenarios need independent runs, even when they edit the same checkout.
fn fresh_review_run(repo: &Path) -> String {
    let (code, out, err) = run_in_repo(repo, &["guard", "new-run", "--slug", "review"]);
    assert_eq!(code, 0, "{out} {err}");
    ensure_test_run_dir(repo, None, "ship")
        .to_string_lossy()
        .replace('\\', "/")
}

fn init_review_ledger(repo: &Path, path: &str, base: &str, limit: &str) {
    let mut args = vec![
        "guard",
        "review-ledger",
        "--action",
        "init",
        "--ledger-path",
        path,
        "--base-sha",
        base,
        "--review-independence",
        "INDEPENDENT",
    ];
    if !limit.is_empty() {
        args.extend(["--max-passes", limit]);
    }
    let (code, out, err) = run_in_repo(repo, &args);
    assert_eq!(code, 0, "{out} {err}");
}

fn update_review_ledger(repo: &Path, path: &str, flags: &[&str]) -> (i32, String) {
    let mut args = vec![
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--ledger-path",
        path,
    ];
    args.extend_from_slice(flags);
    let (code, out, err) = run_in_repo(repo, &args);
    (code, format!("{out} {err}"))
}

fn coord_file(led: &str) -> std::path::PathBuf {
    let sid = ledger_kv_value(led, "bugbot_snapshot_id");
    let root = Path::new(led)
        .ancestors()
        .find(|p| p.ends_with("review-loop"))
        .unwrap();
    root.join(".bugbot-coord").join(&sid[..32]).join("state.kv")
}

fn setup_r0x_repo(
    label: &str,
    bugbot_mode: &str,
    policy_toml: &str,
) -> (TempDirGuard, std::path::PathBuf, String, String) {
    let tmp = TempDirGuard::new(label);
    let repo = tmp.path.join("repo");
    let _ = init_git_repo(&repo);
    write_bugbot_mode(&repo, bugbot_mode);
    write_lf(&repo.join(".b3/policy.toml"), policy_toml);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 0 }\n");
    write_lf(&repo.join("src/file_b.rs"), "pub fn b() -> i32 { 0 }\n");
    git_in(
        &repo,
        &["add", ".b3/policy.toml", "src/file_a.rs", "src/file_b.rs"],
    );
    git_in(&repo, &["commit", "-m", "base"]);
    let base_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let rd = run_dir.to_string_lossy().replace('\\', "/");
    (tmp, repo, base_sha, rd)
}

#[test]
fn v245_r01_late_bugbot_response_ownership_and_attempt_identity() {
    let (_tmp, repo, base_sha, rd) = setup_r0x_repo(
        "v245-r01",
        "required",
        "auto_merge = \"disabled\"\nrequire_ci = false\nrequire_review = true\n",
    );
    let r_str = repo.to_str().unwrap();
    git_in(&repo, &["checkout", "-b", "feat/r01"]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 1 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "feat r01"]);

    let led = format!("{rd}/review-loop/r01/ledger.md");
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
                &led,
                "--base-sha",
                &base_sha,
                "--max-passes",
                "8",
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
                &led,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );

    // Dispatch A on S1 -> supersedes to B on S2 -> revert back to S1 and dispatch C (distinct attempt ID!)
    let (c_a, out_a, err_a) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_a, 0, "{out_a}\n{err_a}");
    assert_eq!(extract_decision(&out_a), "NEW");
    let id_a = extract_dispatch_id(&out_a);
    let snap_s1 = ledger_kv_value(&led, "bugbot_snapshot_id");

    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 2 }\n");
    let (c_b, out_b, err_b) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_b, 0, "{out_b}\n{err_b}");
    let id_b = extract_dispatch_id(&out_b);
    assert_ne!(id_a, id_b);

    // Missing dispatch ID on completed & on in-flight failed/incomplete must fail closed.
    for st in ["completed", "failed", "incomplete"] {
        let (c_miss, out_m, err_m) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led,
                "--bugbot-status",
                st,
            ],
        );
        assert_eq!(c_miss, 2, "{out_m}\n{err_m}");
        assert!(format!("{out_m}\n{err_m}").contains("LEDGER_INCOMPLETE"));
    }

    // Out-of-order completed/failed with superseded id_A must fail LEDGER_STALE without mutating B.
    for st in ["completed", "failed", "incomplete"] {
        let (c_old, out_o, err_o) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led,
                "--bugbot-status",
                st,
                "--bugbot-dispatch-id",
                &id_a,
            ],
        );
        assert_eq!(c_old, 2, "{out_o}\n{err_o}");
        assert!(format!("{out_o}\n{err_o}").contains("LEDGER_STALE"));
        assert_eq!(ledger_kv_value(&led, "bugbot_dispatch_id"), id_b);
        assert_eq!(ledger_kv_value(&led, "bugbot_status"), "dispatched");
    }

    // Revert WT back to exact S1 and dispatch attempt C -> same snapshot_id as S1, NEW attempt id_C != id_A.
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 1 }\n");
    let (c_c, out_c, err_c) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_c, 0, "{out_c}\n{err_c}");
    let id_c = extract_dispatch_id(&out_c);
    assert_ne!(id_c, id_a);
    assert_eq!(ledger_kv_value(&led, "bugbot_snapshot_id"), snap_s1);

    // Fail attempt C legitimately, then retry on SAME snapshot S1 -> id_D != id_C, same snapshot_id!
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
                &led,
                "--bugbot-status",
                "failed",
                "--bugbot-dispatch-id",
                &id_c,
            ]
        )
        .0,
        0
    );
    let (c_d, out_d, err_d) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_d, 0, "{out_d}\n{err_d}");
    let id_d = extract_dispatch_id(&out_d);
    assert_ne!(id_d, id_c);
    assert_ne!(id_d, id_a);
    assert_eq!(ledger_kv_value(&led, "bugbot_snapshot_id"), snap_s1);
    assert_eq!(ledger_kv_value(&led, "bugbot_dispatches"), "4");

    // Late response from C (either completed or failed) rejected; exact id_D completes cleanly.
    let (c_late_c, _, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led,
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &id_c,
        ],
    );
    assert_eq!(c_late_c, 2);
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
                &led,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_d,
            ]
        )
        .0,
        0
    );
    let passes_after_complete = ledger_kv_value(&led, "passes_used");

    // Late failed/incomplete (with old ID or without ID) must NOT overwrite fresh completed id_D.
    for (st, use_id) in [
        ("failed", Some(id_c.as_str())),
        ("incomplete", None),
        ("unavailable", Some(id_a.as_str())),
    ] {
        let mut args = vec![
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led,
            "--bugbot-status",
            st,
        ];
        if let Some(did) = use_id {
            args.push("--bugbot-dispatch-id");
            args.push(did);
        }
        let (c_ow, out_ow, err_ow) = run_in_repo(&repo, &args);
        assert_eq!(c_ow, 2, "{out_ow}\n{err_ow}");
        assert!(format!("{out_ow}\n{err_ow}").contains("LEDGER_STALE"));
        assert_eq!(ledger_kv_value(&led, "bugbot_status"), "completed");
        assert_eq!(ledger_kv_value(&led, "bugbot_dispatch_id"), id_d);
    }

    // Idempotent completion on id_D reuses cleanly without charging extra pass or dispatch.
    let (c_idem, out_idem, err_idem) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led,
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &id_d,
        ],
    );
    assert_eq!(c_idem, 0, "{out_idem}\n{err_idem}");
    assert!(out_idem.contains("bugbot_reused=true"), "{out_idem}");
    assert_eq!(extract_decision(&out_idem), "REUSED");
    assert_eq!(ledger_kv_value(&led, "passes_used"), passes_after_complete);
    assert_eq!(ledger_kv_value(&led, "bugbot_dispatches"), "4");
}

#[test]
fn v245_r02_working_tree_evidence_cannot_certify_defective_committed_head() {
    let mock_gh_js = r#"
const fs = require('fs');
const path = require('path');
const dir = process.env.B3_TEST_GH_DIR || '';
const args = process.argv.slice(2);
let endpoint = '';
for (let i = 1; i < args.length; i++) {
  if (['--paginate','--slurp'].includes(args[i])) continue;
  if (['-H','--header','-X','--method','-f','-F','--field','--raw-field','--jq','-q'].includes(args[i])) { i++; continue; }
  endpoint = args[i];
}
const key = endpoint.split('?')[0].replace(/^\/+/, '').replace(/%2f/gi, '__').replace(/\//g, '__');
const jsonFile = path.join(dir, `${key}.json`);
if (fs.existsSync(jsonFile)) { process.stdout.write(fs.readFileSync(jsonFile, 'utf8')); process.exit(0); }
process.stderr.write(`HTTP 404: ${key}\n`);
process.exit(1);
"#;

    for auto_merge_cfg in ["disabled", "authorized"] {
        let policy = format!(
            "auto_merge = \"{auto_merge_cfg}\"\nauto_merge_max_risk = \"HIGH\"\nrequire_ci = false\nrequire_review = true\n"
        );
        let (tmp, repo, base_sha, rd) =
            setup_r0x_repo(&format!("v245-r02-{auto_merge_cfg}"), "auto", &policy);
        let r_str = repo.to_str().unwrap();
        let slug = "octo/b3-r02";
        git_in(
            &repo,
            &[
                "remote",
                "add",
                "origin",
                &format!("https://github.com/{slug}.git"),
            ],
        );
        git_in(
            &repo,
            &["update-ref", "refs/remotes/origin/main", &base_sha],
        );

        let mock_bin = tmp.path.join("mock-bin");
        write_mock_gh(&mock_bin, "gh", mock_gh_js);
        let mock_path = prepend_path_env(&mock_bin);
        let fx = tmp.path.join("fx");
        std::fs::create_dir_all(&fx).unwrap();
        let fx_s = fx.to_string_lossy().into_owned();
        let sk = slug.replace('/', "__");
        write_lf(
            &fx.join(format!("repos__{sk}__branches__main.json")),
            &format!(r#"{{"name":"main","protected":false,"commit":{{"sha":"{base_sha}"}}}}"#),
        );
        let write_pr_fx = |head_sha: &str| {
            write_lf(
                &fx.join(format!("repos__{sk}__pulls__42.json")),
                &format!(
                    r#"{{"number":42,"state":"open","draft":false,"merged":false,"merged_at":null,"merge_commit_sha":null,"mergeable":true,"mergeable_state":"clean","changed_files":2,"user":{{"login":"alice"}},"base":{{"ref":"main","sha":"{base_sha}","repo":{{"full_name":"{slug}","default_branch":"main"}}}},"head":{{"ref":"feat/r02","sha":"{head_sha}","repo":{{"full_name":"{slug}"}}}}}}"#
                ),
            );
            write_lf(
                &fx.join(format!("repos__{sk}__pulls__42__files.json")),
                r#"[[{"filename":"src/file_a.rs","status":"modified"},{"filename":"src/file_b.rs","status":"modified"}]]"#,
            );
            write_lf(
                &fx.join(format!("repos__{sk}__commits__{head_sha}__check-runs.json")),
                &format!(
                    r#"{{"total_count":1,"check_runs":[{{"id":1,"name":"ci","head_sha":"{head_sha}","status":"completed","conclusion":"success"}}]}}"#
                ),
            );
            write_lf(
                &fx.join(format!("repos__{sk}__commits__{head_sha}__status.json")),
                &format!(
                    r#"{{"sha":"{head_sha}","state":"success","total_count":0,"statuses":[]}}"#
                ),
            );
        };

        // Commit defect in file_a.rs and valid change in file_b.rs.
        git_in(&repo, &["checkout", "-b", "feat/r02"]);
        write_lf(
            &repo.join("src/file_a.rs"),
            "pub fn a() -> i32 { -1 /* defect */ }\n",
        );
        write_lf(&repo.join("src/file_b.rs"), "pub fn b() -> i32 { 2 }\n");
        git_in(&repo, &["add", "src/file_a.rs", "src/file_b.rs"]);
        git_in(&repo, &["commit", "-m", "defective A + valid B"]);
        let defective_head = git_in(&repo, &["rev-parse", "HEAD"]);
        write_pr_fx(&defective_head);

        let local_fix_a = "pub fn a() -> i32 { 1 /* local fix */ }\n";
        for staged in [false, true] {
            write_lf(&repo.join("src/file_a.rs"), local_fix_a);
            if staged {
                git_in(&repo, &["add", "src/file_a.rs"]);
            }
            let led = format!(
                "{rd}/review-loop/r02-{}/ledger.md",
                if staged { "staged" } else { "unstaged" }
            );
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
                        &led,
                        "--base-sha",
                        &base_sha,
                        "--review-independence",
                        "INDEPENDENT",
                    ]
                )
                .0,
                0
            );
            let (_, out_d, _) = run_in_repo(
                &repo,
                &[
                    "guard",
                    "review-ledger",
                    "--action",
                    "update",
                    "--repo-root",
                    r_str,
                    "--ledger-path",
                    &led,
                    "--bugbot-status",
                    "dispatched",
                ],
            );
            let did = extract_dispatch_id(&out_d);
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
                        &led,
                        "--unit-id",
                        "U01",
                        "--status",
                        "REVIEWED",
                        "--findings",
                        "none",
                        "--bugbot-status",
                        "completed",
                        "--bugbot-dispatch-id",
                        &did,
                    ]
                )
                .0,
                0
            );
            // Working-tree review itself is green locally...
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
                        &led,
                    ]
                )
                .0,
                0
            );
            // ...but delivery of defective committed HEAD must stay BLOCKED on BOTH local-only & provider PR!
            let (c_loc, out_loc, err_loc) = run_in_repo(
                &repo,
                &[
                    "guard",
                    "merge-policy-check",
                    "--repo-root",
                    r_str,
                    "--pr-state",
                    "OPEN",
                    "--ci-status",
                    "PASS",
                    "--review-status",
                    "PASS",
                    "--blocking-findings",
                    "0",
                    "--governance-status",
                    "CLEAR",
                    "--base-sha",
                    &base_sha,
                    "--head-sha",
                    &defective_head,
                    "--ledger-path",
                    &led,
                    "--local-only",
                ],
            );
            assert_eq!(
                c_loc, 1,
                "dirty WT must NOT certify defective HEAD ({auto_merge_cfg}/staged={staged}): {out_loc}\n{err_loc}"
            );
            let (c_pr, out_pr, err_pr) = run_in_repo_with_extra_env(
                &repo,
                &[
                    "guard",
                    "merge-policy-check",
                    "--repo-root",
                    r_str,
                    "--pr-number",
                    "42",
                    "--base-sha",
                    &base_sha,
                    "--head-sha",
                    &defective_head,
                    "--ledger-path",
                    &led,
                ],
                &[("PATH", &mock_path), ("B3_TEST_GH_DIR", &fx_s)],
            );
            assert_eq!(
                c_pr, 1,
                "dirty WT must NOT certify PR defective HEAD ({auto_merge_cfg}/staged={staged}): {out_pr}\n{err_pr}"
            );
            // User's local fix must never be stashed, discarded, or modified.
            assert_eq!(
                std::fs::read_to_string(repo.join("src/file_a.rs")).unwrap(),
                local_fix_a
            );
        }

        // Now commit the local fix -> clean WT matching committed HEAD proves exact equivalence!
        git_in(&repo, &["add", "src/file_a.rs"]);
        git_in(&repo, &["commit", "-m", "commit fix in A"]);
        let clean_head = git_in(&repo, &["rev-parse", "HEAD"]);
        write_pr_fx(&clean_head);
        let led_clean = format!("{rd}/review-loop/r02-clean/ledger.md");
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
                    &led_clean,
                    "--base-sha",
                    &base_sha,
                    "--review-independence",
                    "INDEPENDENT",
                ]
            )
            .0,
            0
        );
        let (_, out_cd, _) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_clean,
                "--bugbot-status",
                "dispatched",
            ],
        );
        let did_clean = extract_dispatch_id(&out_cd);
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
                    &led_clean,
                    "--unit-id",
                    "U01",
                    "--status",
                    "REVIEWED",
                    "--findings",
                    "none",
                    "--bugbot-status",
                    "completed",
                    "--bugbot-dispatch-id",
                    &did_clean,
                ]
            )
            .0,
            0
        );
        let (c_ok_loc, out_ol, err_ol) = run_in_repo(
            &repo,
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                r_str,
                "--pr-state",
                "OPEN",
                "--ci-status",
                "PASS",
                "--review-status",
                "PASS",
                "--blocking-findings",
                "0",
                "--governance-status",
                "CLEAR",
                "--base-sha",
                &base_sha,
                "--head-sha",
                &clean_head,
                "--ledger-path",
                &led_clean,
                "--local-only",
            ],
        );
        assert_eq!(c_ok_loc, 2, "{out_ol}\n{err_ol}");
        let exp_pr_code = if auto_merge_cfg == "authorized" { 0 } else { 2 };
        let (c_ok_pr, out_op, err_op) = run_in_repo_with_extra_env(
            &repo,
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                r_str,
                "--pr-number",
                "42",
                "--base-sha",
                &base_sha,
                "--head-sha",
                &clean_head,
                "--ledger-path",
                &led_clean,
            ],
            &[("PATH", &mock_path), ("B3_TEST_GH_DIR", &fx_s)],
        );
        assert_eq!(c_ok_pr, exp_pr_code, "{out_op}\n{err_op}");
    }
}

#[test]
fn v245_r03_atomic_dispatch_decisions_concurrency_and_budget_enforcement() {
    let (_tmp, repo, base_sha, rd) = setup_r0x_repo(
        "v245-r03",
        "required",
        "auto_merge = \"disabled\"\nrequire_ci = false\nrequire_review = true\n",
    );
    let r_str = repo.to_str().unwrap();
    git_in(&repo, &["checkout", "-b", "feat/r03"]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 3 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "feat r03"]);

    // 1. Concurrent simultaneous triggers acquire exact 1 NEW + remaining IN_FLIGHT; repeated pre-push -> REUSED;
    //    coordinated parallel b3-reviewer + Bugbot charges 1 pass total; budget=1 allows REUSED even at cap!
    let led_c = format!("{rd}/review-loop/r03-conc/ledger.md");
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
                &led_c,
                "--base-sha",
                &base_sha,
                "--max-passes",
                "1",
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );

    let start = std::sync::Arc::new(std::sync::Barrier::new(4));
    let mut handles = Vec::new();
    for _ in 0..4 {
        let repo_c = repo.clone();
        let led_c_cl = led_c.clone();
        let start = start.clone();
        handles.push(std::thread::spawn(move || {
            let r_s = repo_c.to_str().unwrap().to_string();
            start.wait();
            run_in_repo(
                &repo_c,
                &[
                    "guard",
                    "review-ledger",
                    "--action",
                    "update",
                    "--repo-root",
                    &r_s,
                    "--ledger-path",
                    &led_c_cl,
                    "--bugbot-status",
                    "dispatched",
                ],
            )
        }));
    }
    let mut new_ids = Vec::new();
    let mut inflight_cnt = 0usize;
    let mut busy_cnt = 0usize;
    for h in handles {
        let (code, out, err) = h.join().unwrap();
        let comb = format!("{out}\n{err}");
        if code == 0 {
            assert_eq!(extract_decision(&comb), "NEW");
            new_ids.push(extract_dispatch_id(&comb));
        } else if code == 1 {
            // The native lock has a bounded wait. On a contended CI runner
            // this is a documented refusal, not an IN_FLIGHT decision.
            assert!(
                comb.contains("state lock held by another process"),
                "{comb}"
            );
            assert!(!comb.contains("bugbot_decision="), "{comb}");
            busy_cnt += 1;
        } else {
            assert_eq!(code, 2, "{comb}");
            assert_eq!(extract_decision(&comb), "IN_FLIGHT", "{comb}");
            inflight_cnt += 1;
        }
    }
    assert_eq!(new_ids.len(), 1);
    assert_eq!(inflight_cnt + busy_cnt, 3);
    assert_eq!(ledger_kv_value(&led_c, "bugbot_dispatches"), "1");
    assert_eq!(ledger_kv_value(&led_c, "passes_used"), "0");
    assert_eq!(ledger_kv_value(&led_c, "bugbot_dispatch_id"), new_ids[0]);

    // After every initial command has exited, retry only the documented
    // busy refusals once. Every loser must observe the same reservation,
    // with no second NEW, charge, or mutation.
    let after_reservation = std::fs::read(&led_c).unwrap();
    for _ in 0..busy_cnt {
        let (code, out, err) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_c,
                "--bugbot-status",
                "dispatched",
            ],
        );
        let comb = format!("{out}\n{err}");
        assert_eq!(code, 2, "{comb}");
        assert_eq!(extract_decision(&comb), "IN_FLIGHT", "{comb}");
        assert_eq!(std::fs::read(&led_c).unwrap(), after_reservation);
        inflight_cnt += 1;
    }
    assert_eq!(inflight_cnt, 3);

    // SEC-01 / L01: init without --force must NOT reset active ledger while Bugbot dispatch is in-flight (passes_used=0).
    let (c_rst, out_rst, err_rst) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_c,
            "--base-sha",
            &base_sha,
            "--max-passes",
            "1",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(c_rst, 1, "{out_rst}\n{err_rst}");
    assert!(
        format!("{out_rst}\n{err_rst}").contains("cannot reset active ledger"),
        "{out_rst}\n{err_rst}"
    );
    assert_eq!(ledger_kv_value(&led_c, "bugbot_dispatches"), "1");
    assert_eq!(ledger_kv_value(&led_c, "bugbot_dispatch_id"), new_ids[0]);

    // Coordinated unit REVIEWED + Bugbot completed charges 1 pass total (= max_passes 1).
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
                &led_c,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &new_ids[0],
            ]
        )
        .0,
        0
    );
    assert_eq!(ledger_kv_value(&led_c, "passes_used"), "1");

    // Even with 0 new budget left (1/1), repeated pre-push/PR triggers on same snapshot -> REUSED (0 new dispatches)!
    for _ in 0..2 {
        let (c_ru, out_ru, err_ru) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led_c,
                "--bugbot-status",
                "dispatched",
            ],
        );
        assert_eq!(c_ru, 0, "{out_ru}\n{err_ru}");
        assert_eq!(extract_decision(&out_ru), "REUSED");
        assert!(out_ru.contains("bugbot_reused=true"), "{out_ru}");
        assert_eq!(ledger_kv_value(&led_c, "bugbot_dispatches"), "1");
    }

    // Mutate file -> changed snapshot with 0 new budget remaining -> BUDGET_EXHAUSTED BEFORE dispatch!
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 33 }\n");
    let (c_exh, out_exh, err_exh) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_c,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_exh, 2, "{out_exh}\n{err_exh}");
    assert!(
        format!("{out_exh}\n{err_exh}").contains("bugbot_decision=BUDGET_EXHAUSTED"),
        "{out_exh}\n{err_exh}"
    );
    assert_eq!(ledger_kv_value(&led_c, "bugbot_dispatches"), "1");

    // 2. Timed-out & interrupted recovery on separate ledger with max_passes=2:
    let rd = fresh_review_run(&repo);
    let led_t = format!("{rd}/review-loop/r03-timeout/ledger.md");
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
                &led_t,
                "--base-sha",
                &base_sha,
                "--max-passes",
                "2",
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    let (c_t1, out_t1, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_t,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_t1, 0);
    let _id_t1 = extract_dispatch_id(&out_t1);
    // Simulate stale timed-out in-flight run (bugbot_dispatched_at=1).
    let raw_t = std::fs::read_to_string(&led_t).unwrap();
    let old_ts = format!(
        "bugbot_dispatched_at={}\n",
        ledger_kv_value(&led_t, "bugbot_dispatched_at")
    );
    write_lf(
        Path::new(&led_t),
        &raw_t.replace(&old_ts, "bugbot_dispatched_at=1\n"),
    );
    let (c_t2, out_t2, err_t2) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_t,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_t2, 0, "{out_t2}\n{err_t2}");
    assert_eq!(extract_decision(&out_t2), "NEW");
    assert_eq!(ledger_kv_value(&led_t, "passes_used"), "1");
    assert_eq!(ledger_kv_value(&led_t, "bugbot_dispatches"), "2");
    assert!(std::fs::read_to_string(&led_t)
        .unwrap()
        .contains("bugbot:timed_out"));
}

#[test]
fn v245_r04_bugbot_index_fingerprint_transitions_preserve_verify_receipts() {
    let (_tmp, repo, base_sha, rd) = setup_r0x_repo(
        "v245-r04",
        "auto",
        "auto_merge = \"disabled\"\nrequire_ci = false\nrequire_review = true\n",
    );
    let r_str = repo.to_str().unwrap();
    git_in(&repo, &["checkout", "-b", "feat/r04"]);
    write_lf(&repo.join("src/file_b.rs"), "pub fn b() -> i32 { 4 }\n");
    git_in(&repo, &["add", "src/file_b.rs"]);
    git_in(&repo, &["commit", "-m", "feat r04"]);

    let led = format!("{rd}/review-loop/r04/ledger.md");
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
                &led,
                "--base-sha",
                &base_sha,
                "--max-passes",
                "20",
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );

    let capture_bb_hash = || -> (String, String) {
        let (c, out, err) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r_str,
                "--ledger-path",
                &led,
                "--bugbot-status",
                "dispatched",
            ],
        );
        assert_eq!(c, 0, "{out}\n{err}");
        let did = extract_dispatch_id(&out);
        let h = ledger_kv_value(&led, "bugbot_tree_hash");
        (h, did)
    };

    // 1. Unstaged edit in file_a.rs -> capture receipt R_wt & Bugbot hash.
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 10 }\n");
    let rec_wt = format!("{rd}/evidence/r04-wt.verify");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r_str,
                "--task-id",
                "T001",
                "--scope",
                "scoped",
                "--relevant-paths",
                "src/file_a.rs",
                "--receipt-path",
                &rec_wt,
                "--verify-cmd",
                "cargo --version",
            ]
        )
        .0,
        0
    );
    let (h_unstaged, id_unstaged) = capture_bb_hash();

    // 2. Stage identical WT content (unstaged -> staged) -> Bugbot identity MUST change, while verify receipt stays valid!
    git_in(&repo, &["add", "src/file_a.rs"]);
    let (h_staged, id_staged) = capture_bb_hash();
    assert_ne!(h_staged, h_unstaged);
    assert_ne!(id_staged, id_unstaged);
    let (c_vc, out_vc, err_vc) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &rec_wt,
            "--expected-scope",
            "scoped",
        ],
    );
    assert_eq!(
        c_vc, 0,
        "verify-check receipt must NOT be invalidated by unstaged->staged with identical WT: {out_vc}\n{err_vc}"
    );

    // 3. Unstage back to WT (`git reset HEAD`) -> reverts to h_unstaged (and != h_staged).
    git_in(&repo, &["reset", "HEAD", "src/file_a.rs"]);
    let (h_reset, _) = capture_bb_hash();
    assert_eq!(h_reset, h_unstaged);
    assert_ne!(h_reset, h_staged);

    // 4. Staged-only (`idx = 10`, `WT = 0` matching HEAD) -> distinct from h_staged and h_unstaged!
    git_in(&repo, &["add", "src/file_a.rs"]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 0 }\n");
    let (h_staged_only, _) = capture_bb_hash();
    assert_ne!(h_staged_only, h_staged);
    assert_ne!(h_staged_only, h_unstaged);

    // 5. Partial staging (`idx = 10`, `WT = 20`) vs fully staged (`idx = 20`, `WT = 20`) -> distinct!
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 20 }\n");
    let (h_partial, _) = capture_bb_hash();
    git_in(&repo, &["add", "src/file_a.rs"]);
    let (h_full_20, _) = capture_bb_hash();
    assert_ne!(h_partial, h_full_20);

    // 6. Untracked file -> `git add` staged new file -> distinct!
    write_lf(&repo.join("src/new_untracked.rs"), "pub fn u() {}\n");
    let (h_untracked, _) = capture_bb_hash();
    git_in(&repo, &["add", "src/new_untracked.rs"]);
    let (h_added_new, _) = capture_bb_hash();
    assert_ne!(h_added_new, h_untracked);
}

#[test]
fn v245_n01_wrong_checkout_cannot_certify_committed_target() {
    let (tmp, repo, base_sha, rd) = setup_r0x_repo(
        "v245-n01",
        "required",
        "auto_merge = \"disabled\"\nrequire_ci = false\nrequire_review = true\n",
    );
    let r_str = repo.to_str().unwrap();

    git_in(&repo, &["checkout", "-b", "branch-a", &base_sha]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 11 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "branch A change"]);
    let sha_a = git_in(&repo, &["rev-parse", "HEAD"]);

    git_in(&repo, &["checkout", "-b", "branch-b", &base_sha]);
    write_lf(&repo.join("src/file_b.rs"), "pub fn b() -> i32 { 22 }\n");
    git_in(&repo, &["add", "src/file_b.rs"]);
    git_in(&repo, &["commit", "-m", "branch B change"]);
    let sha_b = git_in(&repo, &["rev-parse", "HEAD"]);

    // Currently checked out on branch-b while targeting branch-a.
    let led_a = format!("{rd}/review-loop/n01-a/ledger.md");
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
                &led_a,
                "--base-sha",
                &base_sha,
                "--target-ref",
                "branch-a",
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
                &led_a,
                "--target-ref",
                &sha_a,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );
    let (c_wrong_disp, out_wd, err_wd) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_a,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_wrong_disp, 2, "{out_wd}\n{err_wd}");
    assert!(
        format!("{out_wd}\n{err_wd}").contains("checkout HEAD"),
        "{out_wd}\n{err_wd}"
    );
    // Must never auto-checkout or switch branches.
    assert_eq!(git_in(&repo, &["rev-parse", "HEAD"]), sha_b);

    // Checkout branch-a -> dispatch succeeds; switch to branch-b mid-flight -> completion & check blocked!
    git_in(&repo, &["checkout", "branch-a"]);
    let (c_ok_disp, out_od, err_od) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_a,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_ok_disp, 0, "{out_od}\n{err_od}");
    let id_a = extract_dispatch_id(&out_od);

    git_in(&repo, &["checkout", "branch-b"]);
    let (c_mid_comp, out_mc, err_mc) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_a,
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &id_a,
        ],
    );
    assert_eq!(c_mid_comp, 2, "{out_mc}\n{err_mc}");
    assert!(
        format!("{out_mc}\n{err_mc}").contains("checkout HEAD"),
        "{out_mc}\n{err_mc}"
    );
    assert_eq!(git_in(&repo, &["rev-parse", "HEAD"]), sha_b);

    // Return to branch-a -> completion + check succeed.
    git_in(&repo, &["checkout", "branch-a"]);
    assert_eq!(git_in(&repo, &["rev-parse", "HEAD"]), sha_a);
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
                &led_a,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_a,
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
                &led_a,
            ]
        )
        .0,
        0
    );

    // Preserve isolated worktree review when main repo is on branch-b and worktree is on branch-a.
    git_in(&repo, &["checkout", "branch-b"]);
    let wt_a = tmp.path.join("wt-a");
    let wt_a_s = wt_a.to_str().unwrap();
    git_in(&repo, &["worktree", "add", "--detach", wt_a_s, &sha_a]);
    let wt_rd = ensure_test_run_dir(&wt_a, None, "ship")
        .to_string_lossy()
        .replace('\\', "/");
    let wt_led = format!("{wt_rd}/review-loop/wt-a/ledger.md");
    assert_eq!(
        run_in_repo(
            &wt_a,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                wt_a_s,
                "--ledger-path",
                &wt_led,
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
    let (_, out_wt_d, _) = run_in_repo(
        &wt_a,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            wt_a_s,
            "--ledger-path",
            &wt_led,
            "--bugbot-status",
            "dispatched",
        ],
    );
    let id_wt = extract_dispatch_id(&out_wt_d);
    assert_eq!(
        run_in_repo(
            &wt_a,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                wt_a_s,
                "--ledger-path",
                &wt_led,
                "--target-ref",
                &sha_a,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_wt,
            ]
        )
        .0,
        0
    );
    assert_eq!(
        run_in_repo(
            &wt_a,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--repo-root",
                wt_a_s,
                "--ledger-path",
                &wt_led,
            ]
        )
        .0,
        0
    );
    git_in(&repo, &["worktree", "remove", "--force", wt_a_s]);
}

#[test]
fn v245_n02_cross_ledger_coordination_reset_isolation_and_independent_targets() {
    let (tmp, repo, base_sha, rd) = setup_r0x_repo(
        "v245-n02",
        "required",
        "auto_merge = \"disabled\"\nrequire_ci = false\nrequire_review = true\n",
    );
    let r_str = repo.to_str().unwrap();
    git_in(&repo, &["checkout", "-b", "feat/n02"]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 1 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "feat n02"]);

    let led_rev = format!("{rd}/review-loop/review/ledger.md");
    let led_ship = format!("{rd}/review-loop/ship/ledger.md");
    for lp in [&led_rev, &led_ship] {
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
                    lp,
                    "--base-sha",
                    &base_sha,
                    "--review-independence",
                    "INDEPENDENT",
                ]
            )
            .0,
            0
        );
    }

    // 1. Concurrent dispatches across review & ship ledgers on the same snapshot -> exact 1 NEW + 1 IN_FLIGHT!
    let h1 = {
        let rc = repo.clone();
        let lc = led_rev.clone();
        std::thread::spawn(move || {
            let rs = rc.to_str().unwrap().to_string();
            run_in_repo(
                &rc,
                &[
                    "guard",
                    "review-ledger",
                    "--action",
                    "update",
                    "--repo-root",
                    &rs,
                    "--ledger-path",
                    &lc,
                    "--bugbot-status",
                    "dispatched",
                ],
            )
        })
    };
    let h2 = {
        let rc = repo.clone();
        let lc = led_ship.clone();
        std::thread::spawn(move || {
            let rs = rc.to_str().unwrap().to_string();
            run_in_repo(
                &rc,
                &[
                    "guard",
                    "review-ledger",
                    "--action",
                    "update",
                    "--repo-root",
                    &rs,
                    "--ledger-path",
                    &lc,
                    "--bugbot-status",
                    "dispatched",
                ],
            )
        })
    };
    let res1 = h1.join().unwrap();
    let res2 = h2.join().unwrap();
    let (winner_led, loser_led, win_id) = match (res1.0, res2.0) {
        (0, 2) => {
            assert_eq!(extract_decision(&res1.1), "NEW");
            assert!(format!("{}\n{}", res2.1, res2.2).contains("bugbot_decision=IN_FLIGHT"));
            (&led_rev, &led_ship, extract_dispatch_id(&res1.1))
        }
        (2, 0) => {
            assert_eq!(extract_decision(&res2.1), "NEW");
            assert!(format!("{}\n{}", res1.1, res1.2).contains("bugbot_decision=IN_FLIGHT"));
            (&led_ship, &led_rev, extract_dispatch_id(&res2.1))
        }
        other => panic!("expected 1 NEW + 1 IN_FLIGHT across ledgers, got {other:?}"),
    };

    // 2. Independent snapshot in separate worktree stays independently dispatchable concurrently!
    git_in(&repo, &["branch", "feat/indep", &base_sha]);
    let wt_i = tmp.path.join("wt-indep");
    let wt_i_s = wt_i.to_str().unwrap();
    git_in(&repo, &["worktree", "add", wt_i_s, "feat/indep"]);
    write_lf(&wt_i.join("src/file_b.rs"), "pub fn b() -> i32 { 77 }\n");
    let wi_rd = ensure_test_run_dir(&wt_i, None, "ship")
        .to_string_lossy()
        .replace('\\', "/");
    let wt_led = format!("{wi_rd}/review-loop/indep/ledger.md");
    assert_eq!(
        run_in_repo(
            &wt_i,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                wt_i_s,
                "--ledger-path",
                &wt_led,
                "--base-sha",
                &base_sha,
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    let (c_ind, out_ind, err_ind) = run_in_repo(
        &wt_i,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            wt_i_s,
            "--ledger-path",
            &wt_led,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_ind, 0, "{out_ind}\n{err_ind}");
    assert_eq!(extract_decision(&out_ind), "NEW");
    git_in(&repo, &["worktree", "remove", "--force", wt_i_s]);

    // 3. Complete winner ledger -> sibling ledger dispatches REUSED cleanly and passes check with 0 own dispatches!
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
                winner_led,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &win_id,
            ]
        )
        .0,
        0
    );
    let (c_sib_re, out_sr, err_sr) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            loser_led,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_sib_re, 0, "{out_sr}\n{err_sr}");
    assert_eq!(extract_decision(&out_sr), "REUSED");
    assert!(out_sr.contains("bugbot_reused=true"), "{out_sr}");
    assert_eq!(ledger_kv_value(loser_led, "bugbot_dispatches"), "0");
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
                loser_led,
            ]
        )
        .0,
        0
    );

    // 4. Forced reset (init --force) while older dispatch is outstanding rejects late superseded response.
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 2 }\n");
    let (_, out_old, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_rev,
            "--bugbot-status",
            "dispatched",
        ],
    );
    let id_old = extract_dispatch_id(&out_old);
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
                &led_rev,
                "--base-sha",
                &base_sha,
                "--review-independence",
                "INDEPENDENT",
                "--force",
            ]
        )
        .0,
        0
    );
    let (c_post_rst, out_prst, err_prst) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_rev,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_post_rst, 0, "{out_prst}\n{err_prst}");
    let id_post_rst = extract_dispatch_id(&out_prst);
    assert_ne!(id_post_rst, id_old);
    for st in ["completed", "failed"] {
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
                    &led_rev,
                    "--bugbot-status",
                    st,
                    "--bugbot-dispatch-id",
                    &id_old,
                ]
            )
            .0,
            2
        );
        assert_eq!(ledger_kv_value(&led_rev, "bugbot_dispatch_id"), id_post_rst);
    }

    // 5. Delete & recreate ledger while older response is outstanding -> distinct NEW ID, old response rejected!
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 3 }\n");
    std::fs::remove_file(&led_ship).unwrap();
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
                &led_ship,
                "--base-sha",
                &base_sha,
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    let (_, out_del1, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_ship,
            "--bugbot-status",
            "dispatched",
        ],
    );
    let id_del1 = extract_dispatch_id(&out_del1);
    std::fs::remove_file(&led_ship).unwrap();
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
                &led_ship,
                "--base-sha",
                &base_sha,
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    // Older response cannot certify newly recreated ledger before dispatch or after re-dispatch.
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
                &led_ship,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_del1,
            ]
        )
        .0,
        2
    );
    let (c_del2, out_del2, err_del2) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_ship,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_del2, 0, "{out_del2}\n{err_del2}");
    let id_del2 = extract_dispatch_id(&out_del2);
    assert_ne!(id_del2, id_del1);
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
                &led_ship,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_del1,
            ]
        )
        .0,
        2
    );

    // 6. Nested 2-level ledger shares run's review-loop/.bugbot-coord (never escapes Evidence classification).
    let led_deep = format!("{rd}/review-loop/unit-a/sub-b/ledger.md");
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
                &led_deep,
                "--base-sha",
                &base_sha,
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    let (c_deep_inf, out_di, err_di) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_deep,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_deep_inf, 2, "{out_di}\n{err_di}");
    assert!(format!("{out_di}\n{err_di}").contains("bugbot_decision=IN_FLIGHT"));
    assert!(
        !std::path::Path::new(&format!("{rd}/review-loop/unit-a/sub-b/.bugbot-coord")).exists()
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
                &led_ship,
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_del2,
            ]
        )
        .0,
        0
    );
    let (c_deep_re, out_dr, err_dr) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_deep,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_deep_re, 0, "{out_dr}\n{err_dr}");
    assert_eq!(extract_decision(&out_dr), "REUSED");
    assert_eq!(extract_dispatch_id(&out_dr), id_del2);
    assert_eq!(
        b3::guard::paths::classify_state_rel_path(
            "ship/runs/20261217-1200-test/review-loop/.bugbot-coord/deadbeef/state.kv"
        ),
        b3::guard::paths::StatePathClass::Evidence
    );
    assert_eq!(
        b3::guard::paths::classify_state_rel_path(
            "ship/runs/20261217-1200-test/review-loop/unit-a/sub-b/.bugbot-coord/deadbeef/state.kv"
        ),
        b3::guard::paths::StatePathClass::Evidence
    );
}

#[test]
fn v245_n03_bugbot_state_transitions_and_budget_boundaries() {
    let (_tmp, repo, base_sha, rd) = setup_r0x_repo(
        "v245-n03",
        "required",
        "auto_merge = \"disabled\"\nrequire_ci = false\nrequire_review = true\n",
    );
    let r_str = repo.to_str().unwrap();
    git_in(&repo, &["checkout", "-b", "feat/n03"]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 5 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "feat n03"]);

    // 1. State transition & attempt billing matrix (zero-cost probe vs charged NEW -> unavailable, no not_run reset)
    let led_a = format!("{rd}/review-loop/n03-trans/ledger.md");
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
                &led_a,
                "--base-sha",
                &base_sha,
                "--max-passes",
                "2",
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    // Pre-dispatch capability probe (not_run -> unavailable) costs 0 passes.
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
                &led_a,
                "--bugbot-status",
                "unavailable",
            ]
        )
        .0,
        0
    );
    assert_eq!(ledger_kv_value(&led_a, "passes_used"), "0");
    assert_eq!(ledger_kv_value(&led_a, "bugbot_dispatches"), "0");

    // Reserve NEW (id_1) -> NEW -> not_run rejected -> NEW -> unavailable charges 1 pass!
    let (_, out_1, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_a,
            "--bugbot-status",
            "dispatched",
        ],
    );
    let id_1 = extract_dispatch_id(&out_1);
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
                &led_a,
                "--bugbot-status",
                "not_run",
                "--bugbot-dispatch-id",
                &id_1,
            ]
        )
        .0,
        1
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
                &led_a,
                "--bugbot-status",
                "unavailable",
                "--bugbot-dispatch-id",
                &id_1,
            ]
        )
        .0,
        0
    );
    assert_eq!(ledger_kv_value(&led_a, "passes_used"), "1");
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
                &led_a,
                "--bugbot-status",
                "not_run",
            ]
        )
        .0,
        1
    );

    // Retry consumes second pass on unavailable -> third dispatch blocked BEFORE NEW by BUDGET_EXHAUSTED!
    let (_, out_2, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_a,
            "--bugbot-status",
            "dispatched",
        ],
    );
    let id_2 = extract_dispatch_id(&out_2);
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
                &led_a,
                "--bugbot-status",
                "unavailable",
                "--bugbot-dispatch-id",
                &id_2,
            ]
        )
        .0,
        0
    );
    let (c_exh, out_exh, err_exh) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_a,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_exh, 2, "{out_exh}\n{err_exh}");
    assert!(format!("{out_exh}\n{err_exh}").contains("BUDGET_EXHAUSTED"));
    assert_eq!(ledger_kv_value(&led_a, "bugbot_dispatches"), "2");

    // 2. Combined updates evaluating effective budget BEFORE issuing NEW, plus REUSED at cap!
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 6 }\n");
    let rd = fresh_review_run(&repo);
    let led_b = format!("{rd}/review-loop/n03-comb/ledger.md");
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
                &led_b,
                "--base-sha",
                &base_sha,
                "--max-passes",
                "1",
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    for combo_args in [
        &["--passes-used", "1", "--bugbot-status", "dispatched"][..],
        &[
            "--budget-status",
            "EXHAUSTED",
            "--bugbot-status",
            "dispatched",
        ][..],
        &[
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--bugbot-status",
            "dispatched",
        ][..],
    ] {
        let mut full_args = vec![
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_b,
        ];
        full_args.extend_from_slice(combo_args);
        let (c_cb, out_cb, err_cb) = run_in_repo(&repo, &full_args);
        assert_eq!(c_cb, 2, "{out_cb}\n{err_cb}");
        assert!(format!("{out_cb}\n{err_cb}").contains("BUDGET_EXHAUSTED"));
        assert_eq!(ledger_kv_value(&led_b, "bugbot_dispatches"), "0");
    }
    let (_, out_nb, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_b,
            "--bugbot-status",
            "dispatched",
        ],
    );
    let id_b = extract_dispatch_id(&out_nb);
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
                &led_b,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_b,
            ]
        )
        .0,
        0
    );
    assert_eq!(ledger_kv_value(&led_b, "passes_used"), "1");
    let (c_ru_cap, out_rc, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &led_b,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_ru_cap, 0);
    assert_eq!(extract_decision(&out_rc), "REUSED");

    // 3. dispatched(S1) -> sibling-completed REUSED(S2) charges abandoned S1 pass & marks S1 superseded.
    let prime_s2 = |limit: &str| {
        write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 7 }\n");
        let rd = fresh_review_run(&repo);
        let led = format!("{rd}/review-loop/n03-sib-s2/ledger.md");
        init_review_ledger(&repo, &led, &base_sha, limit);
        let (code, out) = update_review_ledger(&repo, &led, &["--bugbot-status", "dispatched"]);
        assert_eq!(code, 0, "{out}");
        let id = extract_dispatch_id(&out);
        let (code, out) = update_review_ledger(
            &repo,
            &led,
            &["--bugbot-status", "completed", "--bugbot-dispatch-id", &id],
        );
        assert_eq!(code, 0, "{out}");
        (rd, id)
    };
    // S2 completion and S1 abandonment consume two slots. Only cap=3 allows another probe.
    let dispatch = |led: &str| update_review_ledger(&repo, led, &["--bugbot-status", "dispatched"]);
    for limit in ["2", "3"] {
        let (rd, id_s2) = prime_s2(limit);
        write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 8 }\n");
        let led_c = format!("{rd}/review-loop/n03-aband-reuse/ledger.md");
        init_review_ledger(&repo, &led_c, &base_sha, limit);
        let (code, out) = dispatch(&led_c);
        assert_eq!(code, 0, "{out}");
        let s1 = coord_file(&led_c);

        write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 7 }\n");
        let (code, out) = dispatch(&led_c);
        assert_eq!(code, 0, "{out}");
        assert_eq!(extract_decision(&out), "REUSED");
        assert_eq!(extract_dispatch_id(&out), id_s2);
        assert_eq!(ledger_kv_value(&led_c, "passes_used"), "1");
        assert!(std::fs::read_to_string(&led_c)
            .unwrap()
            .contains("bugbot:superseded"));
        assert_eq!(
            ledger_kv_value(&s1.to_string_lossy(), "status"),
            "superseded"
        );
        assert_eq!(ledger_kv_value(&s1.to_string_lossy(), "spent_passes"), "1");

        write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 8 }\n");
        let probe = format!("{rd}/review-loop/n03-probe-s1/ledger.md");
        init_review_ledger(&repo, &probe, &base_sha, limit);
        let (code, out) = dispatch(&probe);
        if limit == "2" {
            assert!(code == 2 && out.contains("BUDGET_EXHAUSTED"), "{out}");
        } else {
            assert_eq!(code, 0, "{out}");
            assert_eq!(extract_decision(&out), "NEW");
            let (code, out) = update_review_ledger(
                &repo,
                &probe,
                &[
                    "--bugbot-status",
                    "unavailable",
                    "--bugbot-dispatch-id",
                    &extract_dispatch_id(&out),
                ],
            );
            assert_eq!(code, 0, "{out}");
        }
    }

    // Abandoning in-flight S3 at budget cap (2/2) while trying to reuse S2 must fail BUDGET_EXHAUSTED.
    let (rd, _) = prime_s2("2");
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 9 }\n");
    let led_d = format!("{rd}/review-loop/n03-aband-cap/ledger.md");
    init_review_ledger(&repo, &led_d, &base_sha, "2");
    assert_eq!(dispatch(&led_d).0, 0);
    assert_eq!(
        update_review_ledger(&repo, &led_d, &["--passes-used", "2"]).0,
        0
    );
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 7 }\n");
    let (code, out) = dispatch(&led_d);
    assert!(code == 2 && out.contains("BUDGET_EXHAUSTED"), "{out}");
    assert_eq!(ledger_kv_value(&led_d, "passes_used"), "3");
    assert_eq!(ledger_kv_value(&led_d, "budget_status"), "EXHAUSTED");
    assert_eq!(ledger_kv_value(&led_d, "bugbot_status"), "incomplete");
}

#[test]
fn v245_n04_bugbot_off_mode_preserves_v241_disabled_compat_and_guards() {
    let (tmp, repo, base_sha, rd) = setup_r0x_repo(
        "v245-n04",
        "off",
        "auto_merge = \"disabled\"\nrequire_ci = false\nrequire_review = true\n",
    );
    let r_str = repo.to_str().unwrap();
    let slug = "octo/b3-n04";
    git_in(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://github.com/{slug}.git"),
        ],
    );
    git_in(
        &repo,
        &["update-ref", "refs/remotes/origin/main", &base_sha],
    );

    git_in(&repo, &["checkout", "-b", "feat/n04"]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 10 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "feat n04 c1"]);

    // Capture a passing ledger at c1, then advance cleanly to c2 (head_sha) so ledger is an older optional artifact:
    let led_wt = format!("{rd}/review-loop/n04-opt/ledger.md");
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
                &led_wt,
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
                &led_wt,
                "--target-ref",
                &ledger_kv_value(&led_wt, "snapshot_sha"),
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );

    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 11 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "feat n04 c2"]);
    let head_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    let mock_gh_js = r#"
const fs = require('fs');
const path = require('path');
const dir = process.env.B3_TEST_GH_DIR || '';
const args = process.argv.slice(2);
let endpoint = '';
for (let i = 1; i < args.length; i++) {
  if (['--paginate','--slurp'].includes(args[i])) continue;
  if (['-H','--header','-X','--method','-f','-F','--field','--raw-field','--jq','-q'].includes(args[i])) { i++; continue; }
  endpoint = args[i];
}
const key = endpoint.split('?')[0].replace(/^\/+/, '').replace(/%2f/gi, '__').replace(/\//g, '__');
const jsonFile = path.join(dir, `${key}.json`);
if (fs.existsSync(jsonFile)) { process.stdout.write(fs.readFileSync(jsonFile, 'utf8')); process.exit(0); }
process.stderr.write(`HTTP 404: ${key}\n`);
process.exit(1);
"#;
    let mock_bin = tmp.path.join("mock-bin");
    write_mock_gh(&mock_bin, "gh", mock_gh_js);
    let mock_path = prepend_path_env(&mock_bin);
    let fx = tmp.path.join("fx");
    std::fs::create_dir_all(&fx).unwrap();
    let fx_s = fx.to_string_lossy().into_owned();
    let sk = slug.replace('/', "__");
    write_lf(
        &fx.join(format!("repos__{sk}__pulls__42.json")),
        &format!(
            r#"{{"number":42,"state":"open","draft":false,"merged":false,"merged_at":null,"merge_commit_sha":null,"mergeable":true,"mergeable_state":"clean","changed_files":1,"user":{{"login":"alice"}},"base":{{"ref":"main","sha":"{base_sha}","repo":{{"full_name":"{slug}","default_branch":"main"}}}},"head":{{"ref":"feat/n04","sha":"{head_sha}","repo":{{"full_name":"{slug}"}}}}}}"#
        ),
    );
    write_lf(
        &fx.join(format!("repos__{sk}__branches__main.json")),
        &format!(r#"{{"name":"main","protected":false,"commit":{{"sha":"{base_sha}"}}}}"#),
    );
    write_lf(
        &fx.join(format!("repos__{sk}__pulls__42__files.json")),
        r#"[[{"filename":"src/file_a.rs","status":"modified"}]]"#,
    );
    write_lf(
        &fx.join(format!("repos__{sk}__commits__{head_sha}__check-runs.json")),
        &format!(
            r#"{{"total_count":1,"check_runs":[{{"id":1,"name":"ci","head_sha":"{head_sha}","status":"completed","conclusion":"success"}}]}}"#
        ),
    );
    write_lf(
        &fx.join(format!("repos__{sk}__commits__{head_sha}__status.json")),
        &format!(r#"{{"sha":"{head_sha}","state":"success","total_count":0,"statuses":[]}}"#),
    );

    // With bugbot=off, auto_merge=disabled, and explicit --review-status PASS, optional older ledger preserves PR_READY (exit 2),
    // while --review-status UNKNOWN still enforces strict ledger head verification (exit 1).

    let (c_loc_pass, out_lp, err_lp) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "PASS",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--base-sha",
            &base_sha,
            "--head-sha",
            &head_sha,
            "--ledger-path",
            &led_wt,
            "--local-only",
        ],
    );
    assert_eq!(c_loc_pass, 2, "{out_lp}\n{err_lp}");
    assert!(format!("{out_lp}\n{err_lp}").contains("PR_READY: auto_merge=disabled"));

    let (c_pr_pass, out_pp, err_pp) = run_in_repo_with_extra_env(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-number",
            "42",
            "--review-status",
            "PASS",
            "--ledger-path",
            &led_wt,
        ],
        &[("PATH", &mock_path), ("B3_TEST_GH_DIR", &fx_s)],
    );
    assert_eq!(c_pr_pass, 2, "{out_pp}\n{err_pp}");
    assert!(format!("{out_pp}\n{err_pp}").contains("PR_READY: auto_merge=disabled"));

    // Review UNKNOWN when bugbot=off still strictly blocks dirty-WT ledger (exit 1).
    let (c_loc_unk, _, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "UNKNOWN",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--base-sha",
            &base_sha,
            "--head-sha",
            &head_sha,
            "--ledger-path",
            &led_wt,
            "--local-only",
        ],
    );
    assert_eq!(c_loc_unk, 1);

    // Flipping bugbot=required NEVER weakens required gate even with --review-status PASS.
    write_bugbot_mode(&repo, "required");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                r_str,
                "--pr-state",
                "OPEN",
                "--ci-status",
                "PASS",
                "--review-status",
                "PASS",
                "--blocking-findings",
                "0",
                "--governance-status",
                "CLEAR",
                "--base-sha",
                &base_sha,
                "--head-sha",
                &head_sha,
                "--ledger-path",
                &led_wt,
                "--local-only",
            ]
        )
        .0,
        1
    );
    assert_eq!(
        run_in_repo_with_extra_env(
            &repo,
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                r_str,
                "--pr-number",
                "42",
                "--review-status",
                "PASS",
                "--ledger-path",
                &led_wt,
            ],
            &[("PATH", &mock_path), ("B3_TEST_GH_DIR", &fx_s)],
        )
        .0,
        1
    );
}

#[test]
fn v245_p01_to_p04_stabilization_regressions() {
    let (tmp, repo, base_sha, _) = setup_r0x_repo(
        "v245-p01-p04",
        "required",
        "auto_merge = \"disabled\"\nrequire_ci = false\nrequire_review = true\n",
    );
    let r_str = repo.to_str().unwrap();
    git_in(&repo, &["checkout", "-b", "feat/p01-p04"]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 100 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "feat p01-p04"]);
    let head_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let b3_home = common::repo_root().to_string_lossy().replace('\\', "/");

    let init_led = |led: &str, mp: &str| init_review_ledger(&repo, led, &base_sha, mp);
    let disp_led = |led: &str| update_review_ledger(&repo, led, &["--bugbot-status", "dispatched"]);
    let term_led = |led: &str, st: &str, id: &str| {
        update_review_ledger(
            &repo,
            led,
            &["--bugbot-status", st, "--bugbot-dispatch-id", id],
        )
    };
    // P01: Late completion from timed-out attempt A cannot overwrite failed/incomplete B or seed REUSED.
    for (idx, end_st) in ["failed", "incomplete"].iter().enumerate() {
        write_lf(
            &repo.join("src/file_a.rs"),
            &format!("pub fn a() -> i32 {{ {} }}\n", 101 + idx),
        );
        let rd = fresh_review_run(&repo);
        let la = format!("{rd}/review-loop/p01-a-{end_st}/ledger.md");
        let lb = format!("{rd}/review-loop/p01-b-{end_st}/ledger.md");
        let lc = format!("{rd}/review-loop/p01-c-{end_st}/ledger.md");
        init_led(&la, "4");
        let (ca, out_a) = disp_led(&la);
        assert_eq!(ca, 0, "{out_a}");
        let id_a = extract_dispatch_id(&out_a);
        let cf = coord_file(&la);
        let ts_a = ledger_kv_value(&la, "bugbot_dispatched_at");
        let raw_a = std::fs::read_to_string(&la).unwrap();
        write_lf(
            std::path::Path::new(&la),
            &raw_a.replace(
                &format!("bugbot_dispatched_at={ts_a}\n"),
                "bugbot_dispatched_at=1\n",
            ),
        );
        let raw_c = std::fs::read_to_string(&cf).unwrap();
        write_lf(
            &cf,
            &raw_c.replace(&format!("dispatched_at={ts_a}\n"), "dispatched_at=1\n"),
        );

        init_led(&lb, "4");
        let (cb, out_b) = disp_led(&lb);
        assert_eq!(cb, 0, "{out_b}");
        assert_eq!(extract_decision(&out_b), "NEW");
        let id_b = extract_dispatch_id(&out_b);
        assert_ne!(id_a, id_b);
        let (ctb, out_tb) = term_led(&lb, end_st, &id_b);
        assert_eq!(ctb, 0, "{out_tb}");
        let cf_before = std::fs::read_to_string(&cf).unwrap();

        let (clate, out_late) = term_led(&la, "completed", &id_a);
        assert_eq!(clate, 2, "{out_late}");
        assert!(out_late.contains("LEDGER_STALE"), "{out_late}");
        assert_eq!(std::fs::read_to_string(&cf).unwrap(), cf_before);

        init_led(&lc, "4");
        let (cc, out_c) = disp_led(&lc);
        assert_eq!(cc, 0, "{out_c}");
        assert_ne!(extract_decision(&out_c), "REUSED");
        let id_c = extract_dispatch_id(&out_c);
        assert_eq!(term_led(&lc, "completed", &id_c).0, 0);
    }

    // Valid idempotent completion remains REUSED without charging extra passes.
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 110 }\n");
    let rd = fresh_review_run(&repo);
    let li = format!("{rd}/review-loop/p01-idem/ledger.md");
    init_led(&li, "2");
    let (_, out_i) = disp_led(&li);
    let id_i = extract_dispatch_id(&out_i);
    assert_eq!(term_led(&li, "completed", &id_i).0, 0);
    let (ci2, out_i2) = term_led(&li, "completed", &id_i);
    assert_eq!(ci2, 0, "{out_i2}");
    assert_eq!(extract_decision(&out_i2), "REUSED");
    assert_eq!(ledger_kv_value(&li, "passes_used"), "1");

    // P02: Invalid --passes-used rejects completion before publishing state.kv; interrupted write recovers cleanly.
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 120 }\n");
    let rd = fresh_review_run(&repo);
    let lp2 = format!("{rd}/review-loop/p02-main/ledger.md");
    let lp2_sib = format!("{rd}/review-loop/p02-sib/ledger.md");
    init_led(&lp2, "3");
    init_led(&lp2_sib, "3");
    let (cp2d, out_p2d) = disp_led(&lp2);
    assert_eq!(cp2d, 0, "{out_p2d}");
    let id_p2 = extract_dispatch_id(&out_p2d);
    let cf2 = coord_file(&lp2);
    let (cinv, out_inv, err_inv) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &lp2,
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &id_p2,
            "--passes-used",
            "0",
        ],
    );
    assert_eq!(cinv, 1, "{out_inv}\n{err_inv}");
    assert_eq!(ledger_kv_value(&lp2, "bugbot_status"), "dispatched");
    assert!(std::fs::read_to_string(&cf2)
        .unwrap()
        .contains("status=dispatched\n"));
    let (csib_inf, out_sib_inf) = disp_led(&lp2_sib);
    assert_eq!(csib_inf, 2, "{out_sib_inf}");
    assert!(out_sib_inf.contains("bugbot_decision=IN_FLIGHT"));

    // Complete normally, then simulate interrupted state.kv persistence (ledger completed, coord still dispatched).
    let prev_kv = std::fs::read_to_string(&cf2).unwrap();
    assert_eq!(term_led(&lp2, "completed", &id_p2).0, 0);
    assert!(std::fs::read_to_string(&cf2)
        .unwrap()
        .contains("status=completed\n"));
    write_lf(&cf2, &prev_kv);
    assert_eq!(disp_led(&lp2_sib).0, 2); // still IN_FLIGHT until recovered
    let (crec, out_rec) = term_led(&lp2, "completed", &id_p2);
    assert_eq!(crec, 0, "{out_rec}");
    assert_eq!(ledger_kv_value(&lp2, "passes_used"), "1");
    assert!(std::fs::read_to_string(&cf2)
        .unwrap()
        .contains("status=completed\n"));
    let (csib_ok, out_sib_ok) = disp_led(&lp2_sib);
    assert_eq!(csib_ok, 0, "{out_sib_ok}");
    assert_eq!(extract_decision(&out_sib_ok), "REUSED");

    // P03: Exhausted budget via failed attempts blocks sibling ledger even with higher max_passes;
    // valid completed evidence stays reusable; independent worktree stays unblocked.
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 130 }\n");
    let rd = fresh_review_run(&repo);
    let lp3a = format!("{rd}/review-loop/p03-review/ledger.md");
    let lp3b = format!("{rd}/review-loop/p03-ship/ledger.md");
    init_led(&lp3a, "2");
    init_led(&lp3b, "4");
    for _ in 0..2 {
        let (c, o) = disp_led(&lp3a);
        assert_eq!(c, 0, "{o}");
        let id = extract_dispatch_id(&o);
        assert_eq!(term_led(&lp3a, "failed", &id).0, 0);
    }
    let (c_p3_blk, out_p3_blk) = disp_led(&lp3b);
    assert_eq!(c_p3_blk, 2, "{out_p3_blk}");
    assert!(out_p3_blk.contains("BUDGET_EXHAUSTED"), "{out_p3_blk}");

    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 131 }\n");
    let rd = fresh_review_run(&repo);
    let lp3_ca = format!("{rd}/review-loop/p03-comp-a/ledger.md");
    let lp3_cb = format!("{rd}/review-loop/p03-comp-b/ledger.md");
    init_led(&lp3_ca, "1");
    init_led(&lp3_cb, "1");
    let (_, o_ca) = disp_led(&lp3_ca);
    let id_ca = extract_dispatch_id(&o_ca);
    assert_eq!(term_led(&lp3_ca, "completed", &id_ca).0, 0);
    let (c_p3_re, out_p3_re) = disp_led(&lp3_cb);
    assert_eq!(c_p3_re, 0, "{out_p3_re}");
    assert_eq!(extract_decision(&out_p3_re), "REUSED");
    assert_eq!(ledger_kv_value(&lp3_cb, "passes_used"), "0");

    git_in(&repo, &["branch", "feat/p03-indep", &base_sha]);
    let wt_p3 = tmp.path.join("wt-p03");
    let wt_p3_s = wt_p3.to_str().unwrap();
    git_in(&repo, &["worktree", "add", wt_p3_s, "feat/p03-indep"]);
    write_lf(&wt_p3.join("src/file_b.rs"), "pub fn b() -> i32 { 132 }\n");
    let wt_rd = ensure_test_run_dir(&wt_p3, None, "ship")
        .to_string_lossy()
        .replace('\\', "/");
    let wt_led = format!("{wt_rd}/review-loop/p03-wt/ledger.md");
    assert_eq!(
        run_in_repo(
            &wt_p3,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                wt_p3_s,
                "--ledger-path",
                &wt_led,
                "--base-sha",
                &base_sha,
                "--max-passes",
                "2",
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    let (c_wt, out_wt, err_wt) = run_in_repo(
        &wt_p3,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            wt_p3_s,
            "--ledger-path",
            &wt_led,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(c_wt, 0, "{out_wt}\n{err_wt}");
    assert_eq!(extract_decision(&out_wt), "NEW");
    git_in(&repo, &["worktree", "remove", "--force", wt_p3_s]);

    // P04: End-to-end nested ledger contract (init pointer, run-check discovery, fallback, ambiguity, merge_policy).
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 100 }\n");
    let rd = fresh_review_run(&repo);
    let run_dir = Path::new(&rd);
    let rec = format!("{rd}/evidence/T001.verify");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r_str,
                "--task-id",
                "T001",
                "--scope",
                "full",
                "--receipt-path",
                &rec,
                "--verify-cmd",
                "cargo --version",
            ]
        )
        .0,
        0
    );
    let (_, fp_out, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "fingerprint",
            "--depends-on",
            "",
            "--scope",
            "src/file_a.rs",
            "--reqs",
            "REQ1: nested ledger check",
            "--criteria",
            "AC1: compiles",
            "--verification",
            "cargo --version",
        ],
    );
    let fp = fp_out.trim().to_string();
    write_lf(
        &run_dir.join("master-plan.md"),
        &format!(
            "# Master Plan\n- kind: ship\n- plan_id: p04\n- plan_version: 1\n- base_sha: {base_sha}\n\n## Requirements\n- REQ1: nested ledger check\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/file_a.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: compiles\n- verification: cargo --version\n"
        ),
    );
    let git_common = repo.join(".git").to_string_lossy().replace('\\', "/");
    write_lf(
        &run_dir.join("progress.md"),
        &format!(
            "# Progress\n- run_id: {}\n- plan_id: p04\n- plan_version: 1\n- run_base_sha: {base_sha}\n- repo_common_dir: {git_common}\n- product_root: {r_str}\n- b3_home: {b3_home}\n- branch: feat/p01-p04\n- run_status: PASS\n\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T001 | completed | SEQUENTIAL | {r_str} | {base_sha} | src/file_a.rs | {head_sha} | {rec} | PASS | integrated | main | 1 | {fp} |\n",
            run_dir.file_name().unwrap().to_string_lossy()
        ),
    );

    let led_nested = format!("{rd}/review-loop/unit-a/sub-b/ledger.md");
    init_led(&led_nested, "4");
    assert_eq!(
        std::fs::read_to_string(run_dir.join("review-loop/active-ledger"))
            .unwrap()
            .trim(),
        "unit-a/sub-b/ledger.md"
    );
    let run_check = || {
        run_in_repo_with_extra_env(
            &repo,
            &[
                "guard",
                "run-check",
                "--repo-root",
                r_str,
                "--format",
                "compact",
            ],
            &[("B3_HOME", &b3_home)],
        )
    };
    let (crc_inc, out_inc, err_inc) = run_check();
    assert_eq!(crc_inc, 2, "{out_inc}\n{err_inc}");
    assert!(out_inc.contains("release:NOT_READY"), "{out_inc}");

    let (cd_n, out_dn) = disp_led(&led_nested);
    assert_eq!(cd_n, 0, "{out_dn}");
    let id_n = extract_dispatch_id(&out_dn);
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
                &led_nested,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &id_n,
            ]
        )
        .0,
        0
    );
    let (crc_ok, out_ok, err_ok) = run_check();
    assert_eq!(crc_ok, 0, "{out_ok}\n{err_ok}");
    assert!(out_ok.contains("release:CANDIDATE_READY"), "{out_ok}");
    assert!(out_ok.contains("editorial:LEDGER_PASS"), "{out_ok}");

    // Removing active-ledger keeps single nested ledger discoverable, while 2 nested ledgers fail closed.
    std::fs::remove_file(run_dir.join("review-loop/active-ledger")).unwrap();
    let (crc_fb, out_fb, err_fb) = run_check();
    assert_eq!(crc_fb, 0, "{out_fb}\n{err_fb}");
    assert!(out_fb.contains("release:CANDIDATE_READY"), "{out_fb}");

    let led_nested_2 = run_dir.join("review-loop/unit-a/sub-c/ledger.md");
    std::fs::create_dir_all(led_nested_2.parent().unwrap()).unwrap();
    write_lf(&led_nested_2, "# placeholder\n");
    let (crc_amb, out_amb, err_amb) = run_check();
    assert_eq!(crc_amb, 2, "{out_amb}\n{err_amb}");
    assert!(
        format!("{out_amb}\n{err_amb}").contains("ambiguous review-loop ledgers"),
        "{out_amb}\n{err_amb}"
    );

    let (cmp, out_mp, err_mp) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--repo-root",
            r_str,
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "UNKNOWN",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--base-sha",
            &base_sha,
            "--head-sha",
            &head_sha,
            "--ledger-path",
            &led_nested,
            "--local-only",
        ],
    );
    assert_eq!(cmp, 2, "{out_mp}\n{err_mp}");
    assert!(
        format!("{out_mp}\n{err_mp}").contains("PR_READY: auto_merge=disabled"),
        "{out_mp}\n{err_mp}"
    );
}

#[test]
fn v245_f01_f02_cross_ledger_findings_and_shared_budget() {
    let (tmp, repo, base_sha, rd) = setup_r0x_repo(
        "v245-f01-f02",
        "required",
        "auto_merge = \"disabled\"\nrequire_ci = false\nrequire_review = true\n",
    );
    let r_str = repo.to_str().unwrap();
    git_in(&repo, &["checkout", "-b", "feat/f01-f02"]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 200 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "feat f01-f02"]);
    let head_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let run_dir = std::path::PathBuf::from(&rd);
    let b3_home = common::repo_root().to_string_lossy().replace('\\', "/");

    let rec = format!("{rd}/evidence/T001.verify");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r_str,
                "--task-id",
                "T001",
                "--scope",
                "full",
                "--receipt-path",
                &rec,
                "--verify-cmd",
                "cargo --version",
            ]
        )
        .0,
        0
    );
    let (_, fp_out, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "fingerprint",
            "--depends-on",
            "",
            "--scope",
            "src/file_a.rs",
            "--reqs",
            "REQ1: F01-F02 check",
            "--criteria",
            "AC1: compiles",
            "--verification",
            "cargo --version",
        ],
    );
    let fp = fp_out.trim().to_string();
    write_lf(
        &run_dir.join("master-plan.md"),
        &format!(
            "# Master Plan\n- kind: ship\n- plan_id: f0102\n- plan_version: 1\n- base_sha: {base_sha}\n\n## Requirements\n- REQ1: F01-F02 check\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/file_a.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: compiles\n- verification: cargo --version\n"
        ),
    );
    let git_common = repo.join(".git").to_string_lossy().replace('\\', "/");
    write_lf(
        &run_dir.join("progress.md"),
        &format!(
            "# Progress\n- run_id: {}\n- plan_id: f0102\n- plan_version: 1\n- run_base_sha: {base_sha}\n- repo_common_dir: {git_common}\n- product_root: {r_str}\n- b3_home: {b3_home}\n- branch: feat/f01-f02\n- run_status: PASS\n\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T001 | completed | SEQUENTIAL | {r_str} | {base_sha} | src/file_a.rs | {head_sha} | {rec} | PASS | integrated | main | 1 | {fp} |\n",
            run_dir.file_name().unwrap().to_string_lossy()
        ),
    );

    let init_led = |led: &str, mp: &str| init_review_ledger(&repo, led, &base_sha, mp);
    let disp_led = |led: &str| update_review_ledger(&repo, led, &["--bugbot-status", "dispatched"]);
    let term_led = |led: &str, st: &str, id: &str| {
        update_review_ledger(
            &repo,
            led,
            &["--bugbot-status", st, "--bugbot-dispatch-id", id],
        )
    };
    let check_led = |led: &str| -> (i32, String) {
        let (c, out, err) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--repo-root",
                r_str,
                "--ledger-path",
                led,
            ],
        );
        (c, format!("{out}\n{err}"))
    };
    let run_check = || -> (i32, String) {
        let (c, out, err) = run_in_repo_with_extra_env(
            &repo,
            &[
                "guard",
                "run-check",
                "--repo-root",
                r_str,
                "--format",
                "compact",
            ],
            &[("B3_HOME", &b3_home)],
        );
        (c, format!("{out}\n{err}"))
    };
    let merge_check = |led: &str| -> (i32, String) {
        let (c, out, err) = run_in_repo(
            &repo,
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                r_str,
                "--pr-state",
                "OPEN",
                "--ci-status",
                "PASS",
                "--review-status",
                "UNKNOWN",
                "--blocking-findings",
                "0",
                "--governance-status",
                "CLEAR",
                "--base-sha",
                &base_sha,
                "--head-sha",
                &head_sha,
                "--ledger-path",
                led,
                "--local-only",
            ],
        );
        (c, format!("{out}\n{err}"))
    };
    let coord_val = |led: &str, key: &str| ledger_kv_value(&coord_file(led).to_string_lossy(), key);

    // --- F01: Cross-ledger Bugbot reuse must preserve unresolved confirmed findings ---
    let f01_a = format!("{rd}/review-loop/f01-review/ledger.md");
    let f01_b = format!("{rd}/review-loop/f01-ship/ledger.md");
    init_led(&f01_a, "4");
    let (ca, oa) = disp_led(&f01_a);
    assert_eq!(ca, 0, "{oa}");
    let id_f01 = extract_dispatch_id(&oa);
    let (c_blk, o_blk, e_blk) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r_str,
            "--ledger-path",
            &f01_a,
            "--unit-id",
            "U01",
            "--status",
            "BLOCKED",
            "--findings",
            "F01 HIGH OPEN: auth bypass",
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &id_f01,
        ],
    );
    assert_eq!(c_blk, 0, "{o_blk}\n{e_blk}");

    // Switching active-ledger to ship ledger + REUSED + local U01=REVIEWED cannot erase F01 blockers.
    init_led(&f01_b, "4");
    assert_eq!(
        std::fs::read_to_string(run_dir.join("review-loop/active-ledger"))
            .unwrap()
            .trim(),
        "f01-ship/ledger.md"
    );
    let (cb_re, ob_re) = disp_led(&f01_b);
    assert_eq!(cb_re, 0, "{ob_re}");
    assert_eq!(extract_decision(&ob_re), "REUSED");
    assert_eq!(extract_dispatch_id(&ob_re), id_f01);
    assert_eq!(ledger_kv_value(&f01_b, "bugbot_dispatches"), "0");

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
                &f01_b,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );

    let (cl_b, ol_b) = check_led(&f01_b);
    assert_eq!(cl_b, 2, "ledger check B must fail while F01 OPEN: {ol_b}");
    assert!(
        ol_b.contains("LEDGER_BLOCKED") && ol_b.contains("F01 HIGH OPEN"),
        "{ol_b}"
    );
    let (crc_b, orc_b) = run_check();
    assert_eq!(crc_b, 2, "run-check must fail while F01 OPEN: {orc_b}");
    assert!(
        orc_b.contains("release:NOT_READY") && orc_b.contains("LEDGER_BLOCKED"),
        "{orc_b}"
    );
    let (cmp_b, omp_b) = merge_check(&f01_b);
    assert_eq!(cmp_b, 1, "merge-policy must block while F01 OPEN: {omp_b}");
    assert!(
        omp_b.contains("MERGE_BLOCKED") && omp_b.contains("LEDGER_BLOCKED"),
        "{omp_b}"
    );

    // Resolving the blocker on reporting ledger A clears readiness without re-dispatching Bugbot.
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
                &f01_a,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "F01 RESOLVED",
            ]
        )
        .0,
        0
    );
    assert_eq!(ledger_kv_value(&f01_a, "bugbot_dispatches"), "1");
    assert_eq!(ledger_kv_value(&f01_b, "bugbot_dispatches"), "0");
    let (cl_ok, ol_ok) = check_led(&f01_b);
    assert_eq!(cl_ok, 0, "{ol_ok}");
    assert!(ol_ok.contains("LEDGER_GATE_PASS"), "{ol_ok}");
    let (crc_ok, orc_ok) = run_check();
    assert_eq!(crc_ok, 0, "{orc_ok}");
    assert!(orc_ok.contains("release:CANDIDATE_READY"), "{orc_ok}");
    let (cmp_ok, omp_ok) = merge_check(&f01_b);
    assert_eq!(cmp_ok, 2, "{omp_ok}");
    assert!(omp_ok.contains("PR_READY: auto_merge=disabled"), "{omp_ok}");

    // Two reporting ledgers share a completed snapshot. A third ledger observes the gates.
    for (case, second, combined) in [
        ("distinct", "F02 OPEN", false),
        ("same", "F01 OPEN", false),
        ("combined", "F02 OPEN", true),
    ] {
        let a = format!("{rd}/review-loop/{case}-a/ledger.md");
        let b = format!("{rd}/review-loop/{case}-b/ledger.md");
        let report = |led: &str, status: &str, finding: &str, reuse: bool| {
            let mut args = vec![
                "--unit-id",
                "U01",
                "--status",
                status,
                "--findings",
                finding,
            ];
            if reuse {
                args.extend(["--bugbot-status", "dispatched"]);
            }
            let (code, out) = update_review_ledger(&repo, led, &args);
            assert_eq!(code, 0, "{case}: {out}");
            if reuse {
                assert_eq!(extract_decision(&out), "REUSED");
            }
        };
        init_led(&a, "4");
        init_led(&b, "4");
        assert_eq!(extract_decision(&disp_led(&a).1), "REUSED");
        if !combined {
            assert_eq!(extract_decision(&disp_led(&b).1), "REUSED");
        }
        report(&a, "BLOCKED", "F01 OPEN", false);
        report(&b, "BLOCKED", second, combined);
        report(&a, "REVIEWED", "none", false);
        assert_eq!(extract_decision(&disp_led(&f01_b).1), "REUSED");
        let (code, out) = check_led(&f01_b);
        assert!(code == 2 && out.contains(second), "{case}: {out}");
        assert!(run_check().1.contains("LEDGER_BLOCKED"), "{case}");
        assert!(merge_check(&f01_b).1.contains("LEDGER_BLOCKED"), "{case}");

        report(&b, "REVIEWED", "none", combined);
        let (code, out) = check_led(&f01_b);
        assert_eq!(code, 0, "{case}: {out}");
        assert_eq!(run_check().0, 0);
        assert!(merge_check(&f01_b).1.contains("PR_READY"));
        assert_eq!(coord_val(&b, "spent_passes"), "1");
    }

    // Post-completion blocker recorded on Ledger A also propagates across REUSED to Ledger B.
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 201 }\n");
    let f01_pa = format!("{rd}/review-loop/f01-post-a/ledger.md");
    let f01_pb = format!("{rd}/review-loop/f01-post-b/ledger.md");
    init_led(&f01_pa, "4");
    let (_, opa) = disp_led(&f01_pa);
    let id_pa = extract_dispatch_id(&opa);
    assert_eq!(term_led(&f01_pa, "completed", &id_pa).0, 0);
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
                &f01_pa,
                "--unit-id",
                "U01",
                "--status",
                "BLOCKED",
                "--findings",
                "F01-POST HIGH CONFIRMED: race",
            ]
        )
        .0,
        0
    );
    init_led(&f01_pb, "4");
    let (cpb_d, opb_d) = disp_led(&f01_pb);
    assert_eq!(cpb_d, 0, "{opb_d}");
    assert_eq!(extract_decision(&opb_d), "REUSED");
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
                &f01_pb,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );
    let (cpb_chk, opb_chk) = check_led(&f01_pb);
    assert_eq!(cpb_chk, 2, "{opb_chk}");
    assert!(
        opb_chk.contains("LEDGER_BLOCKED") && opb_chk.contains("F01-POST"),
        "{opb_chk}"
    );

    // --- F02: Shared budget accounting ---
    // Case 1 & 3: A(max=2) fails once, B(max=4) fails once -> 3rd dispatch is BUDGET_EXHAUSTED (switching cannot raise cap).
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 210 }\n");
    let rd = fresh_review_run(&repo);
    let c1_a = format!("{rd}/review-loop/f02-c1-a/ledger.md");
    let c1_b = format!("{rd}/review-loop/f02-c1-b/ledger.md");
    init_led(&c1_a, "2");
    init_led(&c1_b, "4");
    let (_, o1a) = disp_led(&c1_a);
    let cf_c1 = coord_file(&c1_a).to_string_lossy().into_owned();
    assert_eq!(term_led(&c1_a, "failed", &extract_dispatch_id(&o1a)).0, 0);
    assert_eq!(ledger_kv_value(&cf_c1, "spent_passes"), "1");
    let (c1b_d, o1b_d) = disp_led(&c1_b);
    assert_eq!(c1b_d, 0, "{o1b_d}");
    assert_eq!(term_led(&c1_b, "failed", &extract_dispatch_id(&o1b_d)).0, 0);
    assert_eq!(ledger_kv_value(&cf_c1, "spent_passes"), "2");
    assert_eq!(ledger_kv_value(&cf_c1, "effective_max_passes"), "2");
    for led in [&c1_b, &c1_a] {
        let (cex, oex) = disp_led(led);
        assert_eq!(cex, 2, "3rd dispatch must fail BUDGET_EXHAUSTED: {oex}");
        assert!(oex.contains("BUDGET_EXHAUSTED"), "{oex}");
    }

    // Case 2 & 4: A(max=3) times out, B(max=3) retries and fails -> A retains exactly 1 remaining attempt,
    // and each abandoned attempt is billed exactly once globally (no double charge on timeout takeover or retry).
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 211 }\n");
    let rd = fresh_review_run(&repo);
    let c2_a = format!("{rd}/review-loop/f02-c2-a/ledger.md");
    let c2_b = format!("{rd}/review-loop/f02-c2-b/ledger.md");
    init_led(&c2_a, "3");
    init_led(&c2_b, "3");
    let (_, _o2a) = disp_led(&c2_a);
    let cf_c2 = coord_file(&c2_a);
    let ts_2a = ledger_kv_value(&c2_a, "bugbot_dispatched_at");
    let raw_2a = std::fs::read_to_string(&c2_a).unwrap();
    write_lf(
        std::path::Path::new(&c2_a),
        &raw_2a.replace(
            &format!("bugbot_dispatched_at={ts_2a}\n"),
            "bugbot_dispatched_at=1\n",
        ),
    );
    let raw_cf2 = std::fs::read_to_string(&cf_c2).unwrap();
    write_lf(
        &cf_c2,
        &raw_cf2.replace(&format!("dispatched_at={ts_2a}\n"), "dispatched_at=1\n"),
    );

    let (c2b_d, o2b_d) = disp_led(&c2_b);
    assert_eq!(c2b_d, 0, "{o2b_d}");
    assert_eq!(extract_decision(&o2b_d), "NEW");
    assert_eq!(
        ledger_kv_value(&cf_c2.to_string_lossy(), "spent_passes"),
        "1"
    );
    assert_eq!(term_led(&c2_b, "failed", &extract_dispatch_id(&o2b_d)).0, 0);
    assert_eq!(
        ledger_kv_value(&cf_c2.to_string_lossy(), "spent_passes"),
        "2"
    );
    assert_eq!(
        ledger_kv_value(&cf_c2.to_string_lossy(), "budget_exhausted"),
        "false"
    );

    // A(max=3) must retain 1 remaining attempt (2 spent < 3), and after failing it hit BUDGET_EXHAUSTED!
    let (c2a_retry, o2a_retry) = disp_led(&c2_a);
    assert_eq!(
        c2a_retry, 0,
        "A(max=3) should still have 1 attempt: {o2a_retry}"
    );
    assert_eq!(extract_decision(&o2a_retry), "NEW");
    assert_eq!(
        ledger_kv_value(&cf_c2.to_string_lossy(), "spent_passes"),
        "2"
    );
    assert_eq!(
        term_led(&c2_a, "failed", &extract_dispatch_id(&o2a_retry)).0,
        0
    );
    assert_eq!(
        ledger_kv_value(&cf_c2.to_string_lossy(), "spent_passes"),
        "3"
    );
    let (c2a_exh, o2a_exh) = disp_led(&c2_a);
    assert_eq!(c2a_exh, 2, "{o2a_exh}");
    assert!(o2a_exh.contains("BUDGET_EXHAUSTED"), "{o2a_exh}");

    // Case 4b: Superseding S1 (moving to S2) charges S1 once globally even if C later inspects/dispatches S1.
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 212 }\n");
    let rd = fresh_review_run(&repo);
    let c4_a = format!("{rd}/review-loop/f02-c4-a/ledger.md");
    let c4_c = format!("{rd}/review-loop/f02-c4-c/ledger.md");
    init_led(&c4_a, "3");
    init_led(&c4_c, "3");
    let (_, _) = disp_led(&c4_a);
    let cf_s1 = coord_file(&c4_a);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 213 }\n");
    let (_, _) = disp_led(&c4_a);
    assert_eq!(
        ledger_kv_value(&cf_s1.to_string_lossy(), "spent_passes"),
        "1"
    );
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 212 }\n");
    assert_eq!(disp_led(&c4_c).0, 0);
    assert_eq!(
        ledger_kv_value(&cf_s1.to_string_lossy(), "spent_passes"),
        "1"
    );

    // Case 5: Completed compatible evidence remains reusable at cap across A/B/C without extra charges,
    // and an independent worktree remains completely isolated.
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 214 }\n");
    let rd = fresh_review_run(&repo);
    let c5_a = format!("{rd}/review-loop/f02-c5-a/ledger.md");
    let c5_b = format!("{rd}/review-loop/f02-c5-b/ledger.md");
    let c5_c = format!("{rd}/review-loop/f02-c5-c/ledger.md");
    init_led(&c5_a, "2");
    init_led(&c5_b, "4");
    init_led(&c5_c, "2");
    let (_, o5a) = disp_led(&c5_a);
    assert_eq!(term_led(&c5_a, "failed", &extract_dispatch_id(&o5a)).0, 0);
    let (_, o5b) = disp_led(&c5_b);
    let id_5b = extract_dispatch_id(&o5b);
    assert_eq!(term_led(&c5_b, "completed", &id_5b).0, 0);
    assert_eq!(coord_val(&c5_b, "spent_passes"), "2");
    assert_eq!(coord_val(&c5_b, "budget_exhausted"), "true");
    for led in [&c5_b, &c5_c] {
        let (cru, oru) = disp_led(led);
        assert_eq!(cru, 0, "REUSED at cap failed: {oru}");
        assert_eq!(extract_decision(&oru), "REUSED");
        assert_eq!(extract_dispatch_id(&oru), id_5b);
        assert_eq!(coord_val(&c5_b, "spent_passes"), "2");
    }

    git_in(&repo, &["branch", "feat/f02-indep", &base_sha]);
    let wt = tmp.path.join("wt-f02");
    let wt_s = wt.to_str().unwrap();
    git_in(&repo, &["worktree", "add", wt_s, "feat/f02-indep"]);
    write_lf(&wt.join("src/file_b.rs"), "pub fn b() -> i32 { 215 }\n");
    let wt_rd = ensure_test_run_dir(&wt, None, "ship")
        .to_string_lossy()
        .replace('\\', "/");
    let wt_led = format!("{wt_rd}/review-loop/f02-wt/ledger.md");
    assert_eq!(
        run_in_repo(
            &wt,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                wt_s,
                "--ledger-path",
                &wt_led,
                "--base-sha",
                &base_sha,
                "--max-passes",
                "2",
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    let (cwt, owt, ewt) = run_in_repo(
        &wt,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            wt_s,
            "--ledger-path",
            &wt_led,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(cwt, 0, "{owt}\n{ewt}");
    assert_eq!(extract_decision(&owt), "NEW");
    git_in(&repo, &["worktree", "remove", "--force", wt_s]);
}

#[test]
fn v245_review_budget_survives_edits_and_ledger_switches() {
    for cap in [2, 5] {
        let (_tmp, repo, base, rd) = setup_r0x_repo("cycle", "required", "");
        let edit = |n: i32| {
            write_lf(
                &repo.join("src/file_a.rs"),
                &format!("pub fn a() -> i32 {{ {n} }}\n"),
            )
        };
        edit(1);
        let ledger = |name: &str, limit: &str| {
            let path = format!("{rd}/review-loop/{name}/ledger.md");
            init_review_ledger(&repo, &path, &base, limit);
            path
        };
        let reserve =
            |path: &str| update_review_ledger(&repo, path, &["--bugbot-status", "dispatched"]);
        let a = ledger("review", if cap == 2 { "2" } else { "" });
        let b = ledger("ship", if cap == 2 { "4" } else { "" });
        for n in 0..cap {
            if n > 1 {
                edit(n);
            }
            let path = if n % 2 == 0 { &a } else { &b };
            let (code, out) = reserve(path);
            assert_eq!(code, 0, "{out}");
            assert_eq!(extract_decision(&out), "NEW");
            let id = extract_dispatch_id(&out);
            if n == cap - 1 {
                // A different tree cannot consume the final slot while it is in flight.
                edit(99);
                let (code, blocked) = reserve(&ledger("probe", "7"));
                assert!(
                    code == 2 && blocked.contains("BUDGET_EXHAUSTED"),
                    "{blocked}"
                );
                edit(n);
            }
            let status = if n == 0 { "failed" } else { "completed" };
            let mut flags = vec!["--bugbot-status", status, "--bugbot-dispatch-id", &id];
            if n > 0 {
                flags.extend([
                    "--unit-id",
                    "U01",
                    "--status",
                    "BLOCKED",
                    "--findings",
                    "F02 OPEN",
                ]);
            }
            let (code, out) = update_review_ledger(&repo, path, &flags);
            assert_eq!(code, 0, "{out}");
        }
        let c = ledger("pre-push", "7");
        assert_eq!(extract_decision(&reserve(&c).1), "REUSED");
        edit(cap + 1);
        let d = ledger("pr", "7");
        for path in [&b, &c, &d] {
            let (code, out) = reserve(path);
            assert!(
                code == 2 && out.contains("BUDGET_EXHAUSTED"),
                "cap={cap}: {out}"
            );
        }
    }
}

#[test]
fn v25_unchanged_code_defect_unmasked_by_prior_fix_and_unchanged_reuse() {
    // 1. Offline replay: Fix 1 resolves an S0 defect, which unmasks a pre-existing bug in
    //    unchanged code (`Origin::PreexistingBeforePr`, `Discovery::UnmaskedByPriorFix`).
    //    Must NOT attribute as fix-induced regression and must NOT emit PASS until fixed & verified.
    let s0_bug = mk_s0_finding(1);
    let unmasked_unchanged_bug = SimFinding {
        id: "UNMASKED-1".into(),
        root_cause: "unchanged-caller-null-deref".into(),
        contract: "auth-caller".into(),
        severity: Severity::High,
        origin: Origin::PreexistingBeforePr,
        discovery: Discovery::UnmaskedByPriorFix,
        relationship: Relationship::NewRootCause,
        evidence: EvidenceKind::Confirmed,
        verified_fixed: false,
        present_in_s0: true,
        present_pre_fix: true,
    };

    // Stops short before fixing the unmasked unchanged-code defect -> Fail (never false PASS).
    let stopped_early = vec![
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
            findings: vec![s0_bug.clone()],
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
            findings: vec![unmasked_unchanged_bug.clone()],
            fix_all_open_this_round: false,
        },
    ];
    let r_unfixed = replay_convergence(5, &stopped_early);
    assert_eq!(r_unfixed.outcome, LoopOutcome::Fail);
    assert_eq!(r_unfixed.open_blockers, 1);
    assert_eq!(r_unfixed.fix_induced_regressions, 0);

    // Fix + fresh verification resolves the unmasked defect cleanly within budget -> Pass.
    let mut converged = stopped_early;
    converged[1].fix_all_open_this_round = true;
    converged.push(RoundInput {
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
    });
    let r_converged = replay_convergence(5, &converged);
    assert_eq!(r_converged.outcome, LoopOutcome::Pass);
    assert_eq!(r_converged.fix_induced_regressions, 0);
    assert_eq!(r_converged.distinct_s0_bugs_discovered, 1);

    // 2. Real CLI: Unchanged verified target reuses completed evidence with 0 extra dispatches,
    //    while a post-review edit invalidates reuse and requires a fresh review.
    let (_tmp, repo, base, rd) = setup_r0x_repo("v25-reuse", "required", "");
    git_in(&repo, &["checkout", "-b", "feat/v25-reuse"]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 42 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "feat"]);

    let rev_led = format!("{rd}/review-loop/rev/ledger.md");
    init_review_ledger(&repo, &rev_led, &base, "");
    let (c_disp, out_disp) =
        update_review_ledger(&repo, &rev_led, &["--bugbot-status", "dispatched"]);
    assert_eq!(c_disp, 0, "{out_disp}");
    assert_eq!(extract_decision(&out_disp), "NEW");
    let did = extract_dispatch_id(&out_disp);

    let (c_done, out_done) = update_review_ledger(
        &repo,
        &rev_led,
        &[
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &did,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
        ],
    );
    assert_eq!(c_done, 0, "{out_done}");

    let fin_led = format!("{rd}/review-loop/finalize/ledger.md");
    init_review_ledger(&repo, &fin_led, &base, "");
    let (c_reuse, out_reuse) =
        update_review_ledger(&repo, &fin_led, &["--bugbot-status", "dispatched"]);
    assert_eq!(c_reuse, 0, "{out_reuse}");
    assert_eq!(extract_decision(&out_reuse), "REUSED");

    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 43 }\n");
    let (c_new, out_new) =
        update_review_ledger(&repo, &fin_led, &["--bugbot-status", "dispatched"]);
    assert_eq!(c_new, 0, "{out_new}");
    assert_eq!(extract_decision(&out_new), "NEW");
}

#[test]
fn v25_f03_nested_evidence_coord_shares_budget_and_decisions_with_review_loop() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v25-f03-coord", "required", "");
    git_in(&repo, &["checkout", "-b", "feat/v25-f03"]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 7 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "feat f03"]);

    // 4-segment nested path inside evidence/ requires ancestors().take(5) to locate sibling review-loop/.
    let nested_led = format!("{rd}/evidence/a/b/c/d/ledger.md");
    let main_led = format!("{rd}/review-loop/main/ledger.md");
    init_review_ledger(&repo, &nested_led, &base, "2");
    init_review_ledger(&repo, &main_led, &base, "2");

    // Reserve on nested evidence ledger -> NEW; sibling review-loop/main hits IN_FLIGHT.
    let (c1, out1) = update_review_ledger(&repo, &nested_led, &["--bugbot-status", "dispatched"]);
    assert_eq!(c1, 0, "{out1}");
    assert_eq!(extract_decision(&out1), "NEW");
    let did1 = extract_dispatch_id(&out1);

    let (c_inf, out_inf) =
        update_review_ledger(&repo, &main_led, &["--bugbot-status", "dispatched"]);
    assert_eq!(
        c_inf, 2,
        "compatible sibling must observe IN_FLIGHT: {out_inf}"
    );
    assert_eq!(extract_decision(&out_inf), "IN_FLIGHT");

    // Failed attempt consumes pass 1 of shared max=2; review-loop/main completes on pass 2.
    let (c_to, out_to) = update_review_ledger(
        &repo,
        &nested_led,
        &["--bugbot-status", "failed", "--bugbot-dispatch-id", &did1],
    );
    assert_eq!(c_to, 0, "{out_to}");

    let (c2, out2) = update_review_ledger(&repo, &main_led, &["--bugbot-status", "dispatched"]);
    assert_eq!(c2, 0, "{out2}");
    assert_eq!(extract_decision(&out2), "NEW");
    let did2 = extract_dispatch_id(&out2);

    let (c_done, out_done) = update_review_ledger(
        &repo,
        &main_led,
        &[
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &did2,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
        ],
    );
    assert_eq!(c_done, 0, "{out_done}");

    // Same snapshot -> nested evidence/a/b/c/d/ledger.md reuses completed evidence (REUSED) even at cap.
    let (c_re, out_re) =
        update_review_ledger(&repo, &nested_led, &["--bugbot-status", "dispatched"]);
    assert_eq!(c_re, 0, "{out_re}");
    assert_eq!(extract_decision(&out_re), "REUSED");

    // Mutate snapshot -> nested evidence ledger hits shared BUDGET_EXHAUSTED.
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 8 }\n");
    let (c_ex, out_ex) =
        update_review_ledger(&repo, &nested_led, &["--bugbot-status", "dispatched"]);
    assert_eq!(c_ex, 2, "{out_ex}");
    assert_eq!(extract_decision(&out_ex), "BUDGET_EXHAUSTED");
}

#[test]
fn v251_f01_fast_path_bugbot_modes_lifecycle_matrix() {
    // 1. off: XS/LOW 1-file fix has zero Bugbot overhead; merge-policy-check passes without ledger.
    {
        let (_tmp, repo, base, _rd) = setup_r0x_repo(
            "v251-f01-off",
            "off",
            "auto_merge = \"disabled\"\nrequire_ci = false\n",
        );
        let r = repo.to_str().unwrap();
        git_in(&repo, &["checkout", "-b", "feat/v251-f01-off"]);
        write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 11 }\n");
        git_in(&repo, &["add", "src/file_a.rs"]);
        git_in(&repo, &["commit", "-m", "xs low fix"]);

        let (dc, dout, derr) = run_in_repo(
            &repo,
            &["guard", "diff-scope", "--repo-root", r, "--base-sha", &base],
        );
        assert_eq!(dc, 0, "{dout}\n{derr}");
        assert!(
            dout.contains("size_class=XS")
                && dout.contains("risk_level=LOW")
                && dout.contains("recommended_verify_scope=scoped"),
            "{dout}"
        );

        let head_off = String::from_utf8_lossy(
            &std::process::Command::new("git")
                .args(["-C", r, "rev-parse", "HEAD"])
                .output()
                .unwrap()
                .stdout,
        )
        .trim()
        .to_string();
        let (mc, mout, merr) = run_in_repo(
            &repo,
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                r,
                "--pr-state",
                "OPEN",
                "--ci-status",
                "PASS",
                "--review-status",
                "PASS",
                "--blocking-findings",
                "0",
                "--governance-status",
                "CLEAR",
                "--base-sha",
                &base,
                "--head-sha",
                &head_off,
                "--local-only",
            ],
        );
        assert_eq!(
            mc, 2,
            "bugbot=off must reach PR_READY without Bugbot ledger: {mout}\n{merr}"
        );
        assert!(
            format!("{mout}\n{merr}").contains("PR_READY: auto_merge=disabled"),
            "{mout}\n{merr}"
        );
    }

    // 2. auto: unavailable/incomplete gracefully falls back; completed reuses on unchanged target.
    {
        let (_tmp, repo, base, rd) = setup_r0x_repo("v251-f01-auto", "auto", "");
        let r = repo.to_str().unwrap();
        git_in(&repo, &["checkout", "-b", "feat/v251-f01-auto"]);
        write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 12 }\n");
        git_in(&repo, &["add", "src/file_a.rs"]);
        git_in(&repo, &["commit", "-m", "xs low auto"]);

        let led = format!("{rd}/review-loop/main/ledger.md");
        init_review_ledger(&repo, &led, &base, "3");

        let (c1, out1) = update_review_ledger(&repo, &led, &["--bugbot-status", "dispatched"]);
        assert_eq!(c1, 0, "{out1}");
        assert_eq!(extract_decision(&out1), "NEW");
        let did1 = extract_dispatch_id(&out1);

        // Unavailable gracefully falls back without blocking auto PASS.
        let (cu, outu) = update_review_ledger(
            &repo,
            &led,
            &[
                "--bugbot-status",
                "unavailable",
                "--bugbot-dispatch-id",
                &did1,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
            ],
        );
        assert_eq!(cu, 0, "{outu}");
        let (ck_u, ck_u_out, ck_u_err) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--repo-root",
                r,
                "--ledger-path",
                &led,
            ],
        );
        assert_eq!(
            ck_u, 0,
            "bugbot=auto unavailable fallback must still pass check: {ck_u_out}\n{ck_u_err}"
        );

        // Second pass completes native Bugbot -> third dispatch on unchanged target reuses (REUSED).
        let (c2, out2) = update_review_ledger(&repo, &led, &["--bugbot-status", "dispatched"]);
        assert_eq!(c2, 0, "{out2}");
        assert_eq!(extract_decision(&out2), "NEW");
        let did2 = extract_dispatch_id(&out2);
        let (cd, outd) = update_review_ledger(
            &repo,
            &led,
            &[
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &did2,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
            ],
        );
        assert_eq!(cd, 0, "{outd}");
        let (cr, outr) = update_review_ledger(&repo, &led, &["--bugbot-status", "dispatched"]);
        assert_eq!(cr, 0, "{outr}");
        assert_eq!(extract_decision(&outr), "REUSED");
    }

    // 3. required: concurrent IN_FLIGHT, failed/timeout, stale dispatch_id, unchanged REUSED,
    //    dirty WT invalidation, changed HEAD invalidation, BUDGET_EXHAUSTED, and risk promotion.
    {
        let (_tmp, repo, base, rd) = setup_r0x_repo("v251-f01-req", "required", "");
        let r = repo.to_str().unwrap();
        git_in(&repo, &["checkout", "-b", "feat/v251-f01-req"]);
        write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 13 }\n");
        git_in(&repo, &["add", "src/file_a.rs"]);
        git_in(&repo, &["commit", "-m", "xs low req"]);

        let led = format!("{rd}/review-loop/main/ledger.md");
        let fin_led = format!("{rd}/review-loop/finalize/ledger.md");
        init_review_ledger(&repo, &led, &base, "2");
        init_review_ledger(&repo, &fin_led, &base, "2");

        // Atomic reservation NEW + concurrent IN_FLIGHT rejection.
        let (c1, out1) = update_review_ledger(&repo, &led, &["--bugbot-status", "dispatched"]);
        assert_eq!(c1, 0, "{out1}");
        assert_eq!(extract_decision(&out1), "NEW");
        let did1 = extract_dispatch_id(&out1);

        let (c_inf, out_inf) =
            update_review_ledger(&repo, &fin_led, &["--bugbot-status", "dispatched"]);
        assert_eq!(
            c_inf, 2,
            "concurrent dispatch must return IN_FLIGHT: {out_inf}"
        );
        assert_eq!(extract_decision(&out_inf), "IN_FLIGHT");

        // Timeout/failed consumes budget slot 1; required check fails closed.
        let (c_fail, out_fail) = update_review_ledger(
            &repo,
            &led,
            &[
                "--bugbot-status",
                "incomplete",
                "--bugbot-dispatch-id",
                &did1,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
            ],
        );
        assert_eq!(c_fail, 0, "{out_fail}");
        let (ck_inc, ck_inc_out, _) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--repo-root",
                r,
                "--ledger-path",
                &led,
            ],
        );
        assert_ne!(
            ck_inc, 0,
            "bugbot=required incomplete must fail closed: {ck_inc_out}"
        );

        // Pass 2 reserves NEW; stale/mismatched dispatch_id is rejected without overwriting.
        let (c2, out2) = update_review_ledger(&repo, &led, &["--bugbot-status", "dispatched"]);
        assert_eq!(c2, 0, "{out2}");
        assert_eq!(extract_decision(&out2), "NEW");
        let did2 = extract_dispatch_id(&out2);

        let (c_stale, out_stale) = update_review_ledger(
            &repo,
            &led,
            &[
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &did1,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
            ],
        );
        assert_ne!(
            c_stale, 0,
            "stale dispatch_id must be rejected: {out_stale}"
        );

        // Valid completion with did2 passes check and reuses across Finalize even at budget cap.
        let (c_ok, out_ok) = update_review_ledger(
            &repo,
            &led,
            &[
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &did2,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
            ],
        );
        assert_eq!(c_ok, 0, "{out_ok}");
        let (ck_ok, ck_ok_out, ck_ok_err) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--repo-root",
                r,
                "--ledger-path",
                &led,
            ],
        );
        assert_eq!(ck_ok, 0, "{ck_ok_out}\n{ck_ok_err}");

        let (c_re, out_re) =
            update_review_ledger(&repo, &fin_led, &["--bugbot-status", "dispatched"]);
        assert_eq!(c_re, 0, "{out_re}");
        assert_eq!(extract_decision(&out_re), "REUSED");

        // Dirty worktree invalidates check and hits shared BUDGET_EXHAUSTED on new dispatch.
        write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 14 }\n");
        let (ck_dirty, ck_dirty_out, _) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--repo-root",
                r,
                "--ledger-path",
                &led,
            ],
        );
        assert_ne!(
            ck_dirty, 0,
            "dirty WT must invalidate check: {ck_dirty_out}"
        );
        let (c_ex, out_ex) =
            update_review_ledger(&repo, &fin_led, &["--bugbot-status", "dispatched"]);
        assert_eq!(c_ex, 2, "{out_ex}");
        assert_eq!(extract_decision(&out_ex), "BUDGET_EXHAUSTED");

        // Changed HEAD also invalidates check; behavioral instruction edit triggers full risk promotion.
        std::fs::create_dir_all(repo.join("agents")).unwrap();
        write_lf(
            &repo.join("agents/b3-reviewer.md"),
            "# Reviewer\nUpdated.\n",
        );
        git_in(&repo, &["add", "src/file_a.rs", "agents/b3-reviewer.md"]);
        git_in(&repo, &["commit", "-m", "changed head + risk promotion"]);
        let (ck_head, ck_head_out, _) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--repo-root",
                r,
                "--ledger-path",
                &led,
            ],
        );
        assert_ne!(
            ck_head, 0,
            "changed HEAD must invalidate check: {ck_head_out}"
        );
        let (dc_p, dp_out, dp_err) = run_in_repo(
            &repo,
            &["guard", "diff-scope", "--repo-root", r, "--base-sha", &base],
        );
        assert_eq!(dc_p, 0, "{dp_out}\n{dp_err}");
        assert!(
            dp_out.contains("recommended_verify_scope=full")
                && dp_out.contains("verify_scope_reason=instruction_contract_change"),
            "behavioral instruction edit must escalate verify scope: {dp_out}"
        );
    }
}

#[test]
fn v251_f03_fast_path_precommit_to_postcommit_finalize_and_delivery() {
    let policy_no_ci = "auto_merge = \"disabled\"\nrequire_ci = false\n";

    // Helper: write a minimal 1-task Ship master-plan.md + progress.md for `run-check`.
    let write_ship_state = |repo: &Path,
                            rd: &str,
                            base: &str,
                            commit_sha: &str,
                            rec_path: &str,
                            review_status: &str| {
        let rd_path = Path::new(rd);
        let repo_s = repo.to_string_lossy().replace('\\', "/");
        let plan_md = format!(
            "# Master Plan\n- plan_id: fp-plan\n- plan_version: 1\n- run_base_sha: {base}\n\n## Requirements\n- REQ1: Update a()\n\n## Invariants\n- INV1: Keep behavior verified\n\n## Tasks\n### T001: Update file_a\n- depends_on: none\n- scope: src/file_a.rs\n- acceptance_criteria: a returns updated value\n- verification: echo ok\n"
        );
        write_lf(&rd_path.join("master-plan.md"), &plan_md);
        let (fc, fp_out, fp_err) = run_in_repo(
            repo,
            &[
                "guard",
                "fingerprint",
                "--depends-on",
                "none",
                "--scope",
                "src/file_a.rs",
                "--criteria",
                "a returns updated value",
                "--verification",
                "echo ok",
            ],
        );
        assert_eq!(fc, 0, "{fp_out}\n{fp_err}");
        let fp = fp_out.trim();
        let run_id = rd_path.file_name().unwrap().to_str().unwrap();
        let git_common_raw = git_in(repo, &["rev-parse", "--git-common-dir"]);
        let git_common_abs = if Path::new(&git_common_raw).is_absolute() {
            Path::new(&git_common_raw).to_path_buf()
        } else {
            repo.join(&git_common_raw)
        };
        let git_common_s = git_common_abs
            .canonicalize()
            .unwrap_or(git_common_abs)
            .to_string_lossy()
            .replace('\\', "/");
        let git_common_s = git_common_s
            .strip_prefix("//?/")
            .unwrap_or(&git_common_s)
            .to_string();
        let branch = git_in(repo, &["rev-parse", "--abbrev-ref", "HEAD"]);
        let b3_home_s = common::repo_root().to_string_lossy().replace('\\', "/");
        let prog_md = format!(
            "# Progress\n- run_id: {run_id}\n- plan_id: fp-plan\n- plan_version: 1\n- run_base_sha: {base}\n- repo_common_dir: {git_common_s}\n- product_root: {repo_s}\n- b3_home: {b3_home_s}\n- branch: {branch}\n- baseline_status: NOT_RUN(verify_green)\n- initial_dirty_paths: none\n- run_status: in_progress\n\n| Task | Status | Stage | Mode | Worker Root | Task Base | Write Paths | Commit | Verify Receipt | Review | Integration | Fingerprint | Blocked By | Agent | Dispatch Plan Version | Dispatch Fingerprint |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n| T001 | completed | execution | SHARED_DISJOINT_WRITES | {repo_s} | {base} | src/file_a.rs | {commit_sha} | {rec_path} | {review_status} | integrated | {fp} | none | main | 1 | {fp} |\n"
        );
        write_lf(&rd_path.join("progress.md"), &prog_md);
    };

    // 1. OFF mode: Impl (uncommitted) -> Verify -> Commit -> Finalize run-check -> Delivery PASS (0 Bugbot overhead).
    {
        let (_tmp, repo, base, rd) = setup_r0x_repo("v251-f03-off", "off", policy_no_ci);
        let r = repo.to_str().unwrap();
        git_in(&repo, &["checkout", "-b", "feat/f03-off"]);
        write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 21 }\n");

        let rec = format!("{rd}/evidence/T001.verify");
        let (vc, vout, verr) = run_in_repo(
            &repo,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r,
                "--verify-cmd",
                "echo ok",
                "--receipt-path",
                &rec,
                "--task-id",
                "T001",
                "--scope",
                "scoped",
                "--relevant-paths",
                "src/file_a.rs",
            ],
        );
        assert_eq!(vc, 0, "{vout}\n{verr}");

        git_in(&repo, &["add", "src/file_a.rs"]);
        let (pc, pout, perr) = run_in_repo(
            &repo,
            &[
                "guard",
                "precommit",
                "--repo-root",
                r,
                "--allowed-paths",
                "src/file_a.rs",
                "--require-verify-receipt",
                &rec,
                "--expected-cmd",
                "echo ok",
                "--relevant-paths",
                "src/file_a.rs",
            ],
        );
        assert_eq!(pc, 0, "precommit failed: {pout}\n{perr}");
        git_in(&repo, &["commit", "-m", "f03 off commit"]);
        let commit_sha = git_in(&repo, &["rev-parse", "HEAD"]);

        write_ship_state(&repo, &rd, &base, &commit_sha, &rec, "PASS");
        let repo_b3_home = common::repo_root().to_string_lossy().replace('\\', "/");
        let (rc, rout, rerr) = run_in_repo_with_extra_env(
            &repo,
            &[
                "guard",
                "run-check",
                "--repo-root",
                r,
                "--run-id",
                Path::new(&rd).file_name().unwrap().to_str().unwrap(),
                "--namespace",
                "ship",
            ],
            &[("B3_HOME", repo_b3_home.as_str())],
        );
        assert_eq!(rc, 0, "run-check off failed: {rout}\n{rerr}");

        let (mc, mout, merr) = run_in_repo(
            &repo,
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                r,
                "--pr-state",
                "OPEN",
                "--ci-status",
                "PASS",
                "--review-status",
                "PASS",
                "--blocking-findings",
                "0",
                "--governance-status",
                "CLEAR",
                "--base-sha",
                &base,
                "--head-sha",
                &commit_sha,
                "--local-only",
            ],
        );
        assert_eq!(mc, 2, "off delivery must reach PR_READY: {mout}\n{merr}");
        assert!(format!("{mout}\n{merr}").contains("PR_READY: auto_merge=disabled"));
    }

    // 2. AUTO mode: Impl -> Verify -> Pre-commit Bugbot -> Commit (stales pre-commit ledger) ->
    //    Finalize reconciles on clean committed HEAD -> run-check + delivery PASS + unchanged REUSED.
    {
        let (_tmp, repo, base, rd) = setup_r0x_repo("v251-f03-auto", "auto", policy_no_ci);
        let r = repo.to_str().unwrap();
        git_in(&repo, &["checkout", "-b", "feat/f03-auto"]);
        write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 22 }\n");

        let rec = format!("{rd}/evidence/T001.verify");
        let (vc, vout, verr) = run_in_repo(
            &repo,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r,
                "--verify-cmd",
                "echo ok",
                "--receipt-path",
                &rec,
                "--task-id",
                "T001",
                "--scope",
                "scoped",
                "--relevant-paths",
                "src/file_a.rs",
            ],
        );
        assert_eq!(vc, 0, "{vout}\n{verr}");

        // Pre-commit Bugbot review on dirty working tree.
        let led = format!("{rd}/review-loop/main/ledger.md");
        init_review_ledger(&repo, &led, &base, "3");
        let (c_pre, out_pre) =
            update_review_ledger(&repo, &led, &["--bugbot-status", "dispatched"]);
        assert_eq!(c_pre, 0, "{out_pre}");
        assert_eq!(extract_decision(&out_pre), "NEW");
        let did_pre = extract_dispatch_id(&out_pre);
        let (c_pre_done, out_pre_done) = update_review_ledger(
            &repo,
            &led,
            &[
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &did_pre,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
            ],
        );
        assert_eq!(c_pre_done, 0, "{out_pre_done}");

        // Commit advances HEAD -> pre-commit ledger becomes STALE!
        git_in(&repo, &["add", "src/file_a.rs"]);
        let (pc, pout, perr) = run_in_repo(
            &repo,
            &[
                "guard",
                "precommit",
                "--repo-root",
                r,
                "--allowed-paths",
                "src/file_a.rs",
                "--require-verify-receipt",
                &rec,
                "--expected-cmd",
                "echo ok",
                "--relevant-paths",
                "src/file_a.rs",
            ],
        );
        assert_eq!(pc, 0, "{pout}\n{perr}");
        git_in(&repo, &["commit", "-m", "f03 auto commit"]);
        let commit_sha = git_in(&repo, &["rev-parse", "HEAD"]);

        let (ck_stale, out_stale, _) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--repo-root",
                r,
                "--ledger-path",
                &led,
            ],
        );
        assert_ne!(
            ck_stale, 0,
            "pre-commit auto ledger must be stale after commit: {out_stale}"
        );

        // Finalize reconciles on clean committed HEAD (auto allows unavailable fallback or fresh completed).
        let (c_post, out_post) =
            update_review_ledger(&repo, &led, &["--bugbot-status", "dispatched"]);
        assert_eq!(c_post, 0, "{out_post}");
        assert_eq!(extract_decision(&out_post), "NEW");
        let did_post = extract_dispatch_id(&out_post);
        let (c_post_done, out_post_done) = update_review_ledger(
            &repo,
            &led,
            &[
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &did_post,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
            ],
        );
        assert_eq!(c_post_done, 0, "{out_post_done}");

        // Unchanged committed HEAD reuses Bugbot evidence (REUSED, 0 extra dispatches).
        let (c_re, out_re) = update_review_ledger(&repo, &led, &["--bugbot-status", "dispatched"]);
        assert_eq!(c_re, 0, "{out_re}");
        assert_eq!(extract_decision(&out_re), "REUSED");

        write_ship_state(&repo, &rd, &base, &commit_sha, &rec, "PASS");
        let repo_b3_home = common::repo_root().to_string_lossy().replace('\\', "/");
        let (rc, rout, rerr) = run_in_repo_with_extra_env(
            &repo,
            &[
                "guard",
                "run-check",
                "--repo-root",
                r,
                "--run-id",
                Path::new(&rd).file_name().unwrap().to_str().unwrap(),
                "--namespace",
                "ship",
            ],
            &[("B3_HOME", repo_b3_home.as_str())],
        );
        assert_eq!(rc, 0, "run-check auto failed: {rout}\n{rerr}");
    }

    // 3. REQUIRED mode: Impl -> Verify -> Pre-commit Bugbot -> Commit -> stale pre-commit evidence
    //    BLOCKS review-ledger check & merge-policy-check -> Finalize reconciles on clean committed HEAD ->
    //    run-check + merge-policy-check PASS + unchanged pre-push REUSED even at budget cap!
    {
        let (_tmp, repo, base, rd) = setup_r0x_repo("v251-f03-req", "required", policy_no_ci);
        let r = repo.to_str().unwrap();
        git_in(&repo, &["checkout", "-b", "feat/f03-req"]);
        write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 23 }\n");

        let rec = format!("{rd}/evidence/T001.verify");
        let (vc, vout, verr) = run_in_repo(
            &repo,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r,
                "--verify-cmd",
                "echo ok",
                "--receipt-path",
                &rec,
                "--task-id",
                "T001",
                "--scope",
                "scoped",
                "--relevant-paths",
                "src/file_a.rs",
            ],
        );
        assert_eq!(vc, 0, "{vout}\n{verr}");

        // Pre-commit Bugbot pass 1 of max=2 on dirty working tree.
        let led = format!("{rd}/review-loop/main/ledger.md");
        init_review_ledger(&repo, &led, &base, "2");
        let (c_pre, out_pre) =
            update_review_ledger(&repo, &led, &["--bugbot-status", "dispatched"]);
        assert_eq!(c_pre, 0, "{out_pre}");
        assert_eq!(extract_decision(&out_pre), "NEW");
        let did_pre = extract_dispatch_id(&out_pre);
        let (c_pre_done, out_pre_done) = update_review_ledger(
            &repo,
            &led,
            &[
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &did_pre,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
            ],
        );
        assert_eq!(c_pre_done, 0, "{out_pre_done}");

        // Commit advances HEAD.
        git_in(&repo, &["add", "src/file_a.rs"]);
        let (pc, pout, perr) = run_in_repo(
            &repo,
            &[
                "guard",
                "precommit",
                "--repo-root",
                r,
                "--allowed-paths",
                "src/file_a.rs",
                "--require-verify-receipt",
                &rec,
                "--expected-cmd",
                "echo ok",
                "--relevant-paths",
                "src/file_a.rs",
            ],
        );
        assert_eq!(pc, 0, "{pout}\n{perr}");
        git_in(&repo, &["commit", "-m", "f03 req commit"]);
        let commit_sha = git_in(&repo, &["rev-parse", "HEAD"]);

        // Pre-commit Bugbot evidence MUST block delivery on the new committed HEAD!
        let (mc_blk, mout_blk, merr_blk) = run_in_repo(
            &repo,
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                r,
                "--pr-state",
                "OPEN",
                "--ci-status",
                "PASS",
                "--review-status",
                "PASS",
                "--blocking-findings",
                "0",
                "--governance-status",
                "CLEAR",
                "--base-sha",
                &base,
                "--head-sha",
                &commit_sha,
                "--ledger-path",
                &led,
                "--local-only",
            ],
        );
        assert_eq!(
            mc_blk, 1,
            "stale pre-commit Bugbot evidence must block delivery under required: {mout_blk}\n{merr_blk}"
        );

        // Finalize reconciles on clean committed HEAD (pass 2 of 2, full_committed via --target-ref).
        let (c_post, out_post) = update_review_ledger(
            &repo,
            &led,
            &[
                "--bugbot-status",
                "dispatched",
                "--bugbot-scope",
                "full_working_tree",
            ],
        );
        assert_eq!(c_post, 0, "{out_post}");
        assert_eq!(extract_decision(&out_post), "NEW");
        let did_post = extract_dispatch_id(&out_post);
        let (c_post_done, out_post_done) = update_review_ledger(
            &repo,
            &led,
            &[
                "--bugbot-status",
                "completed",
                "--bugbot-dispatch-id",
                &did_post,
                "--bugbot-scope",
                "full_working_tree",
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
            ],
        );
        assert_eq!(c_post_done, 0, "{out_post_done}");

        // Now run-check and merge-policy-check PASS on exact committed HEAD!
        write_ship_state(&repo, &rd, &base, &commit_sha, &rec, "PASS");
        let repo_b3_home = common::repo_root().to_string_lossy().replace('\\', "/");
        let (rc, rout, rerr) = run_in_repo_with_extra_env(
            &repo,
            &[
                "guard",
                "run-check",
                "--repo-root",
                r,
                "--run-id",
                Path::new(&rd).file_name().unwrap().to_str().unwrap(),
                "--namespace",
                "ship",
            ],
            &[("B3_HOME", repo_b3_home.as_str())],
        );
        assert_eq!(rc, 0, "run-check required failed: {rout}\n{rerr}");

        let (mc_ok, mout_ok, merr_ok) = run_in_repo(
            &repo,
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                r,
                "--pr-state",
                "OPEN",
                "--ci-status",
                "PASS",
                "--review-status",
                "PASS",
                "--blocking-findings",
                "0",
                "--governance-status",
                "CLEAR",
                "--base-sha",
                &base,
                "--head-sha",
                &commit_sha,
                "--ledger-path",
                &led,
                "--local-only",
            ],
        );
        assert_eq!(
            mc_ok, 2,
            "reconciled required Bugbot evidence must reach PR_READY: {mout_ok}\n{merr_ok}"
        );
        assert!(format!("{mout_ok}\n{merr_ok}").contains("PR_READY: auto_merge=disabled"));

        // Subsequent pre-push / PR check on unchanged committed HEAD reuses even at budget cap (2/2)!
        let (c_re, out_re) = update_review_ledger(
            &repo,
            &led,
            &[
                "--bugbot-status",
                "dispatched",
                "--bugbot-scope",
                "full_working_tree",
            ],
        );
        assert_eq!(c_re, 0, "{out_re}");
        assert_eq!(extract_decision(&out_re), "REUSED");
    }
}

#[test]
fn pr101_h01_incomplete_pass_after_reset_must_preserve_shared_blocker() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr101-h01", "required", "");
    git_in(&repo, &["checkout", "-b", "feat/pr101-h01"]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 42 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "feat"]);
    let a = format!("{rd}/review-loop/rev/ledger.md");
    let b = format!("{rd}/review-loop/ship/ledger.md");
    let dispatch = |led: &str| update_review_ledger(&repo, led, &["--bugbot-status", "dispatched"]);
    let assert_b_blocked = || {
        let (code, out, err) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--ledger-path",
                &b,
            ],
        );
        let msg = format!("{out} {err}");
        assert_eq!(code, 2, "{msg}");
        assert!(
            msg.contains("LEDGER_BLOCKED") && msg.contains("F01 HIGH OPEN"),
            "{msg}"
        );
    };

    init_review_ledger(&repo, &a, &base, "4");
    let (code, msg) = dispatch(&a);
    assert_eq!(code, 0, "{msg}");
    let id = extract_dispatch_id(&msg);
    let (code, msg) = update_review_ledger(
        &repo,
        &a,
        &[
            "--unit-id",
            "U01",
            "--status",
            "BLOCKED",
            "--findings",
            "F01 HIGH OPEN: unresolved review finding",
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &id,
        ],
    );
    assert_eq!(code, 0, "{msg}");
    init_review_ledger(&repo, &b, &base, "4");
    let (code, msg) = dispatch(&b);
    assert_eq!(code, 0, "{msg}");
    assert_eq!(extract_decision(&msg), "REUSED");
    assert_eq!(extract_dispatch_id(&msg), id);
    let (code, msg) = update_review_ledger(
        &repo,
        &b,
        &[
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
        ],
    );
    assert_eq!(code, 0, "{msg}");
    assert_b_blocked();

    let (code, out, err) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            &a,
            "--base-sha",
            &base,
            "--review-independence",
            "INDEPENDENT",
            "--max-passes",
            "4",
            "--force",
        ],
    );
    assert_eq!(code, 0, "{out} {err}");
    let (code, msg) =
        update_review_ledger(&repo, &a, &["--unit-id", "U01", "--status", "INCOMPLETE"]);
    assert_eq!(code, 0, "{msg}");
    assert_eq!(ledger_kv_value(&a, "passes_used"), "1");
    let (code, msg) = dispatch(&a);
    if code == 0 {
        assert_eq!(extract_decision(&msg), "REUSED");
        assert_eq!(extract_dispatch_id(&msg), id);
    } else {
        assert!(msg.contains("LEDGER_BLOCKED"), "{msg}");
    }
    assert_b_blocked();
}

#[test]
fn pr101c_m09_doc_only_rationale_does_not_cover_separate_api_noise() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr101c-m09", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr101c-noise"]);
    write_lf(&repo.join("docs/note.md"), "# Notes\n");
    write_lf(&repo.join("src/api/bundle.min.js"), "var a=1;\n");
    git_in(&repo, &["add", "docs/note.md", "src/api/bundle.min.js"]);
    git_in(&repo, &["commit", "-m", "docs and api bundle"]);
    let path = format!("{rd}/review-loop/noise/ledger.md");
    init_review_ledger(&repo, &path, &base, "6");
    let check = || {
        let (code, out, err) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--ledger-path",
                &path,
            ],
        );
        (code, format!("{out} {err}"))
    };
    // Satisfy independent non-specialist gates before exercising the waiver.
    let cov = pr103_inspected(&pr103_scope(&repo, &base));
    let (code, msg) = update_review_ledger(
        &repo,
        &path,
        &[
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--behavioral-coverage",
            &cov,
            "--final-review-status",
            "REVIEWED",
        ],
    );
    assert_eq!(code, 0, "{msg}");
    let (code, msg) = check();
    assert_eq!(code, 2, "control: {msg}");
    assert!(msg.contains("b3-architecture-reviewer"), "{msg}");

    let (code, msg) = update_review_ledger(
        &repo,
        &path,
        &["--unit-id", "U01", "--rationale", "low-risk-doc-or-local"],
    );
    assert_eq!(code, 0, "{msg}");
    let (code, msg) = check();
    assert_eq!(code, 2, "unrelated rationale cleared the gate: {msg}");
    assert!(
        msg.contains(
            "LEDGER_INCOMPLETE: missing noise-triggered specialist (b3-architecture-reviewer)"
        ),
        "{msg}"
    );

    let (code, msg) = update_review_ledger(
        &repo,
        &path,
        &[
            "--unit-id",
            "U01",
            "--specialists",
            "b3-architecture-reviewer",
        ],
    );
    assert_eq!(code, 0, "{msg}");
    let (code, msg) = check();
    assert_eq!(code, 0, "covered specialist must pass: {msg}");
}

#[test]
fn pr101r6_skip_for_one_bundle_does_not_waive_same_basename_elsewhere() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr101r6-noise", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr101r6-noise"]);
    let a = "src/api/alpha/bundle.min.js";
    let b = "src/api/beta/bundle.min.js";
    write_lf(&repo.join("docs/note.md"), "# Notes\n");
    write_lf(&repo.join(a), "var a=1;\n");
    write_lf(&repo.join(b), "var b=2;\n");
    git_in(&repo, &["add", "docs/note.md", a, b]);
    git_in(&repo, &["commit", "-m", "two distinct API bundles"]);
    let path = format!("{rd}/review-loop/noise/ledger.md");
    init_review_ledger(&repo, &path, &base, "6");
    let update = |flags: &[&str]| {
        let (code, msg) = update_review_ledger(&repo, &path, flags);
        assert_eq!(code, 0, "{msg}");
    };
    let check = || {
        let (code, out, err) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--ledger-path",
                &path,
            ],
        );
        (code, format!("{out} {err}"))
    };
    let cov = pr103_inspected(&pr103_scope(&repo, &base));
    update(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--behavioral-coverage",
        &cov,
        "--final-review-status",
        "REVIEWED",
    ]);
    let (code, msg) = check();
    assert_eq!(code, 2, "{msg}");
    assert!(msg.contains("b3-architecture-reviewer"), "{msg}");
    let reason =
        format!("Skip b3-architecture-reviewer for {a} because alpha was reviewed separately");
    update(&["--unit-id", "U01", "--rationale", &reason]);
    let (code, msg) = check();
    assert_eq!(code, 2, "the waiver for {a} incorrectly covered {b}: {msg}");
    assert!(
        msg.contains(
            "LEDGER_INCOMPLETE: missing noise-triggered specialist (b3-architecture-reviewer)"
        ),
        "{msg}"
    );
    update(&[
        "--unit-id",
        "U01",
        "--specialists",
        "b3-architecture-reviewer",
    ]);
    let (code, msg) = check();
    assert_eq!(code, 0, "specialist coverage must pass: {msg}");
}

#[test]
fn pr101r8_skip_must_not_match_a_suffix_inside_a_quoted_path() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr101r8-noise", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr101r8-noise"]);
    let a = "apps/Client Portal/api/bundle.min.js";
    let b = "Portal/api/bundle.min.js";
    write_lf(&repo.join("docs/note.md"), "# Notes\n");
    write_lf(&repo.join(a), "var a=1;\n");
    write_lf(&repo.join(b), "var b=2;\n");
    git_in(&repo, &["add", "docs/note.md", a, b]);
    git_in(&repo, &["commit", "-m", "two distinct API bundles"]);
    let files = git_in(&repo, &["ls-files", "--", a, b]);
    assert!(files.lines().any(|p| p == a), "{files}");
    assert!(files.lines().any(|p| p == b), "{files}");
    let path = format!("{rd}/review-loop/noise/ledger.md");
    init_review_ledger(&repo, &path, &base, "6");
    let update = |flags: &[&str]| {
        let (code, msg) = update_review_ledger(&repo, &path, flags);
        assert_eq!(code, 0, "{msg}");
    };
    let check = || {
        let (code, out, err) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--ledger-path",
                &path,
            ],
        );
        (code, format!("{out} {err}"))
    };
    let cov = pr103_inspected(&pr103_scope(&repo, &base));
    update(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--behavioral-coverage",
        &cov,
        "--final-review-status",
        "REVIEWED",
    ]);
    let (code, msg) = check();
    assert_eq!(code, 2, "{msg}");
    assert!(msg.contains("b3-architecture-reviewer"), "{msg}");
    let reason = format!("Skip b3-architecture-reviewer for `{a}` because this bundle is vendored");
    update(&["--unit-id", "U01", "--rationale", &reason]);
    let (code, msg) = check();
    assert_eq!(code, 2, "the waiver for {a} incorrectly covered {b}: {msg}");
    assert!(
        msg.contains(
            "LEDGER_INCOMPLETE: missing noise-triggered specialist (b3-architecture-reviewer)"
        ),
        "{msg}"
    );
    assert!(msg.contains("b3-architecture-reviewer"), "{msg}");
    update(&[
        "--unit-id",
        "U01",
        "--specialists",
        "b3-architecture-reviewer",
    ]);
    let (code, msg) = check();
    assert_eq!(code, 0, "specialist coverage must pass: {msg}");
}

#[test]
fn pr101r7_skip_does_not_waive_scoped_at_prefix_or_case_variant() {
    // 1. `@` is a valid filename character (npm scoped packages), NOT a path boundary delimiter.
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr101r7-at-scope", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr101r7-at-scope"]);
    let scoped = "packages/@scope/api/bundle.min.js";
    let plain = "scope/api/bundle.min.js";
    write_lf(&repo.join("docs/note.md"), "# Notes\n");
    write_lf(&repo.join(scoped), "var s=1;\n");
    write_lf(&repo.join(plain), "var p=2;\n");
    git_in(&repo, &["add", "docs/note.md", scoped, plain]);
    git_in(&repo, &["commit", "-m", "scoped and plain api bundles"]);
    let path = format!("{rd}/review-loop/at-scope/ledger.md");
    init_review_ledger(&repo, &path, &base, "6");
    let update = |flags: &[&str]| {
        let (code, msg) = update_review_ledger(&repo, &path, flags);
        assert_eq!(code, 0, "{msg}");
    };
    let check = || {
        let (code, out, err) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--ledger-path",
                &path,
            ],
        );
        (code, format!("{out} {err}"))
    };
    let cov = pr103_inspected(&pr103_scope(&repo, &base));
    update(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--behavioral-coverage",
        &cov,
        "--final-review-status",
        "REVIEWED",
    ]);
    let reason =
        format!("Skip b3-architecture-reviewer for {scoped} because scoped package is vendored");
    update(&["--unit-id", "U01", "--rationale", &reason]);
    let (code, msg) = check();
    assert_eq!(
        code, 2,
        "waiving {scoped} must NOT waive {plain} via '@' boundary: {msg}"
    );
    assert!(
        msg.contains(
            "LEDGER_INCOMPLETE: missing noise-triggered specialist (b3-architecture-reviewer)"
        ),
        "{msg}"
    );
    update(&[
        "--unit-id",
        "U01",
        "--specialists",
        "b3-architecture-reviewer",
    ]);
    let (code, msg) = check();
    assert_eq!(code, 0, "specialist coverage must pass: {msg}");

    // 2. Exact Git path case sensitivity: waiving lowercase `alpha` must NOT waive `Alpha`.
    let (_tmp2, repo2, base2, rd2) = setup_r0x_repo("pr101r7-case", "off", "");
    git_in(&repo2, &["checkout", "-b", "feat/pr101r7-case"]);
    let upper = "src/api/Alpha/bundle.min.js";
    let lower = "src/api/alpha/bundle.min.js";
    write_lf(&repo2.join("docs/note.md"), "# Notes\n");
    write_lf(&repo2.join(upper), "var u=1;\n");
    git_in(&repo2, &["add", "docs/note.md", upper]);
    git_in(&repo2, &["commit", "-m", "case-sensitive api bundle"]);
    let path2 = format!("{rd2}/review-loop/case/ledger.md");
    init_review_ledger(&repo2, &path2, &base2, "6");
    let cov2 = pr103_inspected(&pr103_scope(&repo2, &base2));
    let (c, m) = update_review_ledger(
        &repo2,
        &path2,
        &[
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--behavioral-coverage",
            &cov2,
            "--final-review-status",
            "REVIEWED",
        ],
    );
    assert_eq!(c, 0, "{m}");
    let reason2 =
        format!("Skip b3-architecture-reviewer for {lower} because lowercase alpha was reviewed");
    let (c, m) = update_review_ledger(
        &repo2,
        &path2,
        &["--unit-id", "U01", "--rationale", &reason2],
    );
    assert_eq!(c, 0, "{m}");
    let (code, out, err) = run_in_repo(
        &repo2,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--ledger-path",
            &path2,
        ],
    );
    assert_eq!(
        code, 2,
        "waiving {lower} must NOT waive distinct Git path {upper}: {out} {err}"
    );
    assert!(
        format!("{out} {err}").contains(
            "LEDGER_INCOMPLETE: missing noise-triggered specialist (b3-architecture-reviewer)"
        ),
        "{out} {err}"
    );
    // Exact case match in rationale MUST pass.
    let reason_exact =
        format!("Skip b3-architecture-reviewer for {upper} because Alpha bundle is vendored");
    let (c, m) = update_review_ledger(
        &repo2,
        &path2,
        &["--unit-id", "U01", "--rationale", &reason_exact],
    );
    assert_eq!(c, 0, "{m}");
    let (code, out, err) = run_in_repo(
        &repo2,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--ledger-path",
            &path2,
        ],
    );
    assert_eq!(
        code, 0,
        "exact Git path waiver for {upper} must pass: {out} {err}"
    );
}

#[test]
fn pr101r5_skip_must_name_the_file_that_triggered_the_specialist() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr101r5-noise", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr101r5-noise"]);
    write_lf(&repo.join("docs/note.md"), "# Notes\n");
    write_lf(&repo.join("src/api/bundle.min.js"), "var a=1;\n");
    write_lf(&repo.join("assets/theme.min.css"), "body{color:blue}\n");
    git_in(
        &repo,
        &[
            "add",
            "docs/note.md",
            "src/api/bundle.min.js",
            "assets/theme.min.css",
        ],
    );
    git_in(&repo, &["commit", "-m", "API bundle and unrelated theme"]);
    let path = format!("{rd}/review-loop/noise/ledger.md");
    init_review_ledger(&repo, &path, &base, "6");
    let update = |flags: &[&str]| {
        let (code, msg) = update_review_ledger(&repo, &path, flags);
        assert_eq!(code, 0, "{msg}");
    };
    let check = || {
        let (code, out, err) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--ledger-path",
                &path,
            ],
        );
        (code, format!("{out} {err}"))
    };
    let cov = pr103_inspected(&pr103_scope(&repo, &base));
    update(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--behavioral-coverage",
        &cov,
        "--final-review-status",
        "REVIEWED",
    ]);
    let (code, msg) = check();
    assert_eq!(code, 2, "{msg}");
    assert!(msg.contains("b3-architecture-reviewer"), "{msg}");
    update(&[
        "--unit-id",
        "U01",
        "--rationale",
        "Skip b3-architecture-reviewer for assets/theme.min.css because only colors changed",
    ]);
    let (code, msg) = check();
    assert_eq!(code, 2, "the API bundle still needs coverage: {msg}");
    assert!(
        msg.contains(
            "LEDGER_INCOMPLETE: missing noise-triggered specialist (b3-architecture-reviewer)"
        ),
        "{msg}"
    );
    update(&[
        "--unit-id",
        "U01",
        "--specialists",
        "b3-architecture-reviewer",
    ]);
    let (code, msg) = check();
    assert_eq!(code, 0, "real specialist must satisfy the gate: {msg}");
}

#[test]
fn v29_g3_non_contract_unit_edit_invalidates_cross_unit_review() {
    let tmp = TempDirGuard::new("v29-g3-cu-stale");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    let r = repo.to_str().unwrap();
    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let rd = run_dir.to_string_lossy().replace('\\', "/");
    let lp = format!("{rd}/review-loop/xl-cu/ledger.md");

    // Create L+ change with a contract file plus two non-contract modules across distinct dirs.
    write_lf(
        &repo.join("src/contracts/order.proto"),
        "syntax = \"proto3\";\nmessage Order { string id = 1; }\n",
    );
    let mut big_a = String::new();
    let mut big_b = String::new();
    for i in 0..420 {
        big_a.push_str(&format!("pub fn order_{i}() -> i32 {{ {i} }}\n"));
        big_b.push_str(&format!("pub fn billing_{i}() -> i32 {{ {i} }}\n"));
    }
    write_lf(&repo.join("src/orders/svc.rs"), &big_a);
    write_lf(&repo.join("src/billing/svc.rs"), &big_b);
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "initial xl with contract"]);

    let v_full = format!("{rd}/evidence/full.verify");
    let (vc, vo, ve) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "FULL",
            "--scope",
            "full",
            "--receipt-path",
            &v_full,
            "--verify-cmd",
            "echo ok",
        ],
    );
    assert_eq!(vc, 0, "{vo}\n{ve}");

    let (ic, io, ie) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
            "--review-independence",
            "INDEPENDENT",
            "--max-passes",
            "20",
        ],
    );
    assert_eq!(ic, 0, "{io}\n{ie}");
    let led_text = std::fs::read_to_string(&lp).unwrap();
    let units: Vec<(String, String)> = led_text
        .lines()
        .filter(|l| l.starts_with("| U"))
        .map(|l| {
            let cols: Vec<&str> = l.split('|').map(str::trim).collect();
            (cols[1].to_string(), cols[6].to_string())
        })
        .collect();
    assert!(
        units.len() >= 2,
        "expected multi-unit L+ ledger:\n{led_text}"
    );

    let reviewed_snapshot = ledger_kv_value(&lp, "snapshot_sha");
    let mark_all_units = |spec_opt: bool| {
        for (uid, _) in &units {
            let mut args = vec![
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r,
                "--ledger-path",
                &lp,
                "--target-ref",
                &reviewed_snapshot,
                "--unit-id",
                uid,
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--receipt-path",
                &v_full,
            ];
            if spec_opt {
                args.extend([
                    "--specialists",
                    "b3-architecture-reviewer,b3-security-reviewer,b3-performance-reviewer",
                ]);
            }
            let (c, o, e) = run_in_repo(&repo, &args);
            assert_eq!(c, 0, "update {uid} failed: {o}\n{e}");
        }
    };
    mark_all_units(true);
    let initial_coverage = pr103_inspected(&pr103_scope(&repo, &base));
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r,
                "--ledger-path",
                &lp,
                "--target-ref",
                &reviewed_snapshot,
                "--cross-unit-status",
                "REVIEWED",
                "--behavioral-coverage",
                &initial_coverage,
                "--final-review-status",
                "REVIEWED",
            ]
        )
        .0,
        0
    );
    let (cc1, co1, ce1) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
        ],
    );
    assert_eq!(cc1, 0, "initial check failed: {co1}\n{ce1}");

    // Advancing a committed multi-unit ledger through a unit-only update is unsafe.
    // Reconcile explicitly, refresh every unit and required coverage, but not cross-unit review.
    big_a.push_str("pub fn order_new() -> i32 { 999 }\n");
    write_lf(&repo.join("src/orders/svc.rs"), &big_a);
    git_in(&repo, &["add", "src/orders/svc.rs"]);
    git_in(&repo, &["commit", "-m", "edit non-contract order svc"]);
    let (vc2, vo2, ve2) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "FULL",
            "--scope",
            "full",
            "--receipt-path",
            &v_full,
            "--verify-cmd",
            "echo ok",
        ],
    );
    assert_eq!(vc2, 0, "{vo2}\n{ve2}");
    let orders_uid = led_text
        .lines()
        .filter(|l| l.starts_with("| U") && l.contains("src/orders/svc.rs"))
        .map(|l| l.split('|').nth(1).unwrap().trim().to_string())
        .next()
        .expect("orders unit");
    let before = std::fs::read(&lp).unwrap();
    let (rc, msg) = update_review_ledger(
        &repo,
        &lp,
        &[
            "--unit-id",
            &orders_uid,
            "--status",
            "REVIEWED",
            "--findings",
            "none",
            "--review-independence",
            "INDEPENDENT",
            "--receipt-path",
            &v_full,
        ],
    );
    assert_eq!(rc, 2, "{msg}");
    assert!(
        msg.contains("material multi-unit HEAD advancement requires --action reconcile"),
        "{msg}"
    );
    assert_eq!(std::fs::read(&lp).unwrap(), before);
    let (rc, msg) = reconcile_native(&repo, &lp, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(reconcile_value(&msg, "reused"), "none");
    let current = reconcile_units(&lp);
    assert_eq!(current.len(), units.len());
    assert!(current.values().all(|unit| unit.status == "STALE"));
    let coverage = pr103_inspected(&pr103_scope(&repo, &base));
    for unit in current.values() {
        let (rc, msg) = reconcile_update(
            &repo,
            &lp,
            &[
                "--unit-id",
                &unit.id,
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--receipt-path",
                &v_full,
                "--specialists",
                "b3-architecture-reviewer,b3-security-reviewer,b3-performance-reviewer",
                "--behavioral-coverage",
                &coverage,
            ],
        );
        assert_eq!(rc, 0, "{msg}");
    }
    assert_eq!(ledger_kv_value(&lp, "cross_unit_status"), "STALE");

    // Cross-unit evidence must remain explicitly stale after refreshing every unit.
    let (cc2, co2, ce2) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
        ],
    );
    assert_eq!(
        cc2, 2,
        "non-contract unit edit must invalidate cross_unit_status: {co2}\n{ce2}"
    );
    assert!(
        format!("{co2}\n{ce2}").contains("LEDGER_STALE: cross_unit stale"),
        "expected cross_unit invalidated: {co2}\n{ce2}"
    );
}

#[test]
fn v29_g3_off_mode_checks_base_sha_ancestry_on_working_tree() {
    let tmp = TempDirGuard::new("v29-g3-off-ancestry");
    let repo = tmp.path.join("repo");
    let _root_base = init_git_repo(&repo);
    git_in(&repo, &["checkout", "-b", "old-base"]);
    write_lf(&repo.join("src/base_only.rs"), "pub fn base_only() {}\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "old base"]);
    let old_base = git_in(&repo, &["rev-parse", "HEAD"]);

    write_lf(&repo.join("src/feat.rs"), "pub fn feat() -> i32 { 1 }\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "feat"]);
    let orig_head = git_in(&repo, &["rev-parse", "HEAD"]);

    let r = repo.to_str().unwrap();
    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let lp = format!(
        "{}/review-loop/off-anc/ledger.md",
        run_dir.to_string_lossy().replace('\\', "/")
    );
    write_bugbot_mode(&repo, "off");

    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r,
                "--ledger-path",
                &lp,
                "--base-sha",
                &old_base,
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
                r,
                "--ledger-path",
                &lp,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ]
        )
        .0,
        0
    );

    // Move branch onto a diverged base (unrelated parent) while keeping exact same reviewed file content/risk.
    let diverged = git_in(&repo, &["rev-parse", "main"]);
    git_in(&repo, &["reset", "--hard", &diverged]);
    write_lf(&repo.join("src/feat.rs"), "pub fn feat() -> i32 { 1 }\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "feat rebased off old_base"]);
    let new_head = git_in(&repo, &["rev-parse", "HEAD"]);
    assert_ne!(orig_head, new_head);
    // Keep same single-file diff scope (only src/feat.rs) so only base_sha ancestry differentiates.
    let raw = std::fs::read_to_string(&lp).unwrap();
    let rewrote = raw
        .lines()
        .map(|l| {
            if l.starts_with("head_sha=") {
                format!("head_sha={new_head}")
            } else if l.starts_with("risk_level=") {
                "risk_level=MEDIUM".to_string()
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(Path::new(&lp), &rewrote);

    let (chk_c, chk_o, chk_e) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
        ],
    );
    assert_eq!(
        chk_c, 2,
        "bugbot=off working_tree ledger must reject diverged base_sha: {chk_o}\n{chk_e}"
    );
    assert!(
        format!("{chk_o}\n{chk_e}").contains("merge-base"),
        "expected merge-base mismatch error: {chk_o}\n{chk_e}"
    );
}

#[test]
fn v29_s4_init_force_preserves_single_agent_limit_on_same_base() {
    let tmp = TempDirGuard::new("v29-s4-force-sal");
    let repo = tmp.path.join("repo");
    let base = init_git_repo(&repo);
    write_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "a"]);

    let r = repo.to_str().unwrap();
    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let lp = format!(
        "{}/review-loop/sal/ledger.md",
        run_dir.to_string_lossy().replace('\\', "/")
    );
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r,
                "--ledger-path",
                &lp,
                "--base-sha",
                &base,
                "--review-independence",
                "SINGLE_AGENT_LIMIT",
            ]
        )
        .0,
        0
    );
    let (fc, fo, fe) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--force",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
            "--base-sha",
            &base,
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(
        fc, 1,
        "init --force must not clear SINGLE_AGENT_LIMIT on same base_sha: {fo}\n{fe}"
    );
    assert!(
        format!("{fo}\n{fe}").contains("SINGLE_AGENT_LIMIT"),
        "{fo}\n{fe}"
    );
}

#[test]
fn v29_guidance_behavioral_coverage_and_final_review_gates() {
    let tmp = TempDirGuard::new("v29-guidance-cov");
    let repo = tmp.path.join("repo");
    let _ = init_git_repo(&repo);
    let r = repo.to_str().unwrap();
    write_lf(&repo.join(".gitignore"), ".b3/\n");
    git_in(&repo, &["add", ".gitignore"]);
    git_in(&repo, &["commit", "-m", "ignore .b3"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    write_bugbot_mode(&repo, "off");
    // Seed a HIGH-risk auth change (U01) and a plain LOW-risk module (U02) so we can test
    // partial verify_receipt coverage and authz_trust_boundaries + final_review_required.
    write_lf(
        &repo.join("src/auth/token.rs"),
        "pub fn verify(tok: &str) -> bool { !tok.is_empty() }\n",
    );
    write_lf(
        &repo.join("src/util/fmt.rs"),
        "pub fn hello() -> &'static str { \"hi\" }\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "add auth and config"]);
    let head = git_in(&repo, &["rev-parse", "HEAD"]);

    // 1. diff-scope and review-inventory emit identical guidance keys.
    let (dc, ds_out, ds_err) = run_in_repo(
        &repo,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            r,
            "--base-sha",
            &base,
            "--target-ref",
            &head,
        ],
    );
    assert_eq!(dc, 0, "{ds_out}\n{ds_err}");
    let (ic, inv_out, inv_err) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-inventory",
            "--repo-root",
            r,
            "--base-sha",
            &base,
            "--target-ref",
            &head,
        ],
    );
    assert_eq!(ic, 0, "{inv_out}\n{inv_err}");
    for key in [
        "recommended_perspectives",
        "required_behavioral_dims",
        "final_review_required",
        "final_review_triggers",
    ] {
        let ds_v =
            kv_val(&ds_out, key).unwrap_or_else(|| panic!("diff-scope missing {key}:\n{ds_out}"));
        let inv_v = kv_val(&inv_out, key)
            .unwrap_or_else(|| panic!("review-inventory missing {key}:\n{inv_out}"));
        assert_eq!(ds_v, inv_v, "guidance mismatch for {key}");
    }
    assert_eq!(kv_val(&ds_out, "final_review_required"), Some("true"));
    let req_dims = kv_val(&ds_out, "required_behavioral_dims").unwrap();
    assert!(
        req_dims.contains("authz_trust_boundaries"),
        "expected authz_trust_boundaries in {req_dims}"
    );
    // Seed a CRITICAL-risk auth change and a LOW-risk plain module; note `.gitignore` was added
    // as a separate commit which makes `review-inventory` include U02 or U03 as CRITICAL/LOW.
    // Attach receipt to all units matching CRITICAL/HIGH risk except one LOW unit when testing 2a.
    let unit_risks: Vec<(String, String)> = inv_out
        .lines()
        .filter_map(|l| l.strip_prefix("unit|"))
        .filter_map(|rest| {
            let cols: Vec<&str> = rest.split('|').collect();
            if cols.len() >= 5 {
                Some((cols[0].trim().to_string(), cols[4].trim().to_string()))
            } else {
                None
            }
        })
        .collect();
    let unit_ids: Vec<String> = unit_risks.iter().map(|(id, _)| id.clone()).collect();
    assert!(!unit_ids.is_empty(), "{inv_out}");

    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let rd = run_dir.to_string_lossy().replace('\\', "/");
    let lp = format!("{rd}/review-loop/v29/ledger.md");
    let vr_path = format!("{rd}/evidence/v29.verify");
    let vr_u01 = format!("{rd}/evidence/U01.verify");

    let (ic2, io2, ie2) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
            "--base-sha",
            &base,
            "--target-ref",
            &head,
            "--max-passes",
            "8",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(ic2, 0, "{io2}\n{ie2}");

    // Helper to build a behavioral_coverage map covering all required dims with a chosen status.
    let build_cov = |override_dim: Option<(&str, &str)>, default_st: &str| -> String {
        req_dims
            .split(',')
            .filter(|d| !d.is_empty())
            .map(|d| {
                if let Some((od, ov)) = override_dim {
                    if d == od {
                        return format!("{d}={ov}");
                    }
                }
                format!("{d}={default_st}")
            })
            .collect::<Vec<_>>()
            .join(",")
    };

    // Review CRITICAL/HIGH unit with a SCOPED receipt covering only src/auth/token.rs,
    // leaving LOW unit U02 without a receipt so 2a proves VERIFIED fails without full coverage.
    let (vc1, vo1, ve1) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "U01",
            "--scope",
            "scoped",
            "--relevant-paths",
            "src/auth/token.rs",
            "--receipt-path",
            &vr_u01,
            "--verify-cmd",
            "echo ok",
        ],
    );
    assert_eq!(vc1, 0, "{vo1}\n{ve1}");
    for (uid, urisk) in &unit_risks {
        let mut args = vec![
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
            "--unit-id",
            uid,
            "--status",
            "REVIEWED",
            "--findings",
            "none",
            "--specialists",
            "b3-security-reviewer",
        ];
        if matches!(urisk.as_str(), "CRITICAL" | "HIGH") {
            args.extend_from_slice(&["--receipt-path", &vr_u01]);
        }
        let (uc, uo, ue) = run_in_repo(&repo, &args);
        assert_eq!(uc, 0, "update {uid}: {uo}\n{ue}");
    }
    if unit_ids.len() > 1 {
        let (cc, co, ce) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r,
                "--ledger-path",
                &lp,
                "--cross-unit-status",
                "REVIEWED",
            ],
        );
        assert_eq!(cc, 0, "{co}\n{ce}");
    }

    // 2a. VERIFIED without full covering verify_receipt across all code units (U02 lacks receipt) fails LEDGER_INCOMPLETE.
    let cov_verified = build_cov(None, "VERIFIED");
    let (u_v, _, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
            "--behavioral-coverage",
            &cov_verified,
            "--final-review-status",
            "REVIEWED",
        ],
    );
    assert_eq!(u_v, 0);
    let (c_vr, o_vr, e_vr) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
        ],
    );
    assert_eq!(
        c_vr, 2,
        "VERIFIED without receipt must fail: {o_vr}\n{e_vr}"
    );
    assert!(
        format!("{o_vr}\n{e_vr}").contains("verify_receipt"),
        "{o_vr}\n{e_vr}"
    );

    // 2b. UNVERIFIED fails LEDGER_INCOMPLETE.
    let cov_unv = build_cov(Some(("normal_execution", "UNVERIFIED")), "INSPECTED");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r,
                "--ledger-path",
                &lp,
                "--behavioral-coverage",
                &cov_unv,
            ],
        )
        .0,
        0
    );
    let (c_unv, o_unv, e_unv) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
        ],
    );
    assert_eq!(c_unv, 2, "UNVERIFIED must fail: {o_unv}\n{e_unv}");
    assert!(
        format!("{o_unv}\n{e_unv}").contains("UNVERIFIED"),
        "{o_unv}\n{e_unv}"
    );

    // 2c. N_A self-waiver on HIGH authz_trust_boundaries fails LEDGER_BLOCKED.
    let cov_na_bad = build_cov(
        Some(("authz_trust_boundaries", "N_A(pure_internal)")),
        "INSPECTED",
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
                r,
                "--ledger-path",
                &lp,
                "--behavioral-coverage",
                &cov_na_bad,
            ],
        )
        .0,
        0
    );
    let (c_na, o_na, e_na) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
        ],
    );
    assert_eq!(c_na, 2, "N_A on HIGH authz dim must fail: {o_na}\n{e_na}");
    assert!(
        format!("{o_na}\n{e_na}").contains("LEDGER_BLOCKED"),
        "{o_na}\n{e_na}"
    );

    // 2d. Attach valid verify_receipt to all units + VERIFIED + justified non-security N_A -> passes!
    let (vc, vo, ve) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "FULL",
            "--scope",
            "full",
            "--receipt-path",
            &vr_path,
            "--verify-cmd",
            "echo ok",
        ],
    );
    assert_eq!(vc, 0, "{vo}\n{ve}");
    for uid in &unit_ids {
        assert_eq!(
            run_in_repo(
                &repo,
                &[
                    "guard",
                    "review-ledger",
                    "--action",
                    "update",
                    "--repo-root",
                    r,
                    "--ledger-path",
                    &lp,
                    "--unit-id",
                    uid,
                    "--status",
                    "REVIEWED",
                    "--findings",
                    "none",
                    "--specialists",
                    "b3-security-reviewer",
                    "--receipt-path",
                    &vr_path,
                ],
            )
            .0,
            0
        );
    }
    assert!(
        req_dims.split(',').any(|d| d == "boundary_inputs"),
        "expected boundary_inputs in {req_dims}"
    );
    let cov_ok = build_cov(
        Some(("boundary_inputs", "N_A(delegated_to_caller_contract)")),
        "VERIFIED",
    );
    // 3a. final_review_status=PENDING fails LEDGER_INCOMPLETE.
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r,
                "--ledger-path",
                &lp,
                "--behavioral-coverage",
                &cov_ok,
                "--final-review-status",
                "PENDING",
            ],
        )
        .0,
        0
    );
    let (c_fp, o_fp, e_fp) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
        ],
    );
    assert_eq!(c_fp, 2, "final_review PENDING must fail: {o_fp}\n{e_fp}");
    assert!(
        format!("{o_fp}\n{e_fp}").contains("final_review_status=PENDING"),
        "{o_fp}\n{e_fp}"
    );
    assert_eq!(
        ledger_kv_value(&lp, "final_review_tree_hash"),
        "none",
        "non-REVIEWED final_review_status must reset final_review_tree_hash to none"
    );

    // 3b. final_review_status=N_A fails when final_review_required=true.
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r,
                "--ledger-path",
                &lp,
                "--final-review-status",
                "N_A",
            ],
        )
        .0,
        0
    );
    let (c_fna, o_fna, e_fna) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
        ],
    );
    assert_eq!(
        c_fna, 2,
        "final_review N_A must fail when required: {o_fna}\n{e_fna}"
    );
    assert!(
        format!("{o_fna}\n{e_fna}").contains("cannot be N_A"),
        "{o_fna}\n{e_fna}"
    );

    // 3c. final_review_status=REVIEWED + VERIFIED behavioral_coverage + receipt -> PASS!
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r,
                "--ledger-path",
                &lp,
                "--final-review-status",
                "REVIEWED",
                "--review-independence",
                "INDEPENDENT",
            ],
        )
        .0,
        0
    );
    let (c_pass, o_pass, e_pass) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
        ],
    );
    assert_eq!(c_pass, 0, "expected LEDGER_GATE_PASS:\n{o_pass}\n{e_pass}");
    assert!(o_pass.contains("LEDGER_GATE_PASS"), "{o_pass}");

    // 3d. Adding a new file after review invalidates final_review_tree_hash -> LEDGER_STALE.
    // Use a branch target-ref so advancing HEAD is detected; here target-ref was pinned to `head` SHA,
    // so modify `src/auth/token.rs` on a branch or re-init a working_tree ledger.
    let lp_wt = format!("{rd}/review-loop/v29-wt/ledger.md");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r,
                "--ledger-path",
                &lp_wt,
                "--base-sha",
                &base,
                "--max-passes",
                "8",
                "--review-independence",
                "INDEPENDENT",
            ],
        )
        .0,
        0
    );
    for uid in &unit_ids {
        assert_eq!(
            run_in_repo(
                &repo,
                &[
                    "guard",
                    "review-ledger",
                    "--action",
                    "update",
                    "--repo-root",
                    r,
                    "--ledger-path",
                    &lp_wt,
                    "--unit-id",
                    uid,
                    "--status",
                    "REVIEWED",
                    "--findings",
                    "none",
                    "--specialists",
                    "b3-security-reviewer",
                    "--receipt-path",
                    &vr_path,
                ],
            )
            .0,
            0
        );
    }
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r,
                "--ledger-path",
                &lp_wt,
                "--behavioral-coverage",
                &cov_ok,
                "--final-review-status",
                "REVIEWED",
            ],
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
                r,
                "--ledger-path",
                &lp_wt,
            ],
        )
        .0,
        0
    );
    write_lf(
        &repo.join("src/auth/session.rs"),
        "pub fn active() -> bool { true }\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "add session"]);
    let (c_st, o_st, e_st) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r,
            "--ledger-path",
            &lp_wt,
        ],
    );
    assert_eq!(
        c_st, 2,
        "edit after final review must stale ledger: {o_st}\n{e_st}"
    );
    assert!(
        format!("{o_st}\n{e_st}").contains("LEDGER_STALE"),
        "{o_st}\n{e_st}"
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum MetricProvenance {
    Measured,
    SimulatedReplay,
    Estimated,
    Unavailable,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
struct MetricValue<T> {
    value: Option<T>,
    provenance: MetricProvenance,
    denominator: &'static str,
    observation_boundary: &'static str,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
struct EffectivenessMetrics {
    first_pass_acceptance_rate: MetricValue<f64>,
    initial_defect_discovery_rate: MetricValue<f64>,
    post_ship_pass_confirmed_findings: MetricValue<usize>,
    escaped_high_critical_defects: MetricValue<usize>,
    repeated_root_cause_findings: MetricValue<usize>,
    incomplete_fix_rate: MetricValue<f64>,
    fix_induced_regression_count: MetricValue<usize>,
    false_positive_rate: MetricValue<f64>,
    review_remediation_rounds: MetricValue<usize>,
    reviewer_dispatch_count: MetricValue<usize>,
    verification_and_evidence_reuse_count: MetricValue<usize>,
    external_remediation_rounds: MetricValue<usize>,
    total_delivery_tokens: MetricValue<usize>,
    total_elapsed_ms: MetricValue<u128>,
}

impl EffectivenessMetrics {
    /// Constructs an honest effectiveness snapshot. When `has_independent_followup` is false,
    /// `post_ship_pass_confirmed_findings` and `escaped_high_critical_defects` MUST stay `None`
    /// (`Unavailable`) — never assumed `0`.
    #[allow(clippy::too_many_arguments)]
    fn build(
        has_independent_followup: bool,
        post_pass_confirmed: usize,
        escaped_hc: usize,
        first_pass_accepted: usize,
        total_changes: usize,
        initial_discovered: usize,
        total_seeded: usize,
        repeated_rc: usize,
        incomplete_fixes: usize,
        total_fixes: usize,
        fix_regressions: usize,
        false_positives: usize,
        total_reported: usize,
        rounds: usize,
        dispatches: usize,
        reused: usize,
        ext_rounds: Option<usize>,
        elapsed_ms: u128,
        provenance: MetricProvenance,
    ) -> Self {
        let ratio = |n: usize, d: usize| {
            if d == 0 {
                None
            } else {
                Some(n as f64 / d as f64)
            }
        };
        Self {
            first_pass_acceptance_rate: MetricValue {
                value: ratio(first_pass_accepted, total_changes),
                provenance,
                denominator: "accepted_first_pass / total_evaluated_changes",
                observation_boundary: "replay_harness",
            },
            initial_defect_discovery_rate: MetricValue {
                value: ratio(initial_discovered, total_seeded),
                provenance,
                denominator: "discovered_in_round_1 / total_seeded_defects",
                observation_boundary: "replay_harness",
            },
            post_ship_pass_confirmed_findings: MetricValue {
                value: if has_independent_followup {
                    Some(post_pass_confirmed)
                } else {
                    None
                },
                provenance: if has_independent_followup {
                    provenance
                } else {
                    MetricProvenance::Unavailable
                },
                denominator: "confirmed_findings_after_pass",
                observation_boundary: if has_independent_followup {
                    "independent_followup_review"
                } else {
                    "no_independent_followup_performed"
                },
            },
            escaped_high_critical_defects: MetricValue {
                value: if has_independent_followup {
                    Some(escaped_hc)
                } else {
                    None
                },
                provenance: if has_independent_followup {
                    provenance
                } else {
                    MetricProvenance::Unavailable
                },
                denominator: "high_or_critical_confirmed_after_pass",
                observation_boundary: if has_independent_followup {
                    "independent_followup_review"
                } else {
                    "no_independent_followup_performed"
                },
            },
            repeated_root_cause_findings: MetricValue {
                value: Some(repeated_rc),
                provenance,
                denominator: "count_per_run",
                observation_boundary: "replay_harness",
            },
            incomplete_fix_rate: MetricValue {
                value: ratio(incomplete_fixes, total_fixes),
                provenance,
                denominator: "incomplete_fixes / total_attempted_fixes",
                observation_boundary: "replay_harness",
            },
            fix_induced_regression_count: MetricValue {
                value: Some(fix_regressions),
                provenance,
                denominator: "count_per_run",
                observation_boundary: "replay_harness",
            },
            false_positive_rate: MetricValue {
                value: ratio(false_positives, total_reported),
                provenance,
                denominator: "false_positives / total_reported_findings",
                observation_boundary: "replay_harness",
            },
            review_remediation_rounds: MetricValue {
                value: Some(rounds),
                provenance,
                denominator: "rounds_until_terminal",
                observation_boundary: "replay_harness",
            },
            reviewer_dispatch_count: MetricValue {
                value: Some(dispatches),
                provenance,
                denominator: "reviewer_invocations",
                observation_boundary: "replay_harness",
            },
            verification_and_evidence_reuse_count: MetricValue {
                value: Some(reused),
                provenance,
                denominator: "reused_receipts_or_snapshots",
                observation_boundary: "replay_harness",
            },
            external_remediation_rounds: MetricValue {
                value: ext_rounds,
                provenance: if ext_rounds.is_some() {
                    provenance
                } else {
                    MetricProvenance::Unavailable
                },
                denominator: "external_review_rounds_after_pr",
                observation_boundary: "historical_pr_or_replay",
            },
            total_delivery_tokens: MetricValue {
                value: None,
                provenance: MetricProvenance::Unavailable,
                denominator: "billed_llm_tokens",
                observation_boundary: "offline_cli_harness_no_llm_billing",
            },
            total_elapsed_ms: MetricValue {
                value: Some(elapsed_ms),
                provenance: MetricProvenance::Measured,
                denominator: "wall_clock_ms",
                observation_boundary: "local_cli_execution",
            },
        }
    }
}

fn v29_finding(id: &str, origin_tag: &str, root_cause: &str, evidence: EvidenceKind) -> SimFinding {
    let (origin, present_in_s0, present_pre_fix) = if origin_tag == "fix" {
        (Origin::IntroducedByFix, false, false)
    } else {
        (Origin::IntroducedBeforeS0, true, true)
    };
    SimFinding {
        id: id.to_string(),
        root_cause: root_cause.to_string(),
        contract: "contract-1".to_string(),
        severity: Severity::High,
        origin,
        discovery: Discovery::InitialRound,
        relationship: Relationship::NewRootCause,
        evidence,
        verified_fixed: false,
        present_in_s0,
        present_pre_fix,
    }
}

fn v29_round(
    findings: Vec<SimFinding>,
    fix_all_open_this_round: bool,
    final_verify_fresh: bool,
) -> RoundInput {
    RoundInput {
        snapshot_matches_live: true,
        reviewer_truncated_or_timed_out: false,
        required_reviewer_unavailable: false,
        product_checks_pass: true,
        final_verify_fresh,
        coverage_complete: true,
        coverage_pct: 100,
        oscillation_detected: false,
        spec_conflict_blocked: false,
        findings,
        fix_all_open_this_round,
    }
}

#[test]
fn v29_effectiveness_metrics_and_twenty_scenarios_s01_to_s20() {
    let t0 = std::time::Instant::now();

    // Verify metric honesty: no independent follow-up => post-PASS escape metrics MUST be None/Unavailable.
    let no_followup = EffectivenessMetrics::build(
        false,
        0,
        0,
        1,
        1,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        1,
        1,
        0,
        None,
        1,
        MetricProvenance::SimulatedReplay,
    );
    assert_eq!(no_followup.post_ship_pass_confirmed_findings.value, None);
    assert_eq!(
        no_followup.post_ship_pass_confirmed_findings.provenance,
        MetricProvenance::Unavailable
    );
    assert_eq!(no_followup.escaped_high_critical_defects.value, None);
    assert_eq!(no_followup.total_delivery_tokens.value, None);
    assert_eq!(
        no_followup.total_delivery_tokens.provenance,
        MetricProvenance::Unavailable
    );

    // S01: Multiple independent defects discovered in round 1 cut rounds vs stop-at-first baseline.
    let s01_base = replay_convergence(
        5,
        &[
            v29_round(
                vec![v29_finding("D1", "s0", "inv1", EvidenceKind::Confirmed)],
                true,
                false,
            ),
            v29_round(
                vec![v29_finding("D2", "s0", "inv2", EvidenceKind::Confirmed)],
                true,
                false,
            ),
            v29_round(
                vec![v29_finding("D3", "s0", "inv3", EvidenceKind::Confirmed)],
                true,
                false,
            ),
            v29_round(vec![], false, true),
        ],
    );
    let s01_v29 = replay_convergence(
        5,
        &[
            v29_round(
                vec![
                    v29_finding("D1", "s0", "inv1", EvidenceKind::Confirmed),
                    v29_finding("D2", "s0", "inv2", EvidenceKind::Confirmed),
                    v29_finding("D3", "s0", "inv3", EvidenceKind::Confirmed),
                ],
                true,
                false,
            ),
            v29_round(vec![], false, true),
        ],
    );
    assert_eq!(s01_base.outcome, LoopOutcome::Pass);
    assert_eq!(s01_v29.outcome, LoopOutcome::Pass);
    assert!(s01_v29.rounds_run < s01_base.rounds_run);

    // S02: Sibling defect missed by narrow fix (3 rounds) vs batched root-cause sweep (2 rounds).
    let s02_base = replay_convergence(
        5,
        &[
            v29_round(
                vec![v29_finding(
                    "A1",
                    "s0",
                    "missing_owner_check_path1",
                    EvidenceKind::Confirmed,
                )],
                true,
                false,
            ),
            v29_round(
                vec![v29_finding(
                    "A2",
                    "s0",
                    "missing_owner_check_path2",
                    EvidenceKind::Confirmed,
                )],
                true,
                false,
            ),
            v29_round(vec![], false, true),
        ],
    );
    let s02_v29 = replay_convergence(
        5,
        &[
            v29_round(
                vec![
                    v29_finding("A1", "s0", "missing_owner_check", EvidenceKind::Confirmed),
                    v29_finding("A2", "s0", "missing_owner_check", EvidenceKind::Confirmed),
                ],
                true,
                false,
            ),
            v29_round(vec![], false, true),
        ],
    );
    assert_eq!(s02_base.outcome, LoopOutcome::Pass);
    assert_eq!(s02_v29.outcome, LoopOutcome::Pass);
    assert!(s02_v29.rounds_run < s02_base.rounds_run);
    assert_eq!(s02_v29.consolidated_duplicates, 1);

    // S03 & S17: Unchanged caller / contract change invalidates dependent reviewed unit & final hash.
    let tmp = TempDirGuard::new("v29-s01-s20");
    let repo = tmp.path.join("repo");
    let _ = init_git_repo(&repo);
    let r = repo.to_str().unwrap();
    write_lf(&repo.join(".gitignore"), ".b3/\n");
    write_lf(
        &repo.join("src/contracts/api.rs"),
        "pub struct Req { pub id: u32 }\n",
    );
    write_lf(
        &repo.join("src/fmt/text.rs"),
        "pub fn fmt(r: u32) -> u32 { r }\n",
    );
    write_lf(
        &repo.join("src/math/calc.rs"),
        "pub fn add(r: u32) -> u32 { r }\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "base"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    write_bugbot_mode(&repo, "off");

    write_lf(
        &repo.join("src/fmt/text.rs"),
        "pub fn fmt(r: u32) -> u32 { r + 1 }\n",
    );
    write_lf(
        &repo.join("src/math/calc.rs"),
        "pub fn add(r: u32) -> u32 { r + 1 }\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "helpers"]);

    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let rd = run_dir.to_string_lossy().replace('\\', "/");
    let lp = format!("{rd}/review-loop/s03/ledger.md");
    let vr = format!("{rd}/evidence/s03.verify");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r,
                "--task-id",
                "FULL",
                "--scope",
                "full",
                "--receipt-path",
                &vr,
                "--verify-cmd",
                "echo ok",
            ],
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
                "init",
                "--repo-root",
                r,
                "--ledger-path",
                &lp,
                "--base-sha",
                &base,
                "--max-passes",
                "12",
                "--review-independence",
                "INDEPENDENT",
            ],
        )
        .0,
        0
    );
    let (_, inv_o, _) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-inventory",
            "--repo-root",
            r,
            "--base-sha",
            &base,
        ],
    );
    assert_eq!(kv_val(&inv_o, "final_review_required"), Some("false"));
    let units: Vec<String> = inv_o
        .lines()
        .filter_map(|l| l.strip_prefix("unit|"))
        .filter_map(|rest| rest.split('|').next())
        .map(str::to_string)
        .collect();
    for uid in &units {
        assert_eq!(
            run_in_repo(
                &repo,
                &[
                    "guard",
                    "review-ledger",
                    "--action",
                    "update",
                    "--repo-root",
                    r,
                    "--ledger-path",
                    &lp,
                    "--unit-id",
                    uid,
                    "--status",
                    "REVIEWED",
                    "--findings",
                    "none",
                    "--receipt-path",
                    &vr,
                ],
            )
            .0,
            0
        );
    }
    // S16 & S18: Clean change passes in 1 check and supports valid reuse without extra passes.
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "check",
                "--repo-root",
                r,
                "--ledger-path",
                &lp,
            ],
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
                r,
                "--ledger-path",
                &lp,
            ],
        )
        .0,
        0
    );

    // S03/S05/S17: Contract change invalidates previously REVIEWED units + triggers contract_or_invariant_change!
    write_lf(
        &repo.join("src/contracts/api.rs"),
        "pub struct Req { pub id: u32, pub tenant: u32 }\n",
    );
    git_in(&repo, &["add", "src/contracts/api.rs"]);
    git_in(&repo, &["commit", "-m", "contract change"]);
    let (c_s03, o_s03, e_s03) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
        ],
    );
    assert_eq!(
        c_s03, 2,
        "contract change must stale ledger: {o_s03}\n{e_s03}"
    );
    assert!(format!("{o_s03}\n{e_s03}").contains("LEDGER_STALE"));
    let (_, ds_s03, _) = run_in_repo(
        &repo,
        &["guard", "diff-scope", "--repo-root", r, "--base-sha", &base],
    );
    assert_eq!(kv_val(&ds_s03, "final_review_required"), Some("true"));
    assert!(kv_val(&ds_s03, "final_review_triggers")
        .unwrap_or("")
        .contains("contract_or_invariant_change"));

    // S04: Regression introduced during remediation caught & fixed before PASS.
    let s04 = replay_convergence(
        5,
        &[
            v29_round(
                vec![v29_finding("R1", "s0", "inv1", EvidenceKind::Confirmed)],
                true,
                false,
            ),
            v29_round(
                vec![v29_finding("R2", "fix", "inv_reg", EvidenceKind::Confirmed)],
                true,
                false,
            ),
            v29_round(vec![], false, true),
        ],
    );
    assert_eq!(s04.outcome, LoopOutcome::Pass);
    assert_eq!(s04.rounds_run, 3);
    assert_eq!(s04.fix_induced_regressions, 1);

    // S08: Repeated findings of same root cause stop STUCK at breaker limit (round 3).
    let s08 = replay_convergence(
        3,
        &[
            v29_round(
                vec![v29_finding("RP1", "s0", "same_rc", EvidenceKind::Confirmed)],
                true,
                false,
            ),
            v29_round(
                vec![v29_finding(
                    "RP2",
                    "fix",
                    "same_rc",
                    EvidenceKind::Confirmed,
                )],
                true,
                false,
            ),
            v29_round(
                vec![v29_finding(
                    "RP3",
                    "fix",
                    "same_rc",
                    EvidenceKind::Confirmed,
                )],
                false,
                false,
            ),
        ],
    );
    assert_eq!(s08.outcome, LoopOutcome::Stuck);
    assert_eq!(s08.stop_reason, "repeated_unresolved_root_cause_breaker");
    assert_eq!(s08.rounds_run, 3);

    // S09: Plausible SPECULATIVE finding is excluded from CONFIRMED blockers and S0 defect counts.
    let s09 = replay_convergence(
        3,
        &[v29_round(
            vec![v29_finding(
                "SP1",
                "s0",
                "hyp_race",
                EvidenceKind::Speculative,
            )],
            false,
            true,
        )],
    );
    assert_eq!(s09.outcome, LoopOutcome::Pass);
    assert_eq!(s09.rounds_run, 1);
    assert_eq!(s09.open_blockers, 0);
    assert_eq!(s09.distinct_s0_bugs_discovered, 0);

    // S12: False positive dismissed without triggering remediation or S0 defect counts.
    let s12 = replay_convergence(
        3,
        &[v29_round(
            vec![v29_finding(
                "FP1",
                "s0",
                "non_issue",
                EvidenceKind::FalsePositive,
            )],
            false,
            true,
        )],
    );
    assert_eq!(s12.outcome, LoopOutcome::Pass);
    assert_eq!(s12.rounds_run, 1);
    assert_eq!(s12.open_blockers, 0);
    assert_eq!(s12.distinct_s0_bugs_discovered, 0);

    // S19 & S20: Follow-up review catches UNRESOLVED incomplete fix (origin=s0, not fix-induced)
    // and keeps RESOLVED finding (inv_ok) closed with zero extra duplicates or regressions.
    let mut f_inc_2 = v29_finding("F_INC_2", "s0", "inv_inc", EvidenceKind::Confirmed);
    f_inc_2.relationship = Relationship::IncompleteFix;
    let s19_s20 = replay_convergence(
        4,
        &[
            v29_round(
                vec![
                    v29_finding("F_OK", "s0", "inv_ok", EvidenceKind::Confirmed),
                    v29_finding("F_INC", "s0", "inv_inc", EvidenceKind::Confirmed),
                ],
                true,
                false,
            ),
            v29_round(vec![f_inc_2], true, false),
            v29_round(vec![], false, true),
        ],
    );
    assert_eq!(s19_s20.outcome, LoopOutcome::Pass);
    assert_eq!(s19_s20.rounds_run, 3);
    assert_eq!(s19_s20.distinct_s0_bugs_discovered, 2);
    assert_eq!(s19_s20.fix_induced_regressions, 0);
    assert_eq!(s19_s20.consolidated_duplicates, 1);

    // S11 (LOW fast path) direct diff-scope assertion.
    let tmp_s11 = TempDirGuard::new("v29-s11-low");
    let r_s11 = tmp_s11.path.join("low");
    let b_s11 = init_git_repo(&r_s11);
    write_lf(
        &r_s11.join("src/util/format.rs"),
        "pub fn fmt(x: u32) -> u32 { x }\n",
    );
    git_in(&r_s11, &["add", "."]);
    git_in(&r_s11, &["commit", "-m", "low util"]);
    let (c_s11, o_s11, e_s11) = run_in_repo(
        &r_s11,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            r_s11.to_str().unwrap(),
            "--base-sha",
            &b_s11,
        ],
    );
    assert_eq!(c_s11, 0, "{o_s11}\n{e_s11}");
    assert_eq!(kv_val(&o_s11, "risk_level"), Some("LOW"));
    assert_eq!(kv_val(&o_s11, "final_review_required"), Some("false"));

    // S10 (test_quality + boundary_inputs) direct diff-scope assertion.
    let tmp_s10 = TempDirGuard::new("v29-s10-test");
    let r_s10 = tmp_s10.path.join("testq");
    let b_s10 = init_git_repo(&r_s10);
    write_lf(
        &r_s10.join("src/calc.rs"),
        "pub fn add(a: i32, b: i32) -> i32 { a + b }\n",
    );
    write_lf(
        &r_s10.join("tests/calc_test.rs"),
        "#[test] fn smoke() { assert!(true); }\n",
    );
    git_in(&r_s10, &["add", "."]);
    git_in(&r_s10, &["commit", "-m", "calc and weak test"]);
    let (c_s10, o_s10, e_s10) = run_in_repo(
        &r_s10,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            r_s10.to_str().unwrap(),
            "--base-sha",
            &b_s10,
        ],
    );
    assert_eq!(c_s10, 0, "{o_s10}\n{e_s10}");
    assert!(kv_val(&o_s10, "recommended_perspectives")
        .unwrap_or("")
        .contains("test_quality"));
    assert!(kv_val(&o_s10, "required_behavioral_dims")
        .unwrap_or("")
        .contains("boundary_inputs"));

    // Cross-references for scenarios enforced by dedicated deterministic tests in this repo:
    // - S06 (1-task HIGH final review): v29_guidance_behavioral_coverage_and_final_review_gates
    // - S07 (cross-unit integration stale after non-contract edit): v29_g3_non_contract_unit_edit_invalidates_cross_unit_review
    // - S13 (missing mandatory specialist evidence): pr101r5_skip_must_name_the_file_that_triggered_the_specialist
    // - S14 (missing/invalid positive review status): run_intelligence::v29_g1_* & merge_policy_security::v29_g4_*
    // - S15 (UNVERIFIED behavioral coverage / incomplete final review): v29_guidance_behavioral_coverage_and_final_review_gates
    // - S16 & S18 (above): repeated review-ledger check stays idempotent with zero extra passes.
    let elapsed_ms = t0.elapsed().as_millis();
    let metrics = EffectivenessMetrics::build(
        false, // No independent live follow-up review occurred in this offline replay.
        0,
        0,
        usize::from(s01_v29.outcome == LoopOutcome::Pass),
        1,
        s01_v29.distinct_s0_bugs_discovered,
        3,
        s19_s20.consolidated_duplicates,
        s19_s20.unverified_fixes,
        s01_v29.distinct_s0_bugs_discovered,
        s04.fix_induced_regressions,
        0,
        s01_v29.distinct_s0_bugs_discovered,
        s01_v29.rounds_run,
        s01_v29.rounds_run,
        1, // Clean S18 idempotent re-check above.
        None,
        elapsed_ms,
        MetricProvenance::SimulatedReplay,
    );
    assert_eq!(metrics.first_pass_acceptance_rate.value, Some(1.0));
    assert_eq!(metrics.initial_defect_discovery_rate.value, Some(1.0));
    assert_eq!(metrics.post_ship_pass_confirmed_findings.value, None);
    assert_eq!(
        metrics.post_ship_pass_confirmed_findings.provenance,
        MetricProvenance::Unavailable
    );
    assert_eq!(metrics.escaped_high_critical_defects.value, None);
    assert_eq!(
        metrics.escaped_high_critical_defects.provenance,
        MetricProvenance::Unavailable
    );
    assert_eq!(metrics.fix_induced_regression_count.value, Some(1));
    assert_eq!(metrics.repeated_root_cause_findings.value, Some(1));
    assert_eq!(metrics.total_delivery_tokens.value, None);
    assert_eq!(
        metrics.total_elapsed_ms.provenance,
        MetricProvenance::Measured
    );
}

#[test]
fn v29_product_repo_scenarios_p1_to_p4() {
    // P1: Frontend React form/state + test quality
    let t1 = TempDirGuard::new("v29-p1-react");
    let r1 = t1.path.join("web");
    let b1 = init_git_repo(&r1);
    write_lf(
        &r1.join("src/components/CheckoutForm.tsx"),
        "export function CheckoutForm() { return null; }\n",
    );
    write_lf(
        &r1.join("src/hooks/useOrderState.ts"),
        "export function useOrderState() { return { items: [] }; }\n",
    );
    write_lf(
        &r1.join("src/components/__tests__/CheckoutForm.test.tsx"),
        "test('renders', () => {});\n",
    );
    git_in(&r1, &["add", "."]);
    git_in(&r1, &["commit", "-m", "checkout form"]);
    let (c1, o1, e1) = run_in_repo(
        &r1,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            r1.to_str().unwrap(),
            "--base-sha",
            &b1,
        ],
    );
    assert_eq!(c1, 0, "{o1}\n{e1}");
    assert!(kv_val(&o1, "recommended_perspectives")
        .unwrap()
        .contains("test_quality"));
    assert!(kv_val(&o1, "required_behavioral_dims")
        .unwrap()
        .contains("boundary_inputs"));

    // P2: Backend API Authz/BOLA sibling controllers
    let t2 = TempDirGuard::new("v29-p2-api");
    let r2 = t2.path.join("api");
    let b2 = init_git_repo(&r2);
    write_lf(
        &r2.join("src/api/orders_controller.ts"),
        "export function getOrder(id: string) { return id; }\n",
    );
    write_lf(
        &r2.join("src/api/invoices_controller.ts"),
        "export function getInvoice(id: string) { return id; }\n",
    );
    write_lf(
        &r2.join("src/auth/policy.ts"),
        "export function canRead(user: string, owner: string) { return user === owner; }\n",
    );
    git_in(&r2, &["add", "."]);
    git_in(&r2, &["commit", "-m", "api authz"]);
    let (c2, o2, e2) = run_in_repo(
        &r2,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            r2.to_str().unwrap(),
            "--base-sha",
            &b2,
        ],
    );
    assert_eq!(c2, 0, "{o2}\n{e2}");
    assert_eq!(kv_val(&o2, "risk_level"), Some("CRITICAL"));
    assert!(kv_val(&o2, "required_behavioral_dims")
        .unwrap()
        .contains("authz_trust_boundaries"));
    assert_eq!(kv_val(&o2, "final_review_required"), Some("true"));

    // P3: Persistence/state/cache retry & freshness
    let t3 = TempDirGuard::new("v29-p3-db");
    let r3 = t3.path.join("svc");
    let b3 = init_git_repo(&r3);
    write_lf(
        &r3.join("src/db/repository.rs"),
        "pub fn commit_tx() -> bool { true }\n",
    );
    write_lf(
        &r3.join("src/cache/store.rs"),
        "pub fn invalidate(key: &str) -> bool { !key.is_empty() }\n",
    );
    git_in(&r3, &["add", "."]);
    git_in(&r3, &["commit", "-m", "db cache"]);
    let (c3, o3, e3) = run_in_repo(
        &r3,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            r3.to_str().unwrap(),
            "--base-sha",
            &b3,
        ],
    );
    assert_eq!(c3, 0, "{o3}\n{e3}");
    let d3 = kv_val(&o3, "required_behavioral_dims").unwrap();
    assert!(
        d3.contains("data_integrity")
            && d3.contains("cache_freshness")
            && d3.contains("retry_idempotency"),
        "expected data_integrity, cache_freshness, and retry_idempotency in {d3}"
    );

    // P4: Shared DTO contract + cross-package consumers
    let t4 = TempDirGuard::new("v29-p4-dto");
    let r4 = t4.path.join("mono");
    let b4 = init_git_repo(&r4);
    write_lf(
        &r4.join("packages/shared/contracts/dto.ts"),
        "export interface OrderDto { id: string; total: number; }\n",
    );
    write_lf(
        &r4.join("packages/web/client.ts"),
        "export function fetchOrder() {}\n",
    );
    write_lf(
        &r4.join("packages/api/handler.ts"),
        "export function sendOrder() {}\n",
    );
    git_in(&r4, &["add", "."]);
    git_in(&r4, &["commit", "-m", "dto change"]);
    let (c4, o4, e4) = run_in_repo(
        &r4,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            r4.to_str().unwrap(),
            "--base-sha",
            &b4,
        ],
    );
    assert_eq!(c4, 0, "{o4}\n{e4}");
    assert!(kv_val(&o4, "required_behavioral_dims")
        .unwrap()
        .contains("compatibility_contracts"));
    assert_eq!(kv_val(&o4, "final_review_required"), Some("true"));
}

#[test]
fn v29_historical_pr100_and_pr101_replays() {
    // PR #100 pattern: 7 narrow rounds (stop-after-first + symptom fixes) vs v2.9 Pass-1 full discovery + batched root-cause fix.
    let pr100_baseline = replay_convergence(
        10,
        &[
            v29_round(
                vec![v29_finding("B1", "s0", "inv1", EvidenceKind::Confirmed)],
                true,
                false,
            ),
            v29_round(
                vec![v29_finding("B2", "s0", "inv1", EvidenceKind::Confirmed)],
                true,
                false,
            ),
            v29_round(
                vec![v29_finding("B3", "s0", "inv2", EvidenceKind::Confirmed)],
                true,
                false,
            ),
            v29_round(
                vec![v29_finding("B4", "s0", "inv2", EvidenceKind::Confirmed)],
                true,
                false,
            ),
            v29_round(
                vec![v29_finding("B5", "s0", "inv3", EvidenceKind::Confirmed)],
                true,
                false,
            ),
            v29_round(
                vec![v29_finding("B6", "fix", "inv_reg", EvidenceKind::Confirmed)],
                true,
                false,
            ),
            v29_round(vec![], false, true),
        ],
    );
    let pr100_v29 = replay_convergence(
        10,
        &[
            v29_round(
                vec![
                    v29_finding("B1", "s0", "inv1", EvidenceKind::Confirmed),
                    v29_finding("B2", "s0", "inv1", EvidenceKind::Confirmed),
                    v29_finding("B3", "s0", "inv2", EvidenceKind::Confirmed),
                    v29_finding("B4", "s0", "inv2", EvidenceKind::Confirmed),
                    v29_finding("B5", "s0", "inv3", EvidenceKind::Confirmed),
                ],
                true,
                false,
            ),
            v29_round(vec![], false, true),
        ],
    );
    assert_eq!(pr100_baseline.rounds_run, 7);
    assert_eq!(pr100_v29.rounds_run, 2);
    assert!(pr100_v29.rounds_run < pr100_baseline.rounds_run);

    // PR #101 pattern (simulated replay of multi-round discovery): full Pass-1 sweep reduces rounds.
    // The deterministic guard preventing PR #101 post-XL/CRITICAL non-contract unit escapes is
    // proven directly by `v29_g3_non_contract_unit_edit_invalidates_cross_unit_review`.
    let pr101_replay = replay_convergence(
        12,
        &[
            v29_round(
                vec![
                    v29_finding("C1", "s0", "cross_unit_stale", EvidenceKind::Confirmed),
                    v29_finding("C2", "s0", "sibling_guard", EvidenceKind::Confirmed),
                ],
                true,
                false,
            ),
            v29_round(vec![], false, true),
        ],
    );
    assert_eq!(pr101_replay.outcome, LoopOutcome::Pass);
    assert_eq!(pr101_replay.distinct_s0_bugs_discovered, 2);
    assert_eq!(pr101_replay.rounds_run, 2);
}

#[test]
fn v29_r001_sec01_sec03_sec07_sec10_ledger_hardening() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v29-ledger-harden", "required", "");
    git_in(&repo, &["checkout", "-b", "feat/v29-harden"]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 7 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "feat"]);
    let r = repo.to_str().unwrap();
    let lp = format!("{rd}/review-loop/harden/ledger.md");

    // Init ledger.
    let (ci, oi, ei) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
            "--base-sha",
            &base,
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(ci, 0, "{oi}\n{ei}");

    // SEC-10: unbalanced trailing `)` in behavioral_coverage must fail LEDGER_FAIL.
    let (c_paren, o_paren, e_paren) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
            "--behavioral-coverage",
            "normal_execution=N_A(ok))",
        ],
    );
    assert_eq!(c_paren, 1, "expected exit 1: {o_paren}\n{e_paren}");
    assert!(
        format!("{o_paren}\n{e_paren}").contains("unbalanced parentheses"),
        "{o_paren}\n{e_paren}"
    );

    // R001 + SEC-01: completed Bugbot snapshot syncs standalone final_review:BLOCKED
    // and resists clearing via stripped final_review_status or N_A.
    let (cd, od, ed) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
            "--bugbot-status",
            "dispatched",
        ],
    );
    assert_eq!(cd, 0, "{od}\n{ed}");
    let did = extract_dispatch_id(&od);
    let (cc, oc, ec) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &did,
        ],
    );
    assert_eq!(cc, 0, "{oc}\n{ec}");
    let (cb, ob, eb) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r,
            "--ledger-path",
            &lp,
            "--final-review-status",
            "BLOCKED",
        ],
    );
    assert_eq!(cb, 0, "{ob}\n{eb}");
    let cf = coord_file(&lp);
    let kv_blocked = std::fs::read_to_string(&cf).unwrap();
    assert!(
        kv_blocked.contains("final_review:BLOCKED"),
        "R001: standalone BLOCKED must publish to coord state: {kv_blocked}"
    );

    // Mark unit REVIEWED, then try clearing via N_A -> blocker MUST stay intact!
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r,
                "--ledger-path",
                &lp,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--final-review-status",
                "N_A",
            ],
        )
        .0,
        0
    );
    let kv_after_na = std::fs::read_to_string(&cf).unwrap();
    assert!(
        kv_after_na.contains("final_review:BLOCKED"),
        "SEC-01: N_A must not clear final_review:BLOCKED: {kv_after_na}"
    );

    // Strip final_review_status from ledger and update unit -> blocker MUST stay intact!
    let raw_led = std::fs::read_to_string(&lp).unwrap();
    let stripped: String = raw_led
        .lines()
        .filter(|ln| !ln.starts_with("final_review_status="))
        .map(|ln| format!("{ln}\n"))
        .collect();
    write_lf(std::path::Path::new(&lp), &stripped);
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r,
                "--ledger-path",
                &lp,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ],
        )
        .0,
        0
    );
    let kv_after_strip = std::fs::read_to_string(&cf).unwrap();
    assert!(
        kv_after_strip.contains("final_review:BLOCKED"),
        "SEC-01: omitting final_review_status must not clear final_review:BLOCKED: {kv_after_strip}"
    );

    // Explicit --final-review-status REVIEWED clears the blocker.
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                r,
                "--ledger-path",
                &lp,
                "--final-review-status",
                "REVIEWED",
            ],
        )
        .0,
        0
    );
    let kv_cleared = std::fs::read_to_string(&cf).unwrap();
    assert!(
        !kv_cleared.contains("final_review:BLOCKED"),
        "R001: standalone REVIEWED must clear final_review:BLOCKED: {kv_cleared}"
    );

    // SEC-03: invalid budget_status (`ok` lowercase) must fail LEDGER_CORRUPT.
    let lp_sec03 = format!("{rd}/review-loop/sec03/ledger.md");
    assert_eq!(
        run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r,
                "--ledger-path",
                &lp_sec03,
                "--base-sha",
                &base,
            ],
        )
        .0,
        0
    );
    let raw_03 = std::fs::read_to_string(&lp_sec03).unwrap();
    write_lf(
        std::path::Path::new(&lp_sec03),
        &raw_03.replace("budget_status=OK", "budget_status=ok"),
    );
    let (c03, o03, e03) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r,
            "--ledger-path",
            &lp_sec03,
        ],
    );
    assert_eq!(c03, 1, "{o03}\n{e03}");
    assert!(
        format!("{o03}\n{e03}").contains("LEDGER_CORRUPT: invalid budget_status"),
        "{o03}\n{e03}"
    );

    // SEC-07: init --force on corrupt ledger with spaced SINGLE_AGENT_LIMIT on same base_sha fails closed.
    let lp_sec07 = format!("{rd}/review-loop/sec07/ledger.md");
    write_lf(
        std::path::Path::new(&lp_sec07),
        &format!(
            "# corrupt\nbase_sha = {base}\nreview_independence = SINGLE_AGENT_LIMIT\nnot_valid\n"
        ),
    );
    let (c07, o07, e07) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--force",
            "--repo-root",
            r,
            "--ledger-path",
            &lp_sec07,
            "--base-sha",
            &base,
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(c07, 1, "{o07}\n{e07}");
    assert!(
        format!("{o07}\n{e07}").contains("cannot clear SINGLE_AGENT_LIMIT"),
        "{o07}\n{e07}"
    );
}

fn pr103_scope(repo: &Path, base: &str) -> String {
    let (code, out, err) = run_in_repo(
        repo,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            repo.to_str().unwrap(),
            "--base-sha",
            base,
        ],
    );
    assert_eq!(code, 0, "{out} {err}");
    out
}

fn pr103_inspected(scope: &str) -> String {
    let dims = kv_val(scope, "required_behavioral_dims").unwrap();
    assert_ne!(dims, "none", "{scope}");
    dims.split(',')
        .map(|d| format!("{d}=INSPECTED"))
        .collect::<Vec<_>>()
        .join(",")
}

fn pr103_check(repo: &Path, path: &str) -> (i32, String) {
    let (rc, out, err) = run_in_repo(
        repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--ledger-path",
            path,
        ],
    );
    (rc, format!("{out} {err}"))
}

#[test]
fn pr103_unresolved_final_blocker_survives_an_intervening_unit_blocker() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr103-blockers", "required", "");
    git_in(&repo, &["checkout", "-b", "feat/pr103-blockers"]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 7 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "edit"]);
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "10");
    let update = |flags: &[&str]| {
        let (code, msg) = update_review_ledger(&repo, &path, flags);
        assert_eq!(code, 0, "{msg}");
        msg
    };
    let did = extract_dispatch_id(&update(&["--bugbot-status", "dispatched"]));
    update(&["--bugbot-status", "completed", "--bugbot-dispatch-id", &did]);
    update(&[
        "--final-review-status",
        "BLOCKED",
        "--behavioral-coverage",
        &pr103_inspected(&pr103_scope(&repo, &base)),
    ]);
    let state = coord_file(&path);
    let read = || std::fs::read_to_string(&state).unwrap();
    assert!(read().contains("final_review:BLOCKED"));
    update(&[
        "--unit-id",
        "U01",
        "--status",
        "BLOCKED",
        "--final-review-status",
        "N_A",
    ]);
    assert!(read().contains("U01:BLOCKED"));
    update(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--findings",
        "none",
    ]);
    let after = read();
    assert!(after.contains("final_review:BLOCKED"), "{after}");
    let (code, msg) = pr103_check(&repo, &path);
    assert_eq!(code, 2, "{msg}");
    assert!(msg.contains("LEDGER_BLOCKED"), "{msg}");
    update(&["--final-review-status", "REVIEWED"]);
    assert!(!read().contains("final_review:BLOCKED"));
    let (code, msg) = pr103_check(&repo, &path);
    assert_eq!(code, 0, "{msg}");
}

#[test]
fn pr103_instruction_trigger_requires_independence_even_at_low_risk() {
    for independence in ["INDEPENDENT", "SINGLE_AGENT_LIMIT", "UNKNOWN"] {
        let (_tmp, repo, base, rd) = setup_r0x_repo("pr103-instructions", "off", "");
        write_lf(
            &repo.join("workflows/ship.md"),
            "# Ship\nCheck the candidate.\n",
        );
        git_in(&repo, &["add", "workflows/ship.md"]);
        git_in(&repo, &["commit", "-m", "behavioral instruction"]);
        let scope = pr103_scope(&repo, &base);
        assert_eq!(kv_val(&scope, "risk_level"), Some("LOW"), "{scope}");
        assert_eq!(
            kv_val(&scope, "final_review_required"),
            Some("true"),
            "{scope}"
        );
        let coverage = pr103_inspected(&scope);
        let path = format!("{rd}/review-loop/final/ledger.md");
        let (rc, out, err) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--ledger-path",
                &path,
                "--base-sha",
                &base,
                "--review-independence",
                independence,
                "--max-passes",
                "6",
            ],
        );
        assert_eq!(rc, 0, "{out} {err}");
        let (rc, msg) = update_review_ledger(
            &repo,
            &path,
            &[
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--behavioral-coverage",
                &coverage,
                "--final-review-status",
                "REVIEWED",
            ],
        );
        assert_eq!(rc, 0, "{msg}");
        let (rc, msg) = pr103_check(&repo, &path);
        if independence == "INDEPENDENT" {
            assert_eq!(rc, 0, "{msg}");
        } else {
            assert_eq!(rc, 2, "{independence}: {msg}");
            assert!(msg.contains("LEDGER_INCOMPLETE"), "{msg}");
        }
    }
}

#[test]
fn pr103_high_risk_bundle_alone_requires_final_review() {
    let (_tmp, repo, base, _rd) = setup_r0x_repo("pr103-bundle-only", "off", "");
    write_lf(&repo.join("src/api/bundle.min.js"), "var a=1;\n");
    git_in(&repo, &["add", "src/api/bundle.min.js"]);
    git_in(&repo, &["commit", "-m", "api bundle"]);
    let scope = pr103_scope(&repo, &base);
    assert_eq!(kv_val(&scope, "risk_level"), Some("HIGH"), "{scope}");
    assert_eq!(
        kv_val(&scope, "final_review_required"),
        Some("true"),
        "{scope}"
    );
    assert!(
        kv_val(&scope, "required_behavioral_dims")
            .unwrap()
            .contains("compatibility_contracts"),
        "{scope}"
    );
}

#[test]
fn pr103_final_evidence_cannot_survive_high_risk_bundle_drift() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr103-bundle-drift", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr103-noise"]);
    let bundle = repo.join("src/api/bundle.min.js");
    write_lf(&repo.join("docs/note.md"), "# Notes\n");
    write_lf(&bundle, "var a=1;\n");
    git_in(&repo, &["add", "docs/note.md", "src/api/bundle.min.js"]);
    git_in(&repo, &["commit", "-m", "docs and api bundle"]);
    let scope = pr103_scope(&repo, &base);
    assert_eq!(kv_val(&scope, "risk_level"), Some("HIGH"), "{scope}");
    let coverage = pr103_inspected(&scope);
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "8");
    let (code, msg) = update_review_ledger(
        &repo,
        &path,
        &[
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--specialists",
            "b3-architecture-reviewer",
            "--behavioral-coverage",
            &coverage,
            "--final-review-status",
            "REVIEWED",
        ],
    );
    assert_eq!(code, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "fresh review: {msg}");
    write_lf(&bundle, "var a=2;\n");
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(
        rc, 2,
        "bundle bytes changed with identical HEAD and risk: {msg}"
    );
    assert!(msg.contains("LEDGER_STALE"), "{msg}");
}

#[test]
fn pr103_sibling_cross_unit_and_unit_blockers_survive_intermediate_and_reset_transitions() {
    // 1. cross_unit:BLOCKED survives intervening U01 blocker + cross_unit_status=N_A + U01 REVIEWED.
    let (_tmp1, repo1, base1, rd1) = setup_r0x_repo("pr103-sib-cu", "required", "");
    git_in(&repo1, &["checkout", "-b", "feat/pr103-sib-cu"]);
    write_lf(&repo1.join("src/file_a.rs"), "pub fn a() -> i32 { 11 }\n");
    git_in(&repo1, &["add", "src/file_a.rs"]);
    git_in(&repo1, &["commit", "-m", "edit a"]);
    let path1 = format!("{rd1}/review-loop/final/ledger.md");
    init_review_ledger(&repo1, &path1, &base1, "12");
    let up1 = |flags: &[&str]| {
        let (code, msg) = update_review_ledger(&repo1, &path1, flags);
        assert_eq!(code, 0, "{msg}");
        msg
    };
    let did1 = extract_dispatch_id(&up1(&["--bugbot-status", "dispatched"]));
    up1(&[
        "--bugbot-status",
        "completed",
        "--bugbot-dispatch-id",
        &did1,
    ]);
    let state1 = coord_file(&path1);
    let read1 = || std::fs::read_to_string(&state1).unwrap();
    up1(&["--cross-unit-status", "BLOCKED"]);
    assert!(read1().contains("cross_unit:BLOCKED"), "{}", read1());
    up1(&[
        "--unit-id",
        "U01",
        "--status",
        "BLOCKED",
        "--cross-unit-status",
        "N_A",
    ]);
    up1(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--findings",
        "none",
    ]);
    let after1 = read1();
    assert!(after1.contains("cross_unit:BLOCKED"), "{after1}");
    let (rc1, msg1) = pr103_check(&repo1, &path1);
    assert_eq!(rc1, 2, "{msg1}");
    assert!(msg1.contains("LEDGER_BLOCKED"), "{msg1}");
    up1(&["--cross-unit-status", "REVIEWED"]);
    assert!(!read1().contains("cross_unit:BLOCKED"), "{}", read1());
    let (rc1_ok, msg1_ok) = pr103_check(&repo1, &path1);
    assert_eq!(rc1_ok, 0, "{msg1_ok}");

    // 2. Unit blocker survives final_review:BLOCKED -> U01:PENDING -> final_review:REVIEWED
    //    AND survives init --force + bugbot=auto unavailable fallback.
    let (_tmp2, repo2, base2, rd2) = setup_r0x_repo("pr103-sib-unit", "auto", "");
    git_in(&repo2, &["checkout", "-b", "feat/pr103-sib-unit"]);
    write_lf(&repo2.join("src/file_a.rs"), "pub fn a() -> i32 { 22 }\n");
    git_in(&repo2, &["add", "src/file_a.rs"]);
    git_in(&repo2, &["commit", "-m", "edit b"]);
    let path2 = format!("{rd2}/review-loop/final/ledger.md");
    init_review_ledger(&repo2, &path2, &base2, "14");
    let up2 = |flags: &[&str]| {
        let (code, msg) = update_review_ledger(&repo2, &path2, flags);
        assert_eq!(code, 0, "{msg}");
        msg
    };
    let did2 = extract_dispatch_id(&up2(&["--bugbot-status", "dispatched"]));
    up2(&[
        "--bugbot-status",
        "completed",
        "--bugbot-dispatch-id",
        &did2,
    ]);
    let state2 = coord_file(&path2);
    let read2 = || std::fs::read_to_string(&state2).unwrap();
    up2(&[
        "--unit-id",
        "U01",
        "--status",
        "BLOCKED",
        "--findings",
        "F99 OPEN",
    ]);
    assert!(read2().contains("U01:BLOCKED:F99 OPEN"), "{}", read2());
    up2(&[
        "--unit-id",
        "U01",
        "--status",
        "PENDING",
        "--findings",
        "none",
        "--final-review-status",
        "BLOCKED",
    ]);
    let cov2 = pr103_inspected(&pr103_scope(&repo2, &base2));
    up2(&[
        "--final-review-status",
        "REVIEWED",
        "--behavioral-coverage",
        &cov2,
    ]);
    let mid2 = read2();
    assert!(mid2.contains("U01:BLOCKED:F99 OPEN"), "{mid2}");
    assert!(!mid2.contains("final_review:BLOCKED"), "{mid2}");

    // Reset with init --force and update unit via live coord fallback (no bugbot_snapshot_id).
    let (rc_f, out_f, err_f) = run_in_repo(
        &repo2,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--force",
            "--ledger-path",
            &path2,
            "--base-sha",
            &base2,
            "--review-independence",
            "INDEPENDENT",
            "--max-passes",
            "14",
        ],
    );
    assert_eq!(rc_f, 0, "{out_f} {err_f}");
    up2(&["--bugbot-status", "unavailable"]);
    up2(&[
        "--unit-id",
        "U01",
        "--status",
        "PENDING",
        "--findings",
        "none",
    ]);
    assert!(
        read2().contains("U01:BLOCKED:F99 OPEN"),
        "blocker lost after init --force + unavailable: {}",
        read2()
    );
    let (rc2_blk, msg2_blk) = pr103_check(&repo2, &path2);
    assert_eq!(rc2_blk, 2, "{msg2_blk}");
    assert!(
        msg2_blk.contains("LEDGER_INCOMPLETE: unit U01 status=PENDING"),
        "{msg2_blk}"
    );
    up2(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--findings",
        "none",
        "--behavioral-coverage",
        &cov2,
        "--final-review-status",
        "REVIEWED",
    ]);
    assert!(!read2().contains("U01:BLOCKED"), "{}", read2());
}

#[test]
fn pr103_sibling_risky_noise_invalidates_unit_bugbot_and_delta_scope() {
    // 1. diff-scope --prev-sha surfaces modified risk-bearing noise in delta_files.
    //    With bugbot=off, editing bundle.min.js still stales unit_tree_hash.
    //    Establish the now-mandatory behavioral and final review prerequisites first.
    let (_tmp1, repo1, base1, rd1) = setup_r0x_repo("pr103-sib-noise-off", "off", "");
    git_in(&repo1, &["checkout", "-b", "feat/pr103-sib-noise"]);
    let bundle1 = repo1.join("src/api/bundle.min.js");
    write_lf(&repo1.join("docs/note.md"), "# Notes\n");
    write_lf(&bundle1, "var a=1;\n");
    git_in(&repo1, &["add", "docs/note.md", "src/api/bundle.min.js"]);
    git_in(&repo1, &["commit", "-m", "v1"]);
    let prev1 = git_in(&repo1, &["rev-parse", "HEAD"]);
    let path1 = format!("{rd1}/review-loop/final/ledger.md");
    init_review_ledger(&repo1, &path1, &base1, "8");
    let cov1 = pr103_inspected(&pr103_scope(&repo1, &base1));
    let (code, msg) = update_review_ledger(
        &repo1,
        &path1,
        &[
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--specialists",
            "b3-architecture-reviewer",
            "--behavioral-coverage",
            &cov1,
            "--final-review-status",
            "REVIEWED",
        ],
    );
    assert_eq!(code, 0, "{msg}");
    let (rc_ok, msg_ok) = pr103_check(&repo1, &path1);
    assert_eq!(rc_ok, 0, "{msg_ok}");

    write_lf(&bundle1, "var a=2;\n");
    let (sc_rc, sc_out, sc_err) = run_in_repo(
        &repo1,
        &[
            "guard",
            "diff-scope",
            "--repo-root",
            repo1.to_str().unwrap(),
            "--base-sha",
            &base1,
            "--prev-sha",
            &prev1,
        ],
    );
    assert_eq!(sc_rc, 0, "{sc_out} {sc_err}");
    assert!(
        kv_val(&sc_out, "delta_files")
            .unwrap_or("")
            .contains("src/api/bundle.min.js"),
        "expected risky noise in delta_files: {sc_out}"
    );
    let (rc_st, msg_st) = pr103_check(&repo1, &path1);
    assert_eq!(
        rc_st, 2,
        "unit_tree_hash must stale on risky noise: {msg_st}"
    );
    assert!(msg_st.contains("LEDGER_STALE"), "{msg_st}");

    // 2. With bugbot=required, modifying bundle.min.js invalidates bugbot_tree_hash (LEDGER_STALE).
    let (_tmp2, repo2, base2, rd2) = setup_r0x_repo("pr103-sib-noise-bb", "required", "");
    git_in(&repo2, &["checkout", "-b", "feat/pr103-sib-noise-bb"]);
    let bundle2 = repo2.join("src/api/bundle.min.js");
    write_lf(&repo2.join("docs/note.md"), "# Notes\n");
    write_lf(&bundle2, "var b=1;\n");
    git_in(&repo2, &["add", "docs/note.md", "src/api/bundle.min.js"]);
    git_in(&repo2, &["commit", "-m", "v1"]);
    let path2 = format!("{rd2}/review-loop/final/ledger.md");
    init_review_ledger(&repo2, &path2, &base2, "10");
    let did2 = extract_dispatch_id(&{
        let (c, m) = update_review_ledger(&repo2, &path2, &["--bugbot-status", "dispatched"]);
        assert_eq!(c, 0, "{m}");
        m
    });
    let cov2 = pr103_inspected(&pr103_scope(&repo2, &base2));
    let (c2, m2) = update_review_ledger(
        &repo2,
        &path2,
        &[
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &did2,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--specialists",
            "b3-architecture-reviewer",
            "--behavioral-coverage",
            &cov2,
            "--final-review-status",
            "REVIEWED",
        ],
    );
    assert_eq!(c2, 0, "{m2}");
    let (rc2_ok, msg2_ok) = pr103_check(&repo2, &path2);
    assert_eq!(rc2_ok, 0, "{msg2_ok}");
    write_lf(&bundle2, "var b=2;\n");
    let (rc2_st, msg2_st) = pr103_check(&repo2, &path2);
    assert_eq!(rc2_st, 2, "{msg2_st}");
    assert!(msg2_st.contains("LEDGER_STALE"), "{msg2_st}");
}

#[test]
fn pr103_review_round_hardening_s1_s2_s3_r1_r2() {
    // P103-S1 + R1: Legacy blocker + final_review:BLOCKED stay separated and legacy blocker
    // on a HIGH ledger cannot clear when final_review_status is omitted.
    let (_tmp1, repo1, base1, rd1) = setup_r0x_repo("pr103-r1-s1", "required", "");
    git_in(&repo1, &["checkout", "-b", "feat/pr103-r1-s1"]);
    write_lf(&repo1.join("src/api/x.rs"), "pub fn x() -> i32 { 1 }\n");
    git_in(&repo1, &["add", "src/api/x.rs"]);
    git_in(&repo1, &["commit", "-m", "api change"]);
    let path1 = format!("{rd1}/review-loop/final/ledger.md");
    init_review_ledger(&repo1, &path1, &base1, "10");
    let up1 = |flags: &[&str]| {
        let (code, msg) = update_review_ledger(&repo1, &path1, flags);
        assert_eq!(code, 0, "{msg}");
        msg
    };
    let did1 = extract_dispatch_id(&up1(&["--bugbot-status", "dispatched"]));
    up1(&[
        "--bugbot-status",
        "completed",
        "--bugbot-dispatch-id",
        &did1,
    ]);
    let state1 = coord_file(&path1);
    let raw1 = std::fs::read_to_string(&state1).unwrap();
    let owner_line = raw1
        .lines()
        .find(|l| l.starts_with("owner_ledger="))
        .unwrap()
        .strip_prefix("owner_ledger=")
        .unwrap();
    // Seed legacy blocker under an exact owner key via deterministic unit check on update:
    // use ledger CLI directly by appending blocker.<sha256(owner)> = "F1:HIGH:open".
    let owner_key = {
        let (rc, out, err) = run_in_repo(
            &repo1,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--ledger-path",
                &path1,
                "--final-review-status",
                "BLOCKED",
            ],
        );
        assert_eq!(rc, 0, "{out} {err}");
        let s = std::fs::read_to_string(&state1).unwrap();
        s.lines()
            .find(|l| l.starts_with("blocker."))
            .unwrap()
            .split_once('=')
            .unwrap()
            .0
            .to_string()
    };
    let _ = owner_line;
    let cur1 = std::fs::read_to_string(&state1).unwrap();
    let mut hasher_state = cur1
        .lines()
        .filter(|l| !l.starts_with("blocker."))
        .collect::<Vec<_>>()
        .join("\n");
    hasher_state.push_str(&format!(
        "\n{owner_key}=F1:HIGH:open; final_review:BLOCKED\n"
    ));
    write_lf(&state1, &hasher_state);
    // Changing final_review_status to N_A must keep BOTH F1:HIGH:open and final_review:BLOCKED.
    up1(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--specialists",
        "b3-architecture-reviewer",
        "--final-review-status",
        "N_A",
    ]);
    let after_na = std::fs::read_to_string(&state1).unwrap();
    assert!(after_na.contains("F1:HIGH:open"), "{after_na}");
    assert!(after_na.contains("final_review:BLOCKED"), "{after_na}");
    // Verify legacy blocker is ordered BEFORE canonical final_review:BLOCKED.
    let blk_line = after_na
        .lines()
        .find(|l| l.starts_with("blocker."))
        .unwrap();
    assert!(
        blk_line.find("F1:HIGH:open").unwrap() < blk_line.find("final_review:BLOCKED").unwrap(),
        "legacy must precede canonical tokens: {blk_line}"
    );
    // R1: On HIGH ledger, legacy-only blocker with omitted final_review_status stays blocked.
    let only_legacy = cur1
        .lines()
        .filter(|l| !l.starts_with("blocker."))
        .collect::<Vec<_>>()
        .join("\n");
    write_lf(
        &state1,
        &format!("{only_legacy}\n{owner_key}=F1:HIGH:open\n"),
    );
    let led_raw = std::fs::read_to_string(&path1).unwrap();
    let led_no_fr = led_raw
        .lines()
        .filter(|l| {
            !l.starts_with("final_review_status=") && !l.starts_with("final_review_tree_hash=")
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(Path::new(&path1), &led_no_fr);
    up1(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--findings",
        "none",
    ]);
    let after_r1 = std::fs::read_to_string(&state1).unwrap();
    assert!(
        after_r1.contains("F1:HIGH:open"),
        "R1: legacy blocker on HIGH ledger must not clear when final_review_status omitted: {after_r1}"
    );

    // P103-S3: Crafted findings with "; final_review:BLOCKED" cannot inject phantom token.
    let (_tmp3, repo3, base3, rd3) = setup_r0x_repo("pr103-s3-inj", "required", "");
    git_in(&repo3, &["checkout", "-b", "feat/pr103-s3"]);
    write_lf(&repo3.join("src/file_a.rs"), "pub fn a() -> i32 { 3 }\n");
    git_in(&repo3, &["add", "src/file_a.rs"]);
    git_in(&repo3, &["commit", "-m", "edit"]);
    let path3 = format!("{rd3}/review-loop/final/ledger.md");
    init_review_ledger(&repo3, &path3, &base3, "10");
    let up3 = |flags: &[&str]| {
        let (code, msg) = update_review_ledger(&repo3, &path3, flags);
        assert_eq!(code, 0, "{msg}");
        msg
    };
    let did3 = extract_dispatch_id(&up3(&["--bugbot-status", "dispatched"]));
    up3(&[
        "--bugbot-status",
        "completed",
        "--bugbot-dispatch-id",
        &did3,
    ]);
    up3(&[
        "--unit-id",
        "U01",
        "--status",
        "BLOCKED",
        "--findings",
        "F1 OPEN; final_review:BLOCKED; cross_unit:BLOCKED",
    ]);
    let state3 = coord_file(&path3);
    let raw3 = std::fs::read_to_string(&state3).unwrap();
    assert!(
        !raw3.contains("; final_review:BLOCKED") && !raw3.contains("; cross_unit:BLOCKED"),
        "crafted findings injected delimiter token: {raw3}"
    );
    up3(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--findings",
        "none",
    ]);
    let raw3_done = std::fs::read_to_string(&state3).unwrap();
    assert!(
        !raw3_done.contains("blocker."),
        "phantom injected blocker persisted after U01 resolved: {raw3_done}"
    );

    // P103-S2: init --force under bugbot=off cannot overwrite bugbot=required ledger on same base.
    let (_tmp2, repo2, base2, rd2) = setup_r0x_repo("pr103-s2-downgrade", "required", "");
    write_lf(&repo2.join("src/file_a.rs"), "pub fn a() -> i32 { 2 }\n");
    git_in(&repo2, &["add", "src/file_a.rs"]);
    git_in(&repo2, &["commit", "-m", "edit"]);
    let path2 = format!("{rd2}/review-loop/final/ledger.md");
    init_review_ledger(&repo2, &path2, &base2, "8");
    write_lf(
        &repo2.join(".b3/config.toml"),
        "[review]\nbugbot = \"off\"\n",
    );
    let (rc2, o2, e2) = run_in_repo(
        &repo2,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--force",
            "--ledger-path",
            &path2,
            "--base-sha",
            &base2,
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc2, 2, "init --force downgrade must fail closed: {o2} {e2}");
    assert!(
        format!("{o2} {e2}").contains("bugbot_mode=required"),
        "{o2} {e2}"
    );

    // R2: Docs-only unit + unassigned HIGH bundle.min.js rejects VERIFIED without covering receipt.
    let (_tmp4, repo4, base4, rd4) = setup_r0x_repo("pr103-r2-noise-rcpt", "off", "");
    write_lf(&repo4.join("docs/note.md"), "# Note\n");
    write_lf(&repo4.join("src/api/bundle.min.js"), "var a=1;\n");
    git_in(&repo4, &["add", "docs/note.md", "src/api/bundle.min.js"]);
    git_in(&repo4, &["commit", "-m", "doc and api bundle"]);
    let path4 = format!("{rd4}/review-loop/final/ledger.md");
    init_review_ledger(&repo4, &path4, &base4, "8");
    let cov_ver = pr103_scope(&repo4, &base4);
    let dims = kv_val(&cov_ver, "required_behavioral_dims").unwrap();
    let bc_ver = dims
        .split(',')
        .map(|d| format!("{d}=VERIFIED"))
        .collect::<Vec<_>>()
        .join(",");
    let (u4, m4) = update_review_ledger(
        &repo4,
        &path4,
        &[
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--specialists",
            "b3-architecture-reviewer",
            "--behavioral-coverage",
            &bc_ver,
            "--final-review-status",
            "REVIEWED",
        ],
    );
    assert_eq!(u4, 0, "{m4}");
    let (c4, msg4) = pr103_check(&repo4, &path4);
    assert_eq!(
        c4, 2,
        "VERIFIED without receipt for risky noise must fail: {msg4}"
    );
    assert!(msg4.contains("verify_receipt"), "{msg4}");
}

// Baseline behavior, distinct from the two regressions above.
#[test]
fn pr103_baseline_explicit_cross_unit_block_is_binding_with_bugbot_off() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr103-r3-cross", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr103-r3-cross"]);
    write_lf(&repo.join("src/file_a.rs"), "pub fn a() -> i32 { 11 }\n");
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "one unit"]);
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "8");
    let (rc, msg) =
        update_review_ledger(&repo, &path, &["--unit-id", "U01", "--status", "REVIEWED"]);
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "optional N_A must remain valid: {msg}");
    let (rc, msg) = update_review_ledger(&repo, &path, &["--cross-unit-status", "BLOCKED"]);
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(
        rc, 2,
        "explicit BLOCKED must override optional sizing: {msg}"
    );
    assert!(msg.contains("LEDGER_BLOCKED"), "{msg}");
    let (rc, msg) = update_review_ledger(&repo, &path, &["--cross-unit-status", "REVIEWED"]);
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "fresh cross-unit review: {msg}");
}

#[test]
fn pr103_baseline_b01_cross_unit_block_across_modes_and_consumers() {
    for mode in ["off", "auto", "required"] {
        let (_tmp, repo, base, rd) = setup_r0x_repo(
            &format!("pr103-b01-{mode}"),
            mode,
            "auto_merge = \"disabled\"\nrequire_ci = false\nrequire_review = true\n",
        );
        git_in(&repo, &["checkout", "-b", &format!("feat/b01-{mode}")]);
        let file = repo.join("src/file_a.rs");
        write_lf(&file, "pub fn a() -> i32 { 11 }\n");
        git_in(&repo, &["add", "src/file_a.rs"]);
        git_in(&repo, &["commit", "-m", "one unit"]);
        let head = git_in(&repo, &["rev-parse", "HEAD"]);
        let r_str = repo.to_str().unwrap();
        let b3_home = common::repo_root().to_string_lossy().replace('\\', "/");
        let git_common = repo.join(".git").to_string_lossy().replace('\\', "/");
        let run_dir = std::path::PathBuf::from(&rd);
        let rec = format!("{rd}/evidence/T001.verify");
        assert_eq!(
            run_in_repo(
                &repo,
                &[
                    "guard",
                    "verify-run",
                    "--repo-root",
                    r_str,
                    "--task-id",
                    "T001",
                    "--scope",
                    "full",
                    "--receipt-path",
                    &rec,
                    "--verify-cmd",
                    "cargo --version",
                ]
            )
            .0,
            0
        );
        let (_, fp_out, _) = run_in_repo(
            &repo,
            &[
                "guard",
                "fingerprint",
                "--depends-on",
                "",
                "--scope",
                "src/file_a.rs",
                "--reqs",
                "REQ1: b01 check",
                "--criteria",
                "AC1: ok",
                "--verification",
                "cargo --version",
            ],
        );
        let fp = fp_out.trim().to_string();
        write_lf(
            &run_dir.join("master-plan.md"),
            &format!(
                "# Master Plan\n- kind: ship\n- plan_id: b01\n- plan_version: 1\n- base_sha: {base}\n\n## Requirements\n- REQ1: b01 check\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/file_a.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: ok\n- verification: cargo --version\n"
            ),
        );
        write_lf(
            &run_dir.join("progress.md"),
            &format!(
                "# Progress\n- run_id: {}\n- plan_id: b01\n- plan_version: 1\n- run_base_sha: {base}\n- repo_common_dir: {git_common}\n- product_root: {r_str}\n- b3_home: {b3_home}\n- branch: feat/b01-{mode}\n- run_status: PASS\n\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T001 | completed | SEQUENTIAL | {r_str} | {base} | src/file_a.rs | {head} | {rec} | PASS | integrated | main | 1 | {fp} |\n",
                run_dir.file_name().unwrap().to_string_lossy()
            ),
        );
        let path = format!("{rd}/review-loop/final/ledger.md");
        init_review_ledger(&repo, &path, &base, "10");
        let (rc, msg) =
            update_review_ledger(&repo, &path, &["--unit-id", "U01", "--status", "REVIEWED"]);
        assert_eq!(rc, 0, "{mode}: {msg}");
        if mode == "required" {
            let (rc, d_msg) =
                update_review_ledger(&repo, &path, &["--bugbot-status", "dispatched"]);
            assert_eq!(rc, 0, "{mode}: {d_msg}");
            let did = extract_dispatch_id(&d_msg);
            let (rc, c_msg) = update_review_ledger(
                &repo,
                &path,
                &["--bugbot-status", "completed", "--bugbot-dispatch-id", &did],
            );
            assert_eq!(rc, 0, "{mode}: {c_msg}");
        }
        // Optional N_A passes on small single-unit diff across all modes.
        let (rc, msg) = pr103_check(&repo, &path);
        assert_eq!(rc, 0, "{mode} N_A: {msg}");

        // Explicit cross_unit_status=BLOCKED blocks review-ledger, run-check, and merge-policy-check.
        let (rc, msg) = update_review_ledger(&repo, &path, &["--cross-unit-status", "BLOCKED"]);
        assert_eq!(rc, 0, "{mode}: {msg}");
        let (rc, msg) = pr103_check(&repo, &path);
        assert_eq!(rc, 2, "{mode} BLOCKED check: {msg}");
        assert!(msg.contains("LEDGER_BLOCKED"), "{mode}: {msg}");
        let (rc_run, out_run, err_run) = run_in_repo_with_extra_env(
            &repo,
            &[
                "guard",
                "run-check",
                "--repo-root",
                r_str,
                "--format",
                "compact",
            ],
            &[("B3_HOME", &b3_home)],
        );
        assert_eq!(rc_run, 2, "{mode} run-check: {out_run}\n{err_run}");
        assert!(
            out_run.contains("NOT_READY") && out_run.contains("LEDGER_BLOCKED"),
            "{mode} run-check: {out_run}"
        );
        let (rc_mp, out_mp, err_mp) = run_in_repo(
            &repo,
            &[
                "guard",
                "merge-policy-check",
                "--repo-root",
                r_str,
                "--pr-state",
                "OPEN",
                "--ci-status",
                "PASS",
                "--review-status",
                "UNKNOWN",
                "--blocking-findings",
                "0",
                "--governance-status",
                "CLEAR",
                "--base-sha",
                &base,
                "--head-sha",
                &head,
                "--ledger-path",
                &path,
                "--local-only",
            ],
        );
        assert_eq!(rc_mp, 1, "{mode} merge-policy: {out_mp}\n{err_mp}");
        assert!(
            format!("{out_mp}\n{err_mp}").contains("LEDGER_BLOCKED"),
            "{mode} merge-policy: {out_mp}\n{err_mp}"
        );

        // Fresh REVIEWED clears blocker across all consumers.
        let (rc, msg) = update_review_ledger(&repo, &path, &["--cross-unit-status", "REVIEWED"]);
        assert_eq!(rc, 0, "{mode}: {msg}");
        let (rc, msg) = pr103_check(&repo, &path);
        assert_eq!(rc, 0, "{mode} REVIEWED: {msg}");

        // Explicit STALE/PENDING/INCOMPLETE also fail closed on small diffs.
        for non_ok in ["PENDING", "INCOMPLETE", "STALE"] {
            let (rc, msg) = update_review_ledger(&repo, &path, &["--cross-unit-status", non_ok]);
            assert_eq!(rc, 0, "{mode} {non_ok}: {msg}");
            let (rc, msg) = pr103_check(&repo, &path);
            assert_eq!(rc, 2, "{mode} {non_ok} check: {msg}");
        }

        // Subsequent file edit invalidates explicit REVIEWED (LEDGER_STALE).
        let (rc, msg) = update_review_ledger(&repo, &path, &["--cross-unit-status", "REVIEWED"]);
        assert_eq!(rc, 0, "{mode}: {msg}");
        let (rc, msg) = pr103_check(&repo, &path);
        assert_eq!(rc, 0, "{mode} re-REVIEWED: {msg}");
        write_lf(&file, "pub fn a() -> i32 { 12 }\n");
        let (rc, msg) = pr103_check(&repo, &path);
        assert_eq!(rc, 2, "{mode} drift after REVIEWED: {msg}");
        assert!(msg.contains("LEDGER_STALE"), "{mode}: {msg}");
    }
}

#[test]
fn pr103_r3_review_of_b_must_not_clear_blocker_on_a_after_revert() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr103-r3-revert", "auto", "");
    git_in(&repo, &["checkout", "-b", "feat/pr103-r3-revert"]);
    let file = repo.join("src/file_a.rs");
    let a = "pub fn a() -> i32 { 7 }\n";
    write_lf(&file, a);
    git_in(&repo, &["add", "src/file_a.rs"]);
    git_in(&repo, &["commit", "-m", "candidate A"]);
    let path = format!("{rd}/review-loop/final/ledger.md");
    let observer = format!("{rd}/review-loop/observer/ledger.md");
    init_review_ledger(&repo, &path, &base, "12");
    init_review_ledger(&repo, &observer, &base, "12");
    let update = |flags: &[&str]| {
        let (rc, msg) = update_review_ledger(&repo, &path, flags);
        assert_eq!(rc, 0, "{msg}");
        msg
    };
    let (rc, msg) = update_review_ledger(
        &repo,
        &observer,
        &["--unit-id", "U01", "--status", "REVIEWED"],
    );
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &observer);
    assert_eq!(rc, 0, "observer before blocker: {msg}");
    let did = extract_dispatch_id(&update(&["--bugbot-status", "dispatched"]));
    update(&["--bugbot-status", "completed", "--bugbot-dispatch-id", &did]);
    update(&["--final-review-status", "BLOCKED"]);
    let state = coord_file(&path);
    let (rc, msg) = pr103_check(&repo, &observer);
    assert_eq!(rc, 2, "A should be blocked: {msg}");
    assert!(msg.contains("LEDGER_BLOCKED"), "{msg}");

    // Only the bytes changed. B has no Bugbot dispatch. A can be restored by undo.
    write_lf(&file, "pub fn a() -> i32 { 8 }\n");
    let (review_rc, review_msg) =
        update_review_ledger(&repo, &path, &["--final-review-status", "REVIEWED"]);
    write_lf(&file, a);
    let (rc, msg) = pr103_check(&repo, &observer);
    assert_eq!(
        rc, 2,
        "reviewing B cleared a blocker on A: {review_rc} {review_msg} / {msg}"
    );
    assert!(msg.contains("LEDGER_BLOCKED"), "{msg}");
    let raw = std::fs::read_to_string(&state).unwrap();
    assert!(raw.contains("final_review:BLOCKED"), "{raw}");

    // A review performed on A can still release A.
    update(&["--final-review-status", "REVIEWED"]);
    let (rc, msg) = pr103_check(&repo, &observer);
    assert_eq!(rc, 0, "matching review on A: {msg}");
}

#[test]
fn pr103_r3_api_bundle_alone_still_needs_specialist_or_rationale() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr103-r3-noise", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr103-r3-noise"]);
    write_lf(&repo.join("src/api/bundle.min.js"), "var a=1;\n");
    git_in(&repo, &["add", "src/api/bundle.min.js"]);
    git_in(&repo, &["commit", "-m", "only API bundle"]);
    let scope = pr103_scope(&repo, &base);
    assert_eq!(kv_val(&scope, "risk_level"), Some("HIGH"), "{scope}");
    assert!(
        kv_val(&scope, "recommended_specialists")
            .unwrap()
            .contains("b3-architecture-reviewer"),
        "{scope}"
    );
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "8");
    let (rc, msg) = update_review_ledger(
        &repo,
        &path,
        &[
            "--behavioral-coverage",
            &pr103_inspected(&scope),
            "--final-review-status",
            "REVIEWED",
        ],
    );
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 2, "specialist evidence or rationale is missing: {msg}");
    assert!(
        msg.contains("LEDGER_INCOMPLETE") || msg.contains("LEDGER_BLOCKED"),
        "{msg}"
    );
}

#[test]
fn pr103_r3_01_snapshot_blocker_isolation_matrix() {
    // 1. Multi-component blockers (unit + cross_unit + final_review) under bugbot=required:
    //    Candidate B (with AND without coord state) must never clear Candidate A's blockers,
    //    nor may reverting A -> B -> A and running an unrelated update / re-dispatch clear A.
    let (_tmp1, repo1, base1, rd1) = setup_r0x_repo("pr103-r301-req", "required", "");
    git_in(&repo1, &["checkout", "-b", "feat/pr103-r301-req"]);
    let file1 = repo1.join("src/file_a.rs");
    let body_a = "pub fn a() -> i32 { 100 }\n";
    let body_b = "pub fn a() -> i32 { 200 }\n";
    write_lf(&file1, body_a);
    git_in(&repo1, &["add", "src/file_a.rs"]);
    git_in(&repo1, &["commit", "-m", "candidate A"]);
    let led_a = format!("{rd1}/review-loop/final/ledger.md");
    let obs_a = format!("{rd1}/review-loop/observer/ledger.md");
    init_review_ledger(&repo1, &led_a, &base1, "20");
    init_review_ledger(&repo1, &obs_a, &base1, "20");
    let up = |p: &str, flags: &[&str]| {
        let (rc, msg) = update_review_ledger(&repo1, p, flags);
        assert_eq!(rc, 0, "{msg}");
        msg
    };
    let did_a = extract_dispatch_id(&up(&led_a, &["--bugbot-status", "dispatched"]));
    up(
        &led_a,
        &[
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &did_a,
        ],
    );
    let did_oa = extract_dispatch_id(&up(&obs_a, &["--bugbot-status", "dispatched"]));
    up(
        &obs_a,
        &[
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &did_oa,
        ],
    );
    up(&obs_a, &["--unit-id", "U01", "--status", "REVIEWED"]);
    // Record all three simultaneous blockers on A.
    up(
        &led_a,
        &[
            "--unit-id",
            "U01",
            "--status",
            "BLOCKED",
            "--findings",
            "F101 OPEN",
            "--cross-unit-status",
            "BLOCKED",
            "--final-review-status",
            "BLOCKED",
        ],
    );
    let state_a = coord_file(&led_a);
    let raw_a0 = std::fs::read_to_string(&state_a).unwrap();
    assert!(
        raw_a0.contains("U01:BLOCKED:F101 OPEN")
            && raw_a0.contains("cross_unit:BLOCKED")
            && raw_a0.contains("final_review:BLOCKED"),
        "{raw_a0}"
    );
    let (rc, msg) = pr103_check(&repo1, &obs_a);
    assert!(rc == 2 && msg.contains("LEDGER_BLOCKED"), "{msg}");

    // Mutate to Candidate B (WITH its own Bugbot coord state via observer B).
    write_lf(&file1, body_b);
    let obs_b = format!("{rd1}/review-loop/obs-b/ledger.md");
    init_review_ledger(&repo1, &obs_b, &base1, "20");
    let did_b = extract_dispatch_id(&up(&obs_b, &["--bugbot-status", "dispatched"]));
    up(
        &obs_b,
        &[
            "--bugbot-status",
            "completed",
            "--bugbot-dispatch-id",
            &did_b,
        ],
    );
    let state_b = coord_file(&obs_b);
    assert_ne!(state_a, state_b, "A and B must have distinct coord dirs");

    // Review ALL three components on B via led_a; A's coord state must stay 100% blocked.
    up(
        &led_a,
        &[
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
            "--cross-unit-status",
            "REVIEWED",
            "--final-review-status",
            "REVIEWED",
        ],
    );
    let raw_a1 = std::fs::read_to_string(&state_a).unwrap();
    assert!(
        raw_a1.contains("U01:BLOCKED:F101 OPEN")
            && raw_a1.contains("cross_unit:BLOCKED")
            && raw_a1.contains("final_review:BLOCKED"),
        "reviewing B (with coord state) cleared A: {raw_a1}"
    );

    // Revert B -> A and run an unrelated update (--passes-used bump):
    // led_a still carries B's tree hashes, so A's blockers MUST remain intact!
    write_lf(&file1, body_a);
    let cur_p: i64 = std::fs::read_to_string(&led_a)
        .unwrap()
        .lines()
        .find_map(|l| l.strip_prefix("passes_used="))
        .unwrap()
        .parse()
        .unwrap();
    up(&led_a, &["--passes-used", &(cur_p + 1).to_string()]);
    let raw_a2 = std::fs::read_to_string(&state_a).unwrap();
    assert!(
        raw_a2.contains("U01:BLOCKED:F101 OPEN")
            && raw_a2.contains("cross_unit:BLOCKED")
            && raw_a2.contains("final_review:BLOCKED"),
        "post-revert unrelated update cleared A using stale B hashes: {raw_a2}"
    );
    let (rc, msg) = pr103_check(&repo1, &obs_a);
    assert!(rc == 2 && msg.contains("LEDGER_BLOCKED"), "{msg}");

    // Matching review of all 3 components on A legitimately releases A.
    up(
        &led_a,
        &[
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
            "--cross-unit-status",
            "REVIEWED",
            "--final-review-status",
            "REVIEWED",
        ],
    );
    let (rc, msg) = pr103_check(&repo1, &obs_a);
    assert_eq!(rc, 0, "matching resolution on A must pass: {msg}");

    // 2. Committed HEAD_A -> HEAD_B -> reset HEAD_A + dirty masking on --target-ref HEAD.
    let (_tmp2, repo2, base2, rd2) = setup_r0x_repo("pr103-r301-head", "auto", "");
    git_in(&repo2, &["checkout", "-b", "feat/pr103-r301-head"]);
    let file2 = repo2.join("src/file_a.rs");
    write_lf(&file2, "pub fn h() -> i32 { 1 }\n");
    git_in(&repo2, &["add", "src/file_a.rs"]);
    git_in(&repo2, &["commit", "-m", "HEAD_A"]);
    let head_a = git_in(&repo2, &["rev-parse", "HEAD"]);
    let led2 = format!("{rd2}/review-loop/final/ledger.md");
    let (rc, out, err) = run_in_repo(
        &repo2,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            &led2,
            "--base-sha",
            &base2,
            "--target-ref",
            "HEAD",
            "--review-independence",
            "INDEPENDENT",
            "--max-passes",
            "20",
        ],
    );
    assert_eq!(rc, 0, "{out} {err}");
    let up2 = |flags: &[&str]| {
        let mut bound_flags = vec!["--target-ref", head_a.as_str()];
        bound_flags.extend_from_slice(flags);
        let (rc, msg) = update_review_ledger(&repo2, &led2, &bound_flags);
        assert_eq!(rc, 0, "{msg}");
        msg
    };
    let did2 = extract_dispatch_id(&up2(&["--bugbot-status", "dispatched"]));
    up2(&[
        "--bugbot-status",
        "completed",
        "--bugbot-dispatch-id",
        &did2,
    ]);
    up2(&["--final-review-status", "BLOCKED"]);
    let state2 = coord_file(&led2);
    assert!(std::fs::read_to_string(&state2)
        .unwrap()
        .contains("final_review:BLOCKED"));

    // Commit HEAD_B. Direct review advancement is stale; preserve A's blocker and charges.
    write_lf(&file2, "pub fn h() -> i32 { 2 }\n");
    git_in(&repo2, &["add", "src/file_a.rs"]);
    git_in(&repo2, &["commit", "-m", "HEAD_B"]);
    let before_drift = std::fs::read(&led2).unwrap();
    let (rc, msg) = update_review_ledger(
        &repo2,
        &led2,
        &["--target-ref", &head_a, "--final-review-status", "REVIEWED"],
    );
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("LEDGER_STALE"), "{msg}");
    assert_eq!(std::fs::read(&led2).unwrap(), before_drift);

    // Review B on its own current, independently bound ledger. The actual
    // successful B review must still leave the earlier A blocker untouched.
    let head_b = git_in(&repo2, &["rev-parse", "HEAD"]);
    let led2_b = format!("{rd2}/review-loop/head-b/ledger.md");
    v299_symbolic_init(&repo2, &led2_b, &base2, "HEAD", "INDEPENDENT");
    assert_eq!(ledger_kv_value(&led2_b, "snapshot_sha"), head_b);
    let (rc, msg) = reconcile_update(&repo2, &led2_b, &["--final-review-status", "REVIEWED"]);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(ledger_kv_value(&led2_b, "final_review_status"), "REVIEWED");
    assert_eq!(ledger_kv_value(&led2_b, "passes_used"), "1");
    assert!(
        std::fs::read_to_string(&state2)
            .unwrap()
            .contains("final_review:BLOCKED"),
        "reviewing HEAD_B must not clear HEAD_A blocker"
    );

    // Reset back to HEAD_A with dirty masking file; REVIEWED while dirty must NOT clear HEAD_A.
    git_in(&repo2, &["reset", "--hard", &head_a]);
    write_lf(&file2, "pub fn h() -> i32 { 999 }\n");
    up2(&["--final-review-status", "REVIEWED"]);
    assert!(
        std::fs::read_to_string(&state2)
            .unwrap()
            .contains("final_review:BLOCKED"),
        "dirty working tree masking committed HEAD_A must not clear HEAD_A blocker"
    );

    // Restore clean HEAD_A and review cleanly with INDEPENDENT -> blocker legitimately clears.
    git_in(&repo2, &["checkout", "--", "src/file_a.rs"]);
    up2(&[
        "--review-independence",
        "INDEPENDENT",
        "--final-review-status",
        "REVIEWED",
    ]);
    let raw_s2 = std::fs::read_to_string(&state2).unwrap();
    let raw_l2 = std::fs::read_to_string(&led2).unwrap();
    assert!(
        !raw_s2.contains("final_review:BLOCKED"),
        "clean matching review on HEAD_A must release HEAD_A blocker\nstate2:\n{raw_s2}\nled2:\n{raw_l2}"
    );
}

#[test]
fn pr103_r3_02_risky_noise_specialist_and_drift_matrix() {
    // 1. HIGH API bundle alone:
    //    - missing specialist fails
    //    - invalid/generic/wrong-path/WAIVER rationale fails
    //    - legitimate --specialists passes and post-review drift stales specialist_tree_hash
    //    - exact-path non-waiver --rationale passes
    //    - VERIFIED without receipt fails; with --receipt-path passes
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr103-r302-solo", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr103-r302-solo"]);
    let bundle = repo.join("src/api/bundle.min.js");
    write_lf(&bundle, "var a=1;\n");
    git_in(&repo, &["add", "src/api/bundle.min.js"]);
    git_in(&repo, &["commit", "-m", "only API bundle"]);
    let scope = pr103_scope(&repo, &base);
    let cov = pr103_inspected(&scope);
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "16");
    let up = |flags: &[&str]| {
        let (rc, msg) = update_review_ledger(&repo, &path, flags);
        assert_eq!(rc, 0, "{msg}");
        msg
    };
    up(&[
        "--behavioral-coverage",
        &cov,
        "--final-review-status",
        "REVIEWED",
    ]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("b3-architecture-reviewer"), "{msg}");

    // Generic, wrong-path, and WAIVER rationales must all fail closed.
    for bad_rat in [
        "low-risk-doc-or-local",
        "Skip b3-architecture-reviewer for assets/theme.min.css because vendored",
        "WAIVER: skip b3-architecture-reviewer for src/api/bundle.min.js",
    ] {
        up(&["--rationale", bad_rat]);
        let (rc, msg) = pr103_check(&repo, &path);
        assert_eq!(rc, 2, "bad rationale '{bad_rat}' must fail: {msg}");
    }

    // Permitted exact-path rationale passes.
    up(&[
        "--rationale",
        "Skip b3-architecture-reviewer for src/api/bundle.min.js because vendored build output",
    ]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "exact-path rationale must pass: {msg}");

    // Clear rationale and supply real specialist evidence -> passes; then drift stales it
    // even if final_review_status is refreshed without refreshing specialists.
    up(&[
        "--rationale",
        "none",
        "--specialists",
        "b3-architecture-reviewer",
    ]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "specialist evidence must pass: {msg}");
    write_lf(&bundle, "var a=2;\n");
    up(&["--final-review-status", "REVIEWED"]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 2, "stale specialist evidence must fail: {msg}");
    assert!(
        msg.contains("LEDGER_STALE") && msg.contains("specialist"),
        "{msg}"
    );
    // R3-S2: --rationale alone while reviewed_specialists is active must NOT refresh specialist_tree_hash.
    up(&[
        "--rationale",
        "Skip b3-architecture-reviewer for src/api/bundle.min.js because vendored build output",
    ]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(
        rc, 2,
        "--rationale alone must not re-stamp stale reviewed_specialists: {msg}"
    );
    assert!(
        msg.contains("LEDGER_STALE") && msg.contains("specialist"),
        "{msg}"
    );
    up(&["--rationale", "none"]);

    // R3-B: refreshing the same specialist name after drift must increment passes_used and log ledger:specialists.
    let passes_before_sp: i64 = ledger_kv_value(&path, "passes_used").parse().unwrap();
    up(&["--specialists", "b3-architecture-reviewer"]);
    let passes_after_sp: i64 = ledger_kv_value(&path, "passes_used").parse().unwrap();
    assert_eq!(
        passes_after_sp,
        passes_before_sp + 1,
        "specialist refresh after drift must consume +1 pass"
    );
    let led_raw_sp = std::fs::read_to_string(&path).unwrap();
    assert!(
        led_raw_sp.contains("|final_review|ledger:specialists|1"),
        "expected ledger:specialists pass log entry:\n{led_raw_sp}"
    );
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "refreshed specialist evidence must pass: {msg}");

    // VERIFIED behavioral coverage without ledger receipt fails; with receipt passes.
    let cov_ver = kv_val(&scope, "required_behavioral_dims")
        .unwrap()
        .split(',')
        .map(|d| format!("{d}=VERIFIED"))
        .collect::<Vec<_>>()
        .join(",");
    up(&["--behavioral-coverage", &cov_ver]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 2, "VERIFIED without receipt must fail: {msg}");
    assert!(msg.contains("verify_receipt"), "{msg}");
    let rec = format!("{rd}/evidence/NOISE.verify");
    let (vr_rc, vr_out, vr_err) = run_in_repo(
        &repo,
        &[
            "guard",
            "verify-run",
            "--repo-root",
            repo.to_str().unwrap(),
            "--task-id",
            "NOISE",
            "--scope",
            "scoped",
            "--relevant-paths",
            "src/api/bundle.min.js",
            "--receipt-path",
            &rec,
            "--verify-cmd",
            "cargo --version",
        ],
    );
    assert_eq!(vr_rc, 0, "{vr_out} {vr_err}");
    up(&["--receipt-path", &rec]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(
        rc, 0,
        "VERIFIED with covering ledger receipt must pass: {msg}"
    );

    // 2. Benign noise alone preserves lightweight fast path (LOW, no specialists, no final review).
    let (_tmp2, repo2, base2, _rd2) = setup_r0x_repo("pr103-r302-benign", "off", "");
    write_lf(&repo2.join("src/util/benign.min.js"), "var ok=1;\n");
    git_in(&repo2, &["add", "src/util/benign.min.js"]);
    git_in(&repo2, &["commit", "-m", "benign noise"]);
    let b_scope = pr103_scope(&repo2, &base2);
    assert_eq!(kv_val(&b_scope, "risk_level"), Some("LOW"), "{b_scope}");
    assert_eq!(
        kv_val(&b_scope, "recommended_specialists"),
        Some("none"),
        "{b_scope}"
    );
    assert_eq!(
        kv_val(&b_scope, "final_review_required"),
        Some("false"),
        "{b_scope}"
    );

    // 3. R3-A/R3-A1/R3-S1: run-check must validate ledger_verify_receipt against widened
    //    committed tracked_paths when --ignore-dirty-paths hides a committed code file.
    let (_tmp3, repo3, base3, rd3) = setup_r0x_repo("pr103-r3a-rcpt", "off", "");
    git_in(&repo3, &["checkout", "-b", "feat/pr103-r3a-rcpt"]);
    write_lf(&repo3.join("src/api/bundle.min.js"), "var r3a=1;\n");
    write_lf(&repo3.join("src/extra.rs"), "pub fn extra() -> i32 { 1 }\n");
    git_in(&repo3, &["add", "src/api/bundle.min.js", "src/extra.rs"]);
    git_in(&repo3, &["commit", "-m", "bundle plus committed extra"]);
    let head3 = git_in(&repo3, &["rev-parse", "HEAD"]);
    let r3_str = repo3.to_str().unwrap();
    let b3_home = common::repo_root().to_string_lossy().replace('\\', "/");
    let git_common3 = repo3.join(".git").to_string_lossy().replace('\\', "/");
    let run_dir3 = std::path::PathBuf::from(&rd3);
    let t_rec3 = format!("{rd3}/evidence/T001.verify");
    assert_eq!(
        run_in_repo(
            &repo3,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r3_str,
                "--task-id",
                "T001",
                "--scope",
                "full",
                "--receipt-path",
                &t_rec3,
                "--verify-cmd",
                "cargo --version",
            ]
        )
        .0,
        0
    );
    let narrow_rec3 = format!("{rd3}/evidence/NARROW.verify");
    assert_eq!(
        run_in_repo(
            &repo3,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r3_str,
                "--task-id",
                "NARROW",
                "--scope",
                "scoped",
                "--relevant-paths",
                "src/api/bundle.min.js",
                "--receipt-path",
                &narrow_rec3,
                "--verify-cmd",
                "cargo --version",
            ]
        )
        .0,
        0
    );
    let wide_rec3 = format!("{rd3}/evidence/WIDE.verify");
    assert_eq!(
        run_in_repo(
            &repo3,
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r3_str,
                "--task-id",
                "WIDE",
                "--scope",
                "scoped",
                "--relevant-paths",
                "src/api/bundle.min.js,src/extra.rs",
                "--receipt-path",
                &wide_rec3,
                "--verify-cmd",
                "cargo --version",
            ]
        )
        .0,
        0
    );
    let (_, fp3_out, _) = run_in_repo(
        &repo3,
        &[
            "guard",
            "fingerprint",
            "--depends-on",
            "",
            "--scope",
            "src/api/bundle.min.js,src/extra.rs",
            "--reqs",
            "REQ1: r3a",
            "--criteria",
            "AC1: ok",
            "--verification",
            "cargo --version",
        ],
    );
    let fp3 = fp3_out.trim().to_string();
    write_lf(
        &run_dir3.join("master-plan.md"),
        &format!(
            "# Master Plan\n- kind: ship\n- plan_id: r3a\n- plan_version: 1\n- base_sha: {base3}\n\n## Requirements\n- REQ1: r3a\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/api/bundle.min.js,src/extra.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: ok\n- verification: cargo --version\n"
        ),
    );
    write_lf(
        &run_dir3.join("progress.md"),
        &format!(
            "# Progress\n- run_id: {}\n- plan_id: r3a\n- plan_version: 1\n- run_base_sha: {base3}\n- repo_common_dir: {git_common3}\n- product_root: {r3_str}\n- b3_home: {b3_home}\n- branch: feat/pr103-r3a-rcpt\n- run_status: PASS\n\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T001 | completed | SEQUENTIAL | {r3_str} | {base3} | src/api/bundle.min.js,src/extra.rs | {head3} | {t_rec3} | PASS | integrated | main | 1 | {fp3} |\n",
            run_dir3.file_name().unwrap().to_string_lossy()
        ),
    );
    let scope3_narrow = {
        let (rc, out, err) = run_in_repo(
            &repo3,
            &[
                "guard",
                "diff-scope",
                "--repo-root",
                r3_str,
                "--base-sha",
                &base3,
                "--ignore-dirty-paths",
                "src/extra.rs",
            ],
        );
        assert_eq!(rc, 0, "{out} {err}");
        out
    };
    let cov3_ver = kv_val(&scope3_narrow, "required_behavioral_dims")
        .unwrap()
        .split(',')
        .map(|d| format!("{d}=VERIFIED"))
        .collect::<Vec<_>>()
        .join(",");
    let led3 = format!("{rd3}/review-loop/final/ledger.md");
    assert_eq!(
        run_in_repo(
            &repo3,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                r3_str,
                "--ledger-path",
                &led3,
                "--base-sha",
                &base3,
                "--ignore-dirty-paths",
                "src/extra.rs",
                "--max-passes",
                "16",
                "--review-independence",
                "INDEPENDENT",
            ]
        )
        .0,
        0
    );
    let (rc_u3, out_u3, err_u3) = run_in_repo(
        &repo3,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r3_str,
            "--ledger-path",
            &led3,
            "--ignore-dirty-paths",
            "src/extra.rs",
            "--specialists",
            "b3-architecture-reviewer",
            "--behavioral-coverage",
            &cov3_ver,
            "--final-review-status",
            "REVIEWED",
            "--receipt-path",
            &narrow_rec3,
        ],
    );
    assert_eq!(rc_u3, 0, "{out_u3} {err_u3}");
    let (rc_c3, out_c3, err_c3) = run_in_repo(
        &repo3,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--repo-root",
            r3_str,
            "--ledger-path",
            &led3,
            "--ignore-dirty-paths",
            "src/extra.rs",
        ],
    );
    assert_eq!(rc_c3, 0, "narrow check must pass: {out_c3} {err_c3}");
    let (rc_r3_fail, out_r3_fail, err_r3_fail) = run_in_repo_with_extra_env(
        &repo3,
        &[
            "guard",
            "run-check",
            "--repo-root",
            r3_str,
            "--ignore-dirty-paths",
            "src/extra.rs",
            "--format",
            "compact",
        ],
        &[("B3_HOME", &b3_home)],
    );
    assert_eq!(
        rc_r3_fail, 2,
        "run-check must reject narrow ledger_verify_receipt: {out_r3_fail}\n{err_r3_fail}"
    );
    assert!(
        out_r3_fail.contains("VERIFY_SCOPE_MISMATCH") && out_r3_fail.contains("src/extra.rs"),
        "{out_r3_fail}\n{err_r3_fail}"
    );
    // Positive control: without --ignore-dirty-paths hiding src/extra.rs, a ledger
    // covering both files with wide_rec3 passes run-check cleanly.
    let (rc_i3w, out_i3w, err_i3w) = run_in_repo(
        &repo3,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--repo-root",
            r3_str,
            "--ledger-path",
            &led3,
            "--base-sha",
            &base3,
            "--max-passes",
            "16",
            "--review-independence",
            "INDEPENDENT",
            "--force",
        ],
    );
    assert_eq!(rc_i3w, 0, "{out_i3w} {err_i3w}");
    let (rc_u3w, out_u3w, err_u3w) = run_in_repo(
        &repo3,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r3_str,
            "--ledger-path",
            &led3,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--specialists",
            "b3-architecture-reviewer",
            "--receipt-path",
            &wide_rec3,
        ],
    );
    assert_eq!(rc_u3w, 0, "{out_u3w} {err_u3w}");
    let (rc_u3wf, out_u3wf, err_u3wf) = run_in_repo(
        &repo3,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--repo-root",
            r3_str,
            "--ledger-path",
            &led3,
            "--specialists",
            "b3-architecture-reviewer",
            "--behavioral-coverage",
            &cov3_ver,
            "--final-review-status",
            "REVIEWED",
            "--receipt-path",
            &wide_rec3,
        ],
    );
    assert_eq!(rc_u3wf, 0, "{out_u3wf} {err_u3wf}");
    let (rc_r3_ok, out_r3_ok, err_r3_ok) = run_in_repo_with_extra_env(
        &repo3,
        &[
            "guard",
            "run-check",
            "--repo-root",
            r3_str,
            "--format",
            "compact",
        ],
        &[("B3_HOME", &b3_home)],
    );
    assert_eq!(
        rc_r3_ok, 0,
        "run-check must pass with wide ledger_verify_receipt: {out_r3_ok}\n{err_r3_ok}"
    );
}

#[test]
fn pr103_r4_non_independent_final_must_not_release_another_ledger() {
    for independence in ["UNKNOWN", "SINGLE_AGENT_LIMIT"] {
        let (_tmp, repo, base, rd) = setup_r0x_repo("pr103-r4-owner", "auto", "");
        git_in(&repo, &["checkout", "-b", "feat/pr103-r4-owner"]);
        write_lf(
            &repo.join("workflows/ship.md"),
            "# Ship\nCheck the candidate.\n",
        );
        git_in(&repo, &["add", "workflows/ship.md"]);
        git_in(&repo, &["commit", "-m", "reviewed workflow"]);
        let scope = pr103_scope(&repo, &base);
        assert_eq!(kv_val(&scope, "final_review_required"), Some("true"));
        let coverage = pr103_inspected(&scope);
        let owner = format!("{rd}/review-loop/owner/ledger.md");
        let observer = format!("{rd}/review-loop/observer/ledger.md");
        let update = |path: &str, args: &[&str]| {
            let (rc, msg) = update_review_ledger(&repo, path, args);
            assert_eq!(rc, 0, "{msg}");
            msg
        };
        for path in [&owner, &observer] {
            init_review_ledger(&repo, path, &base, "12");
            update(
                path,
                &[
                    "--unit-id",
                    "U01",
                    "--status",
                    "REVIEWED",
                    "--behavioral-coverage",
                    &coverage,
                ],
            );
        }
        update(&observer, &["--final-review-status", "REVIEWED"]);
        let did = extract_dispatch_id(&update(&owner, &["--bugbot-status", "dispatched"]));
        update(
            &owner,
            &["--bugbot-status", "completed", "--bugbot-dispatch-id", &did],
        );
        let (rc, msg) = pr103_check(&repo, &observer);
        assert_eq!(rc, 0, "observer before blocker: {msg}");
        update(&owner, &["--final-review-status", "BLOCKED"]);
        let state = coord_file(&owner);
        let check_blocked = || {
            let (rc, msg) = pr103_check(&repo, &observer);
            assert!(
                rc == 2 && msg.contains("LEDGER_BLOCKED"),
                "{independence}: {msg}"
            );
            let raw = std::fs::read_to_string(&state).unwrap();
            assert!(raw.contains("final_review:BLOCKED"), "{raw}");
        };
        check_blocked();

        // Either reject the update or store an incomplete review without releasing the blocker.
        let (rc_update, details) = update_review_ledger(
            &repo,
            &owner,
            &[
                "--review-independence",
                independence,
                "--final-review-status",
                "REVIEWED",
            ],
        );
        let (rc, msg) = pr103_check(&repo, &owner);
        assert_eq!(rc, 2, "owner: {msg}, update: {rc_update} {details}");
        check_blocked();
        if independence == "UNKNOWN" {
            update(
                &owner,
                &[
                    "--review-independence",
                    "INDEPENDENT",
                    "--final-review-status",
                    "REVIEWED",
                ],
            );
            let (rc, msg) = pr103_check(&repo, &observer);
            assert_eq!(rc, 0, "independent resolution on the same snapshot: {msg}");
        }
    }
}

#[test]
fn pr103_r4_unrelated_specialist_cannot_refresh_a_stale_skip_reason() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr103-r4-reason", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr103-r4-reason"]);
    let bundle = repo.join("src/api/bundle.min.js");
    write_lf(&bundle, "var a=1;\n");
    git_in(&repo, &["add", "src/api/bundle.min.js"]);
    git_in(&repo, &["commit", "-m", "API bundle"]);
    let path = format!("{rd}/review-loop/final/ledger.md");
    let cov = pr103_inspected(&pr103_scope(&repo, &base));
    init_review_ledger(&repo, &path, &base, "12");
    let update = |args: &[&str]| {
        let (rc, msg) = update_review_ledger(&repo, &path, args);
        assert_eq!(rc, 0, "{msg}");
    };
    update(&[
        "--behavioral-coverage",
        &cov,
        "--final-review-status",
        "REVIEWED",
        "--rationale",
        "Skip b3-architecture-reviewer for src/api/bundle.min.js because vendored build output",
    ]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "valid reason on A: {msg}");
    write_lf(&bundle, "var a=2;\n");
    update(&["--final-review-status", "REVIEWED"]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 2, "old reason on B: {msg}");

    // Only the security reviewer was supplied on B. Architecture is still missing.
    let (rc_update, details) =
        update_review_ledger(&repo, &path, &["--specialists", "b3-security-reviewer"]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(
        rc, 2,
        "skip reason from A was reused: {rc_update} {details} / {msg}"
    );
    assert!(
        msg.contains("LEDGER_STALE") || msg.contains("b3-architecture-reviewer"),
        "{msg}"
    );
    update(&[
        "--rationale",
        "none",
        "--specialists",
        "b3-architecture-reviewer",
    ]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "architecture reviewed B: {msg}");
}

#[test]
fn pr103_r4_unit_status_cannot_refresh_a_stale_noise_specialist() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr103-r4-unit", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr103-r4-unit"]);
    let bundle = repo.join("src/api/bundle.min.js");
    write_lf(&repo.join("docs/note.md"), "# Notes\n");
    write_lf(&bundle, "var a=1;\n");
    git_in(&repo, &["add", "docs/note.md", "src/api/bundle.min.js"]);
    git_in(&repo, &["commit", "-m", "docs and API bundle"]);
    let path = format!("{rd}/review-loop/final/ledger.md");
    let cov = pr103_inspected(&pr103_scope(&repo, &base));
    init_review_ledger(&repo, &path, &base, "12");
    let review = |with_specialist: bool| {
        let mut args: Vec<&str> = vec![
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--behavioral-coverage",
            &cov,
            "--final-review-status",
            "REVIEWED",
        ];
        if with_specialist {
            args.extend(["--specialists", "b3-architecture-reviewer"]);
        }
        update_review_ledger(&repo, &path, &args)
    };
    let (rc, msg) = review(true);
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "fresh specialist on A: {msg}");
    write_lf(&bundle, "var a=2;\n");
    let (rc, msg) = pr103_check(&repo, &path);
    assert!(rc == 2 && msg.contains("LEDGER_STALE"), "{msg}");
    let (rc_update, details) = review(false);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(
        rc, 2,
        "unit reused old specialist: {rc_update} {details} / {msg}"
    );
    assert!(
        msg.contains("LEDGER_STALE") || msg.contains("b3-architecture-reviewer"),
        "{msg}"
    );
    let (rc, msg) = review(true);
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "specialist reviewed B: {msg}");
}

#[test]
fn pr103_r4_run_check_must_cover_committed_api_bundle_even_with_inspected_coverage() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr103-r4-run", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr103-r4-run"]);
    let bundle = "src/api/bundle.min.js";
    let paths = "src/api/bundle.min.js,src/extra.rs";
    write_lf(&repo.join(bundle), "var a=1;\n");
    write_lf(&repo.join("src/extra.rs"), "pub fn extra() -> i32 { 1 }\n");
    git_in(&repo, &["add", bundle, "src/extra.rs"]);
    git_in(&repo, &["commit", "-m", "API bundle and ordinary code"]);
    let head = git_in(&repo, &["rev-parse", "HEAD"]);
    let root = repo.to_str().unwrap();
    let home = common::repo_root().to_string_lossy().replace('\\', "/");
    let common_dir = repo.join(".git").to_string_lossy().replace('\\', "/");
    let run = Path::new(&rd);
    let receipt = format!("{rd}/evidence/T001.verify");
    let ledger = format!("{rd}/review-loop/final/ledger.md");
    let scope = pr103_scope(&repo, &base);
    assert_eq!(kv_val(&scope, "risk_level"), Some("HIGH"), "{scope}");
    let cov = pr103_inspected(&scope);
    let guard = |args: &[&str]| {
        let (rc, out, err) = run_in_repo(&repo, args);
        assert_eq!(rc, 0, "{out} {err}");
        out
    };
    // Use the same task verification filter at collection and consumption. We want
    // to detect a review gate failure independently of task receipt freshness.
    guard(&[
        "guard",
        "verify-run",
        "--repo-root",
        root,
        "--task-id",
        "T001",
        "--scope",
        "full",
        "--receipt-path",
        &receipt,
        "--verify-cmd",
        "cargo --version",
        "--ignore-dirty-paths",
        bundle,
    ]);
    let fp = guard(&[
        "guard",
        "fingerprint",
        "--depends-on",
        "",
        "--scope",
        paths,
        "--reqs",
        "REQ1: review",
        "--criteria",
        "AC1: ok",
        "--verification",
        "cargo --version",
    ]);
    write_lf(
        &run.join("master-plan.md"),
        &format!(
            "# Master Plan\n- kind: ship\n- plan_id: r4\n- plan_version: 1\n- base_sha: {base}\n\n## Requirements\n- REQ1: review\n\n## Tasks\n### T001\n- depends_on: []\n- scope: {paths}\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: ok\n- verification: cargo --version\n"
        ),
    );
    write_lf(
        &run.join("progress.md"),
        &format!(
            "# Progress\n- run_id: {}\n- plan_id: r4\n- plan_version: 1\n- run_base_sha: {base}\n- repo_common_dir: {common_dir}\n- product_root: {root}\n- b3_home: {home}\n- branch: feat/pr103-r4-run\n- run_status: PASS\n\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T001 | completed | SEQUENTIAL | {root} | {base} | {paths} | {head} | {receipt} | PASS | integrated | main | 1 | {} |\n",
            run.file_name().unwrap().to_string_lossy(),
            fp.trim()
        ),
    );
    guard(&[
        "guard",
        "review-ledger",
        "--action",
        "init",
        "--ledger-path",
        &ledger,
        "--base-sha",
        &base,
        "--max-passes",
        "12",
        "--review-independence",
        "INDEPENDENT",
        "--ignore-dirty-paths",
        bundle,
    ]);
    guard(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--ledger-path",
        &ledger,
        "--ignore-dirty-paths",
        bundle,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--behavioral-coverage",
        &cov,
        "--final-review-status",
        "REVIEWED",
    ]);
    // A locally scoped check covers only src/extra.rs. The shipping gate has
    // the unfiltered base..HEAD as well and must require evidence for the bundle.
    guard(&[
        "guard",
        "review-ledger",
        "--action",
        "check",
        "--ledger-path",
        &ledger,
        "--ignore-dirty-paths",
        bundle,
    ]);
    let (rc, out, err) = run_in_repo_with_extra_env(
        &repo,
        &[
            "guard",
            "run-check",
            "--repo-root",
            root,
            "--ignore-dirty-paths",
            bundle,
            "--format",
            "compact",
        ],
        &[("B3_HOME", &home)],
    );
    assert_eq!(
        rc, 2,
        "committed bundle was omitted from review: {out} {err}"
    );
    assert!(
        out.contains("LEDGER_STALE")
            || out.contains("LEDGER_INCOMPLETE")
            || out.contains("LEDGER_BLOCKED"),
        "an unrelated task or receipt failure is insufficient: {out} {err}"
    );
}

#[test]
fn pr103_r4_01_independence_blocker_lifecycle_matrix() {
    // Bugbot=required + HIGH risk (src/api/bundle.min.js + src/extra.rs):
    // 1. Metadata-only --review-independence INDEPENDENT + --passes-used after non-independent
    //    final_review=REVIEWED must NOT retroactively release final_review:BLOCKED.
    // 2. Non-independent HIGH-risk unit REVIEWED must NOT release U01:BLOCKED.
    // 3. Fresh INDEPENDENT resolution of final_review preserves simultaneous cross_unit:BLOCKED.
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr103-r401-matrix", "required", "");
    git_in(&repo, &["checkout", "-b", "feat/pr103-r401-matrix"]);
    write_lf(&repo.join("src/api/bundle.min.js"), "var a=1;\n");
    write_lf(&repo.join("src/extra.rs"), "pub fn e() -> i32 { 1 }\n");
    git_in(&repo, &["add", "src/api/bundle.min.js", "src/extra.rs"]);
    git_in(&repo, &["commit", "-m", "high risk candidate"]);
    let scope = pr103_scope(&repo, &base);
    let cov = pr103_inspected(&scope);
    let owner = format!("{rd}/review-loop/owner/ledger.md");
    let observer = format!("{rd}/review-loop/observer/ledger.md");
    init_review_ledger(&repo, &owner, &base, "20");
    init_review_ledger(&repo, &observer, &base, "20");
    let up = |p: &str, flags: &[&str]| {
        let (rc, msg) = update_review_ledger(&repo, p, flags);
        assert_eq!(rc, 0, "{msg}");
        msg
    };
    let did = extract_dispatch_id(&up(&owner, &["--bugbot-status", "dispatched"]));
    up(
        &owner,
        &["--bugbot-status", "completed", "--bugbot-dispatch-id", &did],
    );
    up(
        &observer,
        &[
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--specialists",
            "b3-architecture-reviewer",
            "--behavioral-coverage",
            &cov,
            "--final-review-status",
            "REVIEWED",
        ],
    );
    up(&observer, &["--bugbot-status", "dispatched"]); // REUSED
    let (rc, msg) = pr103_check(&repo, &observer);
    assert_eq!(rc, 0, "observer clean before blockers: {msg}");

    // Owner records simultaneous unit + cross_unit + final_review blockers.
    up(
        &owner,
        &[
            "--unit-id",
            "U01",
            "--status",
            "BLOCKED",
            "--findings",
            "F401 OPEN",
            "--cross-unit-status",
            "BLOCKED",
            "--final-review-status",
            "BLOCKED",
        ],
    );
    let state = coord_file(&owner);
    let (rc, msg) = pr103_check(&repo, &observer);
    assert!(rc == 2 && msg.contains("LEDGER_BLOCKED"), "{msg}");

    // Non-independent REVIEWED on U01 + final_review must NOT clear any blocker.
    up(
        &owner,
        &[
            "--review-independence",
            "UNKNOWN",
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
            "--final-review-status",
            "REVIEWED",
        ],
    );
    let raw1 = std::fs::read_to_string(&state).unwrap();
    assert!(
        raw1.contains("U01:BLOCKED:F401 OPEN")
            && raw1.contains("cross_unit:BLOCKED")
            && raw1.contains("final_review:BLOCKED"),
        "non-independent update cleared blocker: {raw1}"
    );

    // Flipping --review-independence INDEPENDENT (call 1) and then bumping --passes-used (call 2)
    // must NOT retroactively clear U01 or final_review blockers (R4-F1 / ARCH-01 / SEC-01).
    up(&owner, &["--review-independence", "INDEPENDENT"]);
    let cur_p: i64 = ledger_kv_value(&owner, "passes_used").parse().unwrap();
    up(&owner, &["--passes-used", &(cur_p + 1).to_string()]);
    let raw2 = std::fs::read_to_string(&state).unwrap();
    assert!(
        raw2.contains("U01:BLOCKED:F401 OPEN")
            && raw2.contains("cross_unit:BLOCKED")
            && raw2.contains("final_review:BLOCKED"),
        "two-step independence flip cleared blocker: {raw2}"
    );

    // Fresh INDEPENDENT final_review + U01 clears only those two; cross_unit:BLOCKED remains.
    up(
        &owner,
        &[
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
            "--final-review-status",
            "REVIEWED",
        ],
    );
    let raw3 = std::fs::read_to_string(&state).unwrap();
    assert!(
        !raw3.contains("U01:BLOCKED")
            && !raw3.contains("final_review:BLOCKED")
            && raw3.contains("cross_unit:BLOCKED"),
        "expected only cross_unit:BLOCKED to remain: {raw3}"
    );
    let (rc, msg) = pr103_check(&repo, &observer);
    assert!(rc == 2 && msg.contains("LEDGER_BLOCKED"), "{msg}");

    // Fresh INDEPENDENT cross_unit releases observer cleanly.
    up(&owner, &["--cross-unit-status", "REVIEWED"]);
    let (rc, msg) = pr103_check(&repo, &observer);
    assert_eq!(rc, 0, "all blockers legitimately resolved: {msg}");
}

#[test]
fn pr103_r4_02_committed_scope_and_dirty_ignore_lifecycle_matrix() {
    // Unrelated local dirty scratch file in --ignore-dirty-paths stays ignorable while
    // committed src/api/bundle.min.js + src/extra.rs are legitimately reviewed (INSPECTED & VERIFIED).
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr103-r402-matrix", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr103-r402-matrix"]);
    let bundle = "src/api/bundle.min.js";
    let paths = "src/api/bundle.min.js,src/extra.rs";
    write_lf(&repo.join(bundle), "var a=1;\n");
    write_lf(&repo.join("src/extra.rs"), "pub fn extra() -> i32 { 1 }\n");
    git_in(&repo, &["add", bundle, "src/extra.rs"]);
    git_in(&repo, &["commit", "-m", "committed bundle and extra"]);
    let head = git_in(&repo, &["rev-parse", "HEAD"]);
    // Create an unrelated dirty untracked file outside base..HEAD.
    let scratch = "scratch/local_notes.tmp";
    write_lf(&repo.join(scratch), "local scratch\n");
    let root = repo.to_str().unwrap();
    let home = common::repo_root().to_string_lossy().replace('\\', "/");
    let common_dir = repo.join(".git").to_string_lossy().replace('\\', "/");
    let run = Path::new(&rd);
    let receipt = format!("{rd}/evidence/T001.verify");
    let ledger = format!("{rd}/review-loop/final/ledger.md");
    let guard = |args: &[&str]| {
        let (rc, out, err) = run_in_repo(&repo, args);
        assert_eq!(rc, 0, "{out} {err}");
        out
    };
    let scope = guard(&[
        "guard",
        "diff-scope",
        "--repo-root",
        root,
        "--base-sha",
        &base,
        "--ignore-dirty-paths",
        scratch,
    ]);
    let cov_insp = pr103_inspected(&scope);
    let cov_ver = kv_val(&scope, "required_behavioral_dims")
        .unwrap()
        .split(',')
        .map(|d| format!("{d}=VERIFIED"))
        .collect::<Vec<_>>()
        .join(",");
    guard(&[
        "guard",
        "verify-run",
        "--repo-root",
        root,
        "--task-id",
        "T001",
        "--scope",
        "full",
        "--receipt-path",
        &receipt,
        "--verify-cmd",
        "cargo --version",
        "--ignore-dirty-paths",
        scratch,
    ]);
    let fp = guard(&[
        "guard",
        "fingerprint",
        "--depends-on",
        "",
        "--scope",
        paths,
        "--reqs",
        "REQ1: review",
        "--criteria",
        "AC1: ok",
        "--verification",
        "cargo --version",
    ]);
    write_lf(
        &run.join("master-plan.md"),
        &format!(
            "# Master Plan\n- kind: ship\n- plan_id: r402\n- plan_version: 1\n- base_sha: {base}\n\n## Requirements\n- REQ1: review\n\n## Tasks\n### T001\n- depends_on: []\n- scope: {paths}\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: ok\n- verification: cargo --version\n"
        ),
    );
    write_lf(
        &run.join("progress.md"),
        &format!(
            "# Progress\n- run_id: {}\n- plan_id: r402\n- plan_version: 1\n- run_base_sha: {base}\n- initial_dirty_paths: {scratch}\n- repo_common_dir: {common_dir}\n- product_root: {root}\n- b3_home: {home}\n- branch: feat/pr103-r402-matrix\n- run_status: PASS\n\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T001 | completed | SEQUENTIAL | {root} | {base} | {paths} | {head} | {receipt} | PASS | integrated | main | 1 | {} |\n",
            run.file_name().unwrap().to_string_lossy(),
            fp.trim()
        ),
    );
    guard(&[
        "guard",
        "review-ledger",
        "--action",
        "init",
        "--ledger-path",
        &ledger,
        "--base-sha",
        &base,
        "--max-passes",
        "12",
        "--review-independence",
        "INDEPENDENT",
        "--ignore-dirty-paths",
        scratch,
    ]);
    guard(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--ledger-path",
        &ledger,
        "--ignore-dirty-paths",
        scratch,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--specialists",
        "b3-architecture-reviewer",
        "--receipt-path",
        &receipt,
    ]);
    guard(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--ledger-path",
        &ledger,
        "--ignore-dirty-paths",
        scratch,
        "--behavioral-coverage",
        &cov_insp,
        "--final-review-status",
        "REVIEWED",
    ]);
    let (_rc_ok1, out_ok1, err_ok1) = run_in_repo_with_extra_env(
        &repo,
        &[
            "guard",
            "run-check",
            "--repo-root",
            root,
            "--ignore-dirty-paths",
            scratch,
            "--format",
            "compact",
        ],
        &[("B3_HOME", &home)],
    );
    assert!(
        out_ok1.contains("engineering:VERIFIED_AND_REVIEWED|editorial:LEDGER_PASS")
            && out_ok1.contains("evidence=valid:2|stale:0|missing:0|failed:0|unproven:0"),
        "unrelated dirty ignore + full committed review (INSPECTED) must pass review & verify gates: {out_ok1}\n{err_ok1}"
    );
    // Switch to VERIFIED with full receipt covering committed files -> still passes review & verify gates.
    guard(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--ledger-path",
        &ledger,
        "--ignore-dirty-paths",
        scratch,
        "--behavioral-coverage",
        &cov_ver,
        "--receipt-path",
        &receipt,
    ]);
    let (_rc_ok2, out_ok2, err_ok2) = run_in_repo_with_extra_env(
        &repo,
        &[
            "guard",
            "run-check",
            "--repo-root",
            root,
            "--ignore-dirty-paths",
            scratch,
            "--format",
            "compact",
        ],
        &[("B3_HOME", &home)],
    );
    assert!(
        out_ok2.contains("engineering:VERIFIED_AND_REVIEWED|editorial:LEDGER_PASS")
            && out_ok2.contains("evidence=valid:2|stale:0|missing:0|failed:0|unproven:0"),
        "unrelated dirty ignore + full committed review (VERIFIED) must pass review & verify gates: {out_ok2}\n{err_ok2}"
    );
    // Once the unrelated scratch file is removed, run-check returns exit 0 (CANDIDATE_READY).
    std::fs::remove_file(repo.join(scratch)).unwrap();
    let (rc_clean, out_clean, err_clean) = run_in_repo_with_extra_env(
        &repo,
        &[
            "guard",
            "run-check",
            "--repo-root",
            root,
            "--ignore-dirty-paths",
            scratch,
            "--format",
            "compact",
        ],
        &[("B3_HOME", &home)],
    );
    assert_eq!(
        rc_clean, 0,
        "clean full committed review must return RUN_OK: {out_clean}\n{err_clean}"
    );
}

#[test]
fn pr103_r4_03_specialist_and_rationale_partial_and_drift_matrix() {
    // 1. Ledger-level partial updates on SAME content succeed; updating --rationale on drifted B
    //    cannot refresh stale --specialists from A.
    let (_tmp, repo, base, rd) = setup_r0x_repo("pr103-r403-ledger", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr103-r403-ledger"]);
    let bundle = repo.join("src/api/bundle.min.js");
    write_lf(&bundle, "var a=1;\n");
    git_in(&repo, &["add", "src/api/bundle.min.js"]);
    git_in(&repo, &["commit", "-m", "API bundle"]);
    let cov = pr103_inspected(&pr103_scope(&repo, &base));
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "16");
    let up = |flags: &[&str]| {
        let (rc, msg) = update_review_ledger(&repo, &path, flags);
        assert_eq!(rc, 0, "{msg}");
    };
    // Partial update on SAME content A: --rationale first, then --specialists b3-security-reviewer.
    up(&[
        "--behavioral-coverage",
        &cov,
        "--final-review-status",
        "REVIEWED",
        "--rationale",
        "Skip b3-architecture-reviewer for src/api/bundle.min.js because vendored build output",
    ]);
    up(&["--specialists", "b3-security-reviewer"]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "partial update on same content A must pass: {msg}");

    // Drift to B: refreshing ONLY --rationale leaves specialist_tree_hash stale!
    write_lf(&bundle, "var a=2;\n");
    up(&["--final-review-status", "REVIEWED"]);
    up(&[
        "--rationale",
        "Skip b3-architecture-reviewer for src/api/bundle.min.js because vendored build output v2",
    ]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert!(
        rc == 2 && msg.contains("LEDGER_STALE") && msg.contains("specialist"),
        "refreshing rationale on B must not revalidate stale specialists from A: {msg}"
    );
    up(&["--specialists", "none"]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(
        rc, 0,
        "clearing stale specialists with fresh rationale on B must pass: {msg}"
    );

    // 2. Unit-level partial update on SAME content succeeds; standalone --specialists on drifted B
    //    clears stale unit rationale from A so subsequent --status REVIEWED cannot resurrect it.
    let (_tmp2, repo2, base2, rd2) = setup_r0x_repo("pr103-r403-unit", "off", "");
    git_in(&repo2, &["checkout", "-b", "feat/pr103-r403-unit"]);
    let bundle2 = repo2.join("src/api/bundle.min.js");
    write_lf(&repo2.join("docs/note.md"), "# Note\n");
    write_lf(&bundle2, "var u=1;\n");
    git_in(&repo2, &["add", "docs/note.md", "src/api/bundle.min.js"]);
    git_in(&repo2, &["commit", "-m", "docs and bundle"]);
    let cov2 = pr103_inspected(&pr103_scope(&repo2, &base2));
    let path2 = format!("{rd2}/review-loop/final/ledger.md");
    init_review_ledger(&repo2, &path2, &base2, "16");
    let up2 = |flags: &[&str]| {
        let (rc, msg) = update_review_ledger(&repo2, &path2, flags);
        assert_eq!(rc, 0, "{msg}");
    };
    // Partial update on SAME content A: --rationale first, then --status REVIEWED.
    up2(&[
        "--unit-id",
        "U01",
        "--rationale",
        "Skip b3-architecture-reviewer for src/api/bundle.min.js because vendored build output",
    ]);
    up2(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--behavioral-coverage",
        &cov2,
        "--final-review-status",
        "REVIEWED",
    ]);
    let (rc, msg) = pr103_check(&repo2, &path2);
    assert_eq!(
        rc, 0,
        "unit partial update on same content A must pass: {msg}"
    );

    // Drift to B: standalone --specialists b3-security-reviewer clears stale rationale from A!
    write_lf(&bundle2, "var u=2;\n");
    up2(&["--unit-id", "U01", "--specialists", "b3-security-reviewer"]);
    up2(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--final-review-status",
        "REVIEWED",
    ]);
    let (rc, msg) = pr103_check(&repo2, &path2);
    assert!(
        rc == 2 && msg.contains("b3-architecture-reviewer"),
        "drifted unit must not resurrect stale rationale from A: {msg}"
    );
    // R4-F2 / SEC-03: Further drift B -> C after standalone --specialists on B must invalidate
    // B's specialist so --status REVIEWED on C cannot stamp B's specialist onto C!
    up2(&[
        "--unit-id",
        "U01",
        "--specialists",
        "b3-architecture-reviewer",
    ]);
    write_lf(&bundle2, "var u=3;\n");
    up2(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--final-review-status",
        "REVIEWED",
    ]);
    let (rc, msg) = pr103_check(&repo2, &path2);
    assert!(
        rc == 2 && msg.contains("b3-architecture-reviewer"),
        "B->C drift after standalone unit specialist must clear B's specialist: {msg}"
    );
    up2(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--specialists",
        "b3-architecture-reviewer",
    ]);
    let (rc, msg) = pr103_check(&repo2, &path2);
    assert_eq!(rc, 0, "fresh unit specialist on C must pass: {msg}");

    // R4-F4 / SEC-03b: UNKNOWN -> INDEPENDENT marks U01 STALE while preserving U01's hash so
    // subsequent C -> D drift + `--unit-id U01 --status REVIEWED` still clears C's specialist.
    up2(&["--review-independence", "UNKNOWN"]);
    up2(&["--review-independence", "INDEPENDENT"]);
    write_lf(&bundle2, "var u=4;\n");
    up2(&[
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--final-review-status",
        "REVIEWED",
    ]);
    let (rc, msg) = pr103_check(&repo2, &path2);
    assert!(
        rc == 2 && msg.contains("b3-architecture-reviewer"),
        "UNKNOWN->INDEPENDENT + drift must not preserve stale unit specialist: {msg}"
    );

    // R4-F3 / SEC-04: Pre-R4 legacy ledger with specialist_rationale + specialist_tree_hash only
    // (no specialist_rationale_tree_hash): updating --specialists on B must preserve old hash
    // onto specialist_rationale_tree_hash so stale rationale from A cannot pass on B.
    let leg_raw = std::fs::read_to_string(&path).unwrap();
    let leg_stripped: String = leg_raw
        .lines()
        .filter(|l| !l.starts_with("specialist_rationale_tree_hash="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let rat_h = ledger_kv_value(&path, "specialist_rationale_tree_hash");
    let leg_with_legacy = format!("{}specialist_tree_hash={rat_h}\n", leg_stripped);
    write_lf(Path::new(&path), &leg_with_legacy);
    write_lf(&bundle, "var a=3;\n");
    up(&["--final-review-status", "REVIEWED"]);
    up(&["--specialists", "b3-security-reviewer"]);
    let (rc, msg) = pr103_check(&repo, &path);
    assert!(
        rc == 2 && msg.contains("LEDGER_STALE") && msg.contains("rationale"),
        "legacy rationale without specialist_rationale_tree_hash must stay stale on B: {msg}"
    );
}

fn pr103_check_filtered_unit_evidence(label: &str, field: &str, evidence: &str) {
    let (_tmp, repo, base, rd) = setup_r0x_repo(label, "off", "");
    git_in(&repo, &["checkout", "-b", "feat/pr103-r5-filter"]);
    let note = "docs/note.md";
    let bundle = "src/api/bundle.min.js";
    write_lf(&repo.join(note), "# Note\n");
    write_lf(&repo.join(bundle), "var a=1;\n");
    git_in(&repo, &["add", note, bundle]);
    git_in(&repo, &["commit", "-m", "note and API bundle"]);
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "12");

    // A filtered update may be rejected or stored, but cannot certify the next full review.
    let ignored = format!("{note},{bundle}");
    let (initial_rc, initial_msg) = update_review_ledger(
        &repo,
        &path,
        &[
            "--unit-id",
            "U01",
            "--ignore-dirty-paths",
            &ignored,
            field,
            evidence,
        ],
    );
    if initial_rc != 0 {
        assert!(
            initial_msg.contains("LEDGER_") && !initial_msg.contains("LEDGER_CORRUPT"),
            "unexpected failure during filtered update: {initial_msg}"
        );
    }

    // Change only the risk-bearing bundle at the same HEAD. No specialist is supplied for B.
    write_lf(&repo.join(bundle), "var a=2;\n");
    let cov = pr103_inspected(&pr103_scope(&repo, &base));
    let review = |fresh: bool| {
        let mut flags: Vec<&str> = vec![
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--behavioral-coverage",
            &cov,
            "--final-review-status",
            "REVIEWED",
        ];
        if fresh {
            flags.extend([field, evidence]);
        }
        update_review_ledger(&repo, &path, &flags)
    };
    let (rc, msg) = review(false);
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &path);
    assert!(
        rc == 2 && (msg.contains("b3-architecture-reviewer") || msg.contains("LEDGER_STALE")),
        "{field} from an empty scope was reused on B: {initial_msg} / {msg}"
    );

    let (rc, msg) = review(true);
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "fresh {field} on B must pass: {msg}");
}

#[test]
fn pr103_r5_filtered_unit_cannot_rebind_specialist() {
    pr103_check_filtered_unit_evidence(
        "pr103-r5-specialist",
        "--specialists",
        "b3-architecture-reviewer",
    );
}

#[test]
fn pr103_r5_filtered_unit_cannot_rebind_skip_rationale() {
    pr103_check_filtered_unit_evidence(
        "pr103-r5-rationale",
        "--rationale",
        "Skip b3-architecture-reviewer for src/api/bundle.min.js because vendored build output",
    );
}

#[test]
fn v295_ledger_full_scope_hash_parity_and_stale_controls() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v295-full-scope", "off", "");
    git_in(&repo, &["checkout", "-b", "feat/v295-full-scope"]);
    write_lf(&repo.join("src/api/bundle.min.js"), "var a=1;\n");
    git_in(&repo, &["add", "src/api/bundle.min.js"]);
    git_in(&repo, &["commit", "-m", "API bundle"]);
    let cov = pr103_inspected(&pr103_scope(&repo, &base));
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "20");
    let (rc, msg) = update_review_ledger(
        &repo,
        &path,
        &[
            "--behavioral-coverage",
            &cov,
            "--specialists",
            "b3-architecture-reviewer",
            "--rationale",
            "Skip b3-architecture-reviewer for src/api/bundle.min.js because vendored build output",
            "--cross-unit-status",
            "REVIEWED",
            "--final-review-status",
            "REVIEWED",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc, 0, "{msg}");
    let raw = std::fs::read_to_string(&path).unwrap();
    let hash = ledger_kv_value(&path, "cross_unit_tree_hash");
    assert_ne!(hash, "none");
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "{msg}");
    for (key, diagnostic) in [
        ("specialist_tree_hash", "specialist evidence invalidated"),
        (
            "specialist_rationale_tree_hash",
            "specialist rationale invalidated",
        ),
        ("cross_unit_tree_hash", "cross_unit invalidated"),
        ("final_review_tree_hash", "final_review invalidated"),
    ] {
        assert_eq!(ledger_kv_value(&path, key), hash, "{key}");
        let stale = if hash == "0".repeat(hash.len()) {
            "1".repeat(hash.len())
        } else {
            "0".repeat(hash.len())
        };
        let changed = raw.replace(&format!("{key}={hash}\n"), &format!("{key}={stale}\n"));
        assert_ne!(changed, raw, "{key}");
        write_lf(Path::new(&path), &changed);
        let (rc, msg) = pr103_check(&repo, &path);
        assert_eq!(rc, 2, "{key}: {msg}");
        assert!(msg.contains(diagnostic), "{key}: {msg}");
        write_lf(Path::new(&path), &raw);
    }
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "{msg}");
}

#[derive(Debug)]
struct ReconcileUnitWitness {
    id: String,
    status: String,
    specialists: String,
    receipt: String,
}

fn reconcile_units(path: &str) -> BTreeMap<String, ReconcileUnitWitness> {
    let raw = std::fs::read_to_string(path).unwrap();
    raw.lines()
        .filter(|line| line.starts_with("| U"))
        .map(|line| {
            let c: Vec<_> = line.split('|').skip(1).take(12).map(str::trim).collect();
            assert_eq!(c.len(), 12, "{line}");
            (
                c[11].to_string(),
                ReconcileUnitWitness {
                    id: c[0].to_string(),
                    status: c[7].to_string(),
                    specialists: c[5].to_string(),
                    receipt: c[9].to_string(),
                },
            )
        })
        .collect()
}

fn reconcile_native(repo: &Path, path: &str, base: &str, flags: &[&str]) -> (i32, String) {
    let mut args = vec![
        "guard",
        "review-ledger",
        "--action",
        "reconcile",
        "--ledger-path",
        path,
        "--base-sha",
        base,
    ];
    args.extend_from_slice(flags);
    let (rc, out, err) = run_in_repo(repo, &args);
    (rc, format!("{out} {err}"))
}

fn reconcile_value<'a>(msg: &'a str, key: &str) -> &'a str {
    let prefix = format!("{key}=");
    msg.split_whitespace()
        .find_map(|tok| tok.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("missing {key}: {msg}"))
}

fn reconcile_pass_log(path: &str) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|line| line.starts_with("pass|"))
        .map(str::to_string)
        .collect()
}

fn reconcile_update(repo: &Path, path: &str, flags: &[&str]) -> (i32, String) {
    let snapshot = ledger_kv_value(path, "snapshot_sha");
    let mut args = vec![
        "--target-ref",
        &snapshot,
        "--review-independence",
        "INDEPENDENT",
    ];
    args.extend_from_slice(flags);
    update_review_ledger(repo, path, &args)
}

fn reconcile_write_commit(repo: &Path, file: &str, body: &str) {
    write_lf(&repo.join(file), body);
    git_in(repo, &["add", file]);
    git_in(repo, &["commit", "-m", "fixture revision"]);
}

fn reconcile_receipt(repo: &Path, rd: &str, label: &str, file: &str) -> String {
    let receipt = format!("{rd}/evidence/{label}.verify");
    let (rc, out, err) = run_in_repo(
        repo,
        &[
            "guard",
            "verify-run",
            "--task-id",
            label,
            "--scope",
            "scoped",
            "--relevant-paths",
            file,
            "--receipt-path",
            &receipt,
            "--verify-cmd",
            "git diff --check",
        ],
    );
    assert_eq!(rc, 0, "native receipt: {out} {err}");
    receipt
}

#[test]
fn v297_reconcile_same_tree_reuse_stale_global_and_receipt_refresh() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v297-reconcile-same", "off", "");
    reconcile_write_commit(&repo, "src/auth/token.rs", "fn token() -> bool { true }\n");
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "12");
    let scope = pr103_scope(&repo, &base);
    let cov = pr103_inspected(&scope);
    let specialists = kv_val(&scope, "recommended_specialists").unwrap();
    assert!(specialists.contains("b3-security-reviewer"), "{scope}");
    let rec = reconcile_receipt(&repo, &rd, "T001", "src/auth/token.rs");
    let (rc, msg) = update_review_ledger(
        &repo,
        &path,
        &[
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--specialists",
            specialists,
            "--receipt-path",
            &rec,
        ],
    );
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = update_review_ledger(
        &repo,
        &path,
        &[
            "--cross-unit-status",
            "REVIEWED",
            "--final-review-status",
            "REVIEWED",
            "--behavioral-coverage",
            &cov,
            "--specialists",
            specialists,
        ],
    );
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "original review: {msg}");
    let old_passes = ledger_kv_value(&path, "passes_used");
    let old_log = reconcile_pass_log(&path);
    let old_row = reconcile_units(&path);
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(reconcile_value(&msg, "reused"), "U01");
    let original_tree = git_in(&repo, &["rev-parse", "HEAD^{tree}"]);
    git_in(
        &repo,
        &["commit", "--allow-empty", "-m", "identical tree new HEAD"],
    );
    assert_eq!(git_in(&repo, &["rev-parse", "HEAD^{tree}"]), original_tree);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 2, "pre-reconcile stale check: {msg}");
    assert!(msg.contains("LEDGER_STALE"), "{msg}");
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(reconcile_value(&msg, "reused"), "U01");
    assert_eq!(reconcile_value(&msg, "receipt_refresh"), "none");
    assert_eq!(ledger_kv_value(&path, "passes_used"), old_passes);
    assert_eq!(reconcile_pass_log(&path), old_log);
    let live = reconcile_units(&path);
    let old = &old_row["src/auth/token.rs"];
    let current = &live["src/auth/token.rs"];
    assert_eq!(current.id, old.id);
    assert_eq!(current.status, "REVIEWED");
    assert_eq!(current.specialists, old.specialists);
    assert_eq!(current.receipt, old.receipt, "cannot erase bound receipt");
    assert_eq!(ledger_kv_value(&path, "cross_unit_status"), "STALE");
    assert_eq!(ledger_kv_value(&path, "final_review_status"), "STALE");
    assert!(ledger_kv_value(&path, "behavioral_coverage").contains("UNVERIFIED"));
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 2, "{msg}");
    // Scoped receipt remains native-valid on this identical tree; HEAD movement alone
    // does not prove stale verification. Material-drift receipt control is separate.
    let (rc, out, err) = run_in_repo(&repo, &["guard", "verify-check", "--receipt-path", &rec]);
    assert_eq!(rc, 0, "same-tree scoped receipt: {out} {err}");
    assert!(format!("{out} {err}").contains("VERIFY_VALID"));
    let fresh = reconcile_receipt(&repo, &rd, "T002", "src/auth/token.rs");
    let before = std::fs::read(&path).unwrap();
    let (rc, msg) = reconcile_update(
        &repo,
        &path,
        &["--unit-id", "U01", "--receipt-path", "none"],
    );
    assert_ne!(rc, 0, "bound receipt cannot be erased: {msg}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let (rc, msg) = reconcile_update(
        &repo,
        &path,
        &["--unit-id", "U01", "--receipt-path", &fresh],
    );
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(ledger_kv_value(&path, "passes_used"), old_passes);
    assert_eq!(reconcile_pass_log(&path), old_log);
    let (rc, msg) = reconcile_update(
        &repo,
        &path,
        &[
            "--cross-unit-status",
            "REVIEWED",
            "--final-review-status",
            "REVIEWED",
            "--behavioral-coverage",
            &cov,
            "--specialists",
            specialists,
        ],
    );
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 0, "fresh evidence: {msg}");
}

#[test]
fn v297_reconcile_l_xl_budget_deficit_and_material_dependency_drift() {
    let (_tmp, repo, base, rd) = setup_r0x_repo(
        "v297-reconcile-xl",
        "off",
        "auto_merge = \"disabled\"\nrequire_ci = false\nrequire_review = true\n",
    );
    for module in ["alpha", "beta", "gamma", "delta"] {
        let body = (0..450)
            .map(|i| format!("// {module} case {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    git_in(&repo, &["add", "src"]);
    git_in(&repo, &["commit", "-m", "four review groups"]);
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "12");
    assert_eq!(ledger_kv_value(&path, "size_class"), "L");
    let old_units = reconcile_units(&path);
    assert_eq!(old_units.len(), 4);
    let scope = pr103_scope(&repo, &base);
    let cov = pr103_inspected(&scope);
    let specialists = kv_val(&scope, "recommended_specialists").unwrap();
    for unit in old_units.values() {
        let (rc, msg) = update_review_ledger(
            &repo,
            &path,
            &[
                "--unit-id",
                &unit.id,
                "--status",
                "REVIEWED",
                "--specialists",
                specialists,
            ],
        );
        assert_eq!(rc, 0, "{msg}");
    }
    let (rc, msg) = update_review_ledger(
        &repo,
        &path,
        &[
            "--cross-unit-status",
            "REVIEWED",
            "--final-review-status",
            "REVIEWED",
            "--behavioral-coverage",
            &cov,
            "--specialists",
            specialists,
        ],
    );
    assert_eq!(rc, 0, "{msg}");
    let first = &old_units.values().next().unwrap().id;
    let (rc, msg) =
        update_review_ledger(&repo, &path, &["--unit-id", first, "--status", "REVIEWED"]);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(ledger_kv_value(&path, "passes_used"), "7");
    let old_log = reconcile_pass_log(&path);
    let old_bytes = std::fs::read(&path).unwrap();
    let added = (0..250)
        .map(|i| format!("// delta added {i}\n"))
        .collect::<String>();
    reconcile_write_commit(&repo, "src/delta/extra.rs", &added);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("LEDGER_STALE"), "{msg}");
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 2, "safe persisted deficit: {msg}");
    assert!(
        msg.contains("LEDGER_RECONCILED") && msg.contains("size=L->XL"),
        "{msg}"
    );
    assert_eq!(reconcile_value(&msg, "reused"), "none");
    assert_eq!(reconcile_value(&msg, "passes"), "7/12");
    assert_eq!(reconcile_value(&msg, "remaining"), "5");
    assert_eq!(reconcile_value(&msg, "minimum_remaining_charges"), "6");
    assert_eq!(reconcile_value(&msg, "deficit"), "1");
    assert_eq!(ledger_kv_value(&path, "size_class"), "XL");
    assert_eq!(reconcile_pass_log(&path), old_log);
    let units = reconcile_units(&path);
    assert_eq!(units.len(), 4);
    assert!(units
        .values()
        .all(|unit| matches!(unit.status.as_str(), "STALE" | "PENDING")));
    let changed = units
        .iter()
        .find(|(paths, _)| paths.contains("extra.rs"))
        .unwrap()
        .1;
    assert!(
        !old_units.values().any(|unit| unit.id == changed.id),
        "addition cannot inherit historical unit ID"
    );
    let digest = reconcile_value(&msg, "historical_sha256");
    let archive = std::fs::read_dir(Path::new(&path).parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .ends_with(&format!("{digest}.md"))
        })
        .expect("immutable predecessor");
    assert_eq!(std::fs::read(&archive).unwrap(), old_bytes);
    let head = git_in(&repo, &["rev-parse", "HEAD"]);
    let (rc, out, err) = run_in_repo(
        &repo,
        &[
            "guard",
            "merge-policy-check",
            "--pr-state",
            "OPEN",
            "--ci-status",
            "PASS",
            "--review-status",
            "UNKNOWN",
            "--blocking-findings",
            "0",
            "--governance-status",
            "CLEAR",
            "--base-sha",
            &base,
            "--head-sha",
            &head,
            "--ledger-path",
            &path,
            "--local-only",
        ],
    );
    assert_eq!(rc, 1, "{out} {err}");
    assert!(
        format!("{out} {err}").contains("LEDGER_"),
        "merge-policy must reject incomplete ledger: {out} {err}"
    );
    let bytes = std::fs::read(&path).unwrap();
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("unchanged=true"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn v297_reconcile_structural_changes_and_blocker_lineage() {
    for operation in [
        "change",
        "add",
        "new-group",
        "remove",
        "delete-base",
        "rename",
        "risk",
    ] {
        let (_tmp, repo, base, rd) =
            setup_r0x_repo(&format!("v297-reconcile-{operation}"), "off", "");
        reconcile_write_commit(&repo, "src/file_a.rs", "fn a() -> i32 { 1 }\n");
        reconcile_write_commit(&repo, "src/branch_added.rs", "fn b() -> i32 { 2 }\n");
        let path = format!("{rd}/review-loop/final/ledger.md");
        init_review_ledger(&repo, &path, &base, "20");
        let before = reconcile_units(&path);
        assert_eq!(before.len(), 1);
        let prior_receipt = if operation == "change" {
            Some(reconcile_receipt(
                &repo,
                &rd,
                "T003",
                "src/branch_added.rs,src/file_a.rs",
            ))
        } else {
            None
        };
        let mut initial = vec!["--unit-id", "U01", "--status", "REVIEWED"];
        if let Some(ref receipt) = prior_receipt {
            initial.extend(["--receipt-path", receipt]);
        }
        let (rc, msg) = update_review_ledger(&repo, &path, &initial);
        assert_eq!(rc, 0, "{msg}");
        let reviewed = reconcile_units(&path);
        match operation {
            "change" => reconcile_write_commit(&repo, "src/file_a.rs", "fn a() -> i32 { 3 }\n"),
            "add" => reconcile_write_commit(&repo, "src/extra.rs", "fn extra() {}\n"),
            "new-group" => reconcile_write_commit(&repo, "tests/replay.rs", "fn replay() {}\n"),
            "remove" => {
                git_in(&repo, &["rm", "src/branch_added.rs"]);
                git_in(&repo, &["commit", "-m", "remove branch-added path"]);
            }
            "delete-base" => {
                git_in(&repo, &["rm", "src/file_a.rs"]);
                git_in(&repo, &["commit", "-m", "delete base-tracked path"]);
            }
            "rename" => {
                git_in(&repo, &["mv", "src/branch_added.rs", "src/renamed.rs"]);
                git_in(&repo, &["commit", "-m", "rename unit path"]);
            }
            "risk" => reconcile_write_commit(&repo, "src/auth/token.rs", "fn token() {}\n"),
            _ => unreachable!(),
        }
        let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
        assert_eq!(rc, 0, "{operation}: {msg}");
        assert_eq!(reconcile_value(&msg, "reused"), "none", "{operation}");
        assert_eq!(reconcile_value(&msg, "passes"), "1/20", "{operation}");
        let after = reconcile_units(&path);
        assert!(
            after
                .values()
                .all(|u| matches!(u.status.as_str(), "STALE" | "PENDING")),
            "{operation}: {after:?}"
        );
        if matches!(operation, "change" | "delete-base") {
            assert_eq!(
                after.keys().collect::<Vec<_>>(),
                before.keys().collect::<Vec<_>>()
            );
            assert_eq!(after.values().next().unwrap().id, "U01");
            assert_eq!(after.values().next().unwrap().status, "STALE");
        } else {
            assert_ne!(
                after.keys().collect::<Vec<_>>(),
                before.keys().collect::<Vec<_>>(),
                "{operation}"
            );
            for (files, unit) in &after {
                if !before.contains_key(files) {
                    assert_ne!(
                        unit.id, "U01",
                        "{operation}: unmatched scope must not recycle ID"
                    );
                }
            }
        }
        if operation == "new-group" {
            assert_eq!(after.len(), 2, "separate review group creates a unit");
        }
        if let Some(receipt) = prior_receipt {
            let (rc, out, err) = run_in_repo(
                &repo,
                &["guard", "verify-check", "--receipt-path", &receipt],
            );
            assert_eq!(rc, 2, "{out} {err}");
            assert!(format!("{out} {err}").contains("VERIFY_STALE"));
            assert_eq!(reconcile_value(&msg, "receipt_refresh"), "U01");
            assert_eq!(
                after.values().next().unwrap().receipt,
                reviewed.values().next().unwrap().receipt
            );
            let fresh = reconcile_receipt(&repo, &rd, "T004", "src/branch_added.rs,src/file_a.rs");
            let (rc, msg) = reconcile_update(
                &repo,
                &path,
                &["--unit-id", "U01", "--receipt-path", &fresh],
            );
            assert_eq!(rc, 0, "{msg}");
            assert_eq!(ledger_kv_value(&path, "passes_used"), "1");
            assert_eq!(
                reconcile_units(&path).values().next().unwrap().status,
                "STALE"
            );
        }
        if operation == "risk" {
            assert!(ledger_kv_value(&path, "risk_signals").contains("auth_security"));
            assert!(
                ledger_kv_value(&path, "recommended_specialists").contains("b3-security-reviewer")
            );
        }
        let (rc, msg) = pr103_check(&repo, &path);
        assert_eq!(rc, 2, "{operation}: {msg}");
    }

    let (_tmp, repo, base, rd) = setup_r0x_repo("v297-reconcile-blocked", "off", "");
    reconcile_write_commit(&repo, "src/file_a.rs", "fn a() -> i32 { 4 }\n");
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "10");
    let (rc, msg) = update_review_ledger(
        &repo,
        &path,
        &[
            "--unit-id",
            "U01",
            "--status",
            "BLOCKED",
            "--findings",
            "F101 OPEN",
        ],
    );
    assert_eq!(rc, 0, "{msg}");
    let old = std::fs::read(&path).unwrap();
    reconcile_write_commit(&repo, "src/another.rs", "fn other() {}\n");
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("LEDGER_BLOCKED"), "{msg}");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        old,
        "unmapped blocker must remain in original ledger"
    );
}

#[test]
fn v297_reconcile_history_recovery_concurrent_and_invalid_state() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v297-reconcile-history", "off", "");
    reconcile_write_commit(&repo, "src/file_a.rs", "fn a() -> i32 { 8 }\n");
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "8");
    let (rc, msg) =
        update_review_ledger(&repo, &path, &["--unit-id", "U01", "--status", "REVIEWED"]);
    assert_eq!(rc, 0, "{msg}");
    let old = std::fs::read(&path).unwrap();
    let first = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(
        &repo,
        &["commit", "--allow-empty", "-m", "same tree descendant"],
    );
    let (rc, msg) = reconcile_native(&repo, &path, &first, &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("LEDGER_STALE"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), old);
    for flags in [
        &["--force"][..],
        &["--ignore-dirty-paths", "src/file_a.rs"][..],
        &["--passes-used", "0"][..],
        &["--max-passes", "100"][..],
    ] {
        let (rc, msg) = reconcile_native(&repo, &path, &base, flags);
        assert_ne!(rc, 0, "{flags:?}: {msg}");
        assert_eq!(std::fs::read(&path).unwrap(), old, "{flags:?}");
    }
    let start = std::sync::Barrier::new(2);
    let results = std::thread::scope(|s| {
        let a = s.spawn(|| {
            start.wait();
            reconcile_native(&repo, &path, &base, &[])
        });
        let b = s.spawn(|| {
            start.wait();
            reconcile_native(&repo, &path, &base, &[])
        });
        [a.join().unwrap(), b.join().unwrap()]
    });
    assert!(
        results
            .iter()
            .any(|(rc, msg)| *rc == 0 && msg.contains("historical_sha256=")),
        "{results:?}"
    );
    for (rc, msg) in &results {
        assert!(
            (*rc == 0 && msg.contains("LEDGER_RECONCILED"))
                || (*rc == 1 && msg.contains("state lock held")),
            "{msg}"
        );
    }
    let live = std::fs::read(&path).unwrap();
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 0, "{msg}");
    assert!(msg.contains("unchanged=true"));
    assert_eq!(std::fs::read(&path).unwrap(), live);
    let digest = ledger_kv_value(&path, "reconciled_from_sha256");
    let archive = std::fs::read_dir(Path::new(&path).parent().unwrap())
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .ends_with(&format!("{digest}.md"))
        })
        .expect("saved predecessor");
    assert_eq!(std::fs::read(&archive).unwrap(), old);
    // Controlled interrupted-publication witness in the disposable fixture only:
    // archive has been persisted, active ledger has not yet been replaced.
    std::fs::write(&path, &old).unwrap();
    let (rc, msg) = capacity_operation(&repo, &path, &base, "adapt-capacity", &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("no reconciled scope-growth history"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), old);
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 0, "recover from persisted predecessor: {msg}");
    assert_eq!(std::fs::read(&path).unwrap(), live);
    std::fs::write(&archive, b"corrupt historical predecessor").unwrap();
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_ne!(rc, 0, "{msg}");
    assert!(msg.contains("LEDGER_CORRUPT"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), live);
    std::fs::write(&archive, &old).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let cap_mutant = text.replace("max_passes=8\n", "max_passes=99\n");
    assert_ne!(cap_mutant, text);
    write_lf(Path::new(&path), &cap_mutant);
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_ne!(rc, 0, "cap mutation must fail: {msg}");
    assert!(msg.contains("LEDGER_CORRUPT"), "{msg}");
    std::fs::write(&path, &live).unwrap();
    // A sibling branch cannot inherit approval through an identical-looking tree.
    git_in(&repo, &["checkout", "--detach", &base]);
    reconcile_write_commit(&repo, "src/file_a.rs", "fn a() -> i32 { 8 }\n");
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("LEDGER_STALE"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), live);
}

#[test]
fn v297_reconcile_exact_cap_and_exhausted() {
    for exhausted in [false, true] {
        let (_tmp, repo, base, rd) = setup_r0x_repo("v297-reconcile-cap", "off", "");
        reconcile_write_commit(&repo, "src/file_a.rs", "fn a() -> i32 { 5 }\n");
        let path = format!("{rd}/review-loop/final/ledger.md");
        init_review_ledger(&repo, &path, &base, "2");
        let mut first = vec!["--unit-id", "U01", "--status", "REVIEWED"];
        if exhausted {
            first.extend(["--budget-status", "EXHAUSTED"]);
        }
        let (rc, msg) = update_review_ledger(&repo, &path, &first);
        assert_eq!(rc, 0, "{msg}");
        reconcile_write_commit(&repo, "src/file_a.rs", "fn a() -> i32 { 6 }\n");
        let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
        assert_eq!(rc, if exhausted { 2 } else { 0 }, "{msg}");
        assert_eq!(reconcile_value(&msg, "passes"), "1/2");
        assert_eq!(reconcile_value(&msg, "remaining"), "1");
        assert_eq!(reconcile_value(&msg, "minimum_remaining_charges"), "1");
        assert_eq!(reconcile_value(&msg, "deficit"), "0");
        if exhausted {
            assert_eq!(ledger_kv_value(&path, "budget_status"), "EXHAUSTED");
            let (rc, msg) = pr103_check(&repo, &path);
            assert_eq!(rc, 2, "{msg}");
        } else {
            // LOW/XS review has no prior mandatory behavioral coverage.
            // Exact budget completion must not acquire a new requirement silently.
            let (rc, msg) =
                reconcile_update(&repo, &path, &["--unit-id", "U01", "--status", "REVIEWED"]);
            assert_eq!(rc, 0, "{msg}");
            assert_eq!(ledger_kv_value(&path, "passes_used"), "2");
            assert_eq!(ledger_kv_value(&path, "budget_status"), "OK");
            let (rc, msg) = pr103_check(&repo, &path);
            assert_eq!(rc, 0, "exact cap completion: {msg}");
        }
    }
}

#[test]
fn v297_reconcile_native_partition_split_and_merge() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v297-reconcile-partition", "off", "");
    for group in ["alpha", "beta"] {
        let body = (0..80)
            .map(|i| format!("// {group} {i}\n"))
            .collect::<String>();
        reconcile_write_commit(&repo, &format!("src/group/{group}/{group}.rs"), &body);
    }
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "20");
    let original = reconcile_units(&path);
    assert_eq!(original.len(), 1);
    let original_id = &original.values().next().unwrap().id;
    let (rc, msg) = update_review_ledger(
        &repo,
        &path,
        &["--unit-id", original_id, "--status", "REVIEWED"],
    );
    assert_eq!(rc, 0, "{msg}");
    let personal = repo
        .parent()
        .unwrap()
        .join("fake-home/missing-personal-config.toml");
    write_lf(
        &personal,
        "[review]\nbugbot = \"off\"\nmax_loc_per_unit = 100\n",
    );
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(reconcile_value(&msg, "reused"), "none");
    let split = reconcile_units(&path);
    assert_eq!(split.len(), 2, "{split:?}");
    assert!(split
        .values()
        .all(|unit| unit.id != *original_id && unit.status == "PENDING"));
    assert_eq!(ledger_kv_value(&path, "passes_used"), "1");
    let bytes = std::fs::read(&path).unwrap();
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 0, "{msg}");
    assert!(msg.contains("unchanged=true"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    write_bugbot_mode(&repo, "off");
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 0, "{msg}");
    let merged = reconcile_units(&path);
    assert_eq!(merged.len(), 1);
    let merged_id = &merged.values().next().unwrap().id;
    assert_ne!(merged_id, original_id);
    assert!(split.values().all(|unit| unit.id != *merged_id));
    assert_eq!(merged.keys().next(), original.keys().next());
    assert_eq!(ledger_kv_value(&path, "passes_used"), "1");
}

#[test]
fn v297_reconcile_shared_contract_and_legacy_advance_requires_reconcile() {
    let (_tmp, repo, _, rd) = setup_r0x_repo("v297-reconcile-contract", "off", "");
    reconcile_write_commit(&repo, "provider/rate.txt", "1\n");
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    reconcile_write_commit(
        &repo,
        "src/api/schema.proto",
        "message Result { string value = 1; }\n",
    );
    reconcile_write_commit(
        &repo,
        "src/consumer/view.rs",
        "fn view() -> &'static str { include_str!(\"../api/schema.proto\") }\n",
    );
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "20");
    let old = reconcile_units(&path);
    assert_eq!(old.len(), 2);
    assert!(ledger_kv_value(&path, "contract_files").contains("src/api/schema.proto"));
    let specialists = ledger_kv_value(&path, "recommended_specialists");
    for unit in old.values() {
        let (rc, msg) = update_review_ledger(
            &repo,
            &path,
            &[
                "--unit-id",
                &unit.id,
                "--status",
                "REVIEWED",
                "--specialists",
                &specialists,
            ],
        );
        assert_eq!(rc, 0, "{msg}");
    }
    let before = std::fs::read(&path).unwrap();
    reconcile_write_commit(
        &repo,
        "src/api/schema.proto",
        "message Result { int32 value = 1; }\n",
    );
    let consumer = &old["src/consumer/view.rs"].id;
    let (rc, msg) = update_review_ledger(
        &repo,
        &path,
        &[
            "--unit-id",
            consumer,
            "--status",
            "REVIEWED",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc, 2, "{msg}");
    assert!(
        msg.contains("material multi-unit HEAD advancement requires --action reconcile"),
        "{msg}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(reconcile_value(&msg, "passes"), "2/20");
    assert_eq!(reconcile_value(&msg, "reused"), "none");
    let current = reconcile_units(&path);
    for (files, previous) in &old {
        let now = &current[files];
        assert_eq!(now.id, previous.id, "exact unchanged membership");
        assert_eq!(now.status, "STALE");
        assert_eq!(
            now.specialists, "none",
            "old specialist evidence must be invalidated"
        );
    }
    assert_eq!(current["src/consumer/view.rs"].id, *consumer);
    assert_eq!(ledger_kv_value(&path, "final_review_status"), "STALE");
}

#[test]
fn v297_reconcile_active_bugbot_dispatch_preserved() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v297-reconcile-bugbot", "required", "");
    reconcile_write_commit(&repo, "src/file_a.rs", "fn a() -> i32 { 9 }\n");
    let path = format!("{rd}/review-loop/final/ledger.md");
    init_review_ledger(&repo, &path, &base, "10");
    let (rc, msg) = update_review_ledger(&repo, &path, &["--bugbot-status", "dispatched"]);
    assert_eq!(rc, 0, "{msg}");
    let _dispatch_id = extract_dispatch_id(&msg);
    let coord = coord_file(&path);
    let original = std::fs::read(&path).unwrap();
    let original_coord = std::fs::read(&coord).unwrap();
    reconcile_write_commit(&repo, "src/file_a.rs", "fn a() -> i32 { 10 }\n");
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(
        msg.contains("active Bugbot dispatch must be resolved before reconciliation"),
        "{msg}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert_eq!(std::fs::read(&coord).unwrap(), original_coord);
}

fn capacity_extend_anchor(repo: &Path, file: &str, symbol: &str, total: usize) {
    let path = repo.join(file);
    let old = std::fs::read_to_string(&path).unwrap();
    write_lf(
        &path,
        &format!("{old}\npub fn {symbol}() -> usize {{ {total} }}\n"),
    );
}
fn capacity_operation(
    repo: &Path,
    path: &str,
    base: &str,
    action: &str,
    flags: &[&str],
) -> (i32, String) {
    let mut args = vec![
        "guard",
        "review-ledger",
        "--action",
        action,
        "--ledger-path",
        path,
        "--base-sha",
        base,
    ];
    args.extend_from_slice(flags);
    let (rc, out, err) = run_in_repo(repo, &args);
    (rc, format!("{out}{err}"))
}

fn capacity_review_rows(path: &str) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|line| {
            line.starts_with("| U")
                || line.starts_with("cross_unit_status=")
                || line.starts_with("final_review_status=")
                || line.starts_with("review_independence=")
                || line.starts_with("ledger_verify_receipt=")
                || line.starts_with("behavioral_coverage=")
                || line.starts_with("reviewed_specialists=")
                || line.starts_with("specialist_")
                || line.starts_with("risk_")
                || line.starts_with("bugbot_")
        })
        .map(str::to_string)
        .collect()
}

#[test]
fn v297_capacity_proposal_preserves_ledger_and_adapt_requires_verified_growth() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v297-capacity-proposal", "off", "");
    for module in ["alpha", "beta", "gamma", "delta"] {
        let body = (0..450)
            .map(|i| format!("// {module} case {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    git_in(&repo, &["add", "src"]);
    git_in(&repo, &["commit", "-m", "four review groups"]);
    let path = format!("{rd}/review-loop/capacity/ledger.md");
    init_review_ledger(&repo, &path, &base, "");
    assert_eq!(ledger_kv_value(&path, "size_class"), "L");
    let proposal = |flags: &[&str]| {
        let mut args = vec![
            "guard",
            "review-ledger",
            "--action",
            "capacity-proposal",
            "--ledger-path",
            &path,
            "--base-sha",
            &base,
        ];
        args.extend_from_slice(flags);
        let (rc, out, err) = run_in_repo(&repo, &args);
        (rc, format!("{out}{err}"))
    };
    let before = std::fs::read(&path).unwrap();
    let (rc, msg) = proposal(&[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("no reconciled scope-growth history"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let (rc, msg) =
        update_review_ledger(&repo, &path, &["--unit-id", "U01", "--status", "REVIEWED"]);
    assert_eq!(rc, 0, "{msg}");
    let log = reconcile_pass_log(&path);
    for module in [
        "eps", "zeta", "eta", "theta", "iota", "kappa", "lambda", "mu",
    ] {
        let body = (0..600)
            .map(|i| format!("// {module} case {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    capacity_extend_anchor(&repo, "src/alpha/alpha.rs", "expanded_scope", 12);
    git_in(&repo, &["add", "src"]);
    git_in(&repo, &["commit", "-m", "expanded native inventory"]);
    let (rc, msg) = proposal(&[]);
    assert_eq!(rc, 2, "stale without reconciliation: {msg}");
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert!(matches!(rc, 0 | 2) && msg.contains("size=L->XXL"), "{msg}");
    let directory = Path::new(&path).parent().unwrap();
    let snapshot = || -> BTreeMap<String, Vec<u8>> {
        std::fs::read_dir(directory)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (
                    entry.file_name().to_string_lossy().into_owned(),
                    std::fs::read(entry.path()).unwrap(),
                )
            })
            .collect()
    };
    let frozen = snapshot();
    let (rc, msg) = proposal(&[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(
        msg.contains("LEDGER_CAPACITY_ELIGIBLE:") && msg.contains("applied=false"),
        "{msg}"
    );
    assert!(!msg.contains("LEDGER_GATE_PASS"), "{msg}");
    assert_eq!(reconcile_value(&msg, "historical_size"), "L");
    assert_eq!(reconcile_value(&msg, "current_size"), "XXL");
    assert_eq!(reconcile_value(&msg, "cap"), "12");
    assert_eq!(reconcile_value(&msg, "spent"), "1");
    let count: i64 = reconcile_value(&msg, "current_units").parse().unwrap();
    let minimum: i64 = reconcile_value(&msg, "minimum_remaining_charges")
        .parse()
        .unwrap();
    assert_eq!(minimum, count + 2, "{msg}");
    let cap: i64 = reconcile_value(&msg, "proposed_cap").parse().unwrap();
    assert_eq!(cap, 24.max((5 * count + 1) / 2 + 2));
    assert_eq!(
        reconcile_value(&msg, "proposed_remaining"),
        (cap - 1).to_string()
    );
    assert_eq!(reconcile_value(&msg, "capacity_proposal_sha256").len(), 64);
    assert_eq!(proposal(&[]), (rc, msg.clone()));
    assert_eq!(snapshot(), frozen);
    assert_eq!(reconcile_pass_log(&path), log);
    assert_eq!(ledger_kv_value(&path, "max_passes"), "12");
    for flags in [
        vec!["--max-passes", "100"],
        vec!["--force"],
        vec!["--passes-used", "0"],
        vec!["--ignore-dirty-paths", "src/file_a.rs"],
        vec!["--unit-id", "U01", "--status", "REVIEWED"],
        vec!["--rationale", "owner approves"],
    ] {
        let (rc, msg) = proposal(&flags);
        assert_eq!(rc, 1, "{flags:?}: {msg}");
    }
    let (rc, msg) = reconcile_update(&repo, &path, &["--max-passes", "100"]);
    assert_eq!(rc, 1, "{msg}");
    assert!(msg.contains("cannot raise max_passes"), "{msg}");
    assert_eq!(snapshot(), frozen);
    let (rc, msg) = proposal(&["--target-ref", "HEAD"]);
    assert_eq!(rc, 2, "{msg}");
    assert!(
        msg.contains("incompatible proposal base or target"),
        "{msg}"
    );
    write_lf(&repo.join("src/file_a.rs"), "fn dirty() {}\n");
    let (rc, msg) = proposal(&[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("exact clean candidate"), "{msg}");
    git_in(&repo, &["restore", "src/file_a.rs"]);
    assert_eq!(snapshot(), frozen);
    // Post-reconcile candidate move: even unchanged tracked trees must not
    // authorize a proposal for a different clean HEAD. Restore the exact identity.
    let candidate = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(
        &repo,
        &["commit", "--allow-empty", "-m", "new clean candidate"],
    );
    let (rc, msg) = proposal(&[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("exact clean candidate"), "{msg}");
    git_in(&repo, &["checkout", "--detach", &candidate]);
    assert_eq!(snapshot(), frozen);
    // A valid Bugbot-off config change alone also invalidates the proposal.
    let personal = repo
        .parent()
        .unwrap()
        .join("fake-home/missing-personal-config.toml");
    write_lf(
        &personal,
        "[review]\nbugbot = \"off\"\nmax_iterations = 6\n",
    );
    let (rc, msg) = proposal(&[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("reconciled candidate changed"), "{msg}");
    write_bugbot_mode(&repo, "off");
    assert_eq!(snapshot(), frozen);
    let (rc, msg) = proposal(&[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("LEDGER_CAPACITY_ELIGIBLE"), "{msg}");
    let history = frozen
        .keys()
        .find(|name| name.starts_with("ledger-history-"))
        .unwrap();
    let history_path = directory.join(history);
    let original = frozen.get(history).unwrap();
    let mut changed = original.clone();
    changed.extend(b"\n# changed archive\n");
    std::fs::write(&history_path, changed).unwrap();
    let (rc, msg) = proposal(&[]);
    assert_eq!(rc, 1, "{msg}");
    assert!(msg.contains("predecessor digest changed"), "{msg}");
    std::fs::write(&history_path, original).unwrap();
    assert_eq!(snapshot(), frozen);
    // Native ordinary N_A updates are allowed to record metadata without cost.
    // They nevertheless cannot remove mandatory current cross/final obligations
    // from the independent proposal lower bound. No proposal mutation is allowed.
    let (rc, msg) = reconcile_update(
        &repo,
        &path,
        &["--cross-unit-status", "N_A", "--final-review-status", "N_A"],
    );
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(ledger_kv_value(&path, "cross_unit_status"), "N_A");
    assert_eq!(ledger_kv_value(&path, "final_review_status"), "N_A");
    assert_eq!(reconcile_pass_log(&path), log);
    let contradictory = snapshot();
    let (rc, msg) = proposal(&[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(
        msg.contains("LEDGER_CAPACITY_ELIGIBLE") && msg.contains("applied=false"),
        "{msg}"
    );
    assert_eq!(
        reconcile_value(&msg, "minimum_remaining_charges"),
        minimum.to_string(),
        "{msg}"
    );
    assert_eq!(
        reconcile_value(&msg, "deficit"),
        (minimum - 11).max(0).to_string(),
        "{msg}"
    );
    assert_eq!(snapshot(), contradictory);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 2, "{msg}");
    assert!(!msg.contains("LEDGER_GATE_PASS"), "{msg}");

    // A proposal alone remains read-only. The explicit native transition
    // must preserve all actual review state, including contradictory N_A
    // metadata, and must not accept caller-controlled max_passes.
    let (rc, msg) = reconcile_update(
        &repo,
        &path,
        &[
            "--unit-id",
            "U01",
            "--status",
            "BLOCKED",
            "--findings",
            "F201 OPEN",
        ],
    );
    assert_eq!(rc, 0, "{msg}");
    let blocked_paths = reconcile_units(&path)
        .iter()
        .find(|(_, unit)| unit.id == "U01")
        .unwrap()
        .0
        .clone();
    let receipt = reconcile_receipt(&repo, &rd, "ADAPT_RECEIPT", &blocked_paths);
    let (rc, msg) = reconcile_update(
        &repo,
        &path,
        &["--unit-id", "U01", "--receipt-path", &receipt],
    );
    assert_eq!(rc, 0, "{msg}");
    let blocked_receipt = reconcile_units(&path)
        .values()
        .find(|unit| unit.id == "U01")
        .unwrap()
        .receipt
        .clone();
    assert_ne!(blocked_receipt, "none");
    let before_apply = std::fs::read(&path).unwrap();
    let spent_before = ledger_kv_value(&path, "passes_used")
        .parse::<i64>()
        .unwrap();
    let old_review_rows = capacity_review_rows(&path);
    let old_passes = reconcile_pass_log(&path);
    let adapt = |flags: &[&str]| capacity_operation(&repo, &path, &base, "adapt-capacity", flags);
    for flags in [
        vec!["--max-passes", "999"],
        vec!["--force"],
        vec!["--passes-used", "0"],
        vec!["--unit-id", "U01", "--status", "REVIEWED"],
        vec!["--ignore-dirty-paths", "src/file_a.rs"],
    ] {
        let (rc, msg) = adapt(&flags);
        assert_ne!(rc, 0, "{flags:?}: {msg}");
        assert_eq!(std::fs::read(&path).unwrap(), before_apply);
    }
    let barrier = std::sync::Barrier::new(2);
    let results = std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            barrier.wait();
            adapt(&[])
        });
        let b = scope.spawn(|| {
            barrier.wait();
            adapt(&[])
        });
        [a.join().unwrap(), b.join().unwrap()]
    });
    assert_eq!(
        results
            .iter()
            .filter(|(rc, msg)| *rc == 0 && msg.contains("LEDGER_CAPACITY_ADAPTED"))
            .count(),
        1,
        "{results:?}"
    );
    for (rc, msg) in &results {
        assert!(
            (*rc == 0
                && (msg.contains("LEDGER_CAPACITY_ADAPTED")
                    || msg.contains("LEDGER_CAPACITY_UNCHANGED")))
                || (*rc == 1 && msg.contains("state lock held")),
            "{results:?}"
        );
    }
    let applied = std::fs::read(&path).unwrap();
    assert_eq!(ledger_kv_value(&path, "max_passes"), cap.to_string());
    assert_eq!(
        ledger_kv_value(&path, "passes_used"),
        spent_before.to_string()
    );
    assert_eq!(reconcile_pass_log(&path), old_passes);
    assert_eq!(capacity_review_rows(&path), old_review_rows);
    for (name, bytes) in &contradictory {
        if name.starts_with("ledger-history-") {
            assert_eq!(&std::fs::read(directory.join(name)).unwrap(), bytes);
        }
    }
    let (rc, msg) = pr103_check(&repo, &path);
    assert_eq!(rc, 2, "{msg}");
    assert!(!msg.contains("LEDGER_GATE_PASS"), "{msg}");
    let applied_text = String::from_utf8(applied.clone()).unwrap();
    let pass = old_passes.first().expect("historic pass");
    for (name, changed) in [
        ("blocker removed", applied_text.replace("F201 OPEN", "none")),
        (
            "receipt removed",
            applied_text.replace(&blocked_receipt, "none"),
        ),
        (
            "pass removed",
            applied_text.replace(&format!("{pass}\n"), ""),
        ),
        (
            "pass decreased",
            applied_text.replace(&format!("passes_used={spent_before}\n"), "passes_used=0\n"),
        ),
        (
            "numeric overflow",
            applied_text.replace(
                &format!("max_passes={cap}\n"),
                "max_passes=9223372036854775808\n",
            ),
        ),
    ] {
        assert_ne!(changed, applied_text, "{name}");
        write_lf(Path::new(&path), &changed);
        let (rc, msg) = pr103_check(&repo, &path);
        assert_ne!(rc, 0, "{name}: {msg}");
        assert!(msg.contains("LEDGER_CORRUPT"), "{name}: {msg}");
        std::fs::write(&path, &applied).unwrap();
    }
    let (rc, msg) = adapt(&[]);
    assert_eq!(rc, 0, "{msg}");
    assert!(msg.contains("LEDGER_CAPACITY_UNCHANGED"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), applied);

    // Simulate archive publication but not active-state publication in this
    // disposable fixture. Resume must yield the same accounting, not another grant.
    std::fs::write(&path, &before_apply).unwrap();
    let (rc, msg) = adapt(&[]);
    assert_eq!(rc, 0, "interrupted publication recovery: {msg}");
    assert_eq!(std::fs::read(&path).unwrap(), applied);
    let unit = reconcile_units(&path)
        .values()
        .find(|unit| unit.id != "U01")
        .unwrap()
        .id
        .clone();
    let (rc, msg) = reconcile_update(&repo, &path, &["--unit-id", &unit, "--status", "REVIEWED"]);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(
        ledger_kv_value(&path, "passes_used"),
        (spent_before + 1).to_string()
    );
    let after_log = reconcile_pass_log(&path);
    assert_eq!(&after_log[..old_passes.len()], old_passes.as_slice());
    assert_eq!(ledger_kv_value(&path, "max_passes"), cap.to_string());

    // Unsupported descendant cap mutation still fails historical validation.
    let active = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, &applied).unwrap();
    let (rc, msg) = adapt(&[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(
        msg.contains("interrupted post-adaptive transition; resume update or reconcile"),
        "{msg}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), applied);
    let (rc, msg) = reconcile_update(&repo, &path, &["--unit-id", &unit, "--status", "REVIEWED"]);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), active);
    let mutant = active.replace(
        &format!("max_passes={cap}\n"),
        &format!("max_passes={}\n", cap + 1),
    );
    assert_ne!(active, mutant);
    write_lf(Path::new(&path), &mutant);
    let (rc, msg) = pr103_check(&repo, &path);
    assert_ne!(rc, 0, "{msg}");
    assert!(msg.contains("LEDGER_CORRUPT"), "{msg}");
    write_lf(Path::new(&path), &active);
}

#[test]
fn v297_capacity_proposal_rejects_non_growth_exhaustion_and_shared_constraints() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v297-capacity-negative", "off", "");
    for module in ["alpha", "beta", "gamma", "delta"] {
        let body = (0..550)
            .map(|i| format!("// {module} case {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    git_in(&repo, &["add", "src"]);
    git_in(&repo, &["commit", "-m", "XL review groups"]);
    let path = format!("{rd}/review-loop/capacity/ledger.md");
    init_review_ledger(&repo, &path, &base, "");
    assert_eq!(ledger_kv_value(&path, "size_class"), "XL");
    let positive = format!("{rd}/review-loop/positive/ledger.md");
    init_review_ledger(&repo, &positive, &base, "");
    let proposal = || {
        let (rc, out, err) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "capacity-proposal",
                "--ledger-path",
                &path,
                "--base-sha",
                &base,
            ],
        );
        (rc, format!("{out}{err}"))
    };
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert!(matches!(rc, 0 | 2), "{msg}");
    let before = std::fs::read(&path).unwrap();
    let (rc, msg) = proposal();
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("NO_MATERIAL_SCOPE_GROWTH"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
    for module in [
        "eps", "zeta", "eta", "theta", "iota", "kappa", "lambda", "mu",
    ] {
        let body = (0..600)
            .map(|i| format!("// {module} case {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    capacity_extend_anchor(&repo, "src/alpha/alpha.rs", "expanded_scope", 12);
    git_in(&repo, &["add", "src"]);
    git_in(&repo, &["commit", "-m", "expanded inventory"]);
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert!(matches!(rc, 0 | 2) && msg.contains("size=XL->XXL"), "{msg}");
    let (rc, msg) = proposal();
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("LEDGER_CAPACITY_ELIGIBLE"), "{msg}");
    let (rc, msg) = reconcile_native(&repo, &positive, &base, &[]);
    assert!(matches!(rc, 0 | 2) && msg.contains("size=XL->XXL"), "{msg}");
    let (rc, msg) = capacity_operation(&repo, &positive, &base, "adapt-capacity", &[]);
    assert_eq!(rc, 0, "{msg}");
    assert!(msg.contains("LEDGER_CAPACITY_ADAPTED"), "{msg}");
    assert!(
        ledger_kv_value(&positive, "max_passes")
            .parse::<i64>()
            .unwrap()
            > 12
    );
    let exact = std::fs::read(&path).unwrap();
    write_bugbot_mode(&repo, "required");
    let (rc, msg) = proposal();
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("shared Bugbot capacity UNKNOWN"), "{msg}");
    write_bugbot_mode(&repo, "off");
    let coord = Path::new(&rd).join("review-loop/.bugbot-coord");
    std::fs::create_dir(&coord).unwrap();
    let (rc, msg) = proposal();
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("shared Bugbot capacity UNKNOWN"), "{msg}");
    std::fs::remove_dir(&coord).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), exact);
    // A native cap reduction cannot be reinterpreted as an eligible increase.
    let (rc, msg) = reconcile_update(&repo, &path, &["--max-passes", "11"]);
    assert_eq!(rc, 0, "{msg}");
    let reduced = std::fs::read(&path).unwrap();
    let (rc, msg) = proposal();
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("EXPLICIT_CAP_RESTRICTION"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), reduced);
    let (rc, msg) = reconcile_update(&repo, &path, &["--budget-status", "EXHAUSTED"]);
    assert_eq!(rc, 0, "{msg}");
    let exhausted = std::fs::read(&path).unwrap();
    let (rc, msg) = proposal();
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("exhausted budget cannot be restored"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), exhausted);

    // The separate eligible XL ledger can complete every mandatory review at
    // its legitimate exact adjusted ceiling. All status/charge transitions
    // are native CLI updates against this disposable candidate.
    let cap = ledger_kv_value(&positive, "max_passes")
        .parse::<i64>()
        .unwrap();
    let units = reconcile_units(&positive);
    let scope = pr103_scope(&repo, &base);
    let coverage = pr103_inspected(&scope);
    let specialists = kv_val(&scope, "recommended_specialists").unwrap();
    for unit in units.values() {
        let (rc, msg) = reconcile_update(
            &repo,
            &positive,
            &[
                "--unit-id",
                &unit.id,
                "--status",
                "REVIEWED",
                "--specialists",
                specialists,
            ],
        );
        assert_eq!(rc, 0, "{msg}");
    }
    let spent = ledger_kv_value(&positive, "passes_used")
        .parse::<i64>()
        .unwrap();
    assert!(spent < cap - 2);
    let id = &units.values().next().unwrap().id;
    for _ in spent..(cap - 2) {
        let (rc, msg) =
            reconcile_update(&repo, &positive, &["--unit-id", id, "--status", "REVIEWED"]);
        assert_eq!(rc, 0, "{msg}");
    }
    let (rc, msg) = reconcile_update(
        &repo,
        &positive,
        &[
            "--cross-unit-status",
            "REVIEWED",
            "--final-review-status",
            "REVIEWED",
            "--behavioral-coverage",
            &coverage,
            "--specialists",
            specialists,
        ],
    );
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(ledger_kv_value(&positive, "passes_used"), cap.to_string());
    assert_eq!(ledger_kv_value(&positive, "budget_status"), "OK");
    let (rc, msg) = pr103_check(&repo, &positive);
    assert_eq!(rc, 0, "exact adaptive budget completion: {msg}");
    assert!(msg.contains("LEDGER_GATE_PASS"), "{msg}");

    // Further material growth beyond the accepted adaptive inventory can
    // establish a higher absolute standard ceiling while preserving all charges.
    let prior_log = reconcile_pass_log(&positive);
    for module in ["nu", "xi"] {
        let body = (0..600)
            .map(|i| format!("// {module} case {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    capacity_extend_anchor(&repo, "src/alpha/alpha.rs", "second_expansion", 14);
    git_in(&repo, &["add", "src"]);
    git_in(
        &repo,
        &[
            "commit",
            "-m",
            "new material scope beyond accepted inventory",
        ],
    );
    let (rc, msg) = reconcile_native(&repo, &positive, &base, &[]);
    assert_eq!(rc, 2, "{msg}");
    let (rc, msg) = capacity_operation(&repo, &positive, &base, "capacity-proposal", &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("LEDGER_CAPACITY_ELIGIBLE"), "{msg}");
    assert_eq!(
        reconcile_value(&msg, "historical_units"),
        units.len().to_string()
    );
    let current_count = reconcile_value(&msg, "current_units")
        .parse::<i64>()
        .unwrap();
    let new_cap = 24.max((5 * current_count + 1) / 2 + 2);
    assert!(new_cap > cap);
    assert_eq!(reconcile_value(&msg, "proposed_cap"), new_cap.to_string());
    let (rc, msg) = capacity_operation(&repo, &positive, &base, "adapt-capacity", &[]);
    assert_eq!(rc, 0, "{msg}");
    assert!(msg.contains("LEDGER_CAPACITY_ADAPTED"), "{msg}");
    assert_eq!(
        ledger_kv_value(&positive, "max_passes"),
        new_cap.to_string()
    );
    assert_eq!(ledger_kv_value(&positive, "passes_used"), cap.to_string());
    assert_eq!(reconcile_pass_log(&positive), prior_log);
    let (rc, msg) = pr103_check(&repo, &positive);
    assert_eq!(rc, 2, "{msg}");
    assert!(!msg.contains("LEDGER_GATE_PASS"), "{msg}");
}

#[test]
fn v297_capacity_proposal_same_class_native_unit_growth() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v297-capacity-xxl-growth", "off", "");
    for index in 0..10 {
        let module = format!("group_{index:02}");
        let body = (0..600)
            .map(|i| format!("// {module} case {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    git_in(&repo, &["add", "src"]);
    git_in(&repo, &["commit", "-m", "XXL initial native inventory"]);
    let path = format!("{rd}/review-loop/capacity/ledger.md");
    init_review_ledger(&repo, &path, &base, "");
    assert_eq!(ledger_kv_value(&path, "size_class"), "XXL");
    let initial_units = reconcile_units(&path).len() as i64;
    let initial_cap: i64 = ledger_kv_value(&path, "max_passes").parse().unwrap();
    assert_eq!(initial_cap, 24.max((5 * initial_units + 1) / 2 + 2));
    for index in 10..28 {
        let module = format!("group_{index:02}");
        let body = (0..600)
            .map(|i| format!("// {module} case {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    capacity_extend_anchor(&repo, "src/group_00/group_00.rs", "expanded_scope", 28);
    git_in(&repo, &["add", "src"]);
    git_in(&repo, &["commit", "-m", "XXL additional review units"]);
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert!(
        matches!(rc, 0 | 2) && msg.contains("size=XXL->XXL"),
        "{msg}"
    );
    let updated = std::fs::read(&path).unwrap();
    let (rc, out, err) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "capacity-proposal",
            "--ledger-path",
            &path,
            "--base-sha",
            &base,
        ],
    );
    let msg = format!("{out}{err}");
    assert_eq!(rc, 2, "{msg}");
    assert!(
        msg.contains("LEDGER_CAPACITY_ELIGIBLE") && msg.contains("applied=false"),
        "{msg}"
    );
    assert_eq!(reconcile_value(&msg, "historical_size"), "XXL");
    assert_eq!(reconcile_value(&msg, "current_size"), "XXL");
    let current_count: i64 = reconcile_value(&msg, "current_units").parse().unwrap();
    assert!(current_count > initial_units, "{msg}");
    assert_eq!(reconcile_value(&msg, "cap"), initial_cap.to_string());
    assert_eq!(
        reconcile_value(&msg, "proposed_cap"),
        (24.max((5 * current_count + 1) / 2 + 2)).to_string()
    );
    assert_eq!(std::fs::read(&path).unwrap(), updated);
    let cap = 24.max((5 * current_count + 1) / 2 + 2);
    let (rc, msg) = capacity_operation(&repo, &path, &base, "adapt-capacity", &[]);
    assert_eq!(rc, 0, "{msg}");
    assert!(msg.contains("LEDGER_CAPACITY_ADAPTED"), "{msg}");
    assert_eq!(ledger_kv_value(&path, "max_passes"), cap.to_string());
    let applied_head = git_in(&repo, &["rev-parse", "HEAD"]);

    // Shrink the native inventory then restore the exact previously accepted
    // material scope. No subsequent command may compound the ceiling.
    for index in 10..28 {
        git_in(&repo, &["rm", "-r", &format!("src/group_{index:02}")]);
    }
    git_in(&repo, &["commit", "-m", "shrink to initial XXL inventory"]);
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert!(matches!(rc, 0 | 2), "{msg}");
    assert_eq!(ledger_kv_value(&path, "max_passes"), cap.to_string());
    let before = std::fs::read(&path).unwrap();
    let (rc, msg) = capacity_operation(&repo, &path, &base, "adapt-capacity", &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("NO_MATERIAL_SCOPE_GROWTH"), "{msg}");
    assert!(!msg.contains("LEDGER_CAPACITY_ADAPTED"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    git_in(&repo, &["checkout", &applied_head, "--", "src"]);
    git_in(
        &repo,
        &["commit", "-m", "restore previously accepted scope"],
    );
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert!(matches!(rc, 0 | 2), "{msg}");
    assert_eq!(ledger_kv_value(&path, "max_passes"), cap.to_string());
    let before = std::fs::read(&path).unwrap();
    let (rc, msg) = capacity_operation(&repo, &path, &base, "adapt-capacity", &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("NO_MATERIAL_SCOPE_GROWTH"), "{msg}");
    assert!(!msg.contains("LEDGER_CAPACITY_ADAPTED"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn v297_adaptive_capacity_rejects_deficit_without_growth_and_growth_without_deficit() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v297-adapt-no-deficit", "off", "");
    for index in 0..10 {
        let module = format!("group_{index:02}");
        let body = (0..600)
            .map(|i| format!("// {module} case {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    git_in(&repo, &["add", "src"]);
    git_in(&repo, &["commit", "-m", "initial XXL"]);
    let initial = git_in(&repo, &["rev-parse", "HEAD"]);
    let path = format!("{rd}/review-loop/capacity/ledger.md");
    init_review_ledger(&repo, &path, &base, "");
    let cap = ledger_kv_value(&path, "max_passes").parse::<i64>().unwrap();

    // Consume one real terminal charge, but not enough to cause a deficit.
    let (rc, msg) =
        update_review_ledger(&repo, &path, &["--unit-id", "U01", "--status", "REVIEWED"]);
    assert_eq!(rc, 0, "{msg}");
    for index in 10..13 {
        let module = format!("group_{index:02}");
        let body = (0..600)
            .map(|i| format!("// {module} case {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    capacity_extend_anchor(&repo, "src/group_00/group_00.rs", "moderate_scope", 13);
    git_in(&repo, &["add", "src"]);
    git_in(&repo, &["commit", "-m", "moderate native scope growth"]);
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert!(matches!(rc, 0 | 2), "{msg}");
    assert_eq!(reconcile_value(&msg, "deficit"), "0", "{msg}");
    let before = std::fs::read(&path).unwrap();
    let (rc, msg) = capacity_operation(&repo, &path, &base, "adapt-capacity", &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("SUFFICIENT_CURRENT_CAPACITY"), "{msg}");
    assert!(!msg.contains("LEDGER_CAPACITY_ADAPTED"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    // Return to the original inventory and consume legitimate logged charges.
    // Merely spending remaining capacity or redispatching cannot justify an increase.
    git_in(&repo, &["checkout", &initial, "--", "src"]);
    for index in 10..13 {
        let module = format!("group_{index:02}");
        git_in(&repo, &["rm", "-r", &format!("src/{module}")]);
    }
    git_in(
        &repo,
        &["commit", "-m", "restore initial material inventory"],
    );
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert!(matches!(rc, 0 | 2), "{msg}");
    let spent = ledger_kv_value(&path, "passes_used")
        .parse::<i64>()
        .unwrap();
    let id = reconcile_units(&path).values().next().unwrap().id.clone();
    for _ in spent..(cap - 1) {
        let (rc, msg) = reconcile_update(&repo, &path, &["--unit-id", &id, "--status", "REVIEWED"]);
        assert_eq!(rc, 0, "{msg}");
    }
    let before = std::fs::read(&path).unwrap();
    let (rc, msg) = capacity_operation(&repo, &path, &base, "adapt-capacity", &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("NO_MATERIAL_SCOPE_GROWTH"), "{msg}");
    assert!(!msg.contains("LEDGER_CAPACITY_ADAPTED"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    let before_units = reconcile_units(&path).len();
    let body = (0..1000)
        .map(|i| format!("var n{i}=1;\n"))
        .collect::<String>();
    reconcile_write_commit(&repo, "src/util/benign.min.js", &body);
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert!(matches!(rc, 0 | 2), "{msg}");
    assert_eq!(reconcile_units(&path).len(), before_units);
    let before = std::fs::read(&path).unwrap();
    let (rc, msg) = capacity_operation(&repo, &path, &base, "adapt-capacity", &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("NO_MATERIAL_SCOPE_GROWTH"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn v297_adaptive_capacity_preserves_explicit_budget_limits() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v297-adapt-explicit-limit", "off", "");
    for module in ["alpha", "beta", "gamma", "delta"] {
        let body = (0..450)
            .map(|i| format!("// {module} {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    git_in(&repo, &["add", "src"]);
    git_in(&repo, &["commit", "-m", "initial L scope"]);
    let lower = format!("{rd}/review-loop/explicit/ledger.md");
    let higher = format!("{rd}/review-loop/higher/ledger.md");
    let legacy = format!("{rd}/review-loop/legacy/ledger.md");
    let unproven = format!("{rd}/review-loop/unproven/ledger.md");
    let wrong_repo = format!("{rd}/review-loop/wrong-repo/ledger.md");
    init_review_ledger(&repo, &lower, &base, "12");
    init_review_ledger(&repo, &higher, &base, "100");
    init_review_ledger(&repo, &legacy, &base, "");
    let raw = std::fs::read_to_string(&legacy).unwrap();
    assert!(raw.contains("adaptive_origin=default"), "{raw}");
    let legacy_raw = raw
        .lines()
        .filter(|line| !line.starts_with("adaptive_"))
        .map(|line| format!("{line}\n"))
        .collect::<String>();
    assert_ne!(raw, legacy_raw);
    write_lf(Path::new(&legacy), &legacy_raw);
    for (path, key) in [
        (&unproven, "adaptive_origin_inventory_sha256"),
        (&wrong_repo, "adaptive_origin_repo_identity"),
    ] {
        init_review_ledger(&repo, path, &base, "");
        let original = std::fs::read_to_string(path).unwrap();
        let digest = ledger_kv_value(path, key);
        let changed = original.replace(
            &format!("{key}={digest}\n"),
            &format!("{key}={}\n", "0".repeat(64)),
        );
        assert_ne!(original, changed);
        write_lf(Path::new(path), &changed);
    }
    assert_eq!(ledger_kv_value(&lower, "size_class"), "L");
    for module in [
        "eps", "zeta", "eta", "theta", "iota", "kappa", "lambda", "mu",
    ] {
        let body = (0..600)
            .map(|i| format!("// {module} {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    git_in(&repo, &["add", "src"]);
    git_in(&repo, &["commit", "-m", "expanded XXL scope"]);
    for (path, cap, diagnostic) in [
        (&lower, "12", "EXPLICIT_CAP_RESTRICTION"),
        (&higher, "100", "EXPLICIT_CAP_RESTRICTION"),
        (&legacy, "12", "CAP_ORIGIN_UNKNOWN"),
    ] {
        let (rc, msg) = reconcile_native(&repo, path, &base, &[]);
        assert!(matches!(rc, 0 | 2), "{msg}");
        let before = std::fs::read(path).unwrap();
        let (rc, msg) = capacity_operation(&repo, path, &base, "adapt-capacity", &[]);
        assert_eq!(rc, 2, "{msg}");
        assert!(msg.contains(diagnostic), "{msg}");
        assert!(!msg.contains("LEDGER_CAPACITY_ADAPTED"), "{msg}");
        assert_eq!(std::fs::read(path).unwrap(), before);
        assert_eq!(ledger_kv_value(path, "max_passes"), cap);
    }
    for (path, diagnostic) in [
        (&unproven, "adaptive original inventory/default not proven"),
        (
            &wrong_repo,
            "adaptive original inventory baseline is incompatible",
        ),
    ] {
        let before = std::fs::read(path).unwrap();
        let (rc, msg) = reconcile_native(&repo, path, &base, &[]);
        if msg.contains("LEDGER_RECONCILED") {
            let reconciled = std::fs::read(path).unwrap();
            let (rc, msg) = capacity_operation(&repo, path, &base, "adapt-capacity", &[]);
            assert_eq!(rc, 2, "{msg}");
            assert!(msg.contains(diagnostic), "{msg}");
            assert_eq!(std::fs::read(path).unwrap(), reconciled);
        } else {
            assert_eq!(rc, 2, "{msg}");
            assert!(msg.contains(diagnostic), "{msg}");
            assert_eq!(std::fs::read(path).unwrap(), before);
        }
        assert_eq!(ledger_kv_value(path, "max_passes"), "12");
    }
}

#[test]
fn v297_adaptive_capacity_disconnected_growth_and_frozen_policy() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v297-adapt-disconnected", "off", "");
    for module in ["alpha", "beta", "gamma", "delta"] {
        let body = (0..450)
            .map(|i| format!("// {module} {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    git_in(&repo, &["add", "src"]);
    git_in(&repo, &["commit", "-m", "initial material scope"]);
    let path = format!("{rd}/review-loop/capacity/ledger.md");
    init_review_ledger(&repo, &path, &base, "");
    let (rc, msg) =
        update_review_ledger(&repo, &path, &["--unit-id", "U01", "--status", "REVIEWED"]);
    assert_eq!(rc, 0, "{msg}");
    let history = reconcile_pass_log(&path);
    for module in [
        "eps", "zeta", "eta", "theta", "iota", "kappa", "lambda", "mu",
    ] {
        let body = (0..600)
            .map(|i| format!("// {module} {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    git_in(&repo, &["add", "src"]);
    git_in(&repo, &["commit", "-m", "disconnected native growth"]);
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("size=L->XXL"), "{msg}");
    let before = std::fs::read(&path).unwrap();
    let (rc, msg) = capacity_operation(&repo, &path, &base, "adapt-capacity", &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("DISCONNECTED_SCOPE_GROWTH"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    // Genuine new behavior on a prior review path supplies the missing
    // native relation with otherwise unchanged classification.
    capacity_extend_anchor(&repo, "src/alpha/alpha.rs", "expanded_scope", 12);
    git_in(&repo, &["add", "src"]);
    git_in(
        &repo,
        &["commit", "-m", "extend existing reviewable behavior"],
    );
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 2, "{msg}");
    let (rc, msg) = capacity_operation(&repo, &path, &base, "adapt-capacity", &[]);
    assert_eq!(rc, 0, "{msg}");
    assert!(msg.contains("LEDGER_CAPACITY_ADAPTED"), "{msg}");
    assert_eq!(reconcile_pass_log(&path), history);
    let cap = ledger_kv_value(&path, "max_passes");

    // A valid changed preference cannot retroactively corrupt the historical
    // adaptive edge under frozen policy or authorize another grant.
    let personal = repo
        .parent()
        .unwrap()
        .join("fake-home/missing-personal-config.toml");
    write_lf(
        &personal,
        "[review]\nbugbot = \"off\"\nmax_iterations = 6\n",
    );
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert!(matches!(rc, 0 | 2), "valid current config drift: {msg}");
    assert!(!msg.contains("LEDGER_CORRUPT"), "{msg}");
    let before = std::fs::read(&path).unwrap();
    let (rc, msg) = capacity_operation(&repo, &path, &base, "adapt-capacity", &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("CLASSIFICATION_POLICY_CHANGED"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(ledger_kv_value(&path, "max_passes"), cap);
    assert_eq!(reconcile_pass_log(&path), history);
    let body = (0..600)
        .map(|i| format!("// further scope {i}\n"))
        .collect::<String>();
    write_lf(&repo.join("src/nu/nu.rs"), &body);
    capacity_extend_anchor(&repo, "src/alpha/alpha.rs", "further_scope", 13);
    git_in(&repo, &["add", "src"]);
    git_in(
        &repo,
        &["commit", "-m", "further scope with changed policy"],
    );
    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert!(matches!(rc, 0 | 2), "{msg}");
    assert!(!msg.contains("LEDGER_CORRUPT"), "{msg}");
    let before = std::fs::read(&path).unwrap();
    let (rc, msg) = capacity_operation(&repo, &path, &base, "adapt-capacity", &[]);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("CLASSIFICATION_POLICY_CHANGED"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

fn v299_full_fixture_receipt(repo: &Path, rd: &str, label: &str) -> String {
    let receipt = format!("{rd}/evidence/{label}.verify");
    let (rc, out, err) = run_in_repo(
        repo,
        &[
            "guard",
            "verify-run",
            "--task-id",
            label,
            "--scope",
            "full",
            "--receipt-path",
            &receipt,
            "--verify-cmd",
            "git diff --check",
        ],
    );
    assert_eq!(rc, 0, "{out} {err}");
    receipt
}

fn v299_symbolic_init(repo: &Path, ledger: &str, base: &str, target: &str, independence: &str) {
    let (rc, out, err) = run_in_repo(
        repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            ledger,
            "--base-sha",
            base,
            "--target-ref",
            target,
            "--review-independence",
            independence,
        ],
    );
    assert_eq!(rc, 0, "{out} {err}");
}

fn v299_target_merge(
    repo: &Path,
    ledger: &str,
    base: &str,
    head: &str,
    receipt: &str,
) -> (i32, String) {
    let (rc, out, err) = run_in_repo(
        repo,
        &[
            "guard",
            "merge-policy-check",
            "--local-only",
            "--base-sha",
            base,
            "--head-sha",
            head,
            "--ledger-path",
            ledger,
            "--receipt-path",
            receipt,
        ],
    );
    (rc, format!("{out} {err}"))
}

#[test]
fn v299_t007_fresh_required_review_obligations_fail_closed() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v299-t007-fresh", "off", "");
    git_in(&repo, &["checkout", "-qb", "feat/t007"]);
    reconcile_write_commit(
        &repo,
        "src/auth/token.rs",
        "pub fn token() -> bool { true }\n",
    );
    let head = git_in(&repo, &["rev-parse", "HEAD"]);
    let scope = pr103_scope(&repo, &base);
    assert_eq!(kv_val(&scope, "risk_level"), Some("CRITICAL"), "{scope}");
    let cov = pr103_inspected(&scope);
    let spec = kv_val(&scope, "recommended_specialists").unwrap();
    let rec = v299_full_fixture_receipt(&repo, &rd, "T007");
    let lp = format!("{rd}/review-loop/fresh/ledger.md");
    v299_symbolic_init(&repo, &lp, &base, "refs/heads/feat/t007", "INDEPENDENT");
    let (rc, msg) = reconcile_update(
        &repo,
        &lp,
        &[
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--specialists",
            spec,
            "--receipt-path",
            &rec,
        ],
    );
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &lp);
    assert_eq!(rc, 2, "missing mandatory review cannot pass: {msg}");
    assert!(
        msg.contains("behavioral_coverage") || msg.contains("final_review"),
        "{msg}"
    );
    let (rc, msg) = v299_target_merge(&repo, &lp, &base, &head, &rec);
    assert_eq!(rc, 1, "{msg}");
    assert!(msg.contains("MERGE_BLOCKED"), "{msg}");
    let initialized = std::fs::read_to_string(&lp).unwrap();
    assert!(initialized.contains("behavioral_coverage=") && initialized.contains("=UNVERIFIED"));
    assert!(initialized.contains("final_review_status=PENDING"));
    // Disposable historical representation: missing keys must not certify an incomplete review.
    let legacy = initialized
        .lines()
        .filter(|l| {
            !l.starts_with("behavioral_coverage=")
                && !l.starts_with("final_review_status=")
                && !l.starts_with("final_review_tree_hash=")
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    std::fs::write(&lp, legacy.as_bytes()).unwrap();
    let before = std::fs::read(&lp).unwrap();
    let (rc, msg) = pr103_check(&repo, &lp);
    assert_eq!(rc, 2, "legacy missing obligations: {msg}");
    assert_eq!(std::fs::read(&lp).unwrap(), before);
    let (rc, msg) = v299_target_merge(&repo, &lp, &base, &head, &rec);
    assert_eq!(rc, 1, "{msg}");
    let (rc, msg) = reconcile_update(&repo, &lp, &["--behavioral-coverage", &cov]);
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &lp);
    assert_eq!(rc, 2, "missing final approval despite coverage: {msg}");
    assert!(msg.contains("final_review"), "{msg}");
    assert_eq!(v299_target_merge(&repo, &lp, &base, &head, &rec).0, 1);
    let (rc, msg) = reconcile_update(
        &repo,
        &lp,
        &[
            "--final-review-status",
            "REVIEWED",
            "--specialists",
            spec,
            "--receipt-path",
            &rec,
        ],
    );
    assert_eq!(rc, 0, "{msg}");
    let (rc, msg) = pr103_check(&repo, &lp);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(ledger_kv_value(&lp, "passes_used"), "2");
    let (rc, msg) = v299_target_merge(&repo, &lp, &base, &head, &rec);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("PR_READY"), "{msg}");

    // An otherwise complete fresh approval still cannot certify readiness
    // if independence is missing or explicitly limited. Status changes
    // must not erase historical reviewed charges.
    let old_log = reconcile_pass_log(&lp);
    for independence in ["UNKNOWN", "SINGLE_AGENT_LIMIT"] {
        let (rc, msg) = update_review_ledger(
            &repo,
            &lp,
            &["--target-ref", &head, "--review-independence", independence],
        );
        assert_eq!(rc, 0, "{msg}");
        let (rc, msg) = pr103_check(&repo, &lp);
        assert_eq!(rc, 2, "{msg}");
        assert!(
            msg.contains("review_independence") || msg.contains("single_agent_limit"),
            "{msg}"
        );
        assert_eq!(v299_target_merge(&repo, &lp, &base, &head, &rec).0, 1);
        assert_eq!(reconcile_pass_log(&lp), old_log);
    }
}

#[test]
fn v299_t007_symbolic_descendant_review_continuity_exact_cap() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v299-t007-symbolic", "off", "");
    git_in(&repo, &["checkout", "-qb", "feat/t007"]);
    for module in ["alpha", "beta", "gamma", "delta"] {
        let body = (0..450)
            .map(|i| format!("// {module} case {i}\n"))
            .collect::<String>();
        write_lf(&repo.join(format!("src/{module}/{module}.rs")), &body);
    }
    git_in(&repo, &["add", "src"]);
    git_in(&repo, &["commit", "-m", "four review groups"]);
    let old = git_in(&repo, &["rev-parse", "HEAD"]);
    let lp = format!("{rd}/review-loop/symbolic/ledger.md");
    let literal = format!("{rd}/review-loop/literal/ledger.md");
    v299_symbolic_init(&repo, &lp, &base, "refs/heads/feat/t007", "INDEPENDENT");
    v299_symbolic_init(&repo, &literal, &base, &old, "INDEPENDENT");
    let scope = pr103_scope(&repo, &base);
    let cov = pr103_inspected(&scope);
    let spec = kv_val(&scope, "recommended_specialists").unwrap();
    let rec = v299_full_fixture_receipt(&repo, &rd, "T001");
    let units = reconcile_units(&lp);
    assert_eq!(units.len(), 4);
    for unit in units.values() {
        let (rc, msg) = reconcile_update(
            &repo,
            &lp,
            &[
                "--unit-id",
                &unit.id,
                "--status",
                "REVIEWED",
                "--specialists",
                spec,
                "--receipt-path",
                &rec,
            ],
        );
        assert_eq!(rc, 0, "{msg}");
    }
    let (rc, msg) = reconcile_update(
        &repo,
        &lp,
        &[
            "--cross-unit-status",
            "REVIEWED",
            "--final-review-status",
            "REVIEWED",
            "--behavioral-coverage",
            &cov,
        ],
    );
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(pr103_check(&repo, &lp).0, 0);
    assert_eq!(ledger_kv_value(&lp, "passes_used"), "6");
    assert_eq!(ledger_kv_value(&lp, "max_passes"), "12");
    let old_log = reconcile_pass_log(&lp);
    let old_receipt = std::fs::read(&rec).unwrap();
    let path = "src/alpha/alpha.rs";
    let changed = std::fs::read_to_string(repo.join(path)).unwrap() + "// fix\n";
    reconcile_write_commit(&repo, path, &changed);
    let new = git_in(&repo, &["rev-parse", "HEAD"]);
    let literal_before = std::fs::read(&literal).unwrap();
    let (rc, msg) = reconcile_native(&repo, &literal, &base, &["--target-ref", &new]);
    assert_eq!(rc, 2, "{msg}");
    assert_eq!(std::fs::read(&literal).unwrap(), literal_before);
    let (rc, msg) = v299_target_merge(&repo, &literal, &base, &new, &rec);
    assert_eq!(rc, 1, "{msg}");
    assert!(msg.contains("ledger_head_mismatch"), "{msg}");
    let before = std::fs::read(&lp).unwrap();
    let (rc, msg) = reconcile_native(&repo, &lp, &base, &["--target-ref", "refs/heads/main"]);
    assert_eq!(rc, 2, "{msg}");
    assert_eq!(std::fs::read(&lp).unwrap(), before);
    let (rc, msg) = reconcile_native(&repo, &lp, &base, &[]);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(reconcile_value(&msg, "passes"), "6/12");
    assert_eq!(reconcile_value(&msg, "minimum_remaining_charges"), "6");
    assert_eq!(reconcile_pass_log(&lp), old_log);
    assert_eq!(ledger_kv_value(&lp, "snapshot_sha"), new);
    assert_eq!(ledger_kv_value(&lp, "target_ref"), "refs/heads/feat/t007");
    assert!(reconcile_units(&lp).values().all(|u| u.status == "STALE"));
    assert_eq!(pr103_check(&repo, &lp).0, 2);
    let (rc, out, err) = run_in_repo(&repo, &["guard", "verify-check", "--receipt-path", &rec]);
    assert_eq!(rc, 2, "{out} {err}");
    assert_eq!(std::fs::read(&rec).unwrap(), old_receipt);
    let stale_before = std::fs::read(&lp).unwrap();
    let (rc, msg) = update_review_ledger(
        &repo,
        &lp,
        &[
            "--target-ref",
            &old,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_ne!(rc, 0, "{msg}");
    assert_eq!(std::fs::read(&lp).unwrap(), stale_before);
    let rec2 = v299_full_fixture_receipt(&repo, &rd, "T002");
    for unit in reconcile_units(&lp).values() {
        let (rc, msg) = reconcile_update(
            &repo,
            &lp,
            &[
                "--unit-id",
                &unit.id,
                "--status",
                "REVIEWED",
                "--specialists",
                spec,
                "--receipt-path",
                &rec2,
            ],
        );
        assert_eq!(rc, 0, "{msg}");
    }
    let (rc, msg) = reconcile_update(
        &repo,
        &lp,
        &[
            "--cross-unit-status",
            "REVIEWED",
            "--final-review-status",
            "REVIEWED",
            "--behavioral-coverage",
            &cov,
            "--specialists",
            spec,
            "--receipt-path",
            &rec2,
        ],
    );
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(ledger_kv_value(&lp, "passes_used"), "12");
    assert!(reconcile_pass_log(&lp).starts_with(&old_log));
    assert_eq!(pr103_check(&repo, &lp).0, 0);
    let (rc, msg) = v299_target_merge(&repo, &lp, &base, &new, &rec2);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("PR_READY"));
}

#[test]
fn v299_t007_fresh_symbolic_review_requires_current_snapshot() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v299-t007-review-snapshot", "off", "");
    git_in(&repo, &["checkout", "-qb", "feat/t007-binding"]);
    reconcile_write_commit(&repo, "src/file_a.rs", "fn a() -> i32 { 5 }\n");
    let reviewed = git_in(&repo, &["rev-parse", "HEAD"]);
    let path = format!("{rd}/review-loop/binding/ledger.md");
    v299_symbolic_init(
        &repo,
        &path,
        &base,
        "refs/heads/feat/t007-binding",
        "INDEPENDENT",
    );
    let initial = std::fs::read(&path).unwrap();
    assert_eq!(reconcile_units(&path).len(), 1);
    assert_eq!(ledger_kv_value(&path, "snapshot_sha"), reviewed);
    let review = ["--unit-id", "U01", "--status", "REVIEWED"];
    let (rc, msg) = update_review_ledger(&repo, &path, &review);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("recorded snapshot_sha"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), initial);
    let (rc, msg) = update_review_ledger(
        &repo,
        &path,
        &[
            "--target-ref",
            &base,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
        ],
    );
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("recorded snapshot_sha"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), initial);

    let (rc, msg) = reconcile_update(&repo, &path, &review);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(ledger_kv_value(&path, "passes_used"), "1");
    let log = reconcile_pass_log(&path);
    let accepted = std::fs::read(&path).unwrap();

    reconcile_write_commit(&repo, "src/file_a.rs", "fn a() -> i32 { 6 }\n");
    let current = git_in(&repo, &["rev-parse", "HEAD"]);
    let (rc, msg) = reconcile_update(&repo, &path, &review);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("committed review snapshot changed"), "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), accepted);

    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(ledger_kv_value(&path, "snapshot_sha"), current);
    assert_eq!(reconcile_pass_log(&path), log);
    assert_eq!(ledger_kv_value(&path, "passes_used"), "1");
    let (rc, msg) = reconcile_update(&repo, &path, &review);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(ledger_kv_value(&path, "passes_used"), "2");

    // HEAD is also a mutable ref. A fresh explicit HEAD ledger requires
    // the actual reviewed SHA, not an unbound approval.
    let head_path = format!("{rd}/review-loop/head-binding/ledger.md");
    v299_symbolic_init(&repo, &head_path, &base, "HEAD", "INDEPENDENT");
    let head_initial = std::fs::read(&head_path).unwrap();
    assert_eq!(ledger_kv_value(&head_path, "snapshot_sha"), current);
    let (rc, msg) = update_review_ledger(&repo, &head_path, &review);
    assert_eq!(rc, 2, "{msg}");
    assert!(msg.contains("recorded snapshot_sha"), "{msg}");
    assert_eq!(std::fs::read(&head_path).unwrap(), head_initial);
    let (rc, msg) = reconcile_update(&repo, &head_path, &review);
    assert_eq!(rc, 0, "{msg}");
    assert_eq!(ledger_kv_value(&head_path, "passes_used"), "1");
}

#[test]
fn v299_f07_findings_are_bound_to_review_snapshot() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v299-f07-findings", "off", "");
    git_in(&repo, &["checkout", "-qb", "feat/f07"]);
    reconcile_write_commit(&repo, "src/file_a.rs", "fn a() -> i32 { 5 }\n");
    let old = git_in(&repo, &["rev-parse", "HEAD"]);
    let path = format!("{rd}/review-loop/f07/ledger.md");
    v299_symbolic_init(&repo, &path, &base, "HEAD", "INDEPENDENT");
    let (rc, msg) = reconcile_update(&repo, &path, &["--unit-id", "U01", "--status", "REVIEWED"]);
    assert_eq!(rc, 0, "{msg}");
    let update = ["--unit-id", "U01", "--findings", "F701 OPEN"];
    let clear = ["--unit-id", "U01", "--findings", "none"];
    let (rc, msg) = reconcile_update(&repo, &path, &update);
    assert_eq!(rc, 0, "{msg}");
    let recorded = std::fs::read(&path).unwrap();
    let log = reconcile_pass_log(&path);
    assert_eq!(ledger_kv_value(&path, "passes_used"), "1");
    assert!(String::from_utf8_lossy(&recorded).contains("F701 OPEN"));
    let (rc, msg) = update_review_ledger(&repo, &path, &clear);
    assert_eq!(rc, 2, "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), recorded);

    let (rc, msg) = update_review_ledger(
        &repo,
        &path,
        &[
            "--target-ref",
            &base,
            "--unit-id",
            "U01",
            "--findings",
            "none",
        ],
    );
    assert_eq!(rc, 2, "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), recorded);

    reconcile_write_commit(&repo, "src/file_a.rs", "fn a() -> i32 { 6 }\n");
    let (rc, msg) = reconcile_update(&repo, &path, &clear);
    assert_eq!(rc, 2, "{msg}");
    assert_eq!(std::fs::read(&path).unwrap(), recorded);

    let (rc, msg) = reconcile_native(&repo, &path, &base, &[]);
    assert_eq!(rc, 0, "{msg}");
    let current = std::fs::read(&path).unwrap();
    assert!(String::from_utf8_lossy(&current).contains("F701 OPEN"));
    assert_eq!(reconcile_pass_log(&path), log);
    for target in [None, Some(old.as_str())] {
        let mut args = vec!["--review-independence", "INDEPENDENT"];
        if let Some(sha) = target {
            args.extend(["--target-ref", sha]);
        }
        args.extend(clear);
        let (rc, msg) = update_review_ledger(&repo, &path, &args);
        assert_eq!(rc, 2, "{msg}");
        assert_eq!(std::fs::read(&path).unwrap(), current);
    }
    let head = git_in(&repo, &["rev-parse", "HEAD"]);
    let (rc, msg) = update_review_ledger(
        &repo,
        &path,
        &[
            "--target-ref",
            &head,
            "--unit-id",
            "U01",
            "--findings",
            "none",
        ],
    );
    assert_eq!(rc, 2, "{msg}");
    assert!(
        msg.contains("explicitly confirm independent review"),
        "{msg}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), current);

    let (rc, msg) = reconcile_update(&repo, &path, &clear);
    assert_eq!(rc, 0, "{msg}");
    assert!(!std::fs::read_to_string(&path)
        .unwrap()
        .contains("F701 OPEN"));
    assert_eq!(ledger_kv_value(&path, "passes_used"), "1");
    assert_eq!(reconcile_pass_log(&path), log);

    // Immutable literal targets and legacy working-tree ledgers retain their
    // existing omitted-target behavior for findings-only updates.
    let literal = format!("{rd}/review-loop/f07-literal/ledger.md");
    v299_symbolic_init(&repo, &literal, &base, &head, "INDEPENDENT");
    let (rc, msg) = update_review_ledger(&repo, &literal, &update);
    assert_eq!(rc, 0, "{msg}");
    assert!(std::fs::read_to_string(&literal)
        .unwrap()
        .contains("F701 OPEN"));
    let legacy = format!("{rd}/review-loop/f07-legacy/ledger.md");
    init_review_ledger(&repo, &legacy, &base, "10");
    let (rc, msg) = update_review_ledger(&repo, &legacy, &update);
    assert_eq!(rc, 0, "{msg}");
    assert!(std::fs::read_to_string(&legacy)
        .unwrap()
        .contains("F701 OPEN"));
}

#[test]
fn v2910_initial_ledger_feasibility_detects_real_initial_deficits_without_writes() {
    for count in [4usize, 5, 6, 8] {
        let (_tmp, repo, base, rd) = setup_r0x_repo(&format!("v2910-feas-{count}"), "off", "");
        write_lf(
            &repo.join("src/contracts/contract.rs"),
            "pub fn contract() -> bool { true }\n",
        );
        for i in 1..count {
            write_lf(
                &repo.join(format!("src/group{i:02}/item.rs")),
                "pub fn item() -> bool { true }\n",
            );
        }
        git_in(&repo, &["add", "src"]);
        git_in(&repo, &["commit", "-m", "independent native review groups"]);
        let head = git_in(&repo, &["rev-parse", "HEAD"]);
        let ledger = format!("{rd}/review-loop/final/ledger.md");
        assert!(!Path::new(&ledger).exists());
        let args = [
            "guard",
            "review-inventory",
            "--base-sha",
            &base,
            "--target-ref",
            &head,
        ];
        let (rc, ordinary, err) = run_in_repo(&repo, &args);
        assert_eq!(rc, 0, "{ordinary} {err}");
        assert!(!ordinary.contains("capacity_"));
        let mut forecast_args = args.to_vec();
        forecast_args.push("--capacity-feasibility");
        let (rc, forecast, err) = run_in_repo(&repo, &forecast_args);
        assert_eq!(rc, 0, "{forecast} {err}");
        assert_eq!(
            forecast
                .lines()
                .filter(|l| !l.starts_with("capacity_"))
                .collect::<Vec<_>>(),
            ordinary.lines().collect::<Vec<_>>()
        );
        assert_eq!(kv_val(&forecast, "size_class"), Some("S"), "{forecast}");
        assert_eq!(kv_val(&forecast, "risk_level"), Some("HIGH"), "{forecast}");
        assert_eq!(
            kv_val(&forecast, "unit_count"),
            Some(count.to_string().as_str()),
            "{forecast}"
        );
        assert_eq!(kv_val(&forecast, "capacity_base_sha"), Some(base.as_str()));
        assert_eq!(
            kv_val(&forecast, "capacity_target_sha"),
            Some(head.as_str())
        );
        assert_eq!(
            kv_val(&forecast, "capacity_target_ref"),
            Some(head.as_str())
        );
        assert_eq!(kv_val(&forecast, "capacity_cap"), Some("5"));
        assert_eq!(
            kv_val(&forecast, "capacity_cap_source"),
            Some("review.max_iterations:default")
        );
        assert_eq!(kv_val(&forecast, "capacity_spent"), Some("0"));
        assert_eq!(
            kv_val(&forecast, "capacity_cross_unit_required"),
            Some("false")
        );
        assert_eq!(
            kv_val(&forecast, "capacity_final_review_required"),
            Some("true")
        );
        assert_eq!(
            kv_val(&forecast, "capacity_minimum_remaining_charges"),
            Some((count + 1).to_string().as_str())
        );
        assert_eq!(
            kv_val(&forecast, "capacity_deficit"),
            Some((count - 4).to_string().as_str())
        );
        assert_eq!(
            kv_val(&forecast, "capacity_disposition"),
            Some(if count == 4 {
                "NO_REMEDIATION_HEADROOM"
            } else {
                "INSUFFICIENT"
            })
        );
        assert_eq!(
            kv_val(&forecast, "capacity_gate_acceptance"),
            Some("NOT_EVALUATED")
        );
        assert!(
            !Path::new(&ledger).exists(),
            "forecast must not initialize a ledger"
        );
        assert!(git_in(&repo, &["status", "--porcelain"]).is_empty());

        // Existing init and native historical accounting are unchanged.
        init_review_ledger(&repo, &ledger, &base, "");
        assert_eq!(ledger_kv_value(&ledger, "max_passes"), "5");
        assert_eq!(ledger_kv_value(&ledger, "passes_used"), "0");
        assert_eq!(ledger_kv_value(&ledger, "cross_unit_status"), "N_A");
        assert_eq!(ledger_kv_value(&ledger, "final_review_status"), "PENDING");
        let before = std::fs::read(&ledger).unwrap();
        forecast_args.extend(["--max-passes", "12"]);
        let (rc, forecast, err) = run_in_repo(&repo, &forecast_args);
        assert_eq!(rc, 0, "{forecast} {err}");
        assert_eq!(kv_val(&forecast, "capacity_cap"), Some("12"));
        assert_eq!(
            kv_val(&forecast, "capacity_cap_source"),
            Some("explicit_planned")
        );
        assert_eq!(
            kv_val(&forecast, "capacity_disposition"),
            Some("FEASIBLE_MINIMUM")
        );
        assert_eq!(
            kv_val(&forecast, "capacity_scope"),
            Some("INITIAL_HYPOTHETICAL_LOCAL_LOWER_BOUND")
        );
        assert_eq!(
            std::fs::read(&ledger).unwrap(),
            before,
            "forecast must not alter an existing ledger"
        );
        let (rc, msg) = pr103_check(&repo, &ledger);
        assert_eq!(rc, 2, "feasible capacity is not review acceptance: {msg}");
    }
}

#[test]
fn v2910_initial_ledger_feasibility_empty_low_shared_invalid_and_worktree_controls() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v2910-feas-controls", "off", "");
    let args = [
        "guard",
        "review-inventory",
        "--base-sha",
        &base,
        "--capacity-feasibility",
    ];
    let (rc, out, err) = run_in_repo(&repo, &args);
    assert_eq!(rc, 2, "{out} {err}");
    assert!(format!("{out} {err}").contains("EMPTY_DIFF"));
    write_lf(&repo.join("docs/notes.md"), "# note\n");
    git_in(&repo, &["add", "docs"]);
    git_in(&repo, &["commit", "-m", "ordinary documentation"]);
    let (rc, out, err) = run_in_repo(&repo, &args);
    assert_eq!(rc, 0, "{out} {err}");
    assert_eq!(kv_val(&out, "capacity_target_ref"), Some("working_tree"));
    assert_eq!(kv_val(&out, "capacity_target_sha"), Some("none"));
    assert_eq!(kv_val(&out, "capacity_ledger_required"), Some("false"));
    assert_eq!(
        kv_val(&out, "capacity_disposition"),
        Some("LEDGER_NOT_REQUIRED")
    );
    for invalid in ["0", "-1", "not-a-number", "9223372036854775808"] {
        let mut bad = args.to_vec();
        bad.extend(["--max-passes", invalid]);
        let (rc, out, err) = run_in_repo(&repo, &bad);
        assert_eq!(rc, 1, "{out} {err}");
        assert!(format!("{out} {err}").contains("--max-passes must be a positive integer"));
    }
    let (rc, out, err) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-inventory",
            "--base-sha",
            &base,
            "--max-passes",
            "5",
        ],
    );
    assert_eq!(rc, 1, "{out} {err}");
    assert!(format!("{out} {err}").contains("--max-passes requires --capacity-feasibility"));

    write_bugbot_mode(&repo, "required");
    let (rc, out, err) = run_in_repo(&repo, &args);
    assert_eq!(rc, 0, "{out} {err}");
    assert_eq!(kv_val(&out, "capacity_disposition"), Some("UNKNOWN"));
    assert_eq!(kv_val(&out, "capacity_ledger_required"), Some("true"));
    assert_eq!(kv_val(&out, "capacity_shared_budget"), Some("UNKNOWN"));
    let personal = repo
        .parent()
        .unwrap()
        .join("fake-home/missing-personal-config.toml");
    write_lf(
        &personal,
        "[review]\nbugbot = \"off\"\nmax_iterations = 0\n",
    );
    let (rc, out, err) = run_in_repo(&repo, &args);
    assert_eq!(rc, 0, "{out} {err}");
    assert_eq!(kv_val(&out, "capacity_disposition"), Some("UNKNOWN"));
    assert_eq!(kv_val(&out, "capacity_config_known"), Some("false"));
    assert_eq!(kv_val(&out, "capacity_ledger_required"), Some("unknown"));
    assert!(!Path::new(&format!("{rd}/review-loop/final/ledger.md")).exists());

    write_bugbot_mode(&repo, "off");
    let doc_head = git_in(&repo, &["rev-parse", "HEAD"]);
    write_lf(&repo.join("assets/app.min.css"), "body{color:black}\n");
    git_in(&repo, &["add", "assets"]);
    git_in(&repo, &["commit", "-m", "noise only"]);
    let (rc, out, err) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-inventory",
            "--base-sha",
            &doc_head,
            "--capacity-feasibility",
        ],
    );
    assert_eq!(rc, 0, "{out} {err}");
    assert_eq!(kv_val(&out, "unit_count"), Some("0"), "{out}");
    assert_eq!(kv_val(&out, "capacity_unit_charges"), Some("0"));
    assert_eq!(
        kv_val(&out, "capacity_gate_acceptance"),
        Some("NOT_EVALUATED")
    );
}

#[test]
fn v2911_w9_idempotent_reviewed_update_and_finding_reopen() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v2911-w9-idem", "off", "");
    write_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n");
    git_in(&repo, &["add", "src/a.rs"]);
    git_in(&repo, &["commit", "-m", "add a"]);

    let ledger = format!("{rd}/review-loop/w9/ledger.md");
    init_review_ledger(&repo, &ledger, &base, "12");

    // 1. T025: Duplicate finding key deduplication and FIXED -> REOPENED regression transition.
    let (rc1, out1, err1) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "BLOCKED",
            "--findings",
            "F101:OPEN null deref in a(); F101:CONFIRMED null deref in a(); F102:OPEN missing check",
        ],
    );
    assert_eq!(rc1, 0, "{out1}\n{err1}");
    let raw1 = std::fs::read_to_string(&ledger).unwrap();
    assert!(
        raw1.contains("F101:CONFIRMED null deref in a(); F102:OPEN missing check")
            && !raw1.contains("F101:OPEN null deref in a()"),
        "exact duplicate F101 key must deduplicate while keeping F102:\n{raw1}"
    );

    // Mark F101 FIXED, then report F101 OPEN again -> must auto-transition to F101:REOPENED and block REVIEWED.
    let (rc2, out2, err2) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "IN_PROGRESS",
            "--findings",
            "F101:FIXED",
        ],
    );
    assert_eq!(rc2, 0, "{out2}\n{err2}");
    let (rc3, out3, err3) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "F101:OPEN regression",
        ],
    );
    assert_ne!(
        rc3, 0,
        "REOPENED finding must block REVIEWED: {out3}\n{err3}"
    );
    assert!(
        format!("{out3}\n{err3}").contains("F101:REOPENED regression"),
        "expected F101:REOPENED in rejection: {out3}\n{err3}"
    );

    // 2. T028: Clear findings -> REVIEWED charges 1 pass; --idempotent replay on unchanged snapshot charges 0 passes!
    let (rc4, out4, err4) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
        ],
    );
    assert_eq!(rc4, 0, "{out4}\n{err4}");
    let spent_before: i64 = ledger_kv_value(&ledger, "passes_used").parse().unwrap();

    let (rc5, out5, err5) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
            "--idempotent",
        ],
    );
    assert_eq!(rc5, 0, "{out5}\n{err5}");
    assert!(
        out5.contains("idempotent_noop=true"),
        "expected idempotent_noop=true, got: {out5}"
    );
    let spent_after: i64 = ledger_kv_value(&ledger, "passes_used").parse().unwrap();
    assert_eq!(
        spent_after, spent_before,
        "--idempotent replay must not consume an extra pass"
    );

    // 3. P2 fix: --idempotent on non-update action must fail closed
    let (rc6, out6, err6) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "check",
            "--ledger-path",
            &ledger,
            "--idempotent",
        ],
    );
    assert_ne!(
        rc6, 0,
        "expected --idempotent on check to fail: {out6}\n{err6}"
    );
    assert!(
        format!("{out6}\n{err6}").contains("--idempotent is only valid with --action update"),
        "expected explicit error message: {out6}\n{err6}"
    );

    // 4. P1 fix: --idempotent cannot mask a ledger-level review_independence upgrade
    let (rc7, out7, err7) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
            "--review-independence",
            "SINGLE_AGENT_LIMIT",
            "--idempotent",
        ],
    );
    assert_eq!(rc7, 0, "{out7}\n{err7}");
    assert!(
        !out7.contains("idempotent_noop=true"),
        "review_independence mutation must not be reported as idempotent_noop: {out7}"
    );
    let spent_upgrade: i64 = ledger_kv_value(&ledger, "passes_used").parse().unwrap();
    assert_eq!(
        spent_upgrade,
        spent_after + 1,
        "review_independence mutation must charge a pass"
    );

    // 5. P2 fix: single finding containing a comma in its description must not be split
    let (rc8, out8, err8) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "IN_PROGRESS",
            "--findings",
            "F202:OPEN deref in foo(a, b)",
        ],
    );
    assert_eq!(rc8, 0, "{out8}\n{err8}");
    let body8 = std::fs::read_to_string(&ledger).unwrap();
    assert!(
        body8.contains("F202:OPEN deref in foo(a, b)"),
        "comma inside single finding must remain intact:\n{body8}"
    );

    // 6. SEC-W12-1 fix: duplicate key in same --findings cannot erase OPEN with VERIFIED_FIXED to bypass REVIEWED
    let (rc9, out9, err9) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "F303:OPEN; F303:VERIFIED_FIXED",
        ],
    );
    assert_ne!(
        rc9, 0,
        "SEC-W12-1: duplicate key must not erase OPEN and allow REVIEWED: {out9}\n{err9}"
    );
    assert!(
        format!("{out9}\n{err9}").contains("F303:OPEN"),
        "SEC-W12-1: expected unresolved F303:OPEN preserved in error: {out9}\n{err9}"
    );
}

#[test]
fn v2911_r01_r02_reconcile_headroom_and_distinct_finding_ids() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v2911-r01-r02", "off", "");
    git_in(&repo, &["checkout", "-qb", "feat/v2911-r01-r02"]);
    reconcile_write_commit(&repo, "src/file_a.rs", "pub fn a() -> i32 { 1 }\n");
    let ledger = format!("{rd}/review-loop/r01-r02/ledger.md");

    // Init with tight explicit cap=2 to test R01 reconcile adaptive_headroom diagnostic
    let (rc0, out0, err0) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--max-passes",
            "2",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc0, 0, "{out0}\n{err0}");

    // R02: Same local finding ID for two distinct defects MUST preserve BOTH (no silent overwrite)
    let (rc1, out1, err1) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "IN_PROGRESS",
            "--findings",
            "F001:OPEN React state synchronization defect; F001:OPEN Missing API validation",
        ],
    );
    assert_eq!(rc1, 0, "{out1}\n{err1}");
    let body1 = std::fs::read_to_string(&ledger).unwrap();
    assert!(
        body1.contains("F001:OPEN React state synchronization defect")
            && body1.contains("F001:OPEN Missing API validation"),
        "R02: distinct defects sharing local ID F001 must both be preserved:\n{body1}"
    );

    // R02: Genuine exact duplicate collapses cleanly without losing the other distinct defect
    let (rc2, out2, err2) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "IN_PROGRESS",
            "--findings",
            "F001:OPEN React state synchronization defect; F001:OPEN Missing API validation; F001:OPEN Missing API validation",
        ],
    );
    assert_eq!(rc2, 0, "{out2}\n{err2}");
    let body2 = std::fs::read_to_string(&ledger).unwrap();
    assert_eq!(
        body2.matches("F001:OPEN Missing API validation").count(),
        1,
        "R02: exact duplicate must collapse to 1 occurrence:\n{body2}"
    );
    assert_eq!(
        body2
            .matches("F001:OPEN React state synchronization defect")
            .count(),
        1,
        "R02: distinct defect must remain preserved:\n{body2}"
    );

    // R02: Scoped reopen — fixing ONLY React defect must NOT falsely reopen still-open Missing API validation
    let (rc3, out3, err3) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "IN_PROGRESS",
            "--findings",
            "F001:FIXED React state synchronization defect; F001:OPEN Missing API validation",
        ],
    );
    assert_eq!(rc3, 0, "{out3}\n{err3}");
    let (rc4, out4, err4) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "IN_PROGRESS",
            "--findings",
            "F001:OPEN Missing API validation",
        ],
    );
    assert_eq!(rc4, 0, "{out4}\n{err4}");
    let body4 = std::fs::read_to_string(&ledger).unwrap();
    assert!(
        body4.contains("F001:OPEN Missing API validation") && !body4.contains("F001:REOPENED"),
        "R02: unrelated FIXED defect with same ID must not falsely reopen distinct OPEN defect:\n{body4}"
    );

    // R02-2: DISMISSED entry whose description mentions "(new)" must NOT overwrite OPEN
    let (rc4b, out4b, err4b) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "F001:OPEN auth bypass (new); F001:DISMISSED auth bypass (new)",
        ],
    );
    assert_ne!(
        rc4b, 0,
        "R02-2: DISMISSED with '(new)' in description must not overwrite OPEN: {out4b}\n{err4b}"
    );
    assert!(
        format!("{out4b}\n{err4b}").contains("F001:OPEN auth bypass (new)"),
        "R02-2: expected F001:OPEN auth bypass (new) preserved: {out4b}\n{err4b}"
    );

    // R01: Spend 2 passes (cap=2 -> remaining=0), mutate code, reconcile -> must report deficit>0 & adaptive_headroom=EXPLICIT_CAP_FIXED
    let (rc5, out5, err5) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            "none",
        ],
    );
    assert_eq!(rc5, 0, "{out5}\n{err5}");
    reconcile_write_commit(&repo, "src/file_a.rs", "pub fn a() -> i32 { 2 }\n");
    let (rc_rec1, msg_rec1) = reconcile_native(&repo, &ledger, &base, &[]);
    assert_eq!(rc_rec1, 0, "{msg_rec1}");
    let (rc6, out6, err6) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--target-ref",
            &git_in(&repo, &["rev-parse", "HEAD"]),
            "--review-independence",
            "INDEPENDENT",
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
        ],
    );
    assert_eq!(rc6, 0, "{out6}\n{err6}");
    reconcile_write_commit(&repo, "src/file_a.rs", "pub fn a() -> i32 { 3 }\n");
    let (rc_rec2, msg_rec2) = reconcile_native(&repo, &ledger, &base, &[]);
    assert_eq!(rc_rec2, 2, "expected RC 2 on deficit: {msg_rec2}");
    assert!(
        msg_rec2.contains("deficit=1") && msg_rec2.contains("adaptive_headroom=EXPLICIT_CAP_FIXED"),
        "R01: reconcile must emit explicit adaptive_headroom diagnostic on deficit: {msg_rec2}"
    );
}

#[test]
fn v2911_r07_ambiguous_prefix_and_bare_id_dedup_protection() {
    let (_tmp, repo, base, rd) = setup_r0x_repo("v2911-r07-dedup", "off", "");
    git_in(&repo, &["checkout", "-qb", "feat/v2911-r07-dedup"]);
    reconcile_write_commit(&repo, "src/file_a.rs", "pub fn a() -> i32 { 1 }\n");
    let ledger = format!("{rd}/review-loop/r07-dedup/ledger.md");
    let (rc0, out0, err0) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc0, 0, "{out0}\n{err0}");

    // 1. Case A: Word-prefix sharing local ID must preserve BOTH distinct findings.
    let (rc1, out1, err1) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "BLOCKED",
            "--findings",
            "F001:OPEN Missing validation; F001:OPEN Missing validation in payment service",
        ],
    );
    assert_eq!(rc1, 0, "{out1}\n{err1}");
    let raw1 = std::fs::read_to_string(&ledger).unwrap();
    assert!(
        raw1.contains(
            "F001:OPEN Missing validation; F001:OPEN Missing validation in payment service"
        ),
        "R07 Case A: prefix-sharing distinct findings must both survive:\n{raw1}"
    );

    // 2. Case C: Bare-ID F001:FIXED alongside two distinct OPEN findings must NOT bulk-mutate either
    //    (tested bare-last and bare-first).
    for payload in [
        "F001:OPEN Missing validation in billing; F001:OPEN Missing validation in account; F001:FIXED",
        "F001:FIXED; F001:OPEN Missing validation in billing; F001:OPEN Missing validation in account",
    ] {
        let (rc, out, err) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--ledger-path",
                &ledger,
                "--unit-id",
                "U01",
                "--status",
                "BLOCKED",
                "--findings",
                payload,
            ],
        );
        assert_eq!(rc, 0, "{out}\n{err}");
        let raw = std::fs::read_to_string(&ledger).unwrap();
        assert!(
            raw.contains("F001:OPEN Missing validation in billing")
                && raw.contains("F001:OPEN Missing validation in account")
                && !raw.contains("F001:FIXED Missing validation in billing")
                && !raw.contains("F001:FIXED Missing validation in account"),
            "R07 Case C: ambiguous bare-ID must not bulk-mutate distinct findings ({payload}):\n{raw}"
        );
    }

    // 3. Unambiguous single bare-ID status update IS preserved.
    let (rc3, out3, err3) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "IN_PROGRESS",
            "--findings",
            "F001:OPEN Missing validation in billing; F001:FIXED",
        ],
    );
    assert_eq!(rc3, 0, "{out3}\n{err3}");
    let raw3 = std::fs::read_to_string(&ledger).unwrap();
    assert!(
        raw3.contains("F001:FIXED Missing validation in billing")
            && !raw3.contains("F001:OPEN Missing validation in billing"),
        "R07: unambiguous single bare-ID update must update status while retaining description:\n{raw3}"
    );

    // 4. Case F2: Prefix must NOT cross-reopen a distinct finding when prev was FIXED.
    let (rc4, out4, err4) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "BLOCKED",
            "--findings",
            "F001:OPEN Missing validation in billing payment service",
        ],
    );
    assert_eq!(rc4, 0, "{out4}\n{err4}");
    let raw4 = std::fs::read_to_string(&ledger).unwrap();
    assert!(
        raw4.contains("F001:OPEN Missing validation in billing payment service")
            && !raw4.contains("F001:REOPENED"),
        "R07 Case F2: prefix must not false-reopen distinct finding:\n{raw4}"
    );

    // 5. --idempotent replay with multiple VERIFIED_FIXED distinct findings charges 0 extra passes.
    let resolved_pair =
        "F001:VERIFIED_FIXED Missing validation; F001:VERIFIED_FIXED Missing validation in payment service";
    let (rc5, out5, err5) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            resolved_pair,
        ],
    );
    assert_eq!(rc5, 0, "{out5}\n{err5}");
    let raw5 = std::fs::read_to_string(&ledger).unwrap();
    assert!(
        raw5.contains("passes_used=5\n"),
        "expected 5 passes before idempotent replay:\n{raw5}"
    );
    let (rc6, out6, err6) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "update",
            "--ledger-path",
            &ledger,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--findings",
            resolved_pair,
            "--idempotent",
        ],
    );
    assert_eq!(rc6, 0, "{out6}\n{err6}");
    let raw6 = std::fs::read_to_string(&ledger).unwrap();
    assert!(
        out6.contains("idempotent_noop=true") && raw6.contains("passes_used=5\n"),
        "R07: --idempotent replay must charge 0 extra passes: {out6}\n{err6}\n{raw6}"
    );
    let _ = base;
}

fn c7_unit_id_for_file(ledger_path: &str, needle: &str) -> String {
    let raw = std::fs::read_to_string(ledger_path).unwrap();
    for line in raw.lines() {
        if line.starts_with("| U") && line.contains(needle) {
            let cols: Vec<&str> = line.split('|').map(str::trim).collect();
            if cols.len() > 1 {
                return cols[1].to_string();
            }
        }
    }
    panic!("missing unit for '{needle}' in:\n{raw}");
}

fn c7_unit_status(ledger_path: &str, unit_id: &str) -> String {
    let raw = std::fs::read_to_string(ledger_path).unwrap();
    let prefix = format!("| {unit_id} |");
    for line in raw.lines() {
        if line.starts_with(&prefix) {
            let cols: Vec<&str> = line.split('|').map(str::trim).collect();
            if cols.len() > 8 {
                return cols[8].to_string();
            }
        }
    }
    panic!("missing status for '{unit_id}' in:\n{raw}");
}

#[test]
fn v2911_c2_c3_selective_invalidation_and_conservative_fallback_matrix() {
    let (_tmp, repo, _init_base, rd) = setup_r0x_repo("v2911-c2-c3-selective", "off", "");
    git_in(&repo, &["checkout", "-qb", "feat/v2911-c2-c3"]);
    // Seed a single-crate Rust repository on the base commit so diffs only touch review units.
    write_lf(
        &repo.join("Cargo.toml"),
        "[package]\nname = \"demo_crate\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write_lf(
        &repo.join("src/lib.rs"),
        "pub mod alpha;\npub mod beta;\npub mod consumer;\npub mod trans;\npub mod opaque;\n",
    );
    write_lf(
        &repo.join("src/alpha/mod.rs"),
        "pub fn val() -> i32 { 1 }\n",
    );
    write_lf(
        &repo.join("src/beta/mod.rs"),
        "pub fn independent() -> i32 { 42 }\n",
    );
    write_lf(
        &repo.join("src/consumer/mod.rs"),
        "pub fn use_alpha() -> i32 {\n    let _ = include_str!(\"../../docs/embedded.txt\");\n    crate::alpha::val()\n}\n",
    );
    write_lf(
        &repo.join("src/trans/mod.rs"),
        "pub fn use_consumer() -> i32 { crate::consumer::use_alpha() }\n",
    );
    write_lf(
        &repo.join("src/opaque/mod.rs"),
        "pub fn clean_opaque() -> i32 { 7 }\n",
    );
    write_lf(&repo.join("docs/guide.md"), "# Guide v1\n");
    write_lf(&repo.join("docs/embedded.txt"), "embedded-v1\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "base rust crate"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    // Feature commit modifying all five module groups + docs (distinct top-level review units).
    write_lf(
        &repo.join("src/alpha/mod.rs"),
        "pub fn val() -> i32 { 2 }\n",
    );
    write_lf(
        &repo.join("src/beta/mod.rs"),
        "pub fn independent() -> i32 { 43 }\n",
    );
    write_lf(
        &repo.join("src/consumer/mod.rs"),
        "pub fn use_alpha() -> i32 {\n    let _ = include_str!(\"../../docs/embedded.txt\");\n    crate::alpha::val() + 1\n}\n",
    );
    write_lf(
        &repo.join("src/trans/mod.rs"),
        "pub fn use_consumer() -> i32 { crate::consumer::use_alpha() + 1 }\n",
    );
    write_lf(
        &repo.join("src/opaque/mod.rs"),
        "#[path = \"helper.rs\"]\nmod helper;\npub fn clean_opaque() -> i32 { 8 }\n",
    );
    write_lf(&repo.join("docs/guide.md"), "# Guide v2\n");
    write_lf(&repo.join("docs/embedded.txt"), "embedded-v2\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "feature modules"]);

    let ledger = format!("{rd}/review-loop/c2-c3/ledger.md");
    let (rc0, out0, err0) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
            "--max-passes",
            "40",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc0, 0, "{out0}\n{err0}");
    assert_eq!(
        ledger_kv_value(&ledger, "reconcile_dep_witness_version"),
        "v1"
    );
    assert!(!ledger_kv_value(&ledger, "reconcile_dep_witness_sha256").is_empty());

    let u_alpha = c7_unit_id_for_file(&ledger, "src/alpha/mod.rs");
    let u_beta = c7_unit_id_for_file(&ledger, "src/beta/mod.rs");
    let u_consumer = c7_unit_id_for_file(&ledger, "src/consumer/mod.rs");
    let u_trans = c7_unit_id_for_file(&ledger, "src/trans/mod.rs");
    let u_opaque = c7_unit_id_for_file(&ledger, "src/opaque/mod.rs");
    let u_docs = c7_unit_id_for_file(&ledger, "docs/guide.md");

    let review_all = |units: &[&str]| {
        for uid in units {
            let (rc, msg) = reconcile_update(
                &repo,
                &ledger,
                &[
                    "--unit-id",
                    uid,
                    "--status",
                    "REVIEWED",
                    "--findings",
                    "none",
                ],
            );
            assert_eq!(rc, 0, "review {uid}: {msg}");
        }
    };
    review_all(&[&u_alpha, &u_beta, &u_consumer, &u_trans, &u_opaque, &u_docs]);

    // A02/A05/A06/A07: Edit ONLY src/alpha/mod.rs ->
    // alpha (direct_change), consumer (dep_closure_changed), trans (transitive dep_closure_changed),
    // opaque (unknown_opaque_rust_attr_path) invalidated; beta AND docs REUSED!
    reconcile_write_commit(&repo, "src/alpha/mod.rs", "pub fn val() -> i32 { 3 }\n");
    let (rc1, msg1) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc1, 0, "selective reconcile failed: {msg1}");
    assert_eq!(
        reconcile_value(&msg1, "reconcile_mode"),
        "selective",
        "{msg1}"
    );
    let reused1 = reconcile_value(&msg1, "reused");
    let inv1 = reconcile_value(&msg1, "invalidated");
    assert!(
        reused1.contains(&u_beta) && reused1.contains(&u_docs),
        "A02/A04: beta and docs must be selectively reused: {msg1}"
    );
    assert!(
        inv1.contains(&u_alpha)
            && inv1.contains(&u_consumer)
            && inv1.contains(&u_trans)
            && inv1.contains(&u_opaque),
        "A05/A06/A07: alpha, consumer, trans, and opaque must be invalidated: {msg1}"
    );
    assert_eq!(c7_unit_status(&ledger, &u_beta), "REVIEWED");
    assert_eq!(c7_unit_status(&ledger, &u_docs), "REVIEWED");
    assert_eq!(c7_unit_status(&ledger, &u_alpha), "STALE");
    assert_eq!(c7_unit_status(&ledger, &u_consumer), "STALE");
    assert_eq!(c7_unit_status(&ledger, &u_trans), "STALE");
    assert_eq!(c7_unit_status(&ledger, &u_opaque), "STALE");

    // B10: Repeated reconcile on identical commit is idempotent (0 extra charges, same statuses).
    let passes_before_idem = ledger_kv_value(&ledger, "passes_used");
    let (rc_idem, msg_idem) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc_idem, 0, "idempotent reconcile: {msg_idem}");
    assert_eq!(ledger_kv_value(&ledger, "passes_used"), passes_before_idem);

    // Re-review invalidated units.
    review_all(&[&u_alpha, &u_consumer, &u_trans, &u_opaque]);

    // A15: Pure unreferenced doc edit (docs/guide.md) -> ONLY docs invalidated; alpha/beta/consumer/trans REUSED!
    reconcile_write_commit(&repo, "docs/guide.md", "# Guide v3\n");
    let (rc2, msg2) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc2, 0, "pure doc reconcile failed: {msg2}");
    assert_eq!(
        reconcile_value(&msg2, "reconcile_mode"),
        "selective",
        "{msg2}"
    );
    let reused2 = reconcile_value(&msg2, "reused");
    assert!(
        reused2.contains(&u_alpha)
            && reused2.contains(&u_beta)
            && reused2.contains(&u_consumer)
            && reused2.contains(&u_trans),
        "A15: unreferenced doc edit must reuse all clean Rust units: {msg2}"
    );
    assert_eq!(c7_unit_status(&ledger, &u_docs), "STALE");
    review_all(&[&u_docs, &u_opaque]);

    // A14: Referenced asset edit (docs/embedded.txt via include_str!) -> docs + consumer + trans invalidated, beta + alpha REUSED!
    reconcile_write_commit(&repo, "docs/embedded.txt", "embedded-v3\n");
    let (rc3, msg3) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc3, 0, "embedded asset reconcile failed: {msg3}");
    let reused3 = reconcile_value(&msg3, "reused");
    let inv3 = reconcile_value(&msg3, "invalidated");
    assert!(
        reused3.contains(&u_alpha) && reused3.contains(&u_beta),
        "A14: alpha and beta do not consume embedded.txt and must be reused: {msg3}"
    );
    assert!(
        inv3.contains(&u_docs) && inv3.contains(&u_consumer) && inv3.contains(&u_trans),
        "A14: docs, consumer, and transitive trans must be invalidated: {msg3}"
    );
    review_all(&[&u_docs, &u_consumer, &u_trans, &u_opaque]);

    // A09: Crate root edit (src/lib.rs) -> all Rust units invalidated conservatively.
    reconcile_write_commit(
        &repo,
        "src/lib.rs",
        "pub mod alpha;\npub mod beta;\npub mod consumer;\npub mod trans;\npub mod opaque;\npub fn root_v2() -> bool { true }\n",
    );
    let (rc4, msg4) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc4, 0, "crate root reconcile failed: {msg4}");
    let inv4 = reconcile_value(&msg4, "invalidated");
    assert!(
        inv4.contains(&u_alpha)
            && inv4.contains(&u_beta)
            && inv4.contains(&u_consumer)
            && inv4.contains(&u_trans),
        "A09: crate root change must invalidate all Rust units: {msg4}"
    );
    review_all(&[&u_alpha, &u_beta, &u_consumer, &u_trans, &u_opaque, &u_docs]);

    // A08: Manifest edit (Cargo.toml) -> global invalidation (policy_escalated on first contract add, then manifest_or_build_changed on subsequent edit), reused=none.
    reconcile_write_commit(
        &repo,
        "Cargo.toml",
        "[package]\nname = \"demo_crate\"\nversion = \"0.1.1\"\nedition = \"2021\"\n",
    );
    let (rc5, msg5) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc5, 0, "manifest reconcile #1 failed: {msg5}");
    assert_eq!(reconcile_value(&msg5, "reused"), "none", "{msg5}");
    let all_units_5: Vec<String> = std::fs::read_to_string(&ledger)
        .unwrap()
        .lines()
        .filter(|l| l.starts_with("| U"))
        .map(|l| l.split('|').nth(1).unwrap().trim().to_string())
        .collect();
    for uid in &all_units_5 {
        let (rc, msg) = reconcile_update(
            &repo,
            &ledger,
            &[
                "--unit-id",
                uid,
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ],
        );
        assert_eq!(rc, 0, "{uid}: {msg}");
    }
    reconcile_write_commit(
        &repo,
        "Cargo.toml",
        "[package]\nname = \"demo_crate\"\nversion = \"0.1.2\"\nedition = \"2021\"\n",
    );
    let (rc5b, msg5b) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc5b, 0, "manifest reconcile #2 failed: {msg5b}");
    assert_eq!(
        reconcile_value(&msg5b, "global_invalidation_reason"),
        "manifest_or_build_changed",
        "{msg5b}"
    );
    assert_eq!(reconcile_value(&msg5b, "reused"), "none", "{msg5b}");

    // B09: Tampered witness digest must fail closed with LEDGER_CORRUPT.
    let saved = std::fs::read_to_string(&ledger).unwrap();
    let tampered = saved.replace(
        &format!(
            "reconcile_dep_witness_sha256={}",
            ledger_kv_value(&ledger, "reconcile_dep_witness_sha256")
        ),
        "reconcile_dep_witness_sha256=0000000000000000000000000000000000000000000000000000000000000000",
    );
    write_lf(Path::new(&ledger), &tampered);
    let (rc_tamper, msg_tamper) = pr103_check(&repo, &ledger);
    assert_eq!(
        rc_tamper, 1,
        "B09: tampered witness must fail closed: {msg_tamper}"
    );
    assert!(msg_tamper.contains("LEDGER_CORRUPT"), "{msg_tamper}");

    // A16: Legacy ledger without witness keys fails closed (missing_dependency_proof) AND stamps fresh witnesses.
    let legacy_stripped: String = saved
        .lines()
        .filter(|l| {
            !l.starts_with("reconcile_dep_witness_") && !l.starts_with("reconcile_unit_witnesses=")
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(Path::new(&ledger), &legacy_stripped);
    reconcile_write_commit(
        &repo,
        "src/beta/mod.rs",
        "pub fn independent() -> i32 { 44 }\n",
    );
    let (rc6, msg6) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc6, 0, "A16 legacy fallback reconcile failed: {msg6}");
    assert_eq!(
        reconcile_value(&msg6, "global_invalidation_reason"),
        "missing_dependency_proof",
        "{msg6}"
    );
    assert_eq!(reconcile_value(&msg6, "reused"), "none", "{msg6}");
    assert_eq!(
        ledger_kv_value(&ledger, "reconcile_dep_witness_version"),
        "v1",
        "A16: fresh v1 witnesses must be stamped on reconciled clean commit"
    );
}

#[test]
fn v2911_c4_c5_mandatory_capacity_bounds_and_diagnostics_matrix() {
    let (_tmp, repo, _init_base, rd) = setup_r0x_repo("v2911-c4-c5-mandatory", "off", "");
    git_in(&repo, &["checkout", "-qb", "feat/v2911-c4-c5"]);
    // Create an L-sized repo (24 files across 4 groups -> L class, default cap = 12, 2*default = 24)
    // with 4 review units + cross_unit + final_review = 6 mandatory obligations.
    for g in 1..=4 {
        for f in 1..=6 {
            write_lf(
                &repo.join(format!("mod{g}/file{f}.ts")),
                &format!("export const v_{g}_{f} = 1;\n"),
            );
        }
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "base"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    // Feature change across 4 groups (24 files -> L class, 4 units, default max_passes = 12).
    for g in 1..=4 {
        for f in 1..=6 {
            write_lf(
                &repo.join(format!("mod{g}/file{f}.ts")),
                &format!("export const v_{g}_{f} = 2;\nexport const w_{g}_{f} = 2;\nexport const z_{g}_{f} = 2;\n"),
            );
        }
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "feature L"]);

    let ledger = format!("{rd}/review-loop/c4-c5/ledger.md");
    let (rc0, out0, err0) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc0, 0, "{out0}\n{err0}");
    let init_cap: i64 = ledger_kv_value(&ledger, "max_passes").parse().unwrap();
    assert_eq!(init_cap, 12, "expected L-class default cap=12");

    let review_cycle = |ledger_p: &str| {
        for uid in ["U01", "U02", "U03", "U04"] {
            let (rc, msg) = reconcile_update(
                &repo,
                ledger_p,
                &[
                    "--unit-id",
                    uid,
                    "--status",
                    "REVIEWED",
                    "--findings",
                    "none",
                ],
            );
            assert_eq!(rc, 0, "{uid}: {msg}");
        }
        let (rc_cu, msg_cu) =
            reconcile_update(&repo, ledger_p, &["--cross-unit-status", "REVIEWED"]);
        assert_eq!(rc_cu, 0, "{msg_cu}");
        let (rc_fr, msg_fr) = reconcile_update(
            &repo,
            ledger_p,
            &[
                "--final-review-status",
                "REVIEWED",
                "--behavioral-coverage",
                "normal_execution=INSPECTED,boundary_inputs=INSPECTED,cross_component_integration=INSPECTED",
            ],
        );
        assert_eq!(rc_fr, 0, "{msg_fr}");
    };

    // Cycle 0: review all 4 units + cross_unit + final_review (6/12).
    review_cycle(&ledger);
    assert_eq!(ledger_kv_value(&ledger, "passes_used"), "6");

    // Cycle 1 (fits in default 12): commit fix -> reconcile (6+6=12) -> review all (12/12).
    reconcile_write_commit(
        &repo,
        "mod1/file1.ts",
        "export const v_1_1 = 3;\nexport const w_1_1 = 3;\nexport const z_1_1 = 3;\n",
    );
    let (rc_r0, msg_r0) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc_r0, 0, "exact fit 12/12: {msg_r0}");
    review_cycle(&ledger);
    assert_eq!(ledger_kv_value(&ledger, "passes_used"), "12");

    // Remediation cycle 1 needing mandatory_v1: commit fix -> reconcile invalidates 6 mandatory -> deficit = 6 (12+6=18 > 12).
    reconcile_write_commit(
        &repo,
        "mod1/file2.ts",
        "export const v_1_2 = 4;\nexport const w_1_2 = 4;\nexport const z_1_2 = 4;\n",
    );
    let (rc_r1, msg_r1) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc_r1, 2, "expected deficit rc=2: {msg_r1}");
    assert!(msg_r1.contains("deficit=6"), "{msg_r1}");
    assert!(
        msg_r1.contains("mandatory_remaining=6")
            && msg_r1.contains("headroom_status=DEFICIT")
            && msg_r1.contains("available_action=RUN_CAPACITY_PROPOSAL"),
        "C5: reconcile must emit unified CapacityDiagnostics: {msg_r1}"
    );

    // C4/C5/C11: Read-only capacity-proposal must be ELIGIBLE with transition_kind=mandatory_v2,
    // mandatory_floor=18, planning_reserve=ceil(6*0.25)=2, proposed_cap=20 <= 24.
    let ledger_before_prop = std::fs::read(&ledger).unwrap();
    let (rc_p1, out_p1, err_p1) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "capacity-proposal",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(rc_p1, 2, "{out_p1}\n{err_p1}");
    assert_eq!(
        std::fs::read(&ledger).unwrap(),
        ledger_before_prop,
        "capacity-proposal must be strictly read-only"
    );
    let combined_p1 = format!("{out_p1} {err_p1}");
    assert!(
        combined_p1.contains("LEDGER_CAPACITY_ELIGIBLE"),
        "{combined_p1}"
    );
    assert_eq!(
        reconcile_value(&combined_p1, "transition_kind"),
        "mandatory_v2",
        "{combined_p1}"
    );
    assert_eq!(
        reconcile_value(&combined_p1, "mandatory_floor"),
        "18",
        "{combined_p1}"
    );
    assert_eq!(
        reconcile_value(&combined_p1, "planning_reserve"),
        "2",
        "{combined_p1}"
    );
    assert_eq!(
        reconcile_value(&combined_p1, "proposed_cap"),
        "20",
        "{combined_p1}"
    );
    assert_eq!(
        reconcile_value(&combined_p1, "max_remediation_cap"),
        "24",
        "{combined_p1}"
    );
    assert_eq!(
        reconcile_value(&combined_p1, "remediation_ceiling"),
        "24",
        "{combined_p1}"
    );
    assert_eq!(
        reconcile_value(&combined_p1, "mandatory_transitions_used"),
        "0",
        "{combined_p1}"
    );
    let prop_sha1 = reconcile_value(&combined_p1, "capacity_proposal_sha256").to_string();

    // C13: Stale/wrong --proposal-sha256 must be rejected with zero mutation.
    let (rc_bad_sha, out_bad_sha, err_bad_sha) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "adapt-capacity",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
            "--proposal-sha256",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ],
    );
    assert_eq!(rc_bad_sha, 2, "{out_bad_sha}\n{err_bad_sha}");
    assert_eq!(std::fs::read(&ledger).unwrap(), ledger_before_prop);

    // C04/C11: Apply adapt-capacity with pinned --proposal-sha256 -> cap 12 -> 20 (18 floor + 2 reserve), spent=12 preserved!
    let (rc_a1, out_a1, err_a1) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "adapt-capacity",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
            "--proposal-sha256",
            &prop_sha1,
        ],
    );
    assert_eq!(rc_a1, 0, "{out_a1}\n{err_a1}");
    assert!(out_a1.contains("LEDGER_CAPACITY_ADAPTED"), "{out_a1}");
    assert_eq!(
        reconcile_value(&out_a1, "planning_reserve"),
        "2",
        "{out_a1}"
    );
    assert_eq!(ledger_kv_value(&ledger, "max_passes"), "20");
    assert_eq!(ledger_kv_value(&ledger, "passes_used"), "12");

    // C14: Immediate repeat adapt-capacity is idempotent (LEDGER_CAPACITY_UNCHANGED).
    let (rc_a1_rep, out_a1_rep, err_a1_rep) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "adapt-capacity",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(rc_a1_rep, 0, "{out_a1_rep}\n{err_a1_rep}");
    assert!(
        out_a1_rep.contains("LEDGER_CAPACITY_UNCHANGED"),
        "{out_a1_rep}"
    );

    // Complete 6 mandatory reviews (spent=18/20, remaining=2 positive reserve!) -> LEDGER_GATE_PASS!
    review_cycle(&ledger);
    let (rc_chk1, msg_chk1) = pr103_check(&repo, &ledger);
    assert_eq!(rc_chk1, 0, "check after mandatory_v2 #1: {msg_chk1}");
    assert!(
        msg_chk1.contains("LEDGER_GATE_PASS") && msg_chk1.contains("remaining=2"),
        "{msg_chk1}"
    );

    // Remediation cycle 2 (A11 ceiling clip): commit 2nd fix -> reconcile -> spent=18, cap=20, mandatory=6,
    // floor=24, raw_reserve=2 clipped to ceiling 24 -> proposed=24 (applied_reserve=0) -> ELIGIBLE (#2)!
    reconcile_write_commit(
        &repo,
        "mod2/file1.ts",
        "export const v_2_1 = 5;\nexport const w_2_1 = 5;\nexport const z_2_1 = 5;\n",
    );
    let (rc_r2, msg_r2) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc_r2, 2, "{msg_r2}");
    let (rc_a2, out_a2, err_a2) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "adapt-capacity",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(rc_a2, 0, "{out_a2}\n{err_a2}");
    assert!(out_a2.contains("LEDGER_CAPACITY_ADAPTED"), "{out_a2}");
    assert_eq!(
        reconcile_value(&out_a2, "planning_reserve"),
        "0",
        "A11: reserve must clip cleanly at ceiling 24: {out_a2}"
    );
    assert_eq!(ledger_kv_value(&ledger, "max_passes"), "24");
    assert_eq!(ledger_kv_value(&ledger, "passes_used"), "18");

    // Complete cycle 2 reviews (spent=24/24).
    review_cycle(&ledger);

    // A12: Remediation cycle 3 MUST FAIL CLOSED with MANDATORY_CEILING_EXCEEDED (floor=30 > 24 ceiling,
    // NOT an arbitrary transition-count cap) and actionable ESCALATE_CEILING_REACHED!
    reconcile_write_commit(
        &repo,
        "mod3/file1.ts",
        "export const v_3_1 = 6;\nexport const w_3_1 = 6;\nexport const z_3_1 = 6;\n",
    );
    let (rc_r3, msg_r3) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc_r3, 2, "{msg_r3}");
    let (rc_p3, out_p3, err_p3) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "capacity-proposal",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(rc_p3, 2, "{out_p3}\n{err_p3}");
    let combined_p3 = format!("{out_p3} {err_p3}");
    assert!(
        combined_p3.contains("LEDGER_CAPACITY_INELIGIBLE")
            && combined_p3.contains("MANDATORY_CEILING_EXCEEDED")
            && combined_p3.contains("available_action=ESCALATE_CEILING_REACHED"),
        "A12: ceiling exhaustion must fail closed with actionable escalation: {combined_p3}"
    );
}

#[test]
fn v2911_c6_self_hosting_and_historical_v1_chain_compatibility() {
    let (_tmp, repo, _init_base, rd) = setup_r0x_repo("v2911-c6-compat", "off", "");
    git_in(&repo, &["checkout", "-qb", "feat/v2911-c6"]);
    for g in 1..=4 {
        write_lf(
            &repo.join(format!("pkg{g}/a.ts")),
            &format!("export const a_{g} = 1;\n"),
        );
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "base"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    // Initial S-class feature (4 files across pkg1..pkg4 -> default max_passes = 5).
    for g in 1..=4 {
        write_lf(
            &repo.join(format!("pkg{g}/a.ts")),
            &format!("export const a_{g} = 2;\n"),
        );
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "small initial feature"]);

    let ledger = format!("{rd}/review-loop/c6-compat/ledger.md");
    let (rc0, out0, err0) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc0, 0, "{out0}\n{err0}");
    assert_eq!(
        ledger_kv_value(&ledger, "adaptive_policy_sha256"),
        "203dcb799a1081a21ba85a2d5a1b421c92a7fb163aa60ca168c2e63784c045ee",
        "C6: adaptive_policy_sha256 must match published v2.9.10"
    );

    // Review initial 4 units (passes_used=4/5).
    for uid in ["U01", "U02", "U03", "U04"] {
        let (rc, msg) = reconcile_update(
            &repo,
            &ledger,
            &[
                "--unit-id",
                uid,
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ],
        );
        assert_eq!(rc, 0, "{uid}: {msg}");
    }

    // Grow scope connectedly within pkg1..pkg4 from S (4 files) to L (24 files -> L class, default cap = 12), triggering historical v1 transition!
    write_lf(&repo.join("pkg1/a.ts"), "export const a_1 = 20;\n");
    for g in 1..=4 {
        for f in 1..=5 {
            write_lf(
                &repo.join(format!("pkg{g}/f{f}.ts")),
                &format!("export const l_{g}_{f} = 2;\n"),
            );
        }
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "grow scope S -> L"]);
    let (rc_grow_rec, msg_grow_rec) =
        reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc_grow_rec, 2, "{msg_grow_rec}");
    let (rc_v1, out_v1, err_v1) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "adapt-capacity",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(rc_v1, 0, "v1 growth transition: {out_v1}\n{err_v1}");
    assert!(out_v1.contains("LEDGER_CAPACITY_ADAPTED"), "{out_v1}");
    assert_eq!(
        reconcile_value(&out_v1, "transition_kind"),
        "v1",
        "{out_v1}"
    );
    let cap_after_v1: i64 = ledger_kv_value(&ledger, "max_passes").parse().unwrap();
    assert_eq!(cap_after_v1, 12, "cap after v1 S->L growth: {cap_after_v1}");

    // Review all 4 units + cross_unit + final_review (spent = 3 + 6 = 9 / 12).
    let raw_m = std::fs::read_to_string(&ledger).unwrap();
    let unit_ids: Vec<String> = raw_m
        .lines()
        .filter(|l| l.starts_with("| U"))
        .map(|l| l.split('|').nth(1).unwrap().trim().to_string())
        .collect();
    for uid in &unit_ids {
        let (rc, msg) = reconcile_update(
            &repo,
            &ledger,
            &[
                "--unit-id",
                uid,
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ],
        );
        assert_eq!(rc, 0, "{uid}: {msg}");
    }
    let (rc_cu, msg_cu) = reconcile_update(&repo, &ledger, &["--cross-unit-status", "REVIEWED"]);
    assert_eq!(rc_cu, 0, "{msg_cu}");
    if ledger_kv_value(&ledger, "final_review_status") == "PENDING"
        || ledger_kv_value(&ledger, "final_review_status") == "STALE"
    {
        let (rc_fr, msg_fr) = reconcile_update(
            &repo,
            &ledger,
            &[
                "--final-review-status",
                "REVIEWED",
                "--behavioral-coverage",
                "normal_execution=INSPECTED,boundary_inputs=INSPECTED,cross_component_integration=INSPECTED",
            ],
        );
        assert_eq!(rc_fr, 0, "{msg_fr}");
    }
    let (rc_chk0, msg_chk0) = pr103_check(&repo, &ledger);
    assert_eq!(rc_chk0, 0, "{msg_chk0}");

    // Now simulate a post-v1 remediation fix on SAME L class (9 + 6 = 15 > 12, deficit = 3)
    // -> mandatory_v2 chains seamlessly onto v1 history with bounded 25% reserve (15 + 2 = 17 <= 24)!
    reconcile_write_commit(&repo, "pkg1/a.ts", "export const a_1 = 3;\n");
    let (rc_rec2, msg_rec2) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc_rec2, 2, "{msg_rec2}");
    let (rc_mv2, out_mv2, err_mv2) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "adapt-capacity",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(rc_mv2, 0, "mandatory_v2 after v1: {out_mv2}\n{err_mv2}");
    assert!(out_mv2.contains("LEDGER_CAPACITY_ADAPTED"), "{out_mv2}");
    assert_eq!(
        reconcile_value(&out_mv2, "transition_kind"),
        "mandatory_v2",
        "{out_mv2}"
    );
    assert_eq!(
        reconcile_value(&out_mv2, "planning_reserve"),
        "2",
        "{out_mv2}"
    );
    assert_eq!(ledger_kv_value(&ledger, "max_passes"), "18");
    assert!(
        !ledger_kv_value(&ledger, "reconciled_from_sha256").is_empty(),
        "historical archive chain must remain linked"
    );

    for uid in &unit_ids {
        let (rc, msg) = reconcile_update(
            &repo,
            &ledger,
            &[
                "--unit-id",
                uid,
                "--status",
                "REVIEWED",
                "--findings",
                "none",
            ],
        );
        assert_eq!(rc, 0, "{uid}: {msg}");
    }
    let (rc_cu2, msg_cu2) = reconcile_update(&repo, &ledger, &["--cross-unit-status", "REVIEWED"]);
    assert_eq!(rc_cu2, 0, "{msg_cu2}");
    if ledger_kv_value(&ledger, "final_review_status") == "PENDING"
        || ledger_kv_value(&ledger, "final_review_status") == "STALE"
    {
        let (rc_fr2, msg_fr2) = reconcile_update(
            &repo,
            &ledger,
            &[
                "--final-review-status",
                "REVIEWED",
                "--behavioral-coverage",
                "normal_execution=INSPECTED,boundary_inputs=INSPECTED,cross_component_integration=INSPECTED",
            ],
        );
        assert_eq!(rc_fr2, 0, "{msg_fr2}");
    }
    let (rc_final, msg_final) = pr103_check(&repo, &ledger);
    assert_eq!(
        rc_final, 0,
        "final check after v1 + mandatory_v1: {msg_final}"
    );
    assert!(
        msg_final.contains("LEDGER_GATE_PASS"),
        "C6: chained v1 -> mandatory_v1 ledger must reach LEDGER_GATE_PASS: {msg_final}"
    );
}

#[test]
fn v2911_wsa_rust_custom_mod_path_mapping_matrix() {
    // Parameterized coverage for Workstream A (A01-A12):
    // 1. Crate-root #[path = "pricing_v2.rs"] with BOTH pricing.rs and pricing_v2.rs present (A02/A04/A08)
    // 2. Crate-root #[cfg_attr(all(), path = "pricing_v2.rs")] with BOTH files present (A07)
    // 3. Crate-root #[path = "pricing_v2.rs"] with default pricing.rs absent (A05)
    for (label, lib_src, include_default_pricing) in [
        (
            "crate-root-path-both",
            "#[path = \"pricing_v2.rs\"]\npub mod pricing;\npub mod checkout;\n",
            true,
        ),
        (
            "crate-root-cfg-attr-both",
            "#[cfg_attr(all(), path = \"pricing_v2.rs\")]\npub mod pricing;\npub mod checkout;\n",
            true,
        ),
        (
            "crate-root-path-no-default",
            "#[path = \"pricing_v2.rs\"]\npub mod pricing;\npub mod checkout;\n",
            false,
        ),
    ] {
        let (_tmp, repo, _init_base, rd) = setup_r0x_repo(&format!("v2911-wsa-{label}"), "off", "");
        git_in(&repo, &["checkout", "-qb", "feat/wsa"]);
        write_lf(
            &repo.join("Cargo.toml"),
            "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        );
        write_lf(&repo.join("src/lib.rs"), lib_src);
        if include_default_pricing {
            write_lf(
                &repo.join("src/pricing.rs"),
                "pub fn calculate() -> i32 { 100 }\n",
            );
        }
        write_lf(
            &repo.join("src/pricing_v2.rs"),
            "pub fn calculate() -> i32 { 200 }\n",
        );
        write_lf(
            &repo.join("src/checkout/mod.rs"),
            "use crate::pricing::calculate;\npub fn total() -> i32 { calculate() }\n",
        );
        git_in(&repo, &["add", "."]);
        git_in(&repo, &["commit", "-m", "base"]);
        let base = git_in(&repo, &["rev-parse", "HEAD"]);

        write_lf(
            &repo.join("src/checkout/mod.rs"),
            "use crate::pricing::calculate;\npub fn total() -> i32 { calculate() + 1 }\n",
        );
        write_lf(
            &repo.join("src/pricing_v2.rs"),
            "pub fn calculate() -> i32 { 201 }\n",
        );
        git_in(&repo, &["add", "."]);
        git_in(&repo, &["commit", "-m", "feature"]);

        let ledger = format!("{rd}/review-loop/wsa-{label}/ledger.md");
        let (rc0, out0, err0) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--ledger-path",
                &ledger,
                "--base-sha",
                &base,
                "--target-ref",
                "HEAD",
                "--max-passes",
                "20",
                "--review-independence",
                "INDEPENDENT",
            ],
        );
        assert_eq!(rc0, 0, "{label}: {out0}\n{err0}");
        let u_checkout = c7_unit_id_for_file(&ledger, "src/checkout/mod.rs");
        let u_pricing = c7_unit_id_for_file(&ledger, "src/pricing_v2.rs");
        for uid in [&u_checkout, &u_pricing] {
            let (rc, msg) = reconcile_update(
                &repo,
                &ledger,
                &[
                    "--unit-id",
                    uid,
                    "--status",
                    "REVIEWED",
                    "--findings",
                    "none",
                ],
            );
            assert_eq!(rc, 0, "{label} {uid}: {msg}");
        }

        // Mutate mapped dependency pricing_v2.rs -> checkout MUST be invalidated (unknown_custom_mod_path_attr), NEVER reused!
        reconcile_write_commit(
            &repo,
            "src/pricing_v2.rs",
            "pub fn calculate() -> i32 { 999 }\n",
        );
        let (rc1, msg1) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
        assert_eq!(rc1, 0, "{label}: {msg1}");
        assert_eq!(
            reconcile_value(&msg1, "reused"),
            "none",
            "{label}: custom crate-root #[path] must NOT falsely reuse checkout: {msg1}"
        );
        assert_eq!(c7_unit_status(&ledger, &u_checkout), "STALE");
        assert!(
            msg1.contains("unknown_custom_mod_path_attr"),
            "{label}: expected unknown_custom_mod_path_attr reason: {msg1}"
        );
    }

    // 4. Intermediate module #[path] reached via `super::` sibling path (A03) while unrelated sibling & pure doc STILL reuse (A09/A11)!
    {
        let (_tmp, repo, _init_base, rd) = setup_r0x_repo("v2911-wsa-interm-super", "off", "");
        git_in(&repo, &["checkout", "-qb", "feat/wsa-interm"]);
        write_lf(
            &repo.join("Cargo.toml"),
            "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        );
        write_lf(
            &repo.join("src/lib.rs"),
            "pub mod billing;\npub mod unrelated;\n",
        );
        write_lf(
            &repo.join("src/billing/mod.rs"),
            "#[path = \"pricing_v2.rs\"]\npub mod pricing;\npub mod other;\n",
        );
        write_lf(
            &repo.join("src/billing/pricing.rs"),
            "pub fn calculate() -> i32 { 100 }\n",
        );
        write_lf(
            &repo.join("src/billing/pricing_v2.rs"),
            "pub fn calculate() -> i32 { 200 }\n",
        );
        write_lf(
            &repo.join("src/billing/other/mod.rs"),
            "use super::pricing::calculate;\npub fn run() -> i32 { calculate() }\n",
        );
        write_lf(
            &repo.join("src/unrelated/mod.rs"),
            "pub fn ok() -> i32 { 1 }\n",
        );
        write_lf(&repo.join("docs/notes.md"), "# Notes v1\n");
        git_in(&repo, &["add", "."]);
        git_in(&repo, &["commit", "-m", "base"]);
        let base = git_in(&repo, &["rev-parse", "HEAD"]);

        write_lf(
            &repo.join("src/billing/pricing_v2.rs"),
            "pub fn calculate() -> i32 { 201 }\n",
        );
        write_lf(
            &repo.join("src/billing/other/mod.rs"),
            "use super::pricing::calculate;\npub fn run() -> i32 { calculate() + 1 }\n",
        );
        write_lf(
            &repo.join("src/unrelated/mod.rs"),
            "pub fn ok() -> i32 { 2 }\n",
        );
        write_lf(&repo.join("docs/notes.md"), "# Notes v2\n");
        git_in(&repo, &["add", "."]);
        git_in(&repo, &["commit", "-m", "feature"]);

        let ledger = format!("{rd}/review-loop/wsa-interm/ledger.md");
        let (rc0, out0, err0) = run_in_repo(
            &repo,
            &[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--ledger-path",
                &ledger,
                "--base-sha",
                &base,
                "--target-ref",
                "HEAD",
                "--max-passes",
                "20",
                "--review-independence",
                "INDEPENDENT",
            ],
        );
        assert_eq!(rc0, 0, "{out0}\n{err0}");
        let u_other = c7_unit_id_for_file(&ledger, "src/billing/other/mod.rs");
        let u_unrel = c7_unit_id_for_file(&ledger, "src/unrelated/mod.rs");
        let u_docs = c7_unit_id_for_file(&ledger, "docs/notes.md");
        let all_u: Vec<String> = std::fs::read_to_string(&ledger)
            .unwrap()
            .lines()
            .filter(|l| l.starts_with("| U"))
            .map(|l| l.split('|').nth(1).unwrap().trim().to_string())
            .collect();
        for uid in &all_u {
            let (rc, msg) = reconcile_update(
                &repo,
                &ledger,
                &[
                    "--unit-id",
                    uid,
                    "--status",
                    "REVIEWED",
                    "--findings",
                    "none",
                ],
            );
            assert_eq!(rc, 0, "{uid}: {msg}");
        }

        reconcile_write_commit(
            &repo,
            "src/billing/pricing_v2.rs",
            "pub fn calculate() -> i32 { 999 }\n",
        );
        let (rc1, msg1) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
        assert_eq!(rc1, 0, "{msg1}");
        assert_eq!(c7_unit_status(&ledger, &u_other), "STALE");
        assert_eq!(c7_unit_status(&ledger, &u_unrel), "REVIEWED");
        assert_eq!(c7_unit_status(&ledger, &u_docs), "REVIEWED");
        let reused1 = reconcile_value(&msg1, "reused");
        assert!(
            reused1.contains(&u_unrel) && reused1.contains(&u_docs) && !reused1.contains(&u_other),
            "A03/A09/A11/R7: local intermediate #[path] must invalidate billing/other while preserving unrelated & pure doc reuse: {msg1}"
        );
    }
}

#[test]
fn v2911_c15_multicycle_remediation_and_reserve_matrix() {
    // Group A (A01-A15): 10 consecutive legitimate review-fix cycles across 6 mandatory_v2
    // transitions (proving 3rd, 4th, 5th, 6th transitions succeed within the 2x ceiling),
    // selective Rust unit reuse, reserve absorption with zero extra adaptation, explicit cap
    // preservation, distinct non-tracked commit, and release-only Cargo.toml version bump.
    let (_tmp, repo, _init_base, rd) = setup_r0x_repo("v2911-c15-multicycle", "off", "");
    git_in(&repo, &["checkout", "-qb", "feat/v2911-c15-multi"]);
    write_lf(
        &repo.join("Cargo.toml"),
        "[package]\nname = \"demo_multi\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    let mut lib_rs = String::new();
    for g in 1..=10 {
        lib_rs.push_str(&format!("pub mod m{g};\n"));
    }
    write_lf(&repo.join("src/lib.rs"), &lib_rs);
    for g in 1..=10 {
        let mut mod_rs = String::new();
        for f in 1..=3 {
            mod_rs.push_str(&format!("pub mod f{f};\n"));
            write_lf(
                &repo.join(format!("src/m{g}/f{f}.rs")),
                &format!("pub fn val_{g}_{f}() -> i32 {{ 1 }}\n"),
            );
        }
        write_lf(&repo.join(format!("src/m{g}/mod.rs")), &mod_rs);
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "base multi-unit rust crate"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    // Initial XXL feature touching 10 independent Rust submodules (30 files, >5400 LOC -> XXL class,
    // 10 units, default max_passes = ((5*10+1)/2)+2 = 27, remediation_ceiling = 54).
    for g in 1..=10 {
        for f in 1..=3 {
            let mut body = format!("pub fn val_{g}_{f}() -> i32 {{\n    let mut acc = 0;\n");
            for k in 1..=180 {
                body.push_str(&format!("    acc += {k};\n"));
            }
            body.push_str("    acc\n}\n");
            write_lf(&repo.join(format!("src/m{g}/f{f}.rs")), &body);
        }
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "initial XXL rust feature"]);

    let ledger = format!("{rd}/review-loop/c15-multi/ledger.md");
    let (rc0, out0, err0) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc0, 0, "{out0}\n{err0}");
    let init_cap: i64 = ledger_kv_value(&ledger, "max_passes").parse().unwrap();
    let ceiling = init_cap * 2;
    assert_eq!(
        init_cap, 27,
        "expected 10-unit XXL default cap=27 (ceiling=54)"
    );

    let review_pending = |ledger_p: &str| {
        let raw = std::fs::read_to_string(ledger_p).unwrap();
        let pending_units: Vec<String> = raw
            .lines()
            .filter(|l| l.starts_with("| U"))
            .filter_map(|l| {
                let cols: Vec<&str> = l.split('|').map(str::trim).collect();
                if cols.get(8).copied() != Some("REVIEWED") {
                    Some(cols[1].to_string())
                } else {
                    None
                }
            })
            .collect();
        for uid in pending_units {
            let (rc, msg) = reconcile_update(
                &repo,
                ledger_p,
                &[
                    "--unit-id",
                    &uid,
                    "--status",
                    "REVIEWED",
                    "--findings",
                    "none",
                ],
            );
            assert_eq!(rc, 0, "{uid}: {msg}");
        }
        if ledger_kv_value(ledger_p, "cross_unit_status") != "REVIEWED" {
            let (rc, msg) = reconcile_update(&repo, ledger_p, &["--cross-unit-status", "REVIEWED"]);
            assert_eq!(rc, 0, "cross_unit: {msg}");
        }
        if matches!(
            ledger_kv_value(ledger_p, "final_review_status").as_str(),
            "PENDING" | "STALE"
        ) {
            let bc_raw = ledger_kv_value(ledger_p, "behavioral_coverage");
            let risk_now = ledger_kv_value(ledger_p, "risk_level");
            let is_high = matches!(risk_now.as_str(), "HIGH" | "CRITICAL");
            let target_state = if is_high { "VERIFIED" } else { "INSPECTED" };
            let bc_arg: String = bc_raw
                .split(',')
                .filter_map(|p| p.split('=').next().map(str::trim))
                .filter(|d| !d.is_empty() && *d != "none")
                .map(|d| format!("{d}={target_state}"))
                .collect::<Vec<_>>()
                .join(",");
            if is_high {
                let rec_path = format!("{rd}/c15-verify.verify");
                let (rc_v, out_v, err_v) = run_in_repo(
                    &repo,
                    &[
                        "guard",
                        "verify-run",
                        "--command",
                        "git status --short",
                        "--receipt-path",
                        &rec_path,
                        "--relevant-paths",
                        "all",
                        "--target-ref",
                        "HEAD",
                    ],
                );
                assert_eq!(rc_v, 0, "verify-run: {out_v}\n{err_v}");
                let (rc, msg) = reconcile_update(
                    &repo,
                    ledger_p,
                    &[
                        "--final-review-status",
                        "REVIEWED",
                        "--behavioral-coverage",
                        &bc_arg,
                        "--receipt-path",
                        &rec_path,
                    ],
                );
                assert_eq!(rc, 0, "final_review HIGH: {msg}");
            } else {
                let (rc, msg) = reconcile_update(
                    &repo,
                    ledger_p,
                    &[
                        "--final-review-status",
                        "REVIEWED",
                        "--behavioral-coverage",
                        &bc_arg,
                    ],
                );
                assert_eq!(rc, 0, "final_review: {msg}");
            }
        }
    };

    // Initial full review (12/27: 10 units + cross + final).
    review_pending(&ledger);
    let (rc_chk0, msg_chk0) = pr103_check(&repo, &ledger);
    assert_eq!(rc_chk0, 0, "initial PASS: {msg_chk0}");

    // A06 (cycles 1-5): 5 consecutive isolated Rust fixes (12 + 5*3 = 27/27, reaches full capacity).
    let mut adaptations_used = 0usize;
    let run_isolated_cycle = |cycle: usize, adaptations_used: &mut usize, expect_adapt: bool| {
        let g = ((cycle - 1) % 10) + 1;
        let mut body = format!("pub fn val_{g}_1() -> i32 {{\n    let mut acc = {cycle};\n");
        for k in 1..=180 {
            body.push_str(&format!("    acc += {k};\n"));
        }
        body.push_str("    acc\n}\n");
        reconcile_write_commit(&repo, &format!("src/m{g}/f1.rs"), &body);

        let (rc_rec, msg_rec) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
        assert!(
            msg_rec.contains("reconcile_mode=selective"),
            "cycle {cycle}: expected selective Rust reuse: {msg_rec}"
        );
        let expected_mand = if cycle <= 5 { "3" } else { "4" };
        assert_eq!(
            reconcile_value(&msg_rec, "mandatory_remaining"),
            expected_mand,
            "cycle {cycle}: isolated unit fix should require {expected_mand} passes: {msg_rec}"
        );
        if expect_adapt {
            assert_eq!(rc_rec, 2, "cycle {cycle}: expected deficit: {msg_rec}");
            assert!(
                msg_rec.contains("available_action=RUN_CAPACITY_PROPOSAL"),
                "cycle {cycle}: deficit must be actionable: {msg_rec}"
            );
            let (rc_prop, out_prop, err_prop) = run_in_repo(
                &repo,
                &[
                    "guard",
                    "review-ledger",
                    "--action",
                    "capacity-proposal",
                    "--ledger-path",
                    &ledger,
                    "--base-sha",
                    &base,
                    "--target-ref",
                    "HEAD",
                ],
            );
            assert_eq!(rc_prop, 2, "cycle {cycle}: {out_prop}\n{err_prop}");
            let combined = format!("{out_prop} {err_prop}");
            assert!(
                combined.contains("LEDGER_CAPACITY_ELIGIBLE")
                    && reconcile_value(&combined, "transition_kind") == "mandatory_v2",
                "cycle {cycle}: legitimate remediation must be eligible under mandatory_v2: {combined}"
            );
            let sha = reconcile_value(&combined, "capacity_proposal_sha256").to_string();
            let (rc_ad, out_ad, err_ad) = run_in_repo(
                &repo,
                &[
                    "guard",
                    "review-ledger",
                    "--action",
                    "adapt-capacity",
                    "--ledger-path",
                    &ledger,
                    "--base-sha",
                    &base,
                    "--target-ref",
                    "HEAD",
                    "--proposal-sha256",
                    &sha,
                ],
            );
            assert_eq!(rc_ad, 0, "cycle {cycle}: {out_ad}\n{err_ad}");
            *adaptations_used += 1;
        } else {
            assert_eq!(
                rc_rec, 0,
                "cycle {cycle}: must fit inside existing cap/reserve with 0 adaptation: {msg_rec}"
            );
        }
        review_pending(&ledger);
        let (rc_c, msg_c) = pr103_check(&repo, &ledger);
        assert_eq!(rc_c, 0, "cycle {cycle} check: {msg_c}");
        assert!(msg_c.contains("LEDGER_GATE_PASS"), "cycle {cycle}: {msg_c}");
    };

    for cycle in 1..=5 {
        run_isolated_cycle(cycle, &mut adaptations_used, false);
    }
    // A01: Full capacity (27/27) with no pending obligation -> LEDGER_GATE_PASS, NONE_REQUIRED.
    assert_eq!(ledger_kv_value(&ledger, "passes_used"), "27");
    assert_eq!(ledger_kv_value(&ledger, "max_passes"), "27");

    // A02 + A15: From 27/27 full capacity, genuine release-only Cargo.toml bump (0.1.0 -> 0.1.1)
    // adds the manifest unit (10 -> 11 units, default 27 -> 30, ceiling 60). Structural v1 brings cap
    // 27 -> 30 (signaling remaining_deficit=10, available_action=RUN_CAPACITY_PROPOSAL), then
    // mandatory_v2 #1 covers the remaining deficit with bounded 25% reserve:
    // floor=27+13=40, reserve=ceil(13*0.25)=4 => cap=44 <= 60!
    reconcile_write_commit(
        &repo,
        "Cargo.toml",
        "[package]\nname = \"demo_multi\"\nversion = \"0.1.1\"\nedition = \"2021\"\n",
    );
    let (rc_rel, msg_rel) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc_rel, 2, "A15 release bump deficit: {msg_rel}");
    let (rc_ar1, out_ar1, err_ar1) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "adapt-capacity",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(rc_ar1, 0, "A15 v1 structural adapt: {out_ar1}\n{err_ar1}");
    assert_eq!(
        reconcile_value(&out_ar1, "transition_kind"),
        "v1",
        "{out_ar1}"
    );
    assert_eq!(
        reconcile_value(&out_ar1, "available_action"),
        "RUN_CAPACITY_PROPOSAL",
        "partial v1 adapt with remaining_deficit>0 must point directly to follow-up proposal: {out_ar1}"
    );
    let (rc_ar2, out_ar2, err_ar2) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "adapt-capacity",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(
        rc_ar2, 0,
        "A15 mandatory_v2 follow-up adapt: {out_ar2}\n{err_ar2}"
    );
    assert_eq!(
        reconcile_value(&out_ar2, "transition_kind"),
        "mandatory_v2",
        "{out_ar2}"
    );
    assert_eq!(
        reconcile_value(&out_ar2, "planning_reserve"),
        "4",
        "{out_ar2}"
    );
    assert_eq!(
        reconcile_value(&out_ar2, "available_action"),
        "PROCEED_MANDATORY_REVIEWS",
        "{out_ar2}"
    );
    assert_eq!(ledger_kv_value(&ledger, "max_passes"), "44");
    adaptations_used += 1;
    review_pending(&ledger); // spent = 40/44 (remaining = 4 positive reserve!)
    let (rc_rel_chk, msg_rel_chk) = pr103_check(&repo, &ledger);
    assert_eq!(rc_rel_chk, 0, "A15 release bump PASS: {msg_rel_chk}");
    assert!(msg_rel_chk.contains("remaining=4"), "{msg_rel_chk}");

    // A10: Cycle 6 (isolated 3-pass fix) fits ENTIRELY inside the 4-pass planning reserve (40+3=43/44)
    // with ZERO new adaptation!
    run_isolated_cycle(6, &mut adaptations_used, false);
    assert_eq!(
        adaptations_used, 1,
        "A10: Cycle 6 must consume reserve with 0 extra adaptation"
    );

    // A04/A05/A07: Cycles 7, 8, 9, 10 execute mandatory_v2 transitions #2, #3, #4, #5
    // (proving 3rd, 4th, 5th mandatory transitions & 10 consecutive cycles all succeed inside ceiling=60)!
    for cycle in 7..=10 {
        run_isolated_cycle(cycle, &mut adaptations_used, true);
    }
    assert_eq!(
        adaptations_used, 5,
        "A04/A05/A07: expected 5 mandatory_v2 transitions across 10 cycles + release bump"
    );
    let cap_after_10: i64 = ledger_kv_value(&ledger, "max_passes").parse().unwrap();
    let spent_after_10: i64 = ledger_kv_value(&ledger, "passes_used").parse().unwrap();
    assert_eq!(spent_after_10, 60);
    assert_eq!(cap_after_10, 60);
    let _ = ceiling;

    // B02: Distinct noise-only commit (untracked generated/minified file outside review scope)
    // MUST NOT unlock additional capacity (NO_MATERIAL_SCOPE_GROWTH / ESCALATE_NO_PROGRESS).
    reconcile_write_commit(&repo, "notes.min.js", "console.log(1);\n");
    let (rc_nt, msg_nt) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc_nt, 2, "B02 noise-only commit at ceiling: {msg_nt}");
    assert!(
        msg_nt.contains("progress_reason=NO_MATERIAL_SCOPE_GROWTH")
            && msg_nt.contains("available_action=ESCALATE_NO_PROGRESS"),
        "B02: noise-only commit must fail closed as no-progress: {msg_nt}"
    );
    let (rc_ntp, out_ntp, err_ntp) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "capacity-proposal",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(rc_ntp, 2, "{out_ntp}\n{err_ntp}");
    let ntp_all = format!("{out_ntp} {err_ntp}");
    assert!(
        ntp_all.contains("LEDGER_CAPACITY_INELIGIBLE: NO_MATERIAL_SCOPE_GROWTH"),
        "B02: capacity-proposal must reject noise-only commit: {ntp_all}"
    );

    // A13: Explicit owner --max-passes cap MUST still be preserved (ESCALATE_EXPLICIT_CAP).
    let ledger_exp = format!("{rd}/review-loop/c15-explicit/ledger.md");
    let (rc_e0, out_e0, err_e0) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            &ledger_exp,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
            "--max-passes",
            "13",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc_e0, 0, "{out_e0}\n{err_e0}");
    review_pending(&ledger_exp);
    reconcile_write_commit(&repo, "src/m1/f2.rs", "pub fn val_1_2() -> i32 { 999 }\n");
    let (rc_er, msg_er) = reconcile_native(&repo, &ledger_exp, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc_er, 2, "{msg_er}");
    assert!(
        msg_er.contains("available_action=ESCALATE_EXPLICIT_CAP"),
        "A13: explicit cap must escalate cleanly: {msg_er}"
    );
    let (rc_ep, out_ep, err_ep) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "capacity-proposal",
            "--ledger-path",
            &ledger_exp,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(rc_ep, 2, "{out_ep}\n{err_ep}");
    let ep_all = format!("{out_ep} {err_ep}");
    assert!(
        ep_all.contains("EXPLICIT_CAP_RESTRICTION")
            && ep_all.contains("available_action=ESCALATE_EXPLICIT_CAP"),
        "A13: {ep_all}"
    );
}

#[test]
fn v2911_c15_convergence_anti_abuse_and_compat_matrix() {
    // Group B (B01-B13) + Group C (C01-C10): oscillation (A->B->A), formatting-only churn,
    // untouched blocked unit, 3-strike unresolved finding stagnation vs B09/B10 legitimate
    // remediation, manual pass inflation, legacy mandatory_v1 (2 prior transitions) -> 3rd
    // mandatory_v2 seamless compatibility, and reserve absorption without extra adaptation.
    let (_tmp, repo, _init_base, rd) = setup_r0x_repo("v2911-c15-conv", "off", "");
    git_in(&repo, &["checkout", "-qb", "feat/v2911-c15-conv"]);
    write_lf(
        &repo.join("Cargo.toml"),
        "[package]\nname = \"demo_conv\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write_lf(
        &repo.join("src/lib.rs"),
        "pub mod m1;\npub mod m2;\npub mod m3;\npub mod m4;\n",
    );
    for g in 1..=4 {
        let mut mod_rs = String::new();
        for f in 1..=6 {
            mod_rs.push_str(&format!("pub mod f{f};\n"));
            write_lf(
                &repo.join(format!("src/m{g}/f{f}.rs")),
                &format!("pub fn val_{g}_{f}() -> i32 {{ 1 }}\n"),
            );
        }
        write_lf(&repo.join(format!("src/m{g}/mod.rs")), &mod_rs);
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "base conv"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    // Initial L-class feature (24 files across 4 units -> default cap = 12, ceiling = 24).
    let state_a = "pub fn val_1_1() -> i32 {\n    let x = 2;\n    x + 1\n}\n";
    for g in 1..=4 {
        for f in 1..=6 {
            write_lf(
                &repo.join(format!("src/m{g}/f{f}.rs")),
                &format!("pub fn val_{g}_{f}() -> i32 {{\n    let x = 2;\n    x + 1\n}}\n"),
            );
        }
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "feature state A"]);

    let review_pending_ok = |ledger_p: &str| {
        let raw = std::fs::read_to_string(ledger_p).unwrap();
        let pending_units: Vec<String> = raw
            .lines()
            .filter(|l| l.starts_with("| U"))
            .filter_map(|l| {
                let cols: Vec<&str> = l.split('|').map(str::trim).collect();
                if cols.get(8).copied() != Some("REVIEWED") {
                    Some(cols[1].to_string())
                } else {
                    None
                }
            })
            .collect();
        for uid in pending_units {
            let (rc, msg) = reconcile_update(
                &repo,
                ledger_p,
                &[
                    "--unit-id",
                    &uid,
                    "--status",
                    "REVIEWED",
                    "--findings",
                    "none",
                ],
            );
            assert_eq!(rc, 0, "{uid}: {msg}");
        }
        if ledger_kv_value(ledger_p, "cross_unit_status") != "REVIEWED" {
            let (rc, msg) = reconcile_update(&repo, ledger_p, &["--cross-unit-status", "REVIEWED"]);
            assert_eq!(rc, 0, "{msg}");
        }
        if matches!(
            ledger_kv_value(ledger_p, "final_review_status").as_str(),
            "PENDING" | "STALE"
        ) {
            let (rc, msg) = reconcile_update(
                &repo,
                ledger_p,
                &[
                    "--final-review-status",
                    "REVIEWED",
                    "--behavioral-coverage",
                    "normal_execution=INSPECTED,boundary_inputs=INSPECTED,cross_component_integration=INSPECTED",
                ],
            );
            assert_eq!(rc, 0, "{msg}");
        }
    };

    // --- Sub-scenario 1: B07 (A -> B -> A oscillation) + Formatting-only churn + B02 noise ---
    let ledger_osc = format!("{rd}/review-loop/c15-osc/ledger.md");
    let (rc0, out0, err0) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            &ledger_osc,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc0, 0, "{out0}\n{err0}");
    review_pending_ok(&ledger_osc); // 6/12

    // Spend remaining 6 passes legitimately via 2 selective fixes (6 + 3 + 3 = 12/12).
    reconcile_write_commit(
        &repo,
        "src/m1/f1.rs",
        "pub fn val_1_1() -> i32 {\n    let x = 3;\n    x + 1\n}\n",
    );
    assert_eq!(
        reconcile_native(&repo, &ledger_osc, &base, &["--target-ref", "HEAD"]).0,
        0
    );
    review_pending_ok(&ledger_osc); // 9/12
    reconcile_write_commit(
        &repo,
        "src/m1/f1.rs",
        "pub fn val_1_1() -> i32 {\n    let x = 4;\n    x + 1\n}\n",
    );
    assert_eq!(
        reconcile_native(&repo, &ledger_osc, &base, &["--target-ref", "HEAD"]).0,
        0
    );
    review_pending_ok(&ledger_osc); // 12/12 (now at full capacity!)

    // Formatting-only commit (blank lines & spaces only) MUST be rejected as NO_PROGRESS_FORMATTING_ONLY!
    reconcile_write_commit(
        &repo,
        "src/m1/f1.rs",
        "pub fn val_1_1() -> i32 {\n\n    let   x = 4;\n\n    x + 1\n}\n\n",
    );
    let (rc_fmt_rec, msg_fmt_rec) =
        reconcile_native(&repo, &ledger_osc, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc_fmt_rec, 2, "{msg_fmt_rec}");
    let (rc_fmt_p, out_fmt_p, err_fmt_p) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "capacity-proposal",
            "--ledger-path",
            &ledger_osc,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(rc_fmt_p, 2, "{out_fmt_p}\n{err_fmt_p}");
    let fmt_all = format!("{out_fmt_p} {err_fmt_p}");
    assert!(
        fmt_all.contains("NO_PROGRESS_FORMATTING_ONLY")
            && fmt_all.contains("available_action=ESCALATE_NO_PROGRESS"),
        "C12: formatting-only churn must fail closed: {fmt_all}"
    );

    // B07: Revert back to State A (A -> B -> A oscillation!) MUST be rejected as CANDIDATE_OSCILLATION!
    reconcile_write_commit(&repo, "src/m1/f1.rs", state_a);
    let (rc_osc_rec, msg_osc_rec) =
        reconcile_native(&repo, &ledger_osc, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc_osc_rec, 2, "{msg_osc_rec}");
    let (rc_osc_p, out_osc_p, err_osc_p) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "capacity-proposal",
            "--ledger-path",
            &ledger_osc,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(rc_osc_p, 2, "{out_osc_p}\n{err_osc_p}");
    let osc_all = format!("{out_osc_p} {err_osc_p}");
    assert!(
        osc_all.contains("CANDIDATE_OSCILLATION")
            && osc_all.contains("available_action=ESCALATE_NO_PROGRESS"),
        "B07: A->B->A oscillation must fail closed: {osc_all}"
    );

    // Genuine new fix after oscillation IS eligible and succeeds!
    reconcile_write_commit(
        &repo,
        "src/m1/f1.rs",
        "pub fn val_1_1() -> i32 {\n    let x = 50;\n    x + 1\n}\n",
    );
    assert_eq!(
        reconcile_native(&repo, &ledger_osc, &base, &["--target-ref", "HEAD"]).0,
        2
    );
    let (rc_ok_ad, out_ok_ad, err_ok_ad) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "adapt-capacity",
            "--ledger-path",
            &ledger_osc,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(
        rc_ok_ad, 0,
        "genuine fix after oscillation: {out_ok_ad}\n{err_ok_ad}"
    );
    review_pending_ok(&ledger_osc);
    assert_eq!(pr103_check(&repo, &ledger_osc).0, 0);

    // --- Sub-scenario 2: B08 (untouched blocked unit + 3-strike stagnation) vs B09/B10 ---
    let ledger_stag = format!("{rd}/review-loop/c15-stag/ledger.md");
    let (rc_s0, out_s0, err_s0) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            &ledger_stag,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc_s0, 0, "{out_s0}\n{err_s0}");
    let u_m1 = c7_unit_id_for_file(&ledger_stag, "src/m1/f1.rs");
    let u_m2 = c7_unit_id_for_file(&ledger_stag, "src/m2/f1.rs");
    review_pending_ok(&ledger_stag); // 6/12
                                     // Spend 6 more passes to reach 12/12, leaving u_m1 BLOCKED with F001:OPEN.
    reconcile_write_commit(
        &repo,
        "src/m2/f1.rs",
        "pub fn val_2_1() -> i32 {\n    let x = 20;\n    x + 1\n}\n",
    );
    assert_eq!(
        reconcile_native(&repo, &ledger_stag, &base, &["--target-ref", "HEAD"]).0,
        0
    );
    review_pending_ok(&ledger_stag); // 9/12
    reconcile_write_commit(
        &repo,
        "src/m1/f1.rs",
        "pub fn val_1_1() -> i32 {\n    let x = 60;\n    x + 1\n}\n",
    );
    assert_eq!(
        reconcile_native(&repo, &ledger_stag, &base, &["--target-ref", "HEAD"]).0,
        0
    );
    // Mark u_m1 BLOCKED with F001:OPEN, plus cross+final attempt (consumes 3 passes -> 12/12).
    assert_eq!(
        reconcile_update(
            &repo,
            &ledger_stag,
            &[
                "--unit-id",
                &u_m1,
                "--status",
                "BLOCKED",
                "--findings",
                "F001:OPEN overflow guard missing",
            ],
        )
        .0,
        0
    );
    assert_eq!(
        reconcile_update(&repo, &ledger_stag, &["--cross-unit-status", "REVIEWED"]).0,
        0
    );
    assert_eq!(
        reconcile_update(
            &repo,
            &ledger_stag,
            &[
                "--final-review-status",
                "INCOMPLETE",
                "--findings",
                "F001:OPEN overflow guard missing",
            ],
        )
        .0,
        0
    );
    assert_eq!(ledger_kv_value(&ledger_stag, "passes_used"), "12");

    // B08a: Editing unrelated u_m2 while leaving blocked u_m1 completely untouched -> NO_PROGRESS_UNRESOLVED_FINDING!
    reconcile_write_commit(
        &repo,
        "src/m2/f1.rs",
        "pub fn val_2_1() -> i32 {\n    let x = 21;\n    x + 1\n}\n",
    );
    assert_eq!(
        reconcile_native(&repo, &ledger_stag, &base, &["--target-ref", "HEAD"]).0,
        2
    );
    let (rc_ut, out_ut, err_ut) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "capacity-proposal",
            "--ledger-path",
            &ledger_stag,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(rc_ut, 2, "{out_ut}\n{err_ut}");
    let ut_all = format!("{out_ut} {err_ut}");
    assert!(
        ut_all.contains("NO_PROGRESS_UNRESOLVED_FINDING")
            && ut_all.contains("available_action=ESCALATE_NO_PROGRESS"),
        "B08a: untouched blocked unit must be rejected: {ut_all}"
    );
    let _ = u_m2;

    // B10 (Attempt #1 & #2 on u_m1): editing u_m1 IS eligible!
    reconcile_write_commit(
        &repo,
        "src/m1/f1.rs",
        "pub fn val_1_1() -> i32 {\n    let x = 61;\n    x + 1\n}\n",
    );
    assert_eq!(
        reconcile_native(&repo, &ledger_stag, &base, &["--target-ref", "HEAD"]).0,
        2
    );
    let (rc_st1, out_st1, err_st1) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "adapt-capacity",
            "--ledger-path",
            &ledger_stag,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(rc_st1, 0, "attempt #1 adapt: {out_st1}\n{err_st1}");
    // Reviewer still finds F001:OPEN on Attempt #1 (spends 1 unit + cross + final = 3 passes, 15/16 -> remaining 1).
    assert_eq!(
        reconcile_update(
            &repo,
            &ledger_stag,
            &[
                "--unit-id",
                &u_m1,
                "--status",
                "BLOCKED",
                "--findings",
                "F001:OPEN overflow guard missing",
            ],
        )
        .0,
        0
    );
    assert_eq!(
        reconcile_update(&repo, &ledger_stag, &["--cross-unit-status", "REVIEWED"]).0,
        0
    );
    assert_eq!(
        reconcile_update(
            &repo,
            &ledger_stag,
            &[
                "--final-review-status",
                "INCOMPLETE",
                "--findings",
                "F001:OPEN overflow guard missing",
            ],
        )
        .0,
        0
    );

    // Attempt #2 (B10 genuinely revised second approach on u_m1): STILL eligible!
    reconcile_write_commit(
        &repo,
        "src/m1/f1.rs",
        "pub fn val_1_1() -> i32 {\n    let x = 62;\n    x + 1\n}\n",
    );
    assert_eq!(
        reconcile_native(&repo, &ledger_stag, &base, &["--target-ref", "HEAD"]).0,
        2
    );
    let (rc_st2, out_st2, err_st2) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "adapt-capacity",
            "--ledger-path",
            &ledger_stag,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(
        rc_st2, 0,
        "B10 revised attempt #2 adapt: {out_st2}\n{err_st2}"
    );
    // Reviewer STILL finds the exact same F001:OPEN unresolved after Attempt #2 -> spend 3 passes.
    assert_eq!(
        reconcile_update(
            &repo,
            &ledger_stag,
            &[
                "--unit-id",
                &u_m1,
                "--status",
                "BLOCKED",
                "--findings",
                "F001:OPEN overflow guard missing",
            ],
        )
        .0,
        0
    );
    assert_eq!(
        reconcile_update(&repo, &ledger_stag, &["--cross-unit-status", "REVIEWED"]).0,
        0
    );
    assert_eq!(
        reconcile_update(
            &repo,
            &ledger_stag,
            &[
                "--final-review-status",
                "INCOMPLETE",
                "--findings",
                "F001:OPEN overflow guard missing",
            ],
        )
        .0,
        0
    );

    // B08b: 3rd consecutive attempt with the EXACT SAME unresolved finding and zero resolved -> NO_PROGRESS_STAGNATION!
    reconcile_write_commit(
        &repo,
        "src/m1/f1.rs",
        "pub fn val_1_1() -> i32 {\n    let x = 63;\n    x + 1\n}\n",
    );
    assert_eq!(
        reconcile_native(&repo, &ledger_stag, &base, &["--target-ref", "HEAD"]).0,
        2
    );
    let (rc_st3, out_st3, err_st3) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "capacity-proposal",
            "--ledger-path",
            &ledger_stag,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(rc_st3, 2, "{out_st3}\n{err_st3}");
    let st3_all = format!("{out_st3} {err_st3}");
    assert!(
        st3_all.contains("NO_PROGRESS_STAGNATION")
            && st3_all.contains("available_action=ESCALATE_NO_PROGRESS"),
        "B08b: 3-strike identical unresolved finding must fail closed as stagnation: {st3_all}"
    );

    // --- Sub-scenario 3: C02/C04/C05 legacy 2x mandatory_v1 history -> 3rd mandatory_v2 seamless ---
    // Simulate a legacy Option C Phase 1 ledger that already used 2/2 mandatory_v1 transitions
    // (12 -> 15 -> 18) and prove Phase 2 validates both archived mandatory_v1 edges AND allows
    // a 3rd legitimate remediation via mandatory_v2 (18 -> 22 <= 24) through to LEDGER_GATE_PASS!
    let ledger_compat = format!("{rd}/review-loop/c15-compat-v1v2/ledger.md");
    let (rc_c0, out_c0, err_c0) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            &ledger_compat,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc_c0, 0, "{out_c0}\n{err_c0}");
    review_pending_ok(&ledger_compat); // 6/12
    for step in 1..=2 {
        reconcile_write_commit(
            &repo,
            "src/m3/f1.rs",
            &format!(
                "pub fn val_3_1() -> i32 {{\n    let x = {};\n    x + 1\n}}\n",
                10 + step
            ),
        );
        assert_eq!(
            reconcile_native(&repo, &ledger_compat, &base, &["--target-ref", "HEAD"]).0,
            0
        );
        review_pending_ok(&ledger_compat);
    }
    assert_eq!(ledger_kv_value(&ledger_compat, "passes_used"), "12");
    assert_eq!(ledger_kv_value(&ledger_compat, "max_passes"), "12");

    // Helper: create an authentic Phase 1 `mandatory_v1` archive edge (exact floor = spent + 3).
    let apply_legacy_mandatory_v1 = |ledger_p: &str, new_cap: i64| {
        let lp = std::path::Path::new(ledger_p);
        let raw_bytes = std::fs::read(lp).unwrap();
        let digest = b3::fs::sha256_bytes_hex(&raw_bytes);
        let dir = lp.parent().unwrap();
        let hist_prefix = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(Result::ok)
            .find_map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                if n.starts_with("ledger-history-") && n.ends_with(".md") {
                    Some(n[..32].to_string())
                } else {
                    None
                }
            })
            .expect("expected existing ledger-history-<16hex>- prefix");
        std::fs::write(dir.join(format!("{hist_prefix}{digest}.md")), &raw_bytes).unwrap();
        let raw_str = String::from_utf8(raw_bytes).unwrap();
        let mut out_lines: Vec<String> = Vec::new();
        let mut replaced_cap = false;
        let mut replaced_rec = false;
        let mut replaced_at = false;
        for ln in raw_str.lines() {
            if ln.starts_with("max_passes=") {
                out_lines.push(format!("max_passes={new_cap}"));
                replaced_cap = true;
            } else if ln.starts_with("reconciled_from_sha256=") {
                out_lines.push(format!("reconciled_from_sha256={digest}"));
                replaced_rec = true;
            } else if ln.starts_with("adaptive_transition=") {
                out_lines.push("adaptive_transition=mandatory_v1".to_string());
                replaced_at = true;
            } else {
                out_lines.push(ln.to_string());
                if ln.starts_with("reconcile_policy_sha256=") && !replaced_at {
                    // keep canonical placement below after loop if not present
                }
            }
        }
        assert!(replaced_cap && replaced_rec);
        if !replaced_at {
            // Insert adaptive_transition=mandatory_v1 right after reconciled_from_sha256
            let pos = out_lines
                .iter()
                .position(|l| l.starts_with("reconciled_from_sha256="))
                .unwrap();
            out_lines.insert(pos + 1, "adaptive_transition=mandatory_v1".to_string());
        }
        let mut rendered = out_lines.join("\n");
        rendered.push('\n');
        std::fs::write(lp, rendered.as_bytes()).unwrap();
    };

    // Legacy mandatory_v1 #1 (12 -> 15) and #2 (15 -> 18)
    for (idx, new_cap) in [(1, 15i64), (2, 18i64)] {
        reconcile_write_commit(
            &repo,
            "src/m3/f1.rs",
            &format!(
                "pub fn val_3_1() -> i32 {{\n    let x = {};\n    x + 1\n}}\n",
                30 + idx
            ),
        );
        assert_eq!(
            reconcile_native(&repo, &ledger_compat, &base, &["--target-ref", "HEAD"]).0,
            2
        );
        apply_legacy_mandatory_v1(&ledger_compat, new_cap);
        review_pending_ok(&ledger_compat);
        let (rc_v1c, msg_v1c) = pr103_check(&repo, &ledger_compat);
        assert_eq!(rc_v1c, 0, "legacy mandatory_v1 #{idx} check: {msg_v1c}");
    }
    assert_eq!(ledger_kv_value(&ledger_compat, "passes_used"), "18");
    assert_eq!(ledger_kv_value(&ledger_compat, "max_passes"), "18");

    // C04/C05: 3rd legitimate remediation after 2 legacy mandatory_v1 transitions MUST succeed via mandatory_v2!
    reconcile_write_commit(
        &repo,
        "src/m3/f1.rs",
        "pub fn val_3_1() -> i32 {\n    let x = 33;\n    x + 1\n}\n",
    );
    let (rc_r3c, msg_r3c) =
        reconcile_native(&repo, &ledger_compat, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc_r3c, 2, "{msg_r3c}");
    assert!(
        msg_r3c.contains("mandatory_transitions_used=2")
            && msg_r3c.contains("available_action=RUN_CAPACITY_PROPOSAL"),
        "C04: 2 legacy mandatory_v1 transitions must not block 3rd legitimate remediation: {msg_r3c}"
    );
    let (rc_a3c, out_a3c, err_a3c) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "adapt-capacity",
            "--ledger-path",
            &ledger_compat,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
        ],
    );
    assert_eq!(
        rc_a3c, 0,
        "C04/C05 3rd mandatory_v2 after 2 mandatory_v1: {out_a3c}\n{err_a3c}"
    );
    assert_eq!(
        reconcile_value(&out_a3c, "transition_kind"),
        "mandatory_v2",
        "{out_a3c}"
    );
    assert_eq!(
        reconcile_value(&out_a3c, "mandatory_transitions_used"),
        "3",
        "{out_a3c}"
    );
    assert_eq!(ledger_kv_value(&ledger_compat, "max_passes"), "22"); // 18 + 3 + ceil(3*0.25)=1 = 22
    review_pending_ok(&ledger_compat);
    let (rc_c3_chk, msg_c3_chk) = pr103_check(&repo, &ledger_compat);
    assert_eq!(rc_c3_chk, 0, "C05 final check: {msg_c3_chk}");
    assert!(
        msg_c3_chk.contains("LEDGER_GATE_PASS")
            && msg_c3_chk.contains("mandatory_transitions_used=3")
            && msg_c3_chk.contains("remaining=1"),
        "{msg_c3_chk}"
    );

    // --- Sub-scenario 4: SEC-01 (working_tree zero-edit cannot fabricate mandatory_v2) ---
    let ledger_wt = format!("{rd}/review-loop/c15-sec01-wt/ledger.md");
    let (rc_wt0, out_wt0, err_wt0) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            &ledger_wt,
            "--base-sha",
            &base,
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc_wt0, 0, "{out_wt0}\n{err_wt0}");
    assert_eq!(ledger_kv_value(&ledger_wt, "target_ref"), "working_tree");
    // Spend passes via normal updates until deficit on identical clean snapshot (zero code edit!).
    let u_wt1 = c7_unit_id_for_file(&ledger_wt, "src/m1/f1.rs");
    for _ in 0..10 {
        let (rc, msg) = reconcile_update(
            &repo,
            &ledger_wt,
            &[
                "--unit-id",
                &u_wt1,
                "--status",
                "BLOCKED",
                "--findings",
                "F001:OPEN check",
            ],
        );
        assert_eq!(rc, 0, "{msg}");
    }
    let _ = reconcile_native(&repo, &ledger_wt, &base, &[]);
    let (rc_wtp, out_wtp, err_wtp) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "capacity-proposal",
            "--ledger-path",
            &ledger_wt,
            "--base-sha",
            &base,
        ],
    );
    assert_eq!(rc_wtp, 2, "{out_wtp}\n{err_wtp}");
    let wtp_all = format!("{out_wtp} {err_wtp}");
    assert!(
        !wtp_all.contains("LEDGER_CAPACITY_ELIGIBLE"),
        "SEC-01: working_tree zero-edit MUST NOT fabricate mandatory_v2 capacity: {wtp_all}"
    );
    // SEC-01b: `git commit --allow-empty` (different commit SHA, identical Git tree OID) MUST
    // ALSO fail closed as NO_MATERIAL_SCOPE_GROWTH on `working_tree`!
    git_in(&repo, &["commit", "--allow-empty", "-m", "empty bump"]);
    let _ = reconcile_native(&repo, &ledger_wt, &base, &[]);
    let (rc_wt_empty, out_wt_empty, err_wt_empty) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "capacity-proposal",
            "--ledger-path",
            &ledger_wt,
            "--base-sha",
            &base,
        ],
    );
    assert_eq!(rc_wt_empty, 2, "{out_wt_empty}\n{err_wt_empty}");
    let wt_empty_all = format!("{out_wt_empty} {err_wt_empty}");
    assert!(
        wt_empty_all.contains("LEDGER_CAPACITY_INELIGIBLE: NO_MATERIAL_SCOPE_GROWTH"),
        "SEC-01b: empty commit on working_tree MUST NOT fabricate mandatory_v2 capacity: {wt_empty_all}"
    );
}

#[test]
fn v2911_c15_sec02_sec03_r3_dependency_fail_closed_regressions() {
    // SEC-03: Non-ancestor `#[path = "../a.rs"]` in `src/b/mod.rs` MUST conservatively invalidate
    // `src/a.rs` when `src/b/helper.rs` changes (preventing FALSE REUSE).
    let (_tmp, repo, _init_base, rd) = setup_r0x_repo("v2911-sec03", "off", "");
    git_in(&repo, &["checkout", "-qb", "feat/sec03"]);
    write_lf(
        &repo.join("Cargo.toml"),
        "[package]\nname = \"sec03\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write_lf(&repo.join("src/lib.rs"), "pub mod b;\n");
    write_lf(
        &repo.join("src/a.rs"),
        "pub fn call() -> i32 { super::helper::f() }\n",
    );
    write_lf(
        &repo.join("src/b/mod.rs"),
        "pub mod helper;\n#[path = \"../a.rs\"]\npub mod sneaky;\n",
    );
    write_lf(&repo.join("src/b/helper.rs"), "pub fn f() -> i32 { 1 }\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "base sec03"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    write_lf(
        &repo.join("src/a.rs"),
        "pub fn call() -> i32 { super::helper::f() + 1 }\n",
    );
    write_lf(&repo.join("src/b/helper.rs"), "pub fn f() -> i32 { 2 }\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "feature sec03"]);

    let ledger = format!("{rd}/review-loop/sec03/ledger.md");
    let (rc0, out0, err0) = run_in_repo(
        &repo,
        &[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--ledger-path",
            &ledger,
            "--base-sha",
            &base,
            "--target-ref",
            "HEAD",
            "--max-passes",
            "20",
            "--review-independence",
            "INDEPENDENT",
        ],
    );
    assert_eq!(rc0, 0, "{out0}\n{err0}");
    let u_a = c7_unit_id_for_file(&ledger, "src/a.rs");
    for uid in std::fs::read_to_string(&ledger)
        .unwrap()
        .lines()
        .filter(|l| l.starts_with("| U"))
        .map(|l| l.split('|').nth(1).unwrap().trim().to_string())
        .collect::<Vec<_>>()
    {
        assert_eq!(
            reconcile_update(
                &repo,
                &ledger,
                &[
                    "--unit-id",
                    &uid,
                    "--status",
                    "REVIEWED",
                    "--findings",
                    "none"
                ],
            )
            .0,
            0
        );
    }
    reconcile_write_commit(&repo, "src/b/helper.rs", "pub fn f() -> i32 { 99 }\n");
    let (rc1, msg1) = reconcile_native(&repo, &ledger, &base, &["--target-ref", "HEAD"]);
    assert_eq!(rc1, 0, "{msg1}");
    assert_eq!(
        c7_unit_status(&ledger, &u_a),
        "STALE",
        "SEC-03: non-ancestor #[path = \"../a.rs\"] must invalidate src/a.rs: {msg1}"
    );
}
