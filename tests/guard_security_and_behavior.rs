//! Cross-platform behavioral and security integration tests for `b3 guard` and `b3 install product`.
//! Comprehensive native integration coverage for guard, context-routing, tshirt-hierarchical,
//! research-ship, smoke-ship-product, and ship-behavior suites using fast Rust repo cloning
//! and in-memory fixture generation.

mod common;

#[path = "reliability/parser_roundtrips.rs"]
mod v293_parser_roundtrips;

use common::{
    canonical_test_artifact, clone_seeded_git_repo, create_dir_link, ensure_test_run_dir, git_in,
    git_in_status, init_fresh_git_repo, prepend_path_env, run_b3 as raw_run_b3,
    run_b3_combined as run_b3, run_b3_env_combined as run_b3_env, write_lf, write_mock_gh,
    TempDirGuard,
};
use std::fs;
use std::path::Path;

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

fn create_file_link(link: &Path, target: &Path) {
    if let Some(parent) = link.parent() {
        fs::create_dir_all(parent).expect("create file link parent");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).expect("create unix file symlink");
    }
    #[cfg(windows)]
    {
        // Try file symlink first; if unprivileged Windows blocks file symlinks, fall back to a
        // directory junction on the parent container when tests use a subdir link.
        if std::os::windows::fs::symlink_file(target, link).is_err() {
            panic!(
                "symlink_file failed for {}; use directory junction for Windows tests",
                link.display()
            );
        }
    }
}

fn verify_cmd_fail(code: i32, msg: &str) -> String {
    if cfg!(windows) {
        format!("Write-Output '{msg}'; exit {code}")
    } else {
        format!("echo '{msg}'; exit {code}")
    }
}

fn verify_cmd_big_fail() -> String {
    if cfg!(windows) {
        "1..1500 | ForEach-Object { 10001..10010 -join 9 }; exit 2".to_string()
    } else {
        "awk 'BEGIN{for(i=1;i<=1500;i++) print \"10001910002910003910004910005910006910007910008910009910010\"}'; exit 2".to_string()
    }
}

fn verify_cmd_touch_sentinel(sentinel: &Path) -> String {
    let s = sentinel.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        format!("Set-Content '{s}' 'ran'; exit 0")
    } else {
        format!("touch '{s}'")
    }
}

fn extract_kv<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("{key}=");
    text.lines().find_map(|l| l.trim().strip_prefix(&prefix))
}

fn parse_unit_ids_by_files(ledger_text: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for line in ledger_text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('|').map(str::trim).collect();
        if cols.len() >= 13 && cols[1].starts_with('U') {
            map.insert(cols[12].to_string(), cols[1].to_string());
        }
    }
    map
}

#[cfg(windows)]
fn to_windows_short_path(path: &Path) -> Option<std::path::PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    extern "system" {
        fn GetShortPathNameW(
            lpsz_long_path: *const u16,
            lpsz_short_path: *mut u16,
            cch_buffer: u32,
        ) -> u32;
    }

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let needed = unsafe { GetShortPathNameW(wide.as_ptr(), std::ptr::null_mut(), 0) };
    if needed == 0 {
        return None;
    }
    let mut buf = vec![0u16; needed as usize];
    let written = unsafe { GetShortPathNameW(wide.as_ptr(), buf.as_mut_ptr(), needed) };
    if written == 0 || written >= needed {
        return None;
    }
    Some(std::path::PathBuf::from(OsString::from_wide(
        &buf[..written as usize],
    )))
}

#[test]
fn standalone_verify_provenance_containment_and_large_output() {
    let tmp = TempDirGuard::new("guard-verify-prov");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(&repo.join("src/a.ts"), "export const a = 1;\n");
    write_lf(&repo.join("package.json"), "{\"name\":\"x\"}\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed"]);
    let head = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();
    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let seed_rec = canonical_test_artifact(&repo, "evidence/seed.verify");

    // 1. Seed valid receipt + provenance validation
    let (c, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        "echo prov-ok",
        "--receipt-path",
        &seed_rec,
        "--relevant-paths",
        "src/a.ts",
    ]);
    assert_eq!(c, 0, "seed verify-run failed: {out}\n{err}");
    assert!(out.contains("VERIFY_PASS:"), "out={out}");

    let (c, out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &seed_rec,
    ]);
    assert_eq!(c, 0, "seed verify-check failed: {out}");
    assert!(out.contains("VERIFY_VALID:"), "out={out}");

    let seed_raw = fs::read_to_string(&seed_rec).unwrap();
    let tree_sha = extract_kv(&seed_raw, "tree_hash").unwrap().to_string();

    let outside_dir = tmp.path.join("outside-logs");
    fs::create_dir_all(&outside_dir).unwrap();
    write_lf(&tmp.path.join("escape.log"), "outside repo\n");
    write_lf(&outside_dir.join("secret.log"), "outside secret\n");
    let bad_dir = run_dir.join("evidence");
    let junc = bad_dir.join("extlink");
    create_dir_link(&junc, &outside_dir);
    let miss_log = canonical_test_artifact(&repo, "evidence/missing.log");
    let junc_log = canonical_test_artifact(&repo, "evidence/extlink/secret.log");

    write_lf(
        &bad_dir.join("nocmd.verify"),
        &format!("schema=b3-verify-v1\ntask_id=t1\nscope=scoped\nhead_sha={head}\ntree_hash={tree_sha}\nrelevant_paths=src/a.ts\nexit_code=0\nstatus=PASS\nlog_path=none\ntimestamp_utc=2026-11-22T10:00:00Z\n"),
    );
    write_lf(
        &bad_dir.join("badts.verify"),
        &format!("schema=b3-verify-v1\ntask_id=t1\nscope=scoped\nhead_sha={head}\ntree_hash={tree_sha}\nrelevant_paths=src/a.ts\nexit_code=0\nstatus=PASS\ncommand=echo ok\nlog_path=none\ntimestamp_utc=bad-time\n"),
    );
    write_lf(
        &bad_dir.join("misslog.verify"),
        &format!("schema=b3-verify-v1\ntask_id=t1\nscope=scoped\nhead_sha={head}\ntree_hash={tree_sha}\nrelevant_paths=src/a.ts\nexit_code=0\nstatus=PASS\ncommand=echo ok\nlog_path={miss_log}\ntimestamp_utc=2026-11-22T10:00:00Z\n"),
    );
    for (name, lp) in [
        ("travlog.verify", "../escape.log"),
        ("abslog.verify", "/etc/passwd"),
        ("junclog.verify", junc_log.as_str()),
        ("gitlog1.verify", ".git/HEAD"),
        ("gitlog2.verify", "././.git/HEAD"),
        ("gitlog3.verify", ".GIT/HEAD"),
    ] {
        write_lf(
            &bad_dir.join(name),
            &format!("schema=b3-verify-v1\ntask_id=t1\nscope=scoped\nhead_sha={head}\ntree_hash={tree_sha}\nrelevant_paths=src/a.ts\nexit_code=0\nstatus=PASS\ncommand=echo ok\nlog_path={lp}\ntimestamp_utc=2026-11-22T10:00:00Z\n"),
        );
    }

    for (name, expect) in [
        ("nocmd.verify", "VERIFY_CORRUPT: missing field 'command'"),
        ("badts.verify", "VERIFY_CORRUPT: invalid timestamp_utc"),
        ("misslog.verify", "VERIFY_CORRUPT: missing log_path"),
        ("travlog.verify", "VERIFY_CORRUPT: invalid log_path"),
        ("abslog.verify", "VERIFY_CORRUPT: invalid log_path"),
        ("junclog.verify", "VERIFY_CORRUPT: invalid log_path"),
        ("gitlog1.verify", "VERIFY_CORRUPT: invalid log_path"),
        ("gitlog2.verify", "VERIFY_CORRUPT: invalid log_path"),
        ("gitlog3.verify", "VERIFY_CORRUPT: invalid log_path"),
    ] {
        let rec_path = canonical_test_artifact(&repo, &format!("evidence/{name}"));
        let (rc, rout, rerr) = run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &rec_path,
        ]);
        assert_eq!(rc, 1, "expected 1 for {name}: {rout}\n{rerr}");
        assert!(
            rerr.contains(expect) || rout.contains(expect),
            "{name}: {rout}\n{rerr}"
        );
    }

    // 2. R016 Pre-execution containment: sentinel MUST NEVER be created
    let sentinel = tmp.path.join("sentinel-never-ran.txt");
    let sentinel_cmd = verify_cmd_touch_sentinel(&sentinel);
    let abs_esc_log = tmp.path.join("escape-run.log");
    let abs_esc_rec = tmp.path.join("escape-rec.verify");
    let dot_rec = repo.join("file.");
    let ok_rec = canonical_test_artifact(&repo, "evidence/ok.verify");
    let dirrec = bad_dir.join("dirrec");
    fs::create_dir_all(&dirrec).unwrap();
    let junc_bad_log = canonical_test_artifact(&repo, "evidence/extlink/evil-run.log");
    let junc_bad_rec = canonical_test_artifact(&repo, "evidence/extlink/evil.verify");
    let dirrec_str = dirrec.to_string_lossy().replace('\\', "/");

    for bad_log in [
        "../escape-run.log",
        abs_esc_log.to_str().unwrap(),
        junc_bad_log.as_str(),
    ] {
        let (lc, lout, lerr) = run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            &sentinel_cmd,
            "--receipt-path",
            &ok_rec,
            "--log-path",
            bad_log,
        ]);
        assert_eq!(lc, 1, "bad log {bad_log}: {lout}\n{lerr}");
        assert!(
            lerr.contains("VERIFY_RUN_FAIL: invalid log_path"),
            "{bad_log}: {lerr}"
        );
    }
    for bad_rec in [
        "../escape-rec.verify",
        abs_esc_rec.to_str().unwrap(),
        ".git/evil.verify",
        ".git./hooks/probe",
        "sub/.git/config",
        dot_rec.to_str().unwrap(),
        "/c/tmp/.git./x",
        ".b3/ship/verify/legacy.verify",
        junc_bad_rec.as_str(),
        dirrec_str.as_str(),
    ] {
        let (rc, rout, rerr) = run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            &sentinel_cmd,
            "--receipt-path",
            bad_rec,
        ]);
        assert_eq!(rc, 1, "bad rec {bad_rec}: {rout}\n{rerr}");
        assert!(
            rerr.contains("VERIFY_RUN_FAIL: invalid receipt_path"),
            "{bad_rec}: {rerr}"
        );
    }
    assert!(
        !sentinel.exists(),
        "pre-execution containment failed: verify_cmd ran!"
    );
    assert!(!abs_esc_log.exists());
    assert!(!abs_esc_rec.exists());
    assert!(!outside_dir.join("evil-run.log").exists());
    assert!(!repo.join(".git/evil.verify").exists());
    remove_dir_link_only(&junc);

    // 3. Relative/nested CWD canonicalization stores canonical state log_path
    #[cfg(unix)]
    let canon_repo = fs::canonicalize(&repo).unwrap_or_else(|_| repo.clone());
    #[cfg(not(unix))]
    let canon_repo = repo.clone();
    let abs_rec = canonical_test_artifact(&repo, "evidence/relroot.verify");
    let abs_log = canonical_test_artifact(&repo, "evidence/relroot.log");
    let relroot_cmd = if cfg!(windows) {
        "1..40 | ForEach-Object { \"line-$_\" }"
    } else {
        "i=1; while [ $i -le 40 ]; do echo line-$i; i=$((i+1)); done"
    };
    let (rc, rout, rerr) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--verify-cmd",
            relroot_cmd,
            "--receipt-path",
            &abs_rec,
            "--log-path",
            &abs_log,
            "--relevant-paths",
            "src/a.ts",
        ],
        Some(&canon_repo),
        &[],
        &[],
    );
    assert_eq!(rc, 0, "relroot verify-run failed: {rout}\n{rerr}");
    let rel_txt = fs::read_to_string(&abs_rec).unwrap();
    assert!(
        rel_txt.contains(&format!("log_path={abs_log}\n")),
        "expected canonical log_path: {rel_txt}"
    );
    let (cc, _, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &abs_rec,
    ]);
    assert_eq!(cc, 0);

    // 4. Command mismatch, scope mismatch, ALL coverage -> VERIFY_STALE on dependency edit
    let (_, _, merr) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &seed_rec,
        "--expected-cmd",
        "echo other",
    ]);
    assert!(merr.contains("VERIFY_MISMATCH: command mismatch"), "{merr}");

    let (_, _, serr) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &seed_rec,
        "--relevant-paths",
        "src/a.ts,package.json",
    ]);
    assert!(
        serr.contains("VERIFY_SCOPE_MISMATCH: uncovered path (package.json)"),
        "{serr}"
    );

    let all_rec = canonical_test_artifact(&repo, "evidence/all.verify");
    let (ac, _, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        "echo full-suite",
        "--receipt-path",
        &all_rec,
    ]);
    assert_eq!(ac, 0);
    let (ac2, _, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &all_rec,
        "--expected-cmd",
        "echo full-suite",
        "--relevant-paths",
        "src/a.ts,package.json",
    ]);
    assert_eq!(ac2, 0);
    write_lf(&repo.join("package.json"), "{\"name\":\"x\",\"v\":2}\n");
    let (sc, sout, serr) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &all_rec,
        "--relevant-paths",
        "src/a.ts,package.json",
    ]);
    assert_eq!(sc, 2);
    assert!(
        serr.contains("VERIFY_STALE:") || sout.contains("VERIFY_STALE:"),
        "{sout}\n{serr}"
    );

    // 5. Failing verify-run writes FAIL receipt + log -> VERIFY_FAILED_RECEIPT; >64KB output truncation (<=36 stdout/stderr lines + full .log persisted)
    let fail_cmd = verify_cmd_fail(3, "bad-check");
    let fail_rec = canonical_test_artifact(&repo, "evidence/fail.verify");
    let (fc, fout, ferr) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &fail_cmd,
        "--receipt-path",
        &fail_rec,
        "--task-id",
        "TFAIL",
    ]);
    assert_eq!(fc, 1, "{fout}\n{ferr}");
    assert!(
        ferr.contains("VERIFY_FAIL:") || fout.contains("VERIFY_FAIL:"),
        "{fout}\n{ferr}"
    );
    assert!(Path::new(&format!("{fail_rec}.log")).is_file());
    let (vfc, _, vferr) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &fail_rec,
    ]);
    assert_eq!(vfc, 1);
    assert!(vferr.contains("VERIFY_FAILED_RECEIPT:"), "{vferr}");

    let big_cmd = verify_cmd_big_fail();
    let big_rec = canonical_test_artifact(&repo, "evidence/big.verify");
    let (bc, bout, berr) = raw_run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &big_cmd,
        "--receipt-path",
        &big_rec,
    ]);
    assert_eq!(bc, 1, "big output verify-run must exit 1: {bout}\n{berr}");
    let combined = format!("{bout}\n{berr}");
    assert!(combined.contains("VERIFY_FAIL: exit=2 "), "{combined}");
    assert!(
        combined.lines().count() <= 36,
        "output lines exceeded 36: {}",
        combined.lines().count()
    );
    let big_log = fs::read_to_string(format!("{big_rec}.log")).unwrap();
    assert!(
        big_log.lines().count() >= 1500,
        "full log truncated: {}",
        big_log.lines().count()
    );

    // 6. Broken git binary fails closed on verify-check
    let bad_git_dir = tmp.path.join("bad-git-bin");
    write_mock_gh(
        &bad_git_dir,
        "git",
        "process.stderr.write('fatal: simulated git failure\\n'); process.exit(128);\n",
    );
    let bad_path = prepend_path_env(&bad_git_dir);
    let (gc, gout, gerr) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &seed_rec,
        ],
        None,
        &[("PATH", &bad_path)],
        &[],
    );
    assert_ne!(
        gc, 0,
        "verify-check must fail closed on broken git binary: {gout}\n{gerr}"
    );
}

#[test]
fn verify_check_target_commit_sha_validates_and_rejects_mismatch() {
    let tmp = TempDirGuard::new("guard-verify-target-sha");
    let repo = tmp.path.join("repo");
    let base_sha = clone_seeded_git_repo(&repo);
    let r_str = repo.to_str().unwrap();
    let v1_rec = canonical_test_artifact(&repo, "v1.verify");

    let (vr_c, vr_out, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        "echo verified-ok",
        "--receipt-path",
        &v1_rec,
        "--task-id",
        "T001",
        "--relevant-paths",
        "src/app.txt",
    ]);
    assert_eq!(vr_c, 0, "verify-run failed: {vr_out}");

    let (ok_c, ok_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &v1_rec,
        "--relevant-paths",
        "src/app.txt",
        "--target-commit-sha",
        &base_sha,
    ]);
    assert_eq!(ok_c, 0, "verify-check --target-commit-sha failed: {ok_out}");
    assert!(
        ok_out.starts_with("VERIFY_VALID: task=T001 scope=scoped tree="),
        "out={ok_out}"
    );

    write_lf(&repo.join("src/app.txt"), "v2\n");
    git_in(&repo, &["add", "src/app.txt"]);
    git_in(&repo, &["commit", "-qm", "advance head"]);
    let head2 = git_in(&repo, &["rev-parse", "HEAD"]);

    let (stale_c, stale_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &v1_rec,
        "--relevant-paths",
        "src/app.txt",
        "--target-commit-sha",
        &head2,
    ]);
    assert_eq!(
        stale_c, 2,
        "mismatched target commit must fail stale: {stale_out}"
    );
    assert!(
        stale_out.contains("VERIFY_STALE: head_sha="),
        "out={stale_out}"
    );

    let (bad_c, bad_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &v1_rec,
        "--relevant-paths",
        "src/app.txt",
        "--target-commit-sha",
        "0000000000000000000000000000000000000000",
    ]);
    assert_eq!(bad_c, 1, "unknown target commit must exit 1: {bad_out}");
    assert!(
        bad_out
            .contains("GIT_ERROR: git rev-parse 0000000000000000000000000000000000000000 failed:"),
        "out={bad_out}"
    );
}

#[test]
fn snapshot_safety_and_ignored_b3_isolation() {
    let tmp = TempDirGuard::new("guard-snap-iso");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(&repo.join(".gitignore"), ".b3/\n");
    write_lf(&repo.join("main.ts"), "export const baseline = 1;\n");
    git_in(&repo, &["add", ".gitignore", "main.ts"]);
    git_in(&repo, &["commit", "-qm", "baseline"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();

    // 1. Clean snapshot + cleared diff -> CLEAN_AFTER_FIX then EMPTY_DIFF
    write_lf(&repo.join("temporary.ts"), "temporary change\n");
    let (sc, snap, serr) = run_b3(&["guard", "snapshot", "--repo-root", r_str]);
    assert_eq!(sc, 0, "{serr}");
    let snap = snap.trim();
    assert_eq!(snap.len(), 40);
    assert!(git_in(&repo, &["stash", "list"]).is_empty());

    fs::remove_file(repo.join("temporary.ts")).unwrap();
    let (dc, dout, _) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
        "--prev-sha",
        snap,
    ]);
    assert_eq!(dc, 0);
    assert!(dout.contains("size_class=CLEAN_AFTER_FIX"), "{dout}");
    assert!(dout.contains("delta_files=temporary.ts"), "{dout}");

    let (ec, _, eerr) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
    ]);
    assert_eq!(ec, 2);
    assert!(eerr.contains("EMPTY_DIFF"), "{eerr}");

    // 2. Failed snapshot on credentials.json and .env leaves zero new .git/objects
    for (fname, body) in [
        ("credentials.json", "{\"secret\":\"snapshot-test-unique\"}"),
        (".env", "API_SECRET=12345\n"),
    ] {
        write_lf(&repo.join(fname), body);
        let oid = git_in(&repo, &["hash-object", "--", fname]);
        let (fc, fout, ferr) = run_b3(&["guard", "snapshot", "--repo-root", r_str]);
        assert_eq!(fc, 1, "{fname}: {fout}\n{ferr}");
        assert!(
            ferr.contains("sensitive path cannot be snapshotted"),
            "{ferr}"
        );
        let (cat_c, _, _) = git_in_status(&repo, &["cat-file", "-e", &oid]);
        assert_ne!(cat_c, 0, "secret blob {fname} was written to .git/objects!");
        fs::remove_file(repo.join(fname)).unwrap();
    }

    // 3. Ignored .b3/worktrees and review-loop state ignored in snapshot, diff-scope, verify-check, mechanical-check
    write_lf(
        &repo.join(".b3/worktrees/w1/scratch.txt"),
        "worktree scratch\n",
    );
    write_lf(&repo.join(".b3/ship/review-loop/r1/state.md"), "iter: 1\n");
    write_lf(&repo.join("src/app.ts"), "export const v = 2;\n");

    let claim_rec = canonical_test_artifact(&repo, "evidence/claim.verify");
    let (vc1, _, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        "echo iso-ok",
        "--receipt-path",
        &claim_rec,
        "--relevant-paths",
        "src/app.ts",
    ]);
    assert_eq!(vc1, 0);
    write_lf(&repo.join(".b3/ship/review-loop/r1/state.md"), "iter: 2\n");
    let (vchk, _, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &claim_rec,
    ]);
    assert_eq!(vchk, 0);

    let (ig_snap_c, ig_snap, ig_err) = run_b3(&["guard", "snapshot", "--repo-root", r_str]);
    assert_eq!(ig_snap_c, 0, "{ig_err}");
    let tree_list = git_in(&repo, &["ls-tree", "-r", "--name-only", ig_snap.trim()]);
    assert!(!tree_list.contains(".b3/"), "tree leaked .b3: {tree_list}");

    let (ds_c, ds_out, _) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
    ]);
    assert_eq!(ds_c, 0);
    assert!(ds_out.contains("review_files=src/app.ts"), "{ds_out}");
    assert!(!ds_out.contains(".b3/"), "{ds_out}");

    let (mc_c, mc_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
        "--allowed-paths",
        "src/app.ts",
    ]);
    assert_eq!(mc_c, 0, "{mc_out}");
    assert!(mc_out.contains("MECHANICAL_OK"), "{mc_out}");

    // Staging .b3 checkpoint forcefully must block precommit
    git_in(&repo, &["add", "-f", ".b3/ship/review-loop/r1/state.md"]);
    let (pc_c, _, pc_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/app.ts,.b3/ship/review-loop/r1/state.md",
    ]);
    assert_eq!(pc_c, 1);
    assert!(pc_err.contains("checkpoint staged"), "{pc_err}");
}

#[test]
fn precommit_and_receipt_git_invariants() {
    let tmp = TempDirGuard::new("guard-pc-git");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(&repo.join("src/a.ts"), "export const a = 1;\n");
    write_lf(&repo.join("src/b.ts"), "export const b = 1;\n");
    write_lf(&repo.join("src/c.ts"), "export const c = 1;\n");
    write_lf(&repo.join("src/del.ts"), "export const d = 1;\n");
    write_lf(
        &repo.join("src/[id]/page.tsx"),
        "export const Page = () => 1;\n",
    );
    write_lf(&repo.join("src/café.ts"), "export const cafe = 1;\n");
    write_lf(&repo.join("docs/tài liệu [1] spaced.md"), "uni1\n");
    write_lf(&repo.join("docs/ lead.md"), "lead1\n");
    write_lf(&repo.join("config/.env.example"), "TOKEN=placeholder\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();

    // 1. Parallel wave HEAD advance ancestry + amend invalidation
    write_lf(&repo.join("src/a.ts"), "export const a = 2;\n");
    write_lf(&repo.join("src/b.ts"), "export const b = 2;\n");
    let r_t1 = canonical_test_artifact(&repo, "evidence/T001.verify");
    let r_t2 = canonical_test_artifact(&repo, "evidence/T002.verify");
    let r_all = canonical_test_artifact(&repo, "evidence/ALL.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo t1",
            "--receipt-path",
            &r_t1,
            "--task-id",
            "T001",
            "--relevant-paths",
            "src/a.ts"
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo t2",
            "--receipt-path",
            &r_t2,
            "--task-id",
            "T002",
            "--relevant-paths",
            "src/b.ts"
        ])
        .0,
        0
    );
    git_in(&repo, &["add", "src/a.ts"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            r_str,
            "--allowed-paths",
            "src/a.ts",
            "--require-verify-receipt",
            &r_t1
        ])
        .0,
        0
    );
    git_in(&repo, &["commit", "-qm", "T001"]);
    // After H0 -> H1 commit, T002 receipt remains valid!
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_t2
        ])
        .0,
        0
    );
    git_in(&repo, &["add", "src/b.ts"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            r_str,
            "--allowed-paths",
            "src/b.ts",
            "--require-verify-receipt",
            &r_t2
        ])
        .0,
        0
    );
    git_in(&repo, &["commit", "-qm", "T002"]);

    write_lf(&repo.join("src/c.ts"), "export const c = 2;\n");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo all",
            "--receipt-path",
            &r_all,
            "--task-id",
            "FINAL"
        ])
        .0,
        0
    );
    git_in(&repo, &["add", "src/c.ts"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            r_str,
            "--allowed-paths",
            "src/c.ts",
            "--require-verify-receipt",
            &r_all
        ])
        .0,
        0
    );
    git_in(&repo, &["commit", "-qm", "T003"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_all
        ])
        .0,
        0
    );

    // History rewrite via amend invalidates ancestry even with identical tree content
    let r_amend = canonical_test_artifact(&repo, "evidence/amend.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &r_amend,
            "--relevant-paths",
            "src/c.ts"
        ])
        .0,
        0
    );
    git_in(&repo, &["commit", "--amend", "-q", "-m", "T003-amended"]);
    let (am_c, _, am_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &r_amend,
    ]);
    assert_eq!(am_c, 2);
    assert!(am_err.contains("VERIFY_STALE:"), "{am_err}");

    // 2. H-03 BROKEN_STAGED_CONTENT with WT == HEAD -> VERIFY_STALE + precommit mismatch
    let r_h03 = canonical_test_artifact(&repo, "evidence/h03.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo h03",
            "--receipt-path",
            &r_h03,
            "--relevant-paths",
            "src/a.ts"
        ])
        .0,
        0
    );
    write_lf(&repo.join("src/a.ts"), "BROKEN_STAGED_CONTENT\n");
    git_in(&repo, &["add", "src/a.ts"]);
    write_lf(&repo.join("src/a.ts"), "export const a = 2;\n");
    let (h03_c, _, h03_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &r_h03,
    ]);
    assert_eq!(h03_c, 2);
    assert!(h03_err.contains("VERIFY_STALE:"), "{h03_err}");
    let (h03_pc, _, h03_pc_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/a.ts",
        "--require-verify-receipt",
        &r_h03,
    ]);
    assert_eq!(h03_pc, 1);
    assert!(
        h03_pc_err.contains("staged content differs from working tree"),
        "{h03_pc_err}"
    );
    git_in(&repo, &["reset", "-q", "HEAD", "src/a.ts"]);

    // 3. Partial staging + git rm --cached + R006 IgnoreDirtyPaths mismatch vs staged-ignored block
    write_lf(&repo.join("src/a.ts"), "export const a = 3;\n");
    write_lf(&repo.join("src/new.ts"), "export const n = 1;\n");
    fs::remove_file(repo.join("src/del.ts")).unwrap();
    write_lf(&repo.join("src/b.ts"), "export const b = 99;\n");

    let r_part = canonical_test_artifact(&repo, "evidence/part.verify");
    let r_part_all = canonical_test_artifact(&repo, "evidence/part-all.verify");
    let r_part_ign = canonical_test_artifact(&repo, "evidence/part-ign.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo part",
            "--receipt-path",
            &r_part,
            "--relevant-paths",
            "src/a.ts,src/new.ts,src/del.ts"
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo all",
            "--receipt-path",
            &r_part_all
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo ign",
            "--receipt-path",
            &r_part_ign,
            "--ignore-dirty-paths",
            "src/b.ts"
        ])
        .0,
        0
    );

    git_in(&repo, &["add", "src/a.ts", "src/new.ts"]);
    let (p1, _, p1_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/a.ts,src/new.ts,src/del.ts",
        "--require-verify-receipt",
        &r_part,
    ]);
    assert_eq!(p1, 1);
    assert!(
        p1_err.contains("unstaged changes in receipt scope") && p1_err.contains("src/del.ts"),
        "{p1_err}"
    );

    git_in(&repo, &["add", "-u", "src/del.ts"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            r_str,
            "--allowed-paths",
            "src/a.ts,src/new.ts,src/del.ts",
            "--require-verify-receipt",
            &r_part
        ])
        .0,
        0
    );

    // ALL receipt blocks dirty src/b.ts; IgnoreDirtyPaths mismatch -> VERIFY_STALE
    let (pa_c, _, pa_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/a.ts,src/new.ts,src/del.ts",
        "--require-verify-receipt",
        &r_part_all,
    ]);
    assert_eq!(pa_c, 1);
    assert!(pa_err.contains("src/b.ts"), "{pa_err}");

    let (pm_c, _, pm_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/a.ts,src/new.ts,src/del.ts",
        "--require-verify-receipt",
        &r_part_all,
        "--ignore-dirty-paths",
        "src/b.ts",
    ]);
    assert_eq!(pm_c, 1);
    assert!(pm_err.contains("VERIFY_STALE:"), "{pm_err}");

    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            r_str,
            "--allowed-paths",
            "src/a.ts,src/new.ts,src/del.ts",
            "--require-verify-receipt",
            &r_part_ign,
            "--ignore-dirty-paths",
            "src/b.ts"
        ])
        .0,
        0
    );

    // Staging an ignored path MUST block even when AllowedPaths covers it
    git_in(&repo, &["add", "src/b.ts"]);
    let (si_c, _, si_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/a.ts,src/b.ts,src/new.ts,src/del.ts",
        "--require-verify-receipt",
        &r_part_ign,
        "--ignore-dirty-paths",
        "src/b.ts",
    ]);
    assert_eq!(si_c, 1);
    assert!(
        si_err.contains("staged path excluded by ignore-dirty-paths")
            && si_err.contains("src/b.ts"),
        "{si_err}"
    );
    git_in(&repo, &["reset", "-q", "HEAD", "src/b.ts"]);

    // git rm --cached while WT still exists fails precommit
    git_in(&repo, &["rm", "-q", "--cached", "src/c.ts"]);
    let (rmc_c, _, rmc_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/a.ts,src/c.ts,src/new.ts,src/del.ts",
        "--require-verify-receipt",
        &r_part,
    ]);
    assert_eq!(rmc_c, 1);
    assert!(
        rmc_err.contains("staged content differs from working tree"),
        "{rmc_err}"
    );
    git_in(&repo, &["reset", "-q", "HEAD"]);
    git_in(&repo, &["checkout", "--", "src"]);
    let _ = fs::remove_file(repo.join("src/new.ts"));

    // 4. C-01 secret path + glob *,.* + exact allow + MERGE_HEAD block
    write_lf(&repo.join(".env"), "SECRET=1\n");
    write_lf(&repo.join("src/a.ts"), "export const a = 4;\n");
    git_in(&repo, &["add", ".env", "src/a.ts"]);

    let (g1, _, g1_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "*,.*",
    ]);
    assert_eq!(g1, 1);
    assert!(g1_err.contains("invalid glob in path '*'"), "{g1_err}");

    let (g2, _, g2_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        ".",
    ]);
    assert_eq!(g2, 1);
    assert!(
        g2_err.contains("secret path staged without exact allow"),
        "{g2_err}"
    );

    git_in(&repo, &["reset", "-q", "HEAD", ".env", "src/a.ts"]);
    git_in(&repo, &["add", ".env"]);
    let (g3, g3_out, _) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        ".env",
    ]);
    assert_eq!(g3, 0);
    assert_eq!(g3_out, "PRECOMMIT_OK");
    git_in(&repo, &["reset", "-q", "HEAD", ".env"]);
    fs::remove_file(repo.join(".env")).unwrap();

    // .env.example is NOT a secret path
    write_lf(&repo.join("config/.env.example"), "TOKEN=v2\n");
    git_in(&repo, &["add", "config/.env.example"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            r_str,
            "--allowed-paths",
            "config"
        ])
        .0,
        0
    );

    write_lf(&repo.join(".git/MERGE_HEAD"), &format!("{base}\n"));
    let (mh_c, _, mh_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "config",
    ]);
    assert_eq!(mh_c, 1);
    assert!(
        mh_err.contains("git operation in progress (MERGE_HEAD)"),
        "{mh_err}"
    );
    fs::remove_file(repo.join(".git/MERGE_HEAD")).unwrap();
    git_in(&repo, &["reset", "-q", "HEAD"]);
    git_in(&repo, &["checkout", "--", "."]);

    // 5. SEC-01 bracketed [id]/page.tsx, Unicode café.ts, tài liệu [1] spaced.md, leading space
    write_lf(
        &repo.join("src/[id]/page.tsx"),
        "export const Page = () => 2;\n",
    );
    write_lf(&repo.join("src/café.ts"), "export const cafe = 2;\n");
    write_lf(&repo.join("docs/tài liệu [1] spaced.md"), "uni2\n");
    write_lf(&repo.join("docs/ lead.md"), "lead2\n");

    let r_lit = canonical_test_artifact(&repo, "evidence/lit.verify");
    let rel_lit = "src/[id]/page.tsx,src/café.ts,docs/tài liệu [1] spaced.md,docs/ lead.md";
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo lit",
            "--receipt-path",
            &r_lit,
            "--relevant-paths",
            rel_lit
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_lit
        ])
        .0,
        0
    );
    git_in(
        &repo,
        &[
            "add",
            "src/[id]/page.tsx",
            "src/café.ts",
            "docs/tài liệu [1] spaced.md",
            "docs/ lead.md",
        ],
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            r_str,
            "--allowed-paths",
            rel_lit,
            "--require-verify-receipt",
            &r_lit
        ])
        .0,
        0
    );
    write_lf(
        &repo.join("src/[id]/page.tsx"),
        "export const Page = () => 999;\n",
    );
    let (lit_st, _, lit_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &r_lit,
    ]);
    assert_eq!(lit_st, 2);
    assert!(lit_err.contains("VERIFY_STALE:"), "{lit_err}");

    // 6. core.autocrlf=true stderr isolation
    let crlf_repo = tmp.path.join("crlf-repo");
    init_fresh_git_repo(&crlf_repo);
    git_in(&crlf_repo, &["config", "core.autocrlf", "true"]);
    fs::create_dir_all(crlf_repo.join("src")).unwrap();
    fs::write(crlf_repo.join("src/a.ts"), b"export const x = 1;\r\n").unwrap();
    git_in(&crlf_repo, &["add", "."]);
    git_in(&crlf_repo, &["commit", "-qm", "crlf init"]);
    fs::write(
        crlf_repo.join("src/a.ts"),
        b"export const x = 2;\nexport function hello(): number { return x; }\n",
    )
    .unwrap();
    let crlf_str = crlf_repo.to_str().unwrap();
    let err_rec = canonical_test_artifact(&crlf_repo, "evidence/err.verify");
    let (cv_c, cv_out, cv_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        crlf_str,
        "--verify-cmd",
        "echo stderr-ok",
        "--receipt-path",
        &err_rec,
        "--relevant-paths",
        "src/a.ts",
    ]);
    assert_eq!(cv_c, 0, "{cv_out}\n{cv_err}");
    let err_rec_txt = fs::read_to_string(&err_rec).unwrap();
    assert!(!err_rec_txt.contains("warning:"), "{err_rec_txt}");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            crlf_str,
            "--receipt-path",
            &err_rec
        ])
        .0,
        0
    );
    git_in(&crlf_repo, &["add", "src/a.ts"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            crlf_str,
            "--allowed-paths",
            "src/a.ts",
            "--require-verify-receipt",
            &err_rec
        ])
        .0,
        0
    );
    let (cds_c, cds_out, _) = run_b3(&["guard", "diff-scope", "--repo-root", crlf_str]);
    assert_eq!(cds_c, 0);
    assert!(!cds_out.contains("warning:"));
}

fn init_mode_sub_repo(prefix: &str) -> (TempDirGuard, std::path::PathBuf) {
    let tmp = TempDirGuard::new(prefix);
    let repo = tmp.path.join("mt-repo");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("scripts/run.sh"), "#!/bin/sh\necho run\n");
    write_lf(&repo.join("other.txt"), "other\n");
    write_lf(&repo.join("unrelated.txt"), "unrelated-0\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "init"]);
    (tmp, repo)
}

#[test]
fn receipt_mode_filemode_invariants() {
    let (_tmp, repo) = init_mode_sub_repo("guard-mode-fm");
    let r_str = repo.to_str().unwrap();

    // 1. chmod +x / -x + core.filemode=true untracked script
    git_in(&repo, &["config", "core.filemode", "false"]);
    let r_chmod = canonical_test_artifact(&repo, "evidence/chmod.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo m0",
            "--receipt-path",
            &r_chmod,
            "--relevant-paths",
            "scripts/run.sh"
        ])
        .0,
        0
    );
    git_in(&repo, &["update-index", "--chmod=+x", "scripts/run.sh"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_chmod
        ])
        .0,
        2
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            r_str,
            "--allowed-paths",
            "scripts/run.sh",
            "--require-verify-receipt",
            &r_chmod
        ])
        .0,
        1
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo m1",
            "--receipt-path",
            &r_chmod,
            "--relevant-paths",
            "scripts/run.sh"
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            r_str,
            "--allowed-paths",
            "scripts/run.sh",
            "--require-verify-receipt",
            &r_chmod
        ])
        .0,
        0
    );
    git_in(&repo, &["commit", "-qm", "chmod-x"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_chmod
        ])
        .0,
        0
    );

    git_in(&repo, &["config", "core.filemode", "true"]);
    git_in(&repo, &["update-index", "--chmod=-x", "scripts/run.sh"]);
    git_in(&repo, &["commit", "-qm", "chmod-644"]);
    let r_idxm = canonical_test_artifact(&repo, "evidence/idx-mode.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo idxm",
            "--receipt-path",
            &r_idxm,
            "--relevant-paths",
            "scripts/run.sh"
        ])
        .0,
        0
    );
    git_in(&repo, &["update-index", "--chmod=+x", "scripts/run.sh"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_idxm
        ])
        .0,
        2
    );
    git_in(&repo, &["reset", "-q", "HEAD", "scripts/run.sh"]);
    write_lf(&repo.join("scripts/untr.sh"), "#!/bin/sh\necho u\n");
    let r_ufm = canonical_test_artifact(&repo, "evidence/untr-fm.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo ufm",
            "--receipt-path",
            &r_ufm
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_ufm
        ])
        .0,
        0
    );
    fs::remove_file(repo.join("scripts/untr.sh")).unwrap();
    git_in(&repo, &["config", "core.filemode", "false"]);
    git_in(&repo, &["config", "core.symlinks", "false"]);
}

#[test]
fn receipt_type_symlink_transition_invariants() {
    let (_tmp, repo) = init_mode_sub_repo("guard-mode-sym");
    let r_str = repo.to_str().unwrap();
    git_in(&repo, &["config", "core.filemode", "false"]);
    git_in(&repo, &["config", "core.symlinks", "false"]);

    // 2. 120000 <-> 100644 index mode transition keeping identical bytes ('scripts/run.sh')
    write_lf(&repo.join("lnk"), "scripts/run.sh");
    let lnk_sha = git_in(&repo, &["hash-object", "-w", "--", "lnk"]);
    git_in(
        &repo,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("120000,{lnk_sha},lnk"),
        ],
    );
    let r_sym = canonical_test_artifact(&repo, "evidence/sym.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo s0",
            "--receipt-path",
            &r_sym,
            "--relevant-paths",
            "lnk"
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            r_str,
            "--allowed-paths",
            "lnk",
            "--require-verify-receipt",
            &r_sym
        ])
        .0,
        0
    );
    git_in(&repo, &["commit", "-qm", "add-lnk"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_sym
        ])
        .0,
        0
    );

    // 120000 -> 100644 keeping identical bytes -> MUST go VERIFY_STALE + block precommit
    git_in(&repo, &["update-index", "--force-remove", "lnk"]);
    write_lf(&repo.join("lnk"), "scripts/run.sh");
    git_in(&repo, &["add", "lnk"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_sym
        ])
        .0,
        2
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            r_str,
            "--allowed-paths",
            "lnk",
            "--require-verify-receipt",
            &r_sym
        ])
        .0,
        1
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo s1",
            "--receipt-path",
            &r_sym,
            "--relevant-paths",
            "lnk"
        ])
        .0,
        0
    );
    git_in(&repo, &["commit", "-qm", "lnk-to-file"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_sym
        ])
        .0,
        0
    );

    // 100644 -> 120000 + target edit invalidates receipt
    git_in(&repo, &["update-index", "--force-remove", "lnk"]);
    git_in(
        &repo,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("120000,{lnk_sha},lnk"),
        ],
    );
    git_in(&repo, &["commit", "-qm", "file-to-lnk"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo s2",
            "--receipt-path",
            &r_sym,
            "--relevant-paths",
            "lnk"
        ])
        .0,
        0
    );
    write_lf(&repo.join("lnk"), "other.txt");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_sym
        ])
        .0,
        2
    );
    write_lf(&repo.join("lnk"), "scripts/run.sh");
}

#[test]
fn receipt_submodule_gitlink_and_nested_repo_invariants() {
    let (tmp, repo) = init_mode_sub_repo("guard-mode-sub");
    let sub_origin = tmp.path.join("sub-origin");
    init_fresh_git_repo(&sub_origin);
    write_lf(&sub_origin.join("s.txt"), "sub-v1\n");
    git_in(&sub_origin, &["add", "s.txt"]);
    git_in(&sub_origin, &["commit", "-qm", "sub-v1"]);
    let sub1 = git_in(&sub_origin, &["rev-parse", "HEAD"]);
    write_lf(&sub_origin.join("s.txt"), "sub-v2\n");
    git_in(&sub_origin, &["add", "s.txt"]);
    git_in(&sub_origin, &["commit", "-qm", "sub-v2"]);
    let sub2 = git_in(&sub_origin, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();
    git_in(&repo, &["config", "core.filemode", "false"]);
    git_in(&repo, &["config", "core.symlinks", "false"]);

    // 3. Submodule 160000 gitlink updates + dirty submodule + untracked + nested repo + uninit 160000
    git_in(
        &repo,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            sub_origin.to_str().unwrap(),
            "deps/sub",
        ],
    );
    git_in(&repo.join("deps/sub"), &["checkout", "-q", &sub1]);
    git_in(&repo, &["add", ".gitmodules", "deps/sub"]);
    git_in(&repo, &["commit", "-qm", "add-sub1"]);

    let r_sub_all = canonical_test_artifact(&repo, "evidence/sub-all.verify");
    let r_sub_sc = canonical_test_artifact(&repo, "evidence/sub-sc.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo sub-all",
            "--receipt-path",
            &r_sub_all
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo sub-sc",
            "--receipt-path",
            &r_sub_sc,
            "--relevant-paths",
            "deps/sub"
        ])
        .0,
        0
    );

    // Move submodule pointer unstaged -> both ALL and scoped become VERIFY_STALE
    git_in(&repo.join("deps/sub"), &["checkout", "-q", &sub2]);
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_sub_all
        ])
        .0,
        2
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_sub_sc
        ])
        .0,
        2
    );

    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo sub-mv",
            "--receipt-path",
            &r_sub_sc,
            "--relevant-paths",
            "deps/sub"
        ])
        .0,
        0
    );
    // Unstaged submodule move blocks precommit; staging deps/sub passes; committing keeps VERIFY_VALID
    write_lf(&repo.join("other.txt"), "other-pair\n");
    git_in(&repo, &["add", "other.txt"]);
    let r_pair = canonical_test_artifact(&repo, "evidence/sub-pair.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo sub-pair",
            "--receipt-path",
            &r_pair,
            "--relevant-paths",
            "deps/sub,other.txt"
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            r_str,
            "--allowed-paths",
            "deps/sub,other.txt",
            "--require-verify-receipt",
            &r_pair
        ])
        .0,
        1
    );
    git_in(&repo, &["reset", "-q", "HEAD", "other.txt"]);
    git_in(&repo, &["checkout", "--", "other.txt"]);

    git_in(&repo, &["add", "deps/sub"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            r_str,
            "--allowed-paths",
            "deps/sub",
            "--require-verify-receipt",
            &r_sub_sc
        ])
        .0,
        0
    );
    git_in(&repo, &["commit", "-qm", "bump-sub2"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_sub_sc
        ])
        .0,
        0
    );

    // Dirty tracked + untracked + nested repo inside submodule
    write_lf(&repo.join("deps/sub/s.txt"), "dirty-1\n");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_sub_sc
        ])
        .0,
        2
    );
    git_in(&repo.join("deps/sub"), &["checkout", "-q", "--", "s.txt"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo sub-clean",
            "--receipt-path",
            &r_sub_sc,
            "--relevant-paths",
            "deps/sub"
        ])
        .0,
        0
    );
    write_lf(&repo.join("deps/sub/sub-untr.txt"), "u1\n");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_sub_sc
        ])
        .0,
        2
    );
    fs::remove_file(repo.join("deps/sub/sub-untr.txt")).unwrap();

    let nested = repo.join("deps/sub/inner-nested");
    init_fresh_git_repo(&nested);
    write_lf(&nested.join("i.txt"), "in-dirty\n");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo nested",
            "--receipt-path",
            &r_sub_sc,
            "--relevant-paths",
            "deps/sub"
        ])
        .0,
        0
    );
    write_lf(&nested.join("i.txt"), "in-dirty-2\n");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_sub_sc
        ])
        .0,
        2
    );
    b3::fs::remove_dir_tree_safely(&nested).unwrap();

    // Uninitialized submodule (160000 gitlink in HEAD, empty dir on disk)
    fs::create_dir_all(repo.join("deps/uninit")).unwrap();
    git_in(
        &repo,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{sub1},deps/uninit"),
        ],
    );
    git_in(&repo, &["commit", "-qm", "add-uninit-sub"]);
    let r_uninit = canonical_test_artifact(&repo, "evidence/sub-uninit.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo sub-uninit",
            "--receipt-path",
            &r_uninit,
            "--relevant-paths",
            "deps/uninit"
        ])
        .0,
        0
    );
    git_in(
        &repo,
        &[
            "update-index",
            "--cacheinfo",
            &format!("160000,{sub2},deps/uninit"),
        ],
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &r_uninit
        ])
        .0,
        2
    );
}

fn checked_prune_run_path(
    repo_state_root: &Path,
    result: (i32, String, String),
    expected: &str,
) -> Result<std::path::PathBuf, String> {
    let (code, out, err) = result;
    if code != 0 {
        return Err(format!("resolve-run failed: {code}: {out}\n{err}"));
    }
    let path = Path::new(out.trim());
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    if !path.is_absolute() || !path.is_dir() || b3::fs::has_reparse_in_path_steps(&cwd, path) {
        return Err(format!("invalid run directory: {out}"));
    }
    let canonical = fs::canonicalize(path).map_err(|e| e.to_string())?;
    let root = fs::canonicalize(repo_state_root).map_err(|e| e.to_string())?;
    let relative = canonical.strip_prefix(&root).map_err(|e| e.to_string())?;
    let components: Vec<_> = relative.components().collect();
    if components.len() != 3
        || components[0].as_os_str() != "ship"
        || components[1].as_os_str() != "runs"
        || components[2].as_os_str() != expected
    {
        return Err(format!("unexpected run path topology: {out}"));
    }
    Ok(path.to_path_buf())
}

fn prune_state_base(repo: &Path) -> std::path::PathBuf {
    let name = repo.file_name().unwrap().to_str().unwrap();
    repo.with_file_name(format!("{name}-state"))
}

fn prune_repo_command(repo: &Path, args: &[&str]) -> (i32, String, String) {
    // All prune lifecycle commands for this disposable repo use the same
    // dedicated state base. No mutation of process-global settings.
    run_b3_env(
        args,
        None,
        &[("B3_STATE_DIR", prune_state_base(repo).to_str().unwrap())],
        &[],
    )
}

fn new_checked_prune_run(repo_path: &Path, timestamp: &str, slug: &str) -> std::path::PathBuf {
    let state_base = prune_state_base(repo_path);
    if !state_base.exists() {
        fs::create_dir(&state_base).unwrap();
    }
    let cwd = std::env::current_dir().unwrap();
    assert!(
        state_base.is_absolute()
            && state_base.is_dir()
            && !b3::fs::has_reparse_in_path_steps(&cwd, &state_base)
    );
    let canonical_base = fs::canonicalize(&state_base).unwrap();
    let repo = repo_path.to_str().unwrap();
    let expected = format!("{timestamp}-{slug}");
    let (rc, id, err) = prune_repo_command(
        repo_path,
        &[
            "guard",
            "new-run",
            "--repo-root",
            repo,
            "--slug",
            slug,
            "--timestamp",
            timestamp,
        ],
    );
    assert_eq!(rc, 0, "{id}\n{err}");
    assert_eq!(id.trim(), expected, "unexpected new-run identity");
    // Derive the actual repository state directory from the dedicated base
    // independently of resolve-run's output. A sibling repo-key is not valid.
    let dirs: Vec<_> = fs::read_dir(&state_base)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(dirs.len(), 1, "unexpected state base contents: {dirs:?}");
    let actual = &dirs[0];
    assert!(actual.is_dir() && !b3::fs::has_reparse_in_path_steps(&cwd, actual));
    assert_eq!(
        fs::canonicalize(actual).unwrap().parent(),
        Some(canonical_base.as_path())
    );
    let repo_name = repo_path.file_name().unwrap().to_str().unwrap();
    let key = actual.file_name().unwrap().to_str().unwrap();
    let suffix = key
        .strip_prefix(&format!("{repo_name}-"))
        .expect("expected repository key prefix");
    assert!(
        suffix.len() == 16 && suffix.bytes().all(|b| b.is_ascii_hexdigit()),
        "unexpected repo key: {key}"
    );
    checked_prune_run_path(
        actual,
        prune_repo_command(
            repo_path,
            &[
                "guard",
                "resolve-run",
                "--repo-root",
                repo,
                "--run-id",
                &expected,
            ],
        ),
        &expected,
    )
    .expect("validated prune fixture run directory")
}

#[test]
fn v298_prune_fixture_paths_reject_invalid_command_output() {
    let tmp = TempDirGuard::new_non_git("prune-path-control");
    let state = tmp.path.join("state");
    let root = state.join("repo-key");
    let run = root.join("ship/runs/20261122-0001-test");
    let wrong_repo = state.join("wrong-repo-key/ship/runs/20261122-0001-test");
    let outside = tmp.path.join("outside");
    fs::create_dir_all(&run).unwrap();
    fs::create_dir_all(&wrong_repo).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let id = "20261122-0001-test";
    let response = |p: &Path| (0, p.to_string_lossy().into_owned(), String::new());
    assert_eq!(
        checked_prune_run_path(&root, response(&run), id).unwrap(),
        run
    );
    assert!(checked_prune_run_path(&root, (1, "STATE_UNSAFE".into(), String::new()), id).is_err());
    assert!(checked_prune_run_path(&root, (0, "STATE_UNSAFE".into(), String::new()), id).is_err());
    assert!(checked_prune_run_path(&root, response(&outside), id).is_err());
    assert!(checked_prune_run_path(&root, response(&run), "wrong-id").is_err());
    // Same run identity under a sibling repository key must not be accepted.
    assert!(checked_prune_run_path(&root, response(&wrong_repo), id).is_err());
    let linked = root.join("ship/runs/20261122-0002-linked");
    create_dir_link(&linked, &run);
    assert!(checked_prune_run_path(&root, response(&linked), "20261122-0002-linked").is_err());
    remove_dir_link_only(&linked);
    assert_eq!(fs::read_dir(&run).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&wrong_repo).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
}

#[test]
fn mechanical_symbol_and_prune_safety() {
    let tmp = TempDirGuard::new("guard-mech-sym-prune");

    // 1. SEC-03 staged-only DROP TABLE + deleted .env + 10-file move + Obsoletes + AllowMassDelete
    let repo = tmp.path.join("mech-repo");
    clone_seeded_git_repo(&repo);
    write_lf(&repo.join("secret/.env"), "SECRET=1\n");
    write_lf(&repo.join("src/db.ts"), "export const q = 'SELECT 1';\n");
    write_lf(
        &repo.join("src/a.ts"),
        "export function movedFn() { return 1; }\n",
    );
    write_lf(&repo.join("src/b.ts"), "export const b = 1;\n");
    write_lf(
        &repo.join("src/lib.ts"),
        "export function droppedFn() { return 2; }\n",
    );
    write_lf(
        &repo.join("src/caller.ts"),
        "import { movedFn } from './a';\nimport { droppedFn } from './lib';\nexport const z = movedFn() + droppedFn();\n",
    );
    for i in 1..=10 {
        write_lf(
            &repo.join(format!("m{i}.ts")),
            &format!("export const mv{i} = {i};\n"),
        );
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "init"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();

    // SEC-03: staged DROP TABLE caught even when WT reverted to base
    let drop_sql = format!("DROP {} users;", "TABLE");
    write_lf(
        &repo.join("src/db.ts"),
        &format!("export const q = '{drop_sql}';\n"),
    );
    git_in(&repo, &["add", "src/db.ts"]);
    write_lf(&repo.join("src/db.ts"), "export const q = 'SELECT 1';\n");
    let (sec_c, sec_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
        "--allowed-paths",
        "src/db.ts",
    ]);
    assert_eq!(sec_c, 2);
    assert!(sec_out.contains("destructive_sql"), "{sec_out}");
    git_in(&repo, &["reset", "-q", "HEAD", "src/db.ts"]);

    // Test file destructive SQL exempt
    write_lf(
        &repo.join("tests/db.test.ts"),
        &format!("const sql = \"{drop_sql}\";\n"),
    );
    let (tc, tout, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
        "--allowed-paths",
        "tests/db.test.ts",
    ]);
    assert_eq!(tc, 0, "{tout}");
    fs::remove_file(repo.join("tests/db.test.ts")).unwrap();

    // Delete tracked .env + move 10 files -> NO secret_path or mass_delete false positive
    git_in(&repo, &["rm", "-q", "secret/.env"]);
    fs::create_dir_all(repo.join("moved")).unwrap();
    for i in 1..=10 {
        fs::rename(
            repo.join(format!("m{i}.ts")),
            repo.join(format!("moved/m{i}.ts")),
        )
        .unwrap();
    }
    let (mv_c, mv_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
    ]);
    assert_eq!(mv_c, 0, "move/delete-env false positive: {mv_out}");
    git_in(&repo, &["reset", "-q", "HEAD", "secret/.env"]);
    git_in(&repo, &["checkout", "--", "secret/.env"]);

    // Obsoletes detects token in untracked file
    write_lf(
        &repo.join("src/new_obs.ts"),
        "const old_tok = 'OLD_TOK_XYZ';\n",
    );
    let (oc, oout, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
        "--obsoletes",
        "OLD_TOK_XYZ",
    ]);
    assert_eq!(oc, 2);
    assert!(oout.contains("obsolete_hits=OLD_TOK_XYZ(1f)"), "{oout}");
    fs::remove_file(repo.join("src/new_obs.ts")).unwrap();

    // Real 10-file delete triggers mass_delete:10f, suppressed by --allow-mass-delete
    for i in 1..=10 {
        fs::remove_file(repo.join(format!("moved/m{i}.ts"))).unwrap();
    }
    let (md_c, md_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
    ]);
    assert_eq!(md_c, 2);
    assert!(md_out.contains("mass_delete:10f"), "{md_out}");
    let (md_ok_c, md_ok_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
        "--allow-mass-delete",
    ]);
    assert_eq!(md_ok_c, 0, "{md_ok_out}");

    // 2. symbol-check: batched export move passes; dropped export caught; orphan_internal vs publicApi
    write_lf(&repo.join("src/a.ts"), "export const aOnly = 0;\n");
    write_lf(
        &repo.join("src/b.ts"),
        "export const b = 1;\nexport function movedFn() { return 1; }\n",
    );
    write_lf(
        &repo.join("src/caller.ts"),
        "import { movedFn } from './b';\nimport { droppedFn } from './lib';\nexport const z = movedFn() + droppedFn();\n",
    );
    let (sm_c, sm_out, _) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
    ]);
    assert_eq!(sm_c, 0, "batched export move should pass: {sm_out}");

    write_lf(
        &repo.join("src/lib.ts"),
        "function droppedFn() { return 2; }\nfunction internalDead() { return 3; }\nexport function publicApi() { return 4; }\n",
    );
    let (sd_c, sd_out, _) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
    ]);
    assert_eq!(sd_c, 2);
    assert!(sd_out.contains("exported_removed=droppedFn"), "{sd_out}");
    assert!(sd_out.contains("dangling_refs=droppedFn(1f)"), "{sd_out}");
    assert!(
        sd_out.contains("orphan_internal=src/lib.ts:internalDead"),
        "{sd_out}"
    );
    assert!(!sd_out.contains("publicApi"), "{sd_out}");

    // 3. TargetRef branch literally named 'src' colliding with 'src/' dir + flag injection
    git_in(&repo, &["reset", "-q", "--hard", "HEAD"]);
    git_in(&repo, &["checkout", "-qb", "src"]);
    write_lf(&repo.join("src/pr-only.ts"), "export const pr = 1;\n");
    git_in(&repo, &["add", "src/pr-only.ts"]);
    git_in(&repo, &["commit", "-qm", "branch src"]);
    git_in(&repo, &["checkout", "-q", "main"]);
    let (tr_c, tr_out, _) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r_str,
        "--target-ref",
        "src",
    ]);
    assert_eq!(tr_c, 0, "{tr_out}");
    assert!(tr_out.contains("review_files=src/pr-only.ts"), "{tr_out}");
    let (fi_c, _, fi_err) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r_str,
        "--target-ref",
        "--bad-flag",
    ]);
    assert_eq!(fi_c, 1);
    assert!(fi_err.contains("DIFF_SCOPE_FAIL"), "{fi_err}");

    // 4. Prune safety: nested junction + runs-dir junction + default keep=10 PASS
    let prune_tmp = TempDirGuard::new_non_git("guard-prune");
    let decoy_nested = prune_tmp.path.join("decoy-nested");
    let decoy_top = prune_tmp.path.join("decoy-top");
    let decoy_runs = prune_tmp.path.join("decoy-runs");
    write_lf(&decoy_nested.join("keep1.txt"), "keep1\n");
    write_lf(&decoy_top.join("keep2.txt"), "keep2\n");
    write_lf(&decoy_top.join("progress.md"), "- run_status: PASS\n");
    write_lf(&decoy_runs.join("keep3.txt"), "keep3\n");

    let pr_repo = prune_tmp.path.join("prune-repo");
    fs::create_dir_all(&pr_repo).unwrap();
    let pr_str = pr_repo.to_str().unwrap();
    let p_nest_dir = new_checked_prune_run(&pr_repo, "20261122-0001", "nested-pass");
    let pr_runs_dir = p_nest_dir.parent().unwrap().to_path_buf();
    let p_cur_dir = new_checked_prune_run(&pr_repo, "20261122-0003", "current-active");
    assert_eq!(p_cur_dir.parent(), Some(pr_runs_dir.as_path()));
    write_lf(&p_nest_dir.join("progress.md"), "- run_status: PASS\n");
    write_lf(&p_cur_dir.join("progress.md"), "- run_status: running\n");
    let nest_junc = p_nest_dir.join("nested-junc");
    let top_junc = pr_runs_dir.join("20261122-0002-top-junc");
    create_dir_link(&nest_junc, &decoy_nested);
    create_dir_link(&top_junc, &decoy_top);

    let (pr_c, pr_out, pr_err) = prune_repo_command(
        &pr_repo,
        &["guard", "prune", "--repo-root", pr_str, "--keep", "0"],
    );
    assert_eq!(pr_c, 0, "{pr_out}\n{pr_err}");
    assert!(pr_out.contains("PRUNE_OK: 1 removed"), "{pr_out}");
    assert!(decoy_nested.join("keep1.txt").is_file());
    assert!(decoy_top.join("keep2.txt").is_file());
    remove_dir_link_only(&top_junc);

    // runs dir itself is a junction -> PRUNE_FAIL
    let pr_link_repo = prune_tmp.path.join("prune-runs-link");
    fs::create_dir_all(&pr_link_repo).unwrap();
    let seed_run_dir = new_checked_prune_run(&pr_link_repo, "20261122-0001", "seed");
    let runs_junc = seed_run_dir.parent().unwrap().to_path_buf();
    b3::fs::remove_dir_tree_safely(&runs_junc).unwrap();
    create_dir_link(&runs_junc, &decoy_runs);
    let (pl_c, _, pl_err) = prune_repo_command(
        &pr_link_repo,
        &[
            "guard",
            "prune",
            "--repo-root",
            pr_link_repo.to_str().unwrap(),
            "--keep",
            "0",
        ],
    );
    assert_eq!(pl_c, 1);
    assert!(
        pl_err.contains("PRUNE_FAIL: runs directory is a link"),
        "{pl_err}"
    );
    assert!(decoy_runs.join("keep3.txt").is_file());
    remove_dir_link_only(&runs_junc);

    // Default keep 10 PASS: create 12 PASS runs + 1 running; oldest 2 PASS pruned, newest 10 kept
    let k10_repo = prune_tmp.path.join("keep10-repo");
    fs::create_dir_all(&k10_repo).unwrap();
    let k10_str = k10_repo.to_str().unwrap();
    let mut k10_runs_dir = None;
    for i in 1..=12 {
        let ts = format!("20261122-{i:04}");
        let rdir = new_checked_prune_run(&k10_repo, &ts, "p");
        k10_runs_dir = Some(rdir.parent().unwrap().to_path_buf());
        write_lf(&rdir.join("progress.md"), "- run_status: PASS\n");
    }
    let k10_runs_dir = k10_runs_dir.unwrap();
    let active_dir = new_checked_prune_run(&k10_repo, "20261122-0099", "active");
    assert_eq!(active_dir.parent(), Some(k10_runs_dir.as_path()));
    write_lf(&active_dir.join("progress.md"), "- run_status: running\n");
    let (k10_c, k10_out, _) =
        prune_repo_command(&k10_repo, &["guard", "prune", "--repo-root", k10_str]);
    assert_eq!(k10_c, 0);
    assert!(k10_out.contains("PRUNE_OK: 2 removed"), "{k10_out}");
    assert!(!k10_runs_dir.join("20261122-0001-p").exists());
    assert!(!k10_runs_dir.join("20261122-0002-p").exists());
    assert!(k10_runs_dir.join("20261122-0003-p").is_dir());
    assert!(active_dir.is_dir());
}

#[test]
fn wave_attribution_and_worktree_isolation() {
    let tmp = TempDirGuard::new("guard-wave-wt");
    let repo = tmp.path.join("ai-repo");
    clone_seeded_git_repo(&repo);
    write_lf(&repo.join("api/a.ts"), "export const a = 1;\n");
    write_lf(&repo.join("ui/b.tsx"), "export const B = () => null;\n");
    write_lf(&repo.join("src/c.ts"), "export const c = 1;\n");
    write_lf(
        &repo.join("src/shared/types.ts"),
        "export type Id = string;\n",
    );
    write_lf(&repo.join("docs/scratch.md"), "# scratch\n");
    write_lf(&repo.join("docs/authority/pin.md"), "pin: v1\n");
    write_lf(&repo.join("config/lock.json"), "{\"v\":1}\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed"]);
    let head = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();

    // 1. check-wave concurrency bounds (explicit 8, 64 ok; 65 & 0 rejected).
    let (c8, o8, _) = run_b3_env(
        &[
            "guard",
            "check-wave",
            "--repo-root",
            r_str,
            "--partition",
            "--max-concurrency",
            "8",
            "--wave-specs",
            "T1=api/a.ts;T2=ui/b.tsx",
        ],
        None,
        &[("B3_MAX_CONCURRENCY", "64"), ("B3_EXECUTION_MODE", "auto")],
        &[],
    );
    assert_eq!(c8, 0);
    assert!(o8.contains("max_concurrency=8"), "{o8}");
    assert_eq!(
        run_b3(&[
            "guard",
            "check-wave",
            "--repo-root",
            r_str,
            "--partition",
            "--max-concurrency",
            "64",
            "--wave-specs",
            "T1=api/a.ts;T2=ui/b.tsx"
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "check-wave",
            "--repo-root",
            r_str,
            "--partition",
            "--max-concurrency",
            "65",
            "--wave-specs",
            "T1=api/a.ts;T2=ui/b.tsx"
        ])
        .0,
        1
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "check-wave",
            "--repo-root",
            r_str,
            "--partition",
            "--max-concurrency",
            "0",
            "--wave-specs",
            "T1=api/a.ts"
        ])
        .0,
        1
    );

    // 2. SHARED_READ_ONLY (TaskId=none / []) + mixed RW + '.' rejection + ProtectedPaths + CF-04 junction
    let (ro_c, ro_out, _) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r_str,
        "--partition",
        "--wave-specs",
        "U1=none;U2=[]",
        "--wave-reads",
        "U1=src/shared/types.ts,api/a.ts;U2=src/shared/types.ts,docs/guide.md",
        "--expected-base-sha",
        &head,
    ]);
    assert_eq!(ro_c, 0);
    assert!(
        ro_out.contains("WAVE_OK: disjoint (2 tasks, 0 paths)"),
        "{ro_out}"
    );

    assert_eq!(
        run_b3(&[
            "guard",
            "check-wave",
            "--repo-root",
            r_str,
            "--partition",
            "--wave-specs",
            "T1=.;T2=ui/b.tsx"
        ])
        .0,
        1
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "check-wave",
            "--repo-root",
            r_str,
            "--partition",
            "--wave-specs",
            "T1=docs/authority/pin.md",
            "--protected-paths",
            "docs/authority"
        ])
        .0,
        1
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "check-wave",
            "--repo-root",
            r_str,
            "--partition",
            "--wave-specs",
            "T1=None;T2=api/a.ts",
            "--wave-reads",
            "T2=None",
        ])
        .0,
        2
    );

    // --check-dirty-scope: user_only partial split vs unexpected_dirty
    write_lf(&repo.join("docs/scratch.md"), "# user dirty\n");
    let (ds_c, ds_out, _) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r_str,
        "--partition",
        "--check-dirty-scope",
        "--wave-specs",
        "T1=docs/scratch.md;T2=api/a.ts;T3=ui/b.tsx",
        "--ignore-dirty-paths",
        "docs/scratch.md",
        "--expected-base-sha",
        &head,
    ]);
    assert_eq!(ds_c, 0);
    assert!(ds_out.contains("blocked_tasks=T1"), "{ds_out}");
    assert!(
        ds_out
            .contains("WAVE_PARTITIONED: waves=1 max_parallel=2 reason=dirty_scope_partial_split"),
        "{ds_out}"
    );
    write_lf(&repo.join("src/stray.ts"), "export const s = 1;\n");
    let (unexp_c, unexp_out, _) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r_str,
        "--partition",
        "--check-dirty-scope",
        "--wave-specs",
        "T2=api/a.ts;T3=ui/b.tsx",
        "--ignore-dirty-paths",
        "docs/scratch.md",
        "--expected-base-sha",
        &head,
    ]);
    assert_eq!(unexp_c, 2);
    assert!(
        unexp_out.contains("WAVE_BASE_MISMATCH: unexpected_dirty(src/stray.ts)"),
        "{unexp_out}"
    );
    fs::remove_file(repo.join("src/stray.ts")).unwrap();

    // CF-04 unsafe reparse child rejection
    let child_junc = repo.join("src/junc_docs");
    create_dir_link(&child_junc, &repo.join("docs"));
    let (jc, _, jerr) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r_str,
        "--partition",
        "--wave-specs",
        "T1=src/junc_docs/guide.md",
    ]);
    assert_eq!(jc, 1);
    assert!(jerr.contains("unsafe symlink or junction alias"), "{jerr}");
    let (mjc, _, mjerr) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &head,
        "--protected-paths",
        "src/junc_docs/guide.md",
    ]);
    assert_eq!(mjc, 1);
    assert!(
        mjerr.contains("unsafe symlink or junction alias"),
        "{mjerr}"
    );
    remove_dir_link_only(&child_junc);

    // 3. mechanical-check attribution + WorkerRoots + DirtyDigests WT & staged tamper
    let orig_scratch_sha = b3::fs::sha256_file_hex(&repo.join("docs/scratch.md")).unwrap();
    write_lf(&repo.join("api/a.ts"), "export const a = 20;\n");
    write_lf(&repo.join("ui/b.tsx"), "export const B = () => 'w2';\n");

    let (u_c, u_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &head,
        "--allowed-paths",
        "api/a.ts,ui/b.tsx",
        "--ignore-dirty-paths",
        "docs/scratch.md",
        "--wave-specs",
        "T1=api/a.ts;T2=ui/b.tsx",
    ]);
    assert_eq!(u_c, 0);
    assert!(
        u_out.contains("ownership_verification=UNVERIFIED_COMBINED_ONLY"),
        "{u_out}"
    );

    let (ca_c, ca_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &head,
        "--allowed-paths",
        "api/a.ts,ui/b.tsx",
        "--ignore-dirty-paths",
        "docs/scratch.md",
        "--wave-specs",
        "T1=api/a.ts;T2=ui/b.tsx",
        "--worker-changes",
        "T1=api/a.ts;T2=ui/b.tsx",
    ]);
    assert_eq!(ca_c, 0);
    assert!(
        ca_out.contains("ownership_verification=CALLER_ATTRIBUTED"),
        "{ca_out}"
    );

    git_in(&repo, &["checkout", "--", "ui/b.tsx"]);
    let (pa_c, pa_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &head,
        "--allowed-paths",
        "api/a.ts,ui/b.tsx",
        "--ignore-dirty-paths",
        "docs/scratch.md",
        "--wave-specs",
        "T1=api/a.ts;T2=ui/b.tsx",
        "--worker-changes",
        "T1=api/a.ts",
    ]);
    assert_eq!(pa_c, 2);
    assert!(
        pa_out.contains("ownership_verification=PARTIAL_ATTRIBUTION"),
        "{pa_out}"
    );
    write_lf(&repo.join("ui/b.tsx"), "export const B = () => 'w2';\n");

    // VERIFIED_PER_WORKER via real linked worktrees + content_mismatch
    let wt1 = tmp.path.join("wt1");
    let wt2 = tmp.path.join("wt2");
    git_in(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "b-wt1",
            wt1.to_str().unwrap(),
            &head,
        ],
    );
    git_in(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "b-wt2",
            wt2.to_str().unwrap(),
            &head,
        ],
    );
    write_lf(&wt1.join("api/a.ts"), "export const a = 20;\n");
    write_lf(&wt2.join("ui/b.tsx"), "export const B = () => 'w2';\n");
    let wr_spec = format!("T1={};T2={}", wt1.display(), wt2.display());
    let (wr_c, wr_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &head,
        "--allowed-paths",
        "api/a.ts,ui/b.tsx",
        "--ignore-dirty-paths",
        "docs/scratch.md",
        "--wave-specs",
        "T1=api/a.ts;T2=ui/b.tsx",
        "--worker-roots",
        &wr_spec,
    ]);
    assert_eq!(wr_c, 0, "{wr_out}");
    assert!(
        wr_out.contains("ownership_verification=VERIFIED_PER_WORKER"),
        "{wr_out}"
    );

    write_lf(&wt1.join("api/a.ts"), "export const a = 999;\n");
    let (wrm_c, wrm_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &head,
        "--allowed-paths",
        "api/a.ts,ui/b.tsx",
        "--ignore-dirty-paths",
        "docs/scratch.md",
        "--wave-specs",
        "T1=api/a.ts;T2=ui/b.tsx",
        "--worker-roots",
        &wr_spec,
    ]);
    assert_eq!(wrm_c, 2);
    assert!(
        wrm_out.contains("api/a.ts(T1->content_mismatch)"),
        "{wrm_out}"
    );

    // DirtyDigests WT tamper and staged tamper
    let dd_spec = format!("docs/scratch.md={orig_scratch_sha}");
    assert_eq!(
        run_b3(&[
            "guard",
            "mechanical-check",
            "--repo-root",
            r_str,
            "--base-sha",
            &head,
            "--allowed-paths",
            "api/a.ts,ui/b.tsx",
            "--ignore-dirty-paths",
            "docs/scratch.md",
            "--dirty-digests",
            &dd_spec,
            "--wave-specs",
            "T1=api/a.ts;T2=ui/b.tsx",
            "--worker-changes",
            "T1=api/a.ts;T2=ui/b.tsx"
        ])
        .0,
        0
    );
    write_lf(&repo.join("docs/scratch.md"), "# tampered-wt\n");
    let (dt1_c, dt1_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &head,
        "--allowed-paths",
        "api/a.ts,ui/b.tsx",
        "--ignore-dirty-paths",
        "docs/scratch.md",
        "--dirty-digests",
        &dd_spec,
        "--wave-specs",
        "T1=api/a.ts;T2=ui/b.tsx",
        "--worker-changes",
        "T1=api/a.ts;T2=ui/b.tsx",
    ]);
    assert_eq!(dt1_c, 2);
    assert!(
        dt1_out.contains("dirty_tamper=docs/scratch.md"),
        "{dt1_out}"
    );
    git_in(&repo, &["add", "docs/scratch.md"]);
    let (dt2_c, dt2_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &head,
        "--allowed-paths",
        "api/a.ts,ui/b.tsx",
        "--ignore-dirty-paths",
        "docs/scratch.md",
        "--dirty-digests",
        &dd_spec,
        "--wave-specs",
        "T1=api/a.ts;T2=ui/b.tsx",
        "--worker-changes",
        "T1=api/a.ts;T2=ui/b.tsx",
    ]);
    assert_eq!(dt2_c, 2);
    assert!(
        dt2_out.contains("dirty_tamper=docs/scratch.md"),
        "{dt2_out}"
    );

    // Protected path declared in worker scope is rejected (exit 1 MECHANICAL_FAIL)
    write_lf(&repo.join("ledger/state.md"), "tamper\n");
    let (c_prot_decl, out_prot_decl, err_prot_decl) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &head,
        "--allowed-paths",
        "api/a.ts,ui/b.tsx,ledger/state.md",
        "--ignore-dirty-paths",
        "docs/scratch.md",
        "--wave-specs",
        "T1=api/a.ts,ledger/state.md;T2=ui/b.tsx",
        "--worker-changes",
        "T1=api/a.ts,ledger/state.md;T2=ui/b.tsx",
        "--protected-paths",
        "ledger/state.md",
    ]);
    assert_eq!(
        c_prot_decl, 1,
        "protected path declared in wave-specs must exit 1: out={out_prot_decl} err={err_prot_decl}"
    );
    let combined_prot_decl = format!("{out_prot_decl}\n{err_prot_decl}");
    assert!(
        combined_prot_decl.contains("MECHANICAL_FAIL: protected path 'ledger/state.md'"),
        "combined={combined_prot_decl}"
    );

    // Protected path modified outside declared scope triggers protected_violations + VIOLATION (exit 2)
    let (c_prot, out_prot, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &head,
        "--allowed-paths",
        "api/a.ts,ui/b.tsx",
        "--ignore-dirty-paths",
        "docs/scratch.md",
        "--wave-specs",
        "T1=api/a.ts;T2=ui/b.tsx",
        "--worker-changes",
        "T1=api/a.ts;T2=ui/b.tsx",
        "--protected-paths",
        "ledger/state.md",
    ]);
    assert_eq!(c_prot, 2, "protected path must exit 2: {out_prot}");
    assert!(
        out_prot.contains("protected_violations=ledger/state.md"),
        "out={out_prot}"
    );
    assert!(
        out_prot.contains("ownership_verification=VIOLATION"),
        "out={out_prot}"
    );
    assert!(out_prot.contains("MECHANICAL_FINDINGS"), "out={out_prot}");
    fs::remove_file(repo.join("ledger/state.md")).unwrap();
    fs::remove_dir(repo.join("ledger")).unwrap();

    // 4. check-worktree: --require-isolated, --peer-roots, base_mismatch, 8.3 short paths, Unix $PWD/B3_LOGICAL_PWD
    let (wt_ok_c, wt_ok_out, _) = run_b3(&[
        "guard",
        "check-worktree",
        "--repo-root",
        wt1.to_str().unwrap(),
        "--expected-root",
        r_str,
        "--expected-base-sha",
        &head,
        "--peer-roots",
        wt2.to_str().unwrap(),
        "--require-isolated",
    ]);
    assert_eq!(wt_ok_c, 0, "{wt_ok_out}");
    assert!(
        wt_ok_out.contains("linked=true isolated=true"),
        "{wt_ok_out}"
    );

    let (wt_bm_c, _, wt_bm_err) = run_b3(&[
        "guard",
        "check-worktree",
        "--repo-root",
        wt1.to_str().unwrap(),
        "--expected-base-sha",
        &"0".repeat(40),
    ]);
    assert_eq!(wt_bm_c, 2);
    assert!(wt_bm_err.contains("base_mismatch"), "{wt_bm_err}");

    let (wt_reused_c, _, wt_reused_err) = run_b3(&[
        "guard",
        "check-worktree",
        "--repo-root",
        r_str,
        "--expected-root",
        r_str,
        "--require-isolated",
    ]);
    assert_eq!(wt_reused_c, 2);
    assert!(
        wt_reused_err.contains("parent_root_reused_or_nested"),
        "{wt_reused_err}"
    );

    let (wt_dup_c, _, wt_dup_err) = run_b3(&[
        "guard",
        "check-worktree",
        "--repo-root",
        wt1.to_str().unwrap(),
        "--peer-roots",
        wt1.to_str().unwrap(),
    ]);
    assert_eq!(wt_dup_c, 2);
    assert!(
        wt_dup_err.contains("duplicate_or_nested_worktree"),
        "{wt_dup_err}"
    );

    let other_repo = tmp.path.join("other-repo");
    clone_seeded_git_repo(&other_repo);
    let (wt_peer_mis_c, _, wt_peer_mis_err) = run_b3(&[
        "guard",
        "check-worktree",
        "--repo-root",
        wt1.to_str().unwrap(),
        "--peer-roots",
        other_repo.to_str().unwrap(),
    ]);
    assert_eq!(wt_peer_mis_c, 2);
    assert!(
        wt_peer_mis_err.contains("peer_repo_mismatch"),
        "{wt_peer_mis_err}"
    );

    #[cfg(windows)]
    {
        let long_repo = tmp.path.join("very_long_worktree_directory_name");
        clone_seeded_git_repo(&long_repo);
        let long_head = git_in(&long_repo, &["rev-parse", "HEAD"]);
        if let Some(short_p) = to_windows_short_path(&long_repo) {
            let (sc, sout, serr) = run_b3(&[
                "guard",
                "check-worktree",
                "--repo-root",
                short_p.to_str().unwrap(),
                "--expected-root",
                long_repo.to_str().unwrap(),
                "--expected-base-sha",
                &long_head,
            ]);
            assert_eq!(
                sc, 0,
                "8.3 short path check-worktree failed: {sout}\n{serr}"
            );
        }
    }

    #[cfg(unix)]
    {
        let sym_cwd = tmp.path.join("sym_cwd");
        std::os::unix::fs::symlink(&repo, &sym_cwd).unwrap();
        let (uc1, _, uerr1) = run_b3_env(
            &["guard", "check-worktree", "--repo-root", "."],
            Some(&repo),
            &[("PWD", sym_cwd.to_str().unwrap())],
            &["B3_LOGICAL_PWD"],
        );
        assert_eq!(uc1, 2);
        assert!(uerr1.contains("unsafe_reparse_root"), "{uerr1}");
        let (uc2, _, uerr2) = run_b3_env(
            &["guard", "check-worktree", "--repo-root", "."],
            Some(&repo),
            &[("B3_LOGICAL_PWD", sym_cwd.to_str().unwrap())],
            &[],
        );
        assert_eq!(uc2, 2);
        assert!(uerr2.contains("unsafe_reparse_root"), "{uerr2}");
    }

    git_in(&repo, &["worktree", "remove", "-f", wt1.to_str().unwrap()]);
    git_in(&repo, &["worktree", "remove", "-f", wt2.to_str().unwrap()]);
}

#[test]
fn context_cache_evidence_check_and_product_smoke() {
    let tmp = TempDirGuard::new("guard-ctx-ev-smoke");

    // 1. context-cache lifecycle, invalidation, and tamper rejection
    let repo = tmp.path.join("ctx-repo");
    clone_seeded_git_repo(&repo);
    let sub_origin = tmp.path.join("ctx-sub-origin");
    init_fresh_git_repo(&sub_origin);
    write_lf(&sub_origin.join("sub.ts"), "export const subVer = 1;\n");
    git_in(&sub_origin, &["add", "."]);
    git_in(&sub_origin, &["commit", "-qm", "sub"]);

    write_lf(
        &repo.join("src/contracts/order.ts"),
        "export interface Order { id: string; }\n",
    );
    write_lf(
        &repo.join("src/deps/auth.ts"),
        "export function verifyToken(t: string): boolean { return t.length > 0; }\n",
    );
    write_lf(
        &repo.join("src/orders/handler.ts"),
        "export function handleOrder(id: string): string { return id; }\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "ctx init"]);
    git_in(
        &repo,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            sub_origin.to_str().unwrap(),
            "libs/sub",
        ],
    );
    git_in(&repo, &["commit", "-qm", "add sub"]);
    let head_a = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();

    let run_dir = ensure_test_run_dir(&repo, None, "ship");
    let sum_path = run_dir.join("ctx/sum.md");
    let sum_rel_s = sum_path.to_string_lossy().replace('\\', "/");
    let sum_rel = sum_rel_s.as_str();
    write_lf(&sum_path, "# Iter 1 Summary\n");
    let cache_path = run_dir.join("ctx/iter1.ctx");
    let cache_rel_s = cache_path.to_string_lossy().replace('\\', "/");
    let cache_rel = cache_rel_s.as_str();
    let (rc, rout, rerr) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "record",
        "--cache-path",
        cache_rel,
        "--scope-id",
        "rl-iter1",
        "--anchor-paths",
        "src/contracts/order.ts,src/deps/auth.ts",
        "--summary-ref",
        sum_rel,
        "--graph-index-sha",
        &head_a,
    ]);
    assert_eq!(rc, 0, "{rout}\n{rerr}");
    assert!(rout.contains("CONTEXT_RECORDED:"), "{rout}");

    let (fc, fout, _) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--cache-path",
        cache_rel,
        "--scope-id",
        "rl-iter1",
    ]);
    assert_eq!(fc, 0);
    assert!(
        fout.contains("CONTEXT_FRESH: scope=rl-iter1") && fout.contains("graph_index=FRESH"),
        "{fout}"
    );

    // H-03 staged anchor divergence while WT == HEAD
    write_lf(&repo.join("src/deps/auth.ts"), "BROKEN_STAGED_CONTENT\n");
    git_in(&repo, &["add", "src/deps/auth.ts"]);
    write_lf(
        &repo.join("src/deps/auth.ts"),
        "export function verifyToken(t: string): boolean { return t.length > 0; }\n",
    );
    let (st1, _, st1_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--cache-path",
        cache_rel,
        "--scope-id",
        "rl-iter1",
    ]);
    assert_eq!(st1, 2);
    assert!(st1_err.contains("reasons=anchor_changed"), "{st1_err}");
    git_in(&repo, &["reset", "-q", "HEAD", "src/deps/auth.ts"]);

    // Graph mismatch & dirty submodule with diff.ignoreSubmodules=all
    let (gm_c, _, gm_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--cache-path",
        cache_rel,
        "--scope-id",
        "rl-iter1",
        "--graph-index-sha",
        "none",
    ]);
    assert_eq!(gm_c, 2);
    assert!(gm_err.contains("reasons=graph_index_mismatch"), "{gm_err}");

    git_in(&repo, &["config", "diff.ignoreSubmodules", "all"]);
    write_lf(&repo.join("libs/sub/sub.ts"), "export const subVer = 2;\n");
    let (sm_c, _, sm_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--cache-path",
        cache_rel,
        "--scope-id",
        "rl-iter1",
    ]);
    assert_eq!(sm_c, 2);
    assert!(sm_err.contains("reasons=graph_index_stale"), "{sm_err}");
    git_in(&repo.join("libs/sub"), &["checkout", "--", "sub.ts"]);
    git_in(&repo, &["config", "--unset", "diff.ignoreSubmodules"]);

    // Summary tamper & missing summary & empty cache & hash tamper
    write_lf(&sum_path, "# Mutated\n");
    let (sum_c, _, sum_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--cache-path",
        cache_rel,
        "--scope-id",
        "rl-iter1",
    ]);
    assert_eq!(sum_c, 2);
    assert!(sum_err.contains("reasons=summary_changed"), "{sum_err}");
    fs::remove_file(&sum_path).unwrap();
    let (ms_c, _, ms_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--cache-path",
        cache_rel,
        "--scope-id",
        "rl-iter1",
    ]);
    assert_eq!(ms_c, 1);
    assert!(
        ms_err.contains("CONTEXT_CORRUPT: missing or invalid summary_ref"),
        "{ms_err}"
    );
    write_lf(&sum_path, "# Iter 1 Summary\n");

    let empty_ctx = canonical_test_artifact(&repo, "ctx/empty.ctx");
    let (ec_c, _, ec_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "record",
        "--cache-path",
        &empty_ctx,
        "--scope-id",
        "sec-empty",
        "--anchor-paths",
        "none",
        "--graph-index-sha",
        "none",
    ]);
    assert_eq!(ec_c, 1);
    assert!(ec_err.contains("CONTEXT_ERROR: empty cache"), "{ec_err}");

    let tamper_path = run_dir.join("ctx/tamper.ctx");
    let tamper_rel_s = tamper_path.to_string_lossy().replace('\\', "/");
    let tamper_rel = tamper_rel_s.as_str();
    let valid_raw = fs::read_to_string(&cache_path).unwrap();
    fs::write(&tamper_path, valid_raw.replace('\n', "\r\n").as_bytes()).unwrap();
    let (tc, _, terr) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--cache-path",
        tamper_rel,
    ]);
    assert_eq!(tc, 1);
    assert!(terr.contains("CONTEXT_CORRUPT:"), "{terr}");

    // Symlink/junction escape in context-cache
    let outside_ctx = tmp.path.join("outside-ctx");
    fs::create_dir_all(&outside_ctx).unwrap();
    let ctx_junc = run_dir.join("linked-ctx");
    create_dir_link(&ctx_junc, &outside_ctx);
    let esc_ctx = ctx_junc
        .join("esc.ctx")
        .to_string_lossy()
        .replace('\\', "/");
    let (jc, _, jerr) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "record",
        "--cache-path",
        &esc_ctx,
        "--scope-id",
        "esc",
        "--anchor-paths",
        "src/contracts/order.ts",
    ]);
    assert_eq!(jc, 1);
    assert!(jerr.contains("CONTEXT_ERROR: invalid cache_path"), "{jerr}");
    remove_dir_link_only(&ctx_junc);

    // 2. evidence-check: write-manifest, EVIDENCE_FRESH, EVIDENCE_STALE, tamper
    write_lf(&repo.join("sources/primary.md"), "# Primary\nClause A\n");
    let rship_run = ensure_test_run_dir(&repo, None, "research-ship");
    let m_path = rship_run.join("evidence/sources.manifest");
    let m_rel_s = m_path.to_string_lossy().replace('\\', "/");
    let m_rel = m_rel_s.as_str();
    let (ew_c, ew_out, ew_err) = run_b3(&[
        "guard",
        "evidence-check",
        "--repo-root",
        r_str,
        "--write-manifest",
        "--manifest-path",
        m_rel,
        "--source-paths",
        "sources/primary.md",
    ]);
    assert_eq!(ew_c, 0, "{ew_out}\n{ew_err}");
    assert!(ew_out.contains("EVIDENCE_WRITTEN:"), "{ew_out}");
    assert_eq!(
        run_b3(&[
            "guard",
            "evidence-check",
            "--repo-root",
            r_str,
            "--manifest-path",
            m_rel,
            "--source-paths",
            "sources/primary.md"
        ])
        .0,
        0
    );
    write_lf(
        &repo.join("sources/primary.md"),
        "# Primary\nClause A edited\n",
    );
    let (es_c, _, es_err) = run_b3(&[
        "guard",
        "evidence-check",
        "--repo-root",
        r_str,
        "--manifest-path",
        m_rel,
    ]);
    assert_eq!(es_c, 2);
    assert!(es_err.contains("EVIDENCE_STALE:"), "{es_err}");
    write_lf(&m_path, "corrupt_manifest\n");
    assert_eq!(
        run_b3(&[
            "guard",
            "evidence-check",
            "--repo-root",
            r_str,
            "--manifest-path",
            m_rel
        ])
        .0,
        1
    );

    // 3. Smoke product lifecycle: b3 install product --host cursor + new-run + resolve-run + 2-task resume + verify-run + precommit
    let b3_home = common::repo_root();
    let product = tmp.path.join("product-smoke");
    init_fresh_git_repo(&product);
    let p_str = product.to_str().unwrap();
    let home_str = b3_home.to_str().unwrap();
    let cfg_iso = tmp.path.join("isolated-config.toml");
    let (ic, iout, ierr) = run_b3_env(
        &[
            "install",
            "product",
            "--product-root",
            p_str,
            "--b3-home",
            home_str,
            "--host",
            "cursor",
        ],
        None,
        &[
            ("B3_SKIP_CONFIG_INIT", "1"),
            ("B3_CONFIG_PERSONAL", cfg_iso.to_str().unwrap()),
        ],
        &[],
    );
    assert_eq!(ic, 0, "install product failed: {iout}\n{ierr}");
    assert_eq!(
        fs::read_to_string(product.join(".b3/home")).unwrap().trim(),
        home_str
    );
    assert!(product.join(".cursor/commands/b3-ship.md").is_file());
    assert!(!product.join(".cursor/skills").exists());

    git_in(
        &product,
        &["add", ".gitignore", ".b3/home", "AGENTS.md", ".cursor"],
    );
    git_in(&product, &["commit", "-qm", "attach b3 pointer"]);
    let run_base = git_in(&product, &["rev-parse", "HEAD"]);

    let (nrc, run_id, _) = run_b3(&[
        "guard",
        "new-run",
        "--repo-root",
        p_str,
        "--slug",
        "add-greet",
    ]);
    assert_eq!(nrc, 0);
    let run_id = run_id.trim();
    let (rrc, run_dir_rel, _) = run_b3(&["guard", "resolve-run", "--repo-root", p_str]);
    assert_eq!(rrc, 0);
    assert!(
        run_dir_rel.ends_with(&format!("/ship/runs/{run_id}")),
        "run_dir_rel={run_dir_rel}"
    );
    let (lrc, lr_out, _) = run_b3(&["guard", "list-runs", "--repo-root", p_str]);
    assert_eq!(lrc, 0);
    assert!(
        lr_out.contains(&format!("* {run_id} [")),
        "list-runs={lr_out}"
    );

    write_lf(
        &product.join("greet.js"),
        "exports.greet = (n) => 'Hello, ' + n;\n",
    );
    let t1_rec = format!("{run_dir_rel}/evidence/T001.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            p_str,
            "--verify-cmd",
            "echo t1-greet",
            "--receipt-path",
            &t1_rec,
            "--task-id",
            "T001",
            "--relevant-paths",
            "greet.js"
        ])
        .0,
        0
    );
    git_in(&product, &["add", "greet.js"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            p_str,
            "--allowed-paths",
            "greet.js",
            "--require-verify-receipt",
            &t1_rec
        ])
        .0,
        0
    );
    git_in(&product, &["commit", "-qm", "T001 greet"]);
    let t1_sha = git_in(&product, &["rev-parse", "HEAD"]);

    // Interrupt & resume T002
    write_lf(&product.join("docs/guide.md"), "doc v2\n");
    assert_eq!(
        git_in_status(&product, &["merge-base", "--is-ancestor", &t1_sha, "HEAD"]).0,
        0
    );
    let t2_rec = format!("{run_dir_rel}/evidence/T002.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            p_str,
            "--verify-cmd",
            "echo t2-doc",
            "--receipt-path",
            &t2_rec,
            "--task-id",
            "T002",
            "--relevant-paths",
            "docs/guide.md"
        ])
        .0,
        0
    );
    git_in(&product, &["add", "docs/guide.md"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "precommit",
            "--repo-root",
            p_str,
            "--allowed-paths",
            "docs/guide.md",
            "--require-verify-receipt",
            &t2_rec
        ])
        .0,
        0
    );
    git_in(&product, &["commit", "-qm", "T002 doc"]);
    assert_eq!(
        git_in_status(
            &product,
            &["merge-base", "--is-ancestor", &run_base, &t1_sha]
        )
        .0,
        0
    );
    let tree_files = git_in(&product, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(!tree_files.contains(".b3/ship/"));
}

#[test]
fn tshirt_boundaries_and_risk_routing() {
    let tmp = TempDirGuard::new("guard-tshirt-risk");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();

    // 1. All 10 LOC boundaries
    for (lines, expected) in [
        (100, "XS"),
        (101, "S"),
        (300, "S"),
        (301, "M"),
        (800, "M"),
        (801, "L"),
        (1999, "L"),
        (2000, "XL"),
        (5000, "XL"),
        (5001, "XXL"),
    ] {
        write_lf(&repo.join("docs/loc.md"), &"doc line\n".repeat(lines));
        git_in(&repo, &["add", "docs/loc.md"]);
        let (c, out, err) = run_b3(&[
            "guard",
            "diff-scope",
            "--repo-root",
            r_str,
            "--base-sha",
            &base,
        ]);
        assert_eq!(c, 0, "lines={lines}: {out}\n{err}");
        assert_eq!(
            extract_kv(&out, "size_class"),
            Some(expected),
            "lines={lines} out={out}"
        );
    }
    git_in(&repo, &["reset", "-q", "HEAD", "--", "docs/loc.md"]);
    fs::remove_file(repo.join("docs/loc.md")).unwrap();

    // 2. All 10 file-count boundaries (grow incrementally 3 -> 4 -> ... -> 101 so each file is created once)
    let files: Vec<String> = (1..=101).map(|i| format!("docs/f{i:03}.md")).collect();
    let mut created = 0usize;
    for (count, expected) in [
        (3, "XS"),
        (4, "S"),
        (8, "S"),
        (9, "M"),
        (20, "M"),
        (21, "L"),
        (49, "L"),
        (50, "XL"),
        (100, "XL"),
        (101, "XXL"),
    ] {
        while created < count {
            write_lf(&repo.join(&files[created]), "d\n");
            created += 1;
        }
        let (c, out, err) = run_b3(&[
            "guard",
            "diff-scope",
            "--repo-root",
            r_str,
            "--base-sha",
            &base,
        ]);
        assert_eq!(c, 0, "files={count}: {out}\n{err}");
        assert_eq!(
            extract_kv(&out, "size_class"),
            Some(expected),
            "files={count} out={out}"
        );
    }
    for f in &files {
        fs::remove_file(repo.join(f)).unwrap();
    }

    // 3. NOISE_ONLY (package-lock.json & Form1.Designer.cs)
    write_lf(&repo.join("Form1.Designer.cs"), "// gen\n");
    let (gc, gout, _) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
    ]);
    assert_eq!(gc, 0);
    assert_eq!(extract_kv(&gout, "size_class"), Some("NOISE_ONLY"));
    assert_eq!(extract_kv(&gout, "risk_signals"), Some("generated_code"));
    fs::remove_file(repo.join("Form1.Designer.cs")).unwrap();

    // 4. Decoupled risk routing: XS+CRITICAL, non-false-positive docs/auth & src/authors, JSON.parse co-signals, ++ // comment
    write_lf(
        &repo.join("src/auth/jwt.ts"),
        &"export function verifyToken(t: string) { return t.length > 0; }\n".repeat(30),
    );
    let (_, out, _) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
    ]);
    assert_eq!(extract_kv(&out, "size_class"), Some("XS"));
    assert_eq!(extract_kv(&out, "risk_level"), Some("CRITICAL"));
    assert_eq!(
        extract_kv(&out, "recommended_specialists"),
        Some("b3-security-reviewer")
    );
    fs::remove_file(repo.join("src/auth/jwt.ts")).unwrap();

    for safe_rel in [
        "docs/auth/guide.md",
        "tests/auth/login.test.ts",
        "src/authors/list.ts",
        "evals/auth/case.yaml",
    ] {
        write_lf(&repo.join(safe_rel), "export const item = 1;\n");
        let (sc, sout, _) = run_b3(&[
            "guard",
            "diff-scope",
            "--repo-root",
            r_str,
            "--base-sha",
            &base,
        ]);
        assert_eq!(sc, 0);
        assert_eq!(
            extract_kv(&sout, "risk_level"),
            Some("LOW"),
            "{safe_rel}: {sout}"
        );
        fs::remove_file(repo.join(safe_rel)).unwrap();
    }

    // JSON.parse co-signals
    write_lf(
        &repo.join("src/util/cfg.ts"),
        "export const loadCfg = (raw: string) => JSON.parse(raw);\n",
    );
    let (_, jp_plain, _) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
    ]);
    assert_eq!(extract_kv(&jp_plain, "risk_level"), Some("LOW"));
    fs::remove_file(repo.join("src/util/cfg.ts")).unwrap();

    write_lf(
        &repo.join("src/api/ingest.ts"),
        "export const ingest = (req: { body: string }) => JSON.parse(req.body);\n",
    );
    let (_, jp_req, _) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
    ]);
    assert_eq!(extract_kv(&jp_req, "risk_level"), Some("HIGH"));
    assert_eq!(
        extract_kv(&jp_req, "risk_signals"),
        Some("public_api_contract")
    );
    fs::remove_file(repo.join("src/api/ingest.ts")).unwrap();

    write_lf(
        &repo.join("src/util/batch.ts"),
        "export const parseBatch = (chunks: string[]) => chunks.map((raw) => JSON.parse(raw));\n",
    );
    let (_, jp_hot, _) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
    ]);
    assert_eq!(extract_kv(&jp_hot, "risk_level"), Some("HIGH"));
    assert_eq!(extract_kv(&jp_hot, "risk_signals"), Some("perf_hot_path"));
    fs::remove_file(repo.join("src/util/batch.ts")).unwrap();

    // ++ // comment tolerance + eval + DROP TABLE -> CRITICAL
    let drop_sql = format!("DROP {} users;", "TABLE");
    write_lf(
        &repo.join("src/util.js"),
        &format!("export const ok = 1;\n++ // note\neval(userInput); {drop_sql}\n"),
    );
    let (_, cmt_out, _) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
    ]);
    assert_eq!(extract_kv(&cmt_out, "risk_level"), Some("CRITICAL"));
    fs::remove_file(repo.join("src/util.js")).unwrap();

    // diff.noprefix + diff.mnemonicPrefix with path `a/x.ts`
    let np_repo = tmp.path.join("noprefix-repo");
    clone_seeded_git_repo(&np_repo);
    git_in(&np_repo, &["config", "diff.noprefix", "true"]);
    git_in(&np_repo, &["config", "diff.mnemonicPrefix", "true"]);
    write_lf(&np_repo.join("a/x.ts"), "export const x = 0;\n");
    git_in(&np_repo, &["add", "."]);
    git_in(&np_repo, &["commit", "-qm", "base"]);
    let np_base = git_in(&np_repo, &["rev-parse", "HEAD"]);
    write_lf(
        &np_repo.join("a/x.ts"),
        "export function verifyToken(t: string) { return jwt.verify(t, 'k'); }\n",
    );
    let (_, np_out, _) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        np_repo.to_str().unwrap(),
        "--base-sha",
        &np_base,
    ]);
    assert!(
        np_out.contains("unit|U01|a|1|2|CRITICAL|b3-security-reviewer|auth_security|a/x.ts"),
        "{np_out}"
    );
}

#[test]
fn hierarchical_inventory_25k_30k_and_partition_gates() {
    let tmp = TempDirGuard::new("guard-hier-inv");

    // 1. 25k+ LOC mixed PR with test pairing
    let r25 = tmp.path.join("repo-25k");
    clone_seeded_git_repo(&r25);
    let base25 = git_in(&r25, &["rev-parse", "HEAD"]);
    git_in(&r25, &["checkout", "-qb", "feat/huge-pr"]);
    write_lf(
        &r25.join("src/auth/jwt.ts"),
        &"export function verifyToken(tok: string) { return tok !== ''; }\n".repeat(120),
    );
    write_lf(
        &r25.join("tests/auth/jwt.test.ts"),
        &"export const authTest = true;\n".repeat(40),
    );
    write_lf(
        &r25.join("src/contracts/order.ts"),
        &"export interface OrderDto { id: string; }\n".repeat(150),
    );
    write_lf(
        &r25.join("src/render/scene.ts"),
        &"export function onTick() { useFrame(() => {}); }\n".repeat(150),
    );
    for d in [
        "docs/api/spec.md",
        "docs/arch/design.md",
        "docs/ops/runbook.md",
    ] {
        write_lf(&r25.join(d), &"Detailed guide content line.\n".repeat(4000));
    }
    for m in 1..=16 {
        for f in 1..=7 {
            write_lf(
                &r25.join(format!("src/m{m:02}/file{f}.ts")),
                &format!("export const v_{m}_{f} = {f};\n").repeat(120),
            );
        }
    }
    git_in(&r25, &["add", "."]);
    git_in(&r25, &["commit", "-qm", "25k mixed PR"]);
    let pr25_sha = git_in(&r25, &["rev-parse", "HEAD"]);
    git_in(&r25, &["checkout", "-q", "-b", "main-check", &base25]);

    let (c25, out25, err25) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r25.to_str().unwrap(),
        "--base-sha",
        &base25,
        "--target-ref",
        &pr25_sha,
        "--max-concurrency",
        "4",
    ]);
    assert_eq!(c25, 0, "{out25}\n{err25}");
    assert_eq!(extract_kv(&out25, "size_class"), Some("XXL"));
    assert_eq!(extract_kv(&out25, "risk_level"), Some("CRITICAL"));
    assert_eq!(
        extract_kv(&out25, "l1_specialists"),
        Some("b3-architecture-reviewer,b3-performance-reviewer,b3-security-reviewer")
    );
    assert_eq!(extract_kv(&out25, "l1_skip_rationale"), Some("none"));
    assert!(
        out25.contains("src/auth/jwt.ts,tests/auth/jwt.test.ts"),
        "{out25}"
    );
    let uc25: usize = extract_kv(&out25, "unit_count").unwrap().parse().unwrap();
    assert!(uc25 >= 22, "uc25={uc25}");

    // 2. 30k+ LOC flat directory subdivision + PARTITION_INCOMPLETE + >100f deeper split
    let r30 = tmp.path.join("repo-30k");
    clone_seeded_git_repo(&r30);
    let base30 = git_in(&r30, &["rev-parse", "HEAD"]);
    write_lf(
        &r30.join("src/monolith/api.proto"),
        &"message Order { string id = 1; }\n".repeat(120),
    );
    write_lf(
        &r30.join("src/monolith/alpha_gate.ts"),
        &format!(
            "import {{ runAuth }} from './auth_core';\nexport const gate = () => runAuth();\n{}",
            "export const g = 1;\n".repeat(80)
        ),
    );
    write_lf(
        &r30.join("src/monolith/auth_core.ts"),
        &"export function runAuth() { return true; }\n".repeat(3000),
    );
    write_lf(
        &r30.join("src/monolith/alpha_gate.test.ts"),
        &"export const gateTest = true;\n".repeat(60),
    );
    for idx in 1..=6 {
        let fn_name = format!("feat{idx:02}");
        write_lf(
            &r30.join(format!("src/monolith/{fn_name}_model.ts")),
            &format!("export interface {fn_name}Dto {{ id: number; }}\n").repeat(2200),
        );
        write_lf(
            &r30.join(format!("src/monolith/{fn_name}_service.ts")),
            &format!(
                "import type {{ {fn_name}Dto }} from './{fn_name}_model';\nexport const make_{fn_name} = (x: {fn_name}Dto) => x;\n{}",
                format!("export const line_{fn_name} = 1;\n").repeat(2200)
            ),
        );
        write_lf(
            &r30.join(format!("src/monolith/{fn_name}.test.ts")),
            &format!("export const test_{fn_name} = true;\n").repeat(40),
        );
    }
    write_lf(
        &r30.join("src/monolith/sync_tool.ps1"),
        &"# ps helper\n".repeat(2600),
    );
    write_lf(
        &r30.join("src/monolith/sync_tool.sh"),
        &"# sh helper\n".repeat(2600),
    );
    git_in(&r30, &["add", "."]);
    git_in(&r30, &["commit", "-qm", "30k flat dir"]);
    let r30_str = r30.to_str().unwrap();

    let (c30, out30, err30) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r30_str,
        "--base-sha",
        &base30,
        "--max-concurrency",
        "4",
    ]);
    assert_eq!(c30, 0, "{out30}\n{err30}");
    let unit_lines: Vec<&str> = out30.lines().filter(|l| l.starts_with("unit|")).collect();
    assert!(unit_lines.len() >= 9, "{out30}");
    for ul in &unit_lines {
        let cols: Vec<&str> = ul.split('|').collect();
        let ufc: usize = cols[3].parse().unwrap();
        let ulc: usize = cols[4].parse().unwrap();
        assert!(
            ulc <= 5000 && !(ufc > 100 && ulc > 1000),
            "unbounded unit: {ul}"
        );
    }

    // Indivisible >5000L single file -> PARTITION_INCOMPLETE exit 2
    write_lf(
        &r30.join("src/monolith/giant.ts"),
        &"export const big = 1;\n".repeat(5100),
    );
    let (gc, gout, gerr) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r30_str,
        "--base-sha",
        &base30,
    ]);
    assert_eq!(gc, 2);
    assert!(
        gerr.contains("PARTITION_INCOMPLETE:") || gout.contains("PARTITION_INCOMPLETE:"),
        "{gout}\n{gerr}"
    );
    fs::remove_file(r30.join("src/monolith/giant.ts")).unwrap();

    // Coupled 2-file import >5000L -> PARTITION_INCOMPLETE exit 2
    write_lf(
        &r30.join("src/monolith/mono_a.ts"),
        &format!(
            "import {{ mb }} from './mono_b';\nexport const ma = () => mb;\n{}",
            "export const aLine = 1;\n".repeat(3000)
        ),
    );
    write_lf(
        &r30.join("src/monolith/mono_b.ts"),
        &"export const mb = 2;\n".repeat(3000),
    );
    let (cc, cout, cerr) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r30_str,
        "--base-sha",
        &base30,
    ]);
    assert_eq!(cc, 2);
    assert!(
        cerr.contains("PARTITION_INCOMPLETE:") || cout.contains("PARTITION_INCOMPLETE:"),
        "{cout}\n{cerr}"
    );

    // >100f deeper directory split (110 files across sub1 & sub2)
    let r110 = tmp.path.join("repo-110f");
    clone_seeded_git_repo(&r110);
    let base110 = git_in(&r110, &["rev-parse", "HEAD"]);
    for sd in ["sub1", "sub2"] {
        for i in 1..=55 {
            write_lf(
                &r110.join(format!("src/bigmod/{sd}/f{i}.ts")),
                &format!("export const v = {i};\n").repeat(15),
            );
        }
    }
    let (c110, out110, _) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r110.to_str().unwrap(),
        "--base-sha",
        &base110,
    ]);
    assert_eq!(c110, 0);
    assert!(
        out110.contains("unit|U01|src/bigmod/sub1|55|825|"),
        "{out110}"
    );
    assert!(
        out110.contains("unit|U02|src/bigmod/sub2|55|825|"),
        "{out110}"
    );

    // 3. L/XL max-4-unit cap + hand-crafted 5-unit check fail + post-init >5000L growth fail
    let r_cap = tmp.path.join("repo-cap");
    clone_seeded_git_repo(&r_cap);
    let base_cap = git_in(&r_cap, &["rev-parse", "HEAD"]);
    for d in [
        "src/alpha",
        "src/beta",
        "src/gamma",
        "src/delta",
        "apps/web",
        "apps/admin",
        "ops/scripts",
    ] {
        write_lf(
            &r_cap.join(format!("{d}/mod.ts")),
            &"export const val = 1;\n".repeat(180),
        );
    }
    write_lf(
        &r_cap.join("tests/alpha/alpha.test.ts"),
        &"export const tAlpha = true;\n".repeat(30),
    );
    git_in(&r_cap, &["add", "."]);
    git_in(&r_cap, &["commit", "-qm", "7-dir L PR"]);
    let rc_str = r_cap.to_str().unwrap();
    let (cl, out_l, _) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        rc_str,
        "--base-sha",
        &base_cap,
    ]);
    assert_eq!(cl, 0);
    assert_eq!(extract_kv(&out_l, "size_class"), Some("L"));
    let uc_l: usize = extract_kv(&out_l, "unit_count").unwrap().parse().unwrap();
    assert!((2..=4).contains(&uc_l), "uc_l={uc_l}");

    let cap_lp = canonical_test_artifact(&r_cap, "evidence/cap.md");
    let over5_lp = canonical_test_artifact(&r_cap, "evidence/over5.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            rc_str,
            "--action",
            "init",
            "--ledger-path",
            &cap_lp,
            "--base-sha",
            &base_cap
        ])
        .0,
        0
    );
    let cap_txt = fs::read_to_string(&cap_lp).unwrap();
    let over5 = cap_txt.replace("unit_count=4", "unit_count=5")
        + "| U05 | extra/m | 1 | 10 | LOW | none | none | PENDING | none | none | none | README.md |\n";
    write_lf(std::path::Path::new(&over5_lp), &over5);
    let (o5_c, _, o5_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        rc_str,
        "--action",
        "check",
        "--ledger-path",
        &over5_lp,
    ]);
    assert_eq!(o5_c, 2);
    assert!(
        o5_err.contains("LEDGER_INCOMPLETE: L PR exceeds max 4 units (5)"),
        "{o5_err}"
    );

    // XXL low-risk docs skip rationale
    let r_docs = tmp.path.join("repo-xxl-docs");
    clone_seeded_git_repo(&r_docs);
    let base_docs = git_in(&r_docs, &["rev-parse", "HEAD"]);
    for sec in ["part1", "part2", "part3", "part4"] {
        for i in 1..=26 {
            write_lf(
                &r_docs.join(format!("docs/{sec}/doc{i:02}.md")),
                &"Guide content line.\n".repeat(210),
            );
        }
    }
    let (dx_c, dx_out, _) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r_docs.to_str().unwrap(),
        "--base-sha",
        &base_docs,
    ]);
    assert_eq!(dx_c, 0);
    assert_eq!(extract_kv(&dx_out, "size_class"), Some("XXL"));
    assert_eq!(extract_kv(&dx_out, "risk_level"), Some("LOW"));
    assert_eq!(
        extract_kv(&dx_out, "l1_skip_rationale"),
        Some("low-risk-docs-only")
    );
}

#[test]
fn review_ledger_security_tamper_and_independence() {
    let tmp = TempDirGuard::new("guard-ledger-sec");

    // 1. Full ledger lifecycle, CRITICAL specialist+receipt, contract invalidation, branch move, C-03 head_sha binding
    let repo = tmp.path.join("ledger-repo");
    clone_seeded_git_repo(&repo);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    git_in(&repo, &["checkout", "-qb", "pr-branch"]);
    write_lf(&repo.join("docs/notes.md"), &"Docs line.\n".repeat(805));
    write_lf(
        &repo.join("src/auth/login.ts"),
        "export function verifyToken(t: string) { return t.length > 0; }\n",
    );
    write_lf(
        &repo.join("src/contracts/order.ts"),
        "export interface Order { id: string; }\n",
    );
    write_lf(
        &repo.join("src/orders/handler.ts"),
        "import type { Order } from '../contracts/order';\nexport const makeOrder = (o: Order) => o;\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "work"]);
    let reviewed_commit = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();

    let lp_s = canonical_test_artifact(&repo, "evidence/ledger.md");
    let lp = lp_s.as_str();
    let (ic, iout, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r_str,
        "--action",
        "init",
        "--ledger-path",
        lp,
        "--base-sha",
        &base,
        "--target-ref",
        "pr-branch",
        "--max-passes",
        "15",
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(ic, 0);
    assert!(iout.contains("size=L risk=CRITICAL units=4"), "{iout}");

    let led_txt = fs::read_to_string(lp).unwrap();
    let umap = parse_unit_ids_by_files(&led_txt);
    let u_doc = &umap["docs/notes.md"];
    let u_auth = &umap["src/auth/login.ts"];
    let u_con = &umap["src/contracts/order.ts"];
    let u_ord = &umap["src/orders/handler.ts"];

    let u_auth_rec = canonical_test_artifact(&repo, "evidence/u_auth.verify");
    let u_con_rec = canonical_test_artifact(&repo, "evidence/u_con.verify");

    // R002: self-declared CRITICAL WAIVER: (and lowercase waiver:) rejected as LEDGER_BLOCKED
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo auth-ok",
            "--receipt-path",
            &u_auth_rec,
            "--relevant-paths",
            "src/auth/login.ts"
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo con-ok",
            "--receipt-path",
            &u_con_rec,
            "--relevant-paths",
            "src/contracts/order.ts"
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
            lp,
            "--target-ref",
            &reviewed_commit,
            "--unit-id",
            u_doc,
            "--status",
            "REVIEWED"
        ])
        .0,
        0
    );
    // HIGH skip rationale: update stores provided rationale; check enforces non-empty non-none non-waiver rationale
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "update",
            "--ledger-path",
            lp,
            "--target-ref",
            &reviewed_commit,
            "--unit-id",
            u_con,
            "--status",
            "REVIEWED",
            "--receipt-path",
            &u_con_rec,
            "--rationale",
            "aaaaa"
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
            lp,
            "--target-ref",
            &reviewed_commit,
            "--unit-id",
            u_ord,
            "--status",
            "REVIEWED"
        ])
        .0,
        0
    );
    for waiver in [
        "WAIVER:approved_by=sec-lead@corp;ticket=SEC-404;reason=Pure DTO mapper verified",
        "waiver:approved_by=sec-lead@corp;ticket=SEC-404;reason=lowercase check",
    ] {
        assert_eq!(
            run_b3(&[
                "guard",
                "review-ledger",
                "--repo-root",
                r_str,
                "--action",
                "update",
                "--ledger-path",
                lp,
                "--target-ref",
                &reviewed_commit,
                "--unit-id",
                u_auth,
                "--status",
                "REVIEWED",
                "--receipt-path",
                &u_auth_rec,
                "--rationale",
                waiver
            ])
            .0,
            0
        );
        let (wc, _, werr) = run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "check",
            "--ledger-path",
            lp,
        ]);
        assert_eq!(wc, 2);
        assert!(
            werr.contains("LEDGER_BLOCKED: unverified CRITICAL specialist waiver rejected"),
            "{werr}"
        );
    }

    // Complete u_auth with mandatory specialist; "none" rationale on u_con still blocks
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "update",
            "--ledger-path",
            lp,
            "--target-ref",
            &reviewed_commit,
            "--unit-id",
            u_auth,
            "--status",
            "REVIEWED",
            "--specialists",
            "b3-security-reviewer",
            "--rationale",
            "none",
            "--receipt-path",
            &u_auth_rec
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
            lp,
            "--target-ref",
            &reviewed_commit,
            "--unit-id",
            u_con,
            "--status",
            "REVIEWED",
            "--receipt-path",
            &u_con_rec,
            "--rationale",
            "none"
        ])
        .0,
        0
    );
    let (wkc, _, wk_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--ledger-path",
        lp,
    ]);
    assert_eq!(wkc, 2);
    assert!(wk_err.contains("valid HIGH skip rationale"), "{wk_err}");

    // Concise explicit rationale (<15 chars, no prose-shape proxy) is accepted on HIGH
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "update",
            "--ledger-path",
            lp,
            "--target-ref",
            &reviewed_commit,
            "--unit-id",
            u_con,
            "--status",
            "REVIEWED",
            "--receipt-path",
            &u_con_rec,
            "--rationale",
            "docs-only"
        ])
        .0,
        0
    );
    // Complete the native mandatory dimensions/final review in the fixture
    // before asserting the original rationale and ledger acceptance gates.
    let coverage = led_txt
        .lines()
        .find_map(|line| line.strip_prefix("behavioral_coverage="))
        .expect("native required coverage")
        .replace("=UNVERIFIED", "=INSPECTED");
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "update",
            "--ledger-path",
            lp,
            "--target-ref",
            &reviewed_commit,
            "--cross-unit-status",
            "REVIEWED",
            "--behavioral-coverage",
            &coverage,
            "--final-review-status",
            "REVIEWED"
        ])
        .0,
        0
    );
    let (pc, pout, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--ledger-path",
        lp,
    ]);
    assert_eq!(pc, 0, "{pout}");
    assert!(pout.contains("LEDGER_GATE_PASS:"), "{pout}");

    // CF-08 overwrite guard: refuses re-init without --force, allows with --force
    let (ov_c, _, ov_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r_str,
        "--action",
        "init",
        "--ledger-path",
        lp,
        "--base-sha",
        &base,
        "--target-ref",
        "pr-branch",
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(ov_c, 1);
    assert!(ov_err.contains("cannot reset active ledger"), "{ov_err}");

    // Dependent contract edit invalidates ledger (working-tree ledger mode tracks live contract bytes)
    let wt_lp_s = canonical_test_artifact(&repo, "evidence/ledger-wt.md");
    let wt_lp = wt_lp_s.as_str();
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "init",
            "--ledger-path",
            wt_lp,
            "--base-sha",
            &base,
            "--max-passes",
            "15",
            "--review-independence",
            "INDEPENDENT"
        ])
        .0,
        0
    );
    for (uid, sp, rec, rat) in [
        (u_doc, "none", "none", "none"),
        (u_auth, "b3-security-reviewer", u_auth_rec.as_str(), "none"),
        (
            u_con,
            "none",
            u_con_rec.as_str(),
            "CONFIRMED inline that additive field preserves wire compat",
        ),
        (u_ord, "none", "none", "none"),
    ] {
        assert_eq!(
            run_b3(&[
                "guard",
                "review-ledger",
                "--repo-root",
                r_str,
                "--action",
                "update",
                "--ledger-path",
                wt_lp,
                "--unit-id",
                uid,
                "--status",
                "REVIEWED",
                "--specialists",
                sp,
                "--receipt-path",
                rec,
                "--rationale",
                rat,
            ])
            .0,
            0
        );
    }
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "update",
            "--ledger-path",
            wt_lp,
            "--cross-unit-status",
            "REVIEWED"
        ])
        .0,
        0
    );
    write_lf(
        &repo.join("src/contracts/order.ts"),
        "export interface Order { id: string; total: number; }\n",
    );
    let (dc, _, derr) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--ledger-path",
        wt_lp,
    ]);
    assert_eq!(dc, 2);
    assert!(
        derr.contains("LEDGER_STALE:")
            && derr.contains("invalidated (files or shared contracts changed)"),
        "{derr}"
    );

    // C-03 head_sha binding: receipt generated on `main` even with identical file bytes rejected on `pr-branch`
    let c03_repo = tmp.path.join("c03-repo");
    clone_seeded_git_repo(&c03_repo);
    write_lf(
        &c03_repo.join("src/contracts/api.ts"),
        "export interface Api { v: 1; }\n",
    );
    git_in(&c03_repo, &["add", "."]);
    git_in(&c03_repo, &["commit", "-qm", "base"]);
    let c03_base = git_in(&c03_repo, &["rev-parse", "HEAD"]);
    git_in(&c03_repo, &["checkout", "-qb", "pr-branch"]);
    write_lf(
        &c03_repo.join("src/contracts/api.ts"),
        "export interface Api { v: 2; id: string; }\n",
    );
    git_in(&c03_repo, &["add", "."]);
    git_in(&c03_repo, &["commit", "-qm", "pr"]);
    let c03_pr_head = git_in(&c03_repo, &["rev-parse", "HEAD"]);
    let c03_str = c03_repo.to_str().unwrap();
    let c03_main_v = canonical_test_artifact(&c03_repo, "evidence/main.verify");
    let c03_lp = canonical_test_artifact(&c03_repo, "evidence/c03.md");
    git_in(&c03_repo, &["checkout", "-q", "main"]);
    write_lf(
        &c03_repo.join("src/contracts/api.ts"),
        "export interface Api { v: 2; id: string; }\n",
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            c03_str,
            "--verify-cmd",
            "echo main",
            "--receipt-path",
            &c03_main_v,
            "--relevant-paths",
            "src/contracts/api.ts"
        ])
        .0,
        0
    );
    git_in(&c03_repo, &["checkout", "--", "src/contracts/api.ts"]);
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            c03_str,
            "--action",
            "init",
            "--ledger-path",
            &c03_lp,
            "--base-sha",
            &c03_base,
            "--target-ref",
            "pr-branch",
            "--review-independence",
            "INDEPENDENT"
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            c03_str,
            "--action",
            "update",
            "--ledger-path",
            &c03_lp,
            "--target-ref",
            &c03_pr_head,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--specialists",
            "b3-architecture-reviewer",
            "--receipt-path",
            &c03_main_v
        ])
        .0,
        0
    );
    let (c03_c, _, c03_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        c03_str,
        "--action",
        "check",
        "--ledger-path",
        &c03_lp,
    ]);
    assert_eq!(c03_c, 2);
    assert!(c03_err.contains("VERIFY_STALE: head_sha="), "{c03_err}");

    // 2. Branch move + escalation M->L + LOW->CRITICAL + H-06 max_passes
    let esc_repo = tmp.path.join("esc-repo");
    clone_seeded_git_repo(&esc_repo);
    let esc_base = git_in(&esc_repo, &["rev-parse", "HEAD"]);
    write_lf(&esc_repo.join("docs/notes.md"), &"Doc line\n".repeat(500));
    git_in(&esc_repo, &["add", "."]);
    git_in(&esc_repo, &["commit", "-qm", "m-500"]);
    let esc_str = esc_repo.to_str().unwrap();
    let esc_lp = canonical_test_artifact(&esc_repo, "evidence/esc.md");
    let esc_corrupt_lp = canonical_test_artifact(&esc_repo, "evidence/esc-corrupt.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            esc_str,
            "--action",
            "init",
            "--ledger-path",
            &esc_lp,
            "--base-sha",
            &esc_base,
            "--max-passes",
            "3",
            "--review-independence",
            "INDEPENDENT"
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            esc_str,
            "--action",
            "update",
            "--ledger-path",
            &esc_lp,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED"
        ])
        .0,
        0
    );

    // H-06: raising max_passes rejected (3->8)
    let (mp_c, _, mp_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        esc_str,
        "--action",
        "update",
        "--ledger-path",
        &esc_lp,
        "--max-passes",
        "8",
    ]);
    assert_eq!(mp_c, 1);
    assert!(
        mp_err.contains("LEDGER_CORRUPT: cannot raise max_passes (3->8)"),
        "{mp_err}"
    );

    // Corrupt passes_used fails LEDGER_CORRUPT
    let esc_raw = fs::read_to_string(&esc_lp).unwrap();
    let corrupt_passes = esc_raw.replace("passes_used=1", "passes_used=notanint");
    write_lf(Path::new(&esc_corrupt_lp), &corrupt_passes);
    let (st_c, _, st_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        esc_str,
        "--action",
        "check",
        "--ledger-path",
        &esc_corrupt_lp,
    ]);
    assert_eq!(st_c, 1);
    assert!(st_err.contains("LEDGER_CORRUPT:"), "{st_err}");

    // M -> L escalation: while HEAD is unchanged, check reports scope growth.
    assert!(esc_raw.contains("passes_used=1"));
    assert!(esc_raw.contains("max_passes=3"));
    write_lf(&esc_repo.join("docs/notes.md"), &"Doc line\n".repeat(850));
    let (ml_c, _, ml_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        esc_str,
        "--action",
        "check",
        "--ledger-path",
        &esc_lp,
    ]);
    assert_eq!(ml_c, 2);
    assert!(
        ml_err.contains("LEDGER_STALE: size_class escalated (M->L)"),
        "{ml_err}"
    );

    // Committing the growth does not permit a legacy REVIEWED update.
    git_in(&esc_repo, &["add", "."]);
    git_in(&esc_repo, &["commit", "-qm", "l-850"]);
    let (upd_c, _, upd_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        esc_str,
        "--action",
        "update",
        "--ledger-path",
        &esc_lp,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
    ]);
    assert_eq!(upd_c, 2, "{upd_err}");
    assert!(
        upd_err.contains("LEDGER_STALE: review inventory changed; use --action reconcile"),
        "{upd_err}"
    );
    assert_eq!(fs::read(&esc_lp).unwrap(), esc_raw.as_bytes());
    let (moved_c, _, moved_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        esc_str,
        "--action",
        "check",
        "--ledger-path",
        &esc_lp,
    ]);
    assert_eq!(moved_c, 2);
    assert!(
        moved_err.contains("LEDGER_STALE: head_sha moved"),
        "{moved_err}"
    );

    // 3. H-08 review_independence: UNKNOWN default, SINGLE_AGENT_LIMIT blocks HIGH/CRITICAL, irreversible
    let h08_repo = tmp.path.join("h08-repo");
    clone_seeded_git_repo(&h08_repo);
    let h08_base = git_in(&h08_repo, &["rev-parse", "HEAD"]);
    write_lf(
        &h08_repo.join("src/contracts/api.ts"),
        "export interface ContractA { id: string; }\n",
    );
    git_in(&h08_repo, &["add", "."]);
    git_in(&h08_repo, &["commit", "-qm", "high-diff"]);
    let h08_str = h08_repo.to_str().unwrap();
    let h08_v = canonical_test_artifact(&h08_repo, "evidence/h08.verify");
    let h08_unk_lp = canonical_test_artifact(&h08_repo, "evidence/h08-unk.md");
    let h08_sal_lp = canonical_test_artifact(&h08_repo, "evidence/h08-sal.md");
    let h08_nori_lp = canonical_test_artifact(&h08_repo, "evidence/h08-nori.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            h08_str,
            "--verify-cmd",
            "echo h08",
            "--receipt-path",
            &h08_v,
            "--relevant-paths",
            "src/contracts/api.ts"
        ])
        .0,
        0
    );

    // Default init writes UNKNOWN -> blocks HIGH
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            h08_str,
            "--action",
            "init",
            "--ledger-path",
            &h08_unk_lp,
            "--base-sha",
            &h08_base
        ])
        .0,
        0
    );
    assert!(fs::read_to_string(&h08_unk_lp)
        .unwrap()
        .contains("review_independence=UNKNOWN\n"));
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            h08_str,
            "--action",
            "update",
            "--ledger-path",
            &h08_unk_lp,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--specialists",
            "b3-architecture-reviewer",
            "--receipt-path",
            &h08_v
        ])
        .0,
        0
    );
    // Supply otherwise complete fixture review evidence so the negative
    // controls below reach the independence check, not unrelated obligations.
    let complete_h08_obligations = |ledger: &str| {
        let raw = fs::read_to_string(ledger).unwrap();
        let coverage = raw
            .lines()
            .find_map(|line| line.strip_prefix("behavioral_coverage="))
            .expect("native required coverage")
            .replace("=UNVERIFIED", "=INSPECTED");
        assert_eq!(
            run_b3(&[
                "guard",
                "review-ledger",
                "--repo-root",
                h08_str,
                "--action",
                "update",
                "--ledger-path",
                ledger,
                "--behavioral-coverage",
                &coverage,
                "--final-review-status",
                "REVIEWED",
                "--receipt-path",
                &h08_v,
            ])
            .0,
            0
        );
    };
    complete_h08_obligations(&h08_unk_lp);
    let (uh_c, _, uh_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        h08_str,
        "--action",
        "check",
        "--ledger-path",
        &h08_unk_lp,
    ]);
    assert_eq!(uh_c, 2);
    assert!(
        uh_err.contains("review_independence_unknown_blocks_high_risk"),
        "{uh_err}"
    );

    // SINGLE_AGENT_LIMIT blocks HIGH and cannot upgrade to INDEPENDENT or clear to UNKNOWN
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            h08_str,
            "--action",
            "init",
            "--ledger-path",
            &h08_sal_lp,
            "--base-sha",
            &h08_base,
            "--review-independence",
            "SINGLE_AGENT_LIMIT"
        ])
        .0,
        0
    );
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            h08_str,
            "--action",
            "update",
            "--ledger-path",
            &h08_sal_lp,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--specialists",
            "b3-architecture-reviewer",
            "--receipt-path",
            &h08_v
        ])
        .0,
        0
    );
    complete_h08_obligations(&h08_sal_lp);
    let (sh_c, _, sh_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        h08_str,
        "--action",
        "check",
        "--ledger-path",
        &h08_sal_lp,
    ]);
    assert_eq!(sh_c, 2);
    assert!(
        sh_err.contains("single_agent_limit_blocks_high_risk"),
        "{sh_err}"
    );
    let (upg_c, _, upg_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        h08_str,
        "--action",
        "update",
        "--ledger-path",
        &h08_sal_lp,
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(upg_c, 1);
    assert!(
        upg_err.contains("cannot upgrade SINGLE_AGENT_LIMIT to INDEPENDENT"),
        "{upg_err}"
    );
    let (clr_c, _, clr_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        h08_str,
        "--action",
        "update",
        "--ledger-path",
        &h08_sal_lp,
        "--review-independence",
        "UNKNOWN",
    ]);
    assert_eq!(clr_c, 1);
    assert!(
        clr_err.contains("cannot clear SINGLE_AGENT_LIMIT"),
        "{clr_err}"
    );

    // Stripped review_independence fails LEDGER_CORRUPT
    let sal_raw = fs::read_to_string(&h08_sal_lp).unwrap();
    let no_ri: String = sal_raw
        .lines()
        .filter(|l| !l.starts_with("review_independence="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(Path::new(&h08_nori_lp), &no_ri);
    let (nori_c, _, nori_err) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        h08_str,
        "--action",
        "check",
        "--ledger-path",
        &h08_nori_lp,
    ]);
    assert_eq!(nori_c, 1);
    assert!(nori_err.contains("LEDGER_CORRUPT:"), "{nori_err}");

    // XXL scaled max_passes (8 units -> 24, 11 units -> 30)
    let r_xxl = tmp.path.join("xxl-pass-scale");
    clone_seeded_git_repo(&r_xxl);
    let xxl_base = git_in(&r_xxl, &["rev-parse", "HEAD"]);
    let u8_lp = canonical_test_artifact(&r_xxl, "evidence/u8.md");
    let u11_lp = canonical_test_artifact(&r_xxl, "evidence/u11.md");
    for i in 1..=8 {
        write_lf(
            &r_xxl.join(format!("docs/s{i:02}/part.md")),
            &"Doc line\n".repeat(700),
        );
    }
    let (u8_c, u8_out, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r_xxl.to_str().unwrap(),
        "--action",
        "init",
        "--ledger-path",
        &u8_lp,
        "--base-sha",
        &xxl_base,
    ]);
    assert_eq!(u8_c, 0);
    assert!(u8_out.contains("units=8 max_passes=24 "), "{u8_out}");
    for i in 9..=11 {
        write_lf(
            &r_xxl.join(format!("docs/s{i:02}/part.md")),
            &"Doc line\n".repeat(700),
        );
    }
    let (u11_c, u11_out, _) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r_xxl.to_str().unwrap(),
        "--action",
        "init",
        "--ledger-path",
        &u11_lp,
        "--base-sha",
        &xxl_base,
    ]);
    assert_eq!(u11_c, 0);
    assert!(u11_out.contains("units=11 max_passes=30 "), "{u11_out}");

    // Silence unused helper warning on Unix/Windows if create_file_link isn't invoked on Windows
    let _ = create_file_link as fn(&Path, &Path);
}

#[test]
fn symbol_check_literal_pathspec_handles_bracketed_route_paths() {
    let tmp = TempDirGuard::new("sym-literal");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // Multi-symbol diff with `[id]` route directory so scoped `git grep` uses `:(literal)`
    write_lf(
        &repo.join("src/[id]/page.tsx"),
        "export function removedAlpha() { return 1; }\nexport function removedBeta() { return 2; }\nexport const useBoth = () => removedAlpha() + removedBeta();\n",
    );
    git_in(&repo, &["add", "src/[id]/page.tsx"]);
    git_in(&repo, &["commit", "-m", "add bracket route"]);
    let base_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    write_lf(
        &repo.join("src/[id]/page.tsx"),
        "export const useBoth = () => removedAlpha() + removedBeta();\nfunction orphanInternalOne() { return 3; }\nfunction orphanInternalTwo() { return 4; }\n",
    );

    let (c, out, err) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r,
        "--base-sha",
        &base_sha,
    ]);
    assert_eq!(c, 2, "expected SYMBOL_FINDINGS exit 2: {out}\n{err}");
    assert!(out.contains("dangling_refs="), "{out}");
    assert!(out.contains("removedAlpha(1f)"), "{out}");
    assert!(out.contains("removedBeta(1f)"), "{out}");
    assert!(out.contains("orphan_internal="), "{out}");
    assert!(out.contains("src/[id]/page.tsx:orphanInternalOne"), "{out}");
    assert!(out.contains("src/[id]/page.tsx:orphanInternalTwo"), "{out}");
}

#[test]
fn continuous_wave_abcde_release_with_active_and_verified_dirty_scope() {
    let tmp = TempDirGuard::new("cont-wave-abcde");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let r = repo.to_str().unwrap();

    for name in ["a", "b", "c", "d", "e"] {
        write_lf(
            &repo.join(format!("src/{name}.rs")),
            &format!("pub fn {name}() {{}}\n"),
        );
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed abcde"]);

    // A + E started; A finished & verified src/a.rs while E is still active editing src/e.rs
    write_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 42 }\n");
    write_lf(&repo.join("src/e.rs"), "pub fn e() -> i32 { 99 }\n");

    let (c, out, err) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "4",
        "--wave-specs",
        "B=src/b.rs;C=src/c.rs;D=src/d.rs",
        "--wave-reads",
        "B=src/a.rs;C=src/a.rs;D=src/a.rs",
        "--active-specs",
        "E=src/e.rs",
        "--verified-dirty-paths",
        "src/a.rs",
        "--check-dirty-scope",
    ]);
    assert_eq!(c, 0, "expected B,C,D parallel release: {out}\n{err}");
    assert!(out.contains("dirty_scope=clean\n"), "{out}");
    assert!(out.contains("unexpected_dirty=none\n"), "{out}");
    assert!(out.contains("active_tasks=E\n"), "{out}");
    assert!(out.contains("active_count=1\n"), "{out}");
    assert!(out.contains("available_slots=3\n"), "{out}");
    assert!(out.contains("active_dirty=src/e.rs\n"), "{out}");
    assert!(out.contains("verified_dirty=src/a.rs\n"), "{out}");
    assert!(out.contains("admitted_tasks=B,C,D\n"), "{out}");
    assert!(out.contains("deferred_tasks=none\n"), "{out}");
    assert!(
        out.contains("wave|1|PARALLEL|agents=3|tasks=B,C,D|reason=independent_ready_tasks\n"),
        "{out}"
    );

    // Candidate X trying to WRITE verified-uncommitted src/a.rs is deferred while B,C proceed
    let (cx, out_x, err_x) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "4",
        "--wave-specs",
        "X=src/a.rs;B=src/b.rs;C=src/c.rs",
        "--active-specs",
        "E=src/e.rs",
        "--verified-dirty-paths",
        "src/a.rs",
        "--check-dirty-scope",
    ]);
    assert_eq!(
        cx, 0,
        "expected X deferred and B,C admitted: {out_x}\n{err_x}"
    );
    assert!(
        out_x.contains("conflicts=verified_uncommitted:src/a.rs(X)\n"),
        "{out_x}"
    );
    assert!(out_x.contains("admitted_tasks=B,C\n"), "{out_x}");
    assert!(out_x.contains("deferred_tasks=X\n"), "{out_x}");

    // Undeclared dirty file src/rogue.rs fails closed with WAVE_BASE_MISMATCH
    write_lf(&repo.join("src/rogue.rs"), "pub fn rogue() {}\n");
    let (cr, out_r, err_r) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "4",
        "--wave-specs",
        "B=src/b.rs;C=src/c.rs;D=src/d.rs",
        "--active-specs",
        "E=src/e.rs",
        "--verified-dirty-paths",
        "src/a.rs",
        "--check-dirty-scope",
    ]);
    assert_eq!(
        cr, 2,
        "expected fail-closed unexpected_dirty: {out_r}\n{err_r}"
    );
    assert!(out_r.contains("dirty_scope=unexpected\n"), "{out_r}");
    assert!(out_r.contains("unexpected_dirty=src/rogue.rs\n"), "{out_r}");
    assert!(out_r.contains("admitted_tasks=none\n"), "{out_r}");
    assert!(
        out_r.contains("WAVE_BASE_MISMATCH: unexpected_dirty(src/rogue.rs)"),
        "{out_r}"
    );
}

#[test]
fn continuous_wave_cross_wave_write_conflict_defers_only_conflicting_task() {
    let tmp = TempDirGuard::new("cont-wave-ww");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let r = repo.to_str().unwrap();

    write_lf(&repo.join("src/shared.rs"), "pub fn shared() {}\n");
    write_lf(&repo.join("src/c.rs"), "pub fn c() {}\n");
    write_lf(&repo.join("src/d.rs"), "pub fn d() {}\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed ww"]);

    // Active E writes src/shared.rs; B conflicts while C,D are admitted in parallel
    let (c, out, err) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "4",
        "--wave-specs",
        "B=src/shared.rs;C=src/c.rs;D=src/d.rs",
        "--active-specs",
        "E=src/shared.rs",
    ]);
    assert_eq!(c, 0, "expected partial admission C,D: {out}\n{err}");
    assert!(
        out.contains("conflicts=active:src/shared.rs(E,B)\n"),
        "{out}"
    );
    assert!(out.contains("admitted_tasks=C,D\n"), "{out}");
    assert!(out.contains("deferred_tasks=B\n"), "{out}");
    assert!(
        out.contains("wave|1|PARALLEL|agents=2|tasks=C,D|reason=independent_ready_tasks"),
        "{out}"
    );

    // When ALL candidates conflict with active E -> exit 2 active_worker_conflict
    let (ca, out_a, err_a) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "4",
        "--wave-specs",
        "B=src/shared.rs",
        "--active-specs",
        "E=src/shared.rs",
    ]);
    assert_eq!(ca, 2, "expected all-conflicting exit 2: {out_a}\n{err_a}");
    assert!(
        out_a.contains("conflicts=active:src/shared.rs(E,B)\n"),
        "{out_a}"
    );
    assert!(out_a.contains("admitted_tasks=none\n"), "{out_a}");
    assert!(out_a.contains("deferred_tasks=B\n"), "{out_a}");
    assert!(
        out_a.contains("WAVE_SEQUENTIAL: waves=0 max_parallel=0 reason=active_worker_conflict"),
        "{out_a}"
    );
}

#[test]
fn continuous_wave_cross_wave_read_write_conflicts_both_directions() {
    let tmp = TempDirGuard::new("cont-wave-rw");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let r = repo.to_str().unwrap();

    for name in ["contract", "e", "b", "c", "d"] {
        write_lf(
            &repo.join(format!("src/{name}.rs")),
            &format!("pub fn {name}() {{}}\n"),
        );
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed rw"]);

    // Case 3a: Active E reads src/contract.rs; candidate B writes it while C,D are disjoint
    let (c_a, out_a, err_a) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "4",
        "--wave-specs",
        "B=src/contract.rs;C=src/c.rs;D=src/d.rs",
        "--active-specs",
        "E=src/e.rs",
        "--active-reads",
        "E=src/contract.rs",
    ]);
    assert_eq!(c_a, 0, "expected B->E active_rw deferral: {out_a}\n{err_a}");
    assert!(
        out_a.contains("conflicts=active_rw:src/contract.rs(B->E)\n"),
        "{out_a}"
    );
    assert!(out_a.contains("admitted_tasks=C,D\n"), "{out_a}");
    assert!(out_a.contains("deferred_tasks=B\n"), "{out_a}");
    assert!(
        out_a.contains("wave|1|PARALLEL|agents=2|tasks=C,D|reason=independent_ready_tasks\n"),
        "{out_a}"
    );

    // Case 3b: Active E writes src/contract.rs; candidate B reads it while C,D are disjoint
    let (c_b, out_b, err_b) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "4",
        "--wave-specs",
        "B=src/b.rs;C=src/c.rs;D=src/d.rs",
        "--wave-reads",
        "B=src/contract.rs",
        "--active-specs",
        "E=src/contract.rs",
    ]);
    assert_eq!(c_b, 0, "expected E->B active_rw deferral: {out_b}\n{err_b}");
    assert!(
        out_b.contains("conflicts=active_rw:src/contract.rs(E->B)\n"),
        "{out_b}"
    );
    assert!(out_b.contains("admitted_tasks=C,D\n"), "{out_b}");
    assert!(out_b.contains("deferred_tasks=B\n"), "{out_b}");
    assert!(
        out_b.contains("wave|1|PARALLEL|agents=2|tasks=C,D|reason=independent_ready_tasks\n"),
        "{out_b}"
    );
}

#[test]
fn partition_counts_disambiguate_task_named_none() {
    let tmp = TempDirGuard::new("wave-none-task");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let root = repo.to_str().unwrap();

    for (specs, admitted, deferred) in [
        ("none=src/a.rs;B=src/b.rs", "none", "B"),
        ("A=src/a.rs;none=src/b.rs", "A", "none"),
    ] {
        for active in [false, true] {
            let mut args = vec![
                "guard",
                "check-wave",
                "--repo-root",
                root,
                "--partition",
                "--wave-specs",
                specs,
                "--max-concurrency",
                if active { "2" } else { "1" },
            ];
            if active {
                args.extend(["--active-specs", "C=src/c.rs"]);
            }
            let (code, out, err) = run_b3(&args);
            assert_eq!(code, 0, "{out}\n{err}");
            assert!(
                out.contains(&format!("admitted_tasks={admitted}\n")),
                "{out}"
            );
            assert!(
                out.contains(&format!("deferred_tasks={deferred}\n")),
                "{out}"
            );
            assert!(out.contains("admitted_count=1\n"), "{out}");
            assert!(out.contains("deferred_count=1\n"), "{out}");
        }
    }
}

#[test]
fn wave_serializes_writers_that_share_a_mutable_fixture() {
    let tmp = TempDirGuard::new("wave-shared-fixture");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let root = repo.to_str().unwrap();
    let first = [
        "guard",
        "check-wave",
        "--repo-root",
        root,
        "--partition",
        "--max-concurrency",
        "2",
        "--wave-specs",
        "A=src/a.rs,tests/fixtures/state.db;B=src/b.rs,tests/fixtures/state.db;C=src/c.rs",
    ];
    let (code, out, err) = run_b3(&first);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("admitted_tasks=A,C\n"), "{out}");
    assert!(out.contains("deferred_tasks=B\n"), "{out}");

    // A releases the fixture while unrelated C still owns a slot.
    let (code, out, err) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        root,
        "--partition",
        "--max-concurrency",
        "2",
        "--wave-specs",
        "B=src/b.rs,tests/fixtures/state.db",
        "--active-specs",
        "C=src/c.rs",
    ]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.contains("admitted_tasks=B\n"), "{out}");
    assert!(out.contains("active_tasks=C\n"), "{out}");
}

#[test]
fn wave_falls_back_to_rechecking_one_conflicting_writer_when_serial() {
    let tmp = TempDirGuard::new("wave-serial-fixture");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let root = repo.to_str().unwrap();
    let fixture_pair = "B=src/b.rs,tests/fixtures/state.db;A=src/a.rs,tests/fixtures/state.db";
    let fixture_with_peer = format!("{fixture_pair};C=src/c.rs");

    for (mode, mode_args) in [
        ("auto", &["--max-concurrency", "1"][..]),
        ("sequential", &[][..]),
    ] {
        for (specs, deferred) in [(fixture_pair, "A"), (fixture_with_peer.as_str(), "A,C")] {
            let check = |specs, extra: &[&str]| {
                let mut args = vec![
                    "guard",
                    "check-wave",
                    "--repo-root",
                    root,
                    "--partition",
                    "--wave-specs",
                    specs,
                ];
                args.extend_from_slice(mode_args);
                args.extend_from_slice(extra);
                run_b3_env(
                    &args,
                    None,
                    &[("B3_MAX_CONCURRENCY", "4"), ("B3_EXECUTION_MODE", mode)],
                    &[],
                )
            };

            let (code, out, err) = check(specs, &[]);
            assert_eq!(code, 2, "{mode}: {out}\n{err}");
            assert!(out.contains("reason=shared_write_conflict"), "{out}");
            assert!(out.contains("available_slots=1\n"), "{out}");
            assert!(out.contains("admitted_count=0\n"), "{out}");
            assert!(out.contains("sequential_fallback_task=B\n"), "{out}");

            let (code, out, err) = check("B=src/b.rs,tests/fixtures/state.db", &[]);
            assert_eq!(code, 0, "{mode}: {out}\n{err}");
            assert!(out.contains("admitted_tasks=B\n"), "{out}");
            assert!(!out.contains("sequential_fallback_task="), "{out}");

            // With no active worker, an unrelated verified path enables continuous reporting.
            let (code, out, err) = check(specs, &["--verified-dirty-paths", "src/settled.rs"]);
            assert_eq!(code, 0, "{mode}: {out}\n{err}");
            assert!(out.contains("admitted_tasks=B\n"), "{out}");
            assert!(
                out.contains(&format!("deferred_tasks={deferred}\n")),
                "{out}"
            );
        }
    }

    write_lf(&repo.join("src/unexpected.rs"), "pub fn unexpected() {}\n");
    let (code, out, err) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        root,
        "--partition",
        "--check-dirty-scope",
        "--wave-specs",
        fixture_pair,
    ]);
    assert_eq!(code, 2, "{out}\n{err}");
    assert!(
        out.contains("WAVE_BASE_MISMATCH: unexpected_dirty"),
        "{out}"
    );
    assert!(!out.contains("sequential_fallback_task="), "{out}");
}

#[test]
fn continuous_wave_concurrency_slot_saturation_bounds_admission() {
    let tmp = TempDirGuard::new("cont-wave-slots");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let r = repo.to_str().unwrap();

    for name in ["a", "b", "c", "d", "e"] {
        write_lf(
            &repo.join(format!("src/{name}.rs")),
            &format!("pub fn {name}() {{}}\n"),
        );
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed slots"]);

    // Case 4a: --max-concurrency 2 while E is active -> available_slots=1 admits B and defers C,D
    let (c_1, out_1, err_1) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "2",
        "--wave-specs",
        "B=src/b.rs;C=src/c.rs;D=src/d.rs",
        "--active-specs",
        "E=src/e.rs",
    ]);
    assert_eq!(
        c_1, 0,
        "expected 1-slot bounded admission: {out_1}\n{err_1}"
    );
    assert!(out_1.contains("available_slots=1\n"), "{out_1}");
    assert!(out_1.contains("admitted_tasks=B\n"), "{out_1}");
    assert!(out_1.contains("deferred_tasks=C,D\n"), "{out_1}");
    assert!(
        out_1.contains("wave|1|SEQUENTIAL|agents=1|tasks=B|reason=bounded_concurrency\n"),
        "{out_1}"
    );
    assert!(
        out_1.contains("WAVE_PARTITIONED: waves=2 max_parallel=2"),
        "{out_1}"
    );

    // 2 ready tasks with available_slots=1 + active blocker on C -> concurrency_cap sequential terminal line
    let (c_cap, out_cap, err_cap) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "2",
        "--wave-specs",
        "B=src/b.rs;C=src/c.rs",
        "--wave-reads",
        "C=src/b.rs",
        "--active-specs",
        "E=src/e.rs",
    ]);
    assert_eq!(
        c_cap, 0,
        "expected concurrency_cap terminal: {out_cap}\n{err_cap}"
    );
    assert!(out_cap.contains("available_slots=1\n"), "{out_cap}");
    assert!(out_cap.contains("admitted_tasks=B\n"), "{out_cap}");
    assert!(out_cap.contains("deferred_tasks=C\n"), "{out_cap}");
    assert!(
        out_cap.contains("WAVE_SEQUENTIAL: waves=2 max_parallel=1 reason=concurrency_cap"),
        "{out_cap}"
    );

    // Case 4b: --max-concurrency 2 while A and E are both active -> available_slots=0 saturated
    let (c_0, out_0, err_0) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "2",
        "--wave-specs",
        "B=src/b.rs;C=src/c.rs;D=src/d.rs",
        "--active-specs",
        "A=src/a.rs;E=src/e.rs",
    ]);
    assert_eq!(c_0, 2, "expected saturated exit 2: {out_0}\n{err_0}");
    assert!(out_0.contains("active_tasks=A,E\n"), "{out_0}");
    assert!(out_0.contains("active_count=2\n"), "{out_0}");
    assert!(out_0.contains("available_slots=0\n"), "{out_0}");
    assert!(out_0.contains("admitted_tasks=none\n"), "{out_0}");
    assert!(out_0.contains("deferred_tasks=B,C,D\n"), "{out_0}");
    assert!(
        out_0.contains("WAVE_SEQUENTIAL: waves=0 max_parallel=0 reason=concurrency_saturated"),
        "{out_0}"
    );
}

#[test]
fn continuous_wave_duplicate_active_rejection_partial_failure_and_single_slot_fallback() {
    let tmp = TempDirGuard::new("cont-wave-dup-part-seq");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let r = repo.to_str().unwrap();

    for name in ["b", "c", "d", "e"] {
        write_lf(
            &repo.join(format!("src/{name}.rs")),
            &format!("pub fn {name}() {{}}\n"),
        );
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed dup-part-seq"]);
    let head = git_in(&repo, &["rev-parse", "HEAD"]);

    // Duplicate active task ID in --wave-specs and --active-specs -> exit 1 WAVE_FAIL
    let (c_dup, _, err_dup) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--wave-specs",
        "E=src/e.rs;B=src/b.rs",
        "--active-specs",
        "E=src/e.rs",
    ]);
    assert_eq!(c_dup, 1, "expected duplicate active task error: {err_dup}");
    assert!(
        err_dup.contains("WAVE_FAIL: duplicate active task 'E'"),
        "{err_dup}"
    );

    // --active-reads without --active-specs -> exit 1 WAVE_FAIL
    let (c_ar, _, err_ar) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--wave-specs",
        "B=src/b.rs",
        "--active-reads",
        "E=src/e.rs",
    ]);
    assert_eq!(c_ar, 1, "expected --active-reads error: {err_ar}");
    assert!(
        err_ar.contains("WAVE_FAIL: --active-reads requires --active-specs"),
        "{err_ar}"
    );

    // Partial failure attribution: D edits src/d.rs while C failed/omitted -> PARTIAL_ATTRIBUTION
    write_lf(&repo.join("src/d.rs"), "pub fn d() -> i32 { 7 }\n");
    let (c_mc, out_mc, err_mc) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &head,
        "--allowed-paths",
        "src/c.rs,src/d.rs",
        "--wave-specs",
        "C=src/c.rs;D=src/d.rs",
        "--worker-changes",
        "D=src/d.rs",
    ]);
    assert_eq!(
        c_mc, 2,
        "expected PARTIAL_ATTRIBUTION exit 2: {out_mc}\n{err_mc}"
    );
    assert!(
        out_mc.contains("ownership_verification=PARTIAL_ATTRIBUTION\n"),
        "{out_mc}"
    );
    assert!(
        out_mc.contains("ownership_violations=C(missing_worker)\n"),
        "{out_mc}"
    );
    assert!(out_mc.contains("MECHANICAL_FINDINGS"), "{out_mc}");
    assert_eq!(
        fs::read_to_string(repo.join("src/d.rs")).unwrap(),
        "pub fn d() -> i32 { 7 }\n"
    );

    // Single-slot sequential fallback (--max-concurrency 1 with no active tasks and B,C,D ready)
    let (c_seq, out_seq, err_seq) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "1",
        "--wave-specs",
        "B=src/b.rs;C=src/c.rs;D=src/d.rs",
    ]);
    assert_eq!(
        c_seq, 0,
        "expected single-slot sequential waves: {out_seq}\n{err_seq}"
    );
    assert!(
        out_seq.contains("wave|1|SEQUENTIAL|agents=1|tasks=B|reason=bounded_concurrency\n"),
        "{out_seq}"
    );
    assert!(
        out_seq.contains("wave|2|SEQUENTIAL|agents=1|tasks=C|reason=bounded_concurrency\n"),
        "{out_seq}"
    );
    assert!(
        out_seq.contains("wave|3|SEQUENTIAL|agents=1|tasks=D|reason=bounded_concurrency\n"),
        "{out_seq}"
    );
    assert!(
        out_seq.contains("WAVE_SEQUENTIAL: waves=3 max_parallel=1 reason=bounded_concurrency"),
        "{out_seq}"
    );

    // Regression guards for ARCH-001/002, SEC-01/02/03, F1/F2/F3:
    // 1. Reject '.' root in --active-specs and --active-reads (even without --partition)
    let (c_dot_as, _, err_dot_as) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--wave-specs",
        "B=src/b.rs",
        "--active-specs",
        "E=.",
    ]);
    assert_eq!(
        c_dot_as, 1,
        "expected '.' rejection in --active-specs: {err_dot_as}"
    );
    assert!(err_dot_as.contains("WAVE_FAIL:"), "{err_dot_as}");

    let (c_dot_ar, _, err_dot_ar) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--wave-specs",
        "B=src/b.rs",
        "--active-specs",
        "E=src/e.rs",
        "--active-reads",
        "E=.",
    ]);
    assert_eq!(
        c_dot_ar, 1,
        "expected '.' rejection in --active-reads: {err_dot_ar}"
    );
    assert!(err_dot_ar.contains("WAVE_FAIL:"), "{err_dot_ar}");

    // 2. Allow .b3/* read-only paths in --active-reads (parity with --wave-reads for research-ship Phase E)
    fs::remove_file(repo.join("src/d.rs")).ok();
    git_in(&repo, &["checkout", "--", "src/d.rs"]);
    let (c_b3_ar, out_b3_ar, err_b3_ar) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--wave-specs",
        "V2=none",
        "--wave-reads",
        "V2=.b3/research-ship/runs/r1/evidence-index.md",
        "--active-specs",
        "V1=none",
        "--active-reads",
        "V1=.b3/research-ship/runs/r1/evidence-index.md",
    ]);
    assert_eq!(
        c_b3_ar, 0,
        "--active-reads must allow .b3/* read deps: {out_b3_ar}\n{err_b3_ar}"
    );
    assert!(out_b3_ar.contains("admitted_tasks=V2\n"), "{out_b3_ar}");

    // 3. --verified-dirty-paths auto-runs dirty-scope check even without --check-dirty-scope,
    //    and nested protected paths (e.g. src/.gitmodules) inside directory scopes stay UNEXPECTED_DIRTY
    write_lf(&repo.join("src/b.rs"), "pub fn b() -> i32 { 1 }\n");
    write_lf(&repo.join("src/rogue.rs"), "pub fn rogue() {}\n");
    let (c_auto_dirty, out_auto_dirty, err_auto_dirty) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--wave-specs",
        "C=src/c.rs",
        "--verified-dirty-paths",
        "src/b.rs",
    ]);
    assert_eq!(
        c_auto_dirty, 2,
        "omitting --check-dirty-scope with --verified-dirty-paths must still catch rogue dirty: {out_auto_dirty}\n{err_auto_dirty}"
    );
    assert!(
        format!("{out_auto_dirty}\n{err_auto_dirty}").contains("unexpected_dirty(src/rogue.rs)"),
        "{out_auto_dirty}\n{err_auto_dirty}"
    );
    fs::remove_file(repo.join("src/rogue.rs")).unwrap();

    write_lf(&repo.join("src/.gitmodules"), "[submodule \"x\"]\n");
    let (c_nested_prot, out_nested_prot, err_nested_prot) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--wave-specs",
        "D=docs/guide.md",
        "--active-specs",
        "E=src",
        "--check-dirty-scope",
    ]);
    assert_eq!(
        c_nested_prot, 2,
        "nested protected dirty file inside directory scope must fail closed: {out_nested_prot}\n{err_nested_prot}"
    );
    assert!(
        format!("{out_nested_prot}\n{err_nested_prot}")
            .contains("unexpected_dirty(src/.gitmodules)"),
        "{out_nested_prot}\n{err_nested_prot}"
    );
    fs::remove_file(repo.join("src/.gitmodules")).unwrap();
    git_in(&repo, &["checkout", "--", "src/b.rs"]);

    // 4. F3: when available_slots == 1 and sibling candidate is active_blocked (eligible_now.len() == 1),
    //    wave|1|SEQUENTIAL reports reason=active_worker_conflict rather than vacuous bounded_concurrency
    let (c_f3, out_f3, err_f3) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--partition",
        "--max-concurrency",
        "2",
        "--wave-specs",
        "B=src/b.rs;C=src/e.rs",
        "--active-specs",
        "E=src/e.rs",
    ]);
    assert_eq!(
        c_f3, 0,
        "expected B admitted and C active-deferred: {out_f3}\n{err_f3}"
    );
    assert!(
        out_f3.contains("wave|1|SEQUENTIAL|agents=1|tasks=B|reason=active_worker_conflict\n"),
        "{out_f3}"
    );
}

#[test]
fn guard_commands_honor_project_toml_config_consumers() {
    let tmp = TempDirGuard::new("guard-toml-cfg");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(&repo.join(".gitignore"), ".b3/config.toml\n.b3/ship/\n");
    git_in(&repo, &["add", ".gitignore"]);
    git_in(&repo, &["commit", "-qm", "gitignore b3 config"]);
    let r = repo.to_str().unwrap();

    // 1. `diff-scope` honors customized `review.sizing.*` thresholds from `<project>/.b3/config.toml`
    let mut lines_150 = String::new();
    for i in 1..=150 {
        lines_150.push_str(&format!("pub const C_{i}: i32 = {i};\n"));
    }
    write_lf(&repo.join("src/mod_a/sub_a/f1.rs"), &lines_150);
    let base_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    // Default sizing: 1 file, 150 LOC (> xs_max_loc=100, <= s_max_loc=300) -> S
    let (c_ds0, out_ds0, err_ds0) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base_sha,
    ]);
    assert_eq!(c_ds0, 0, "{out_ds0}\n{err_ds0}");
    assert!(out_ds0.contains("size_class=S\n"), "{out_ds0}");

    // Raise xs_max_loc = 200 -> same 150-LOC diff becomes XS
    write_lf(
        &repo.join(".b3/config.toml"),
        "[review.sizing]\nxs_max_loc = 200\nxs_max_files = 3\ns_max_loc = 400\ns_max_files = 8\nm_max_loc = 800\nm_max_files = 20\nl_max_loc = 1999\nl_max_files = 49\nxl_max_loc = 5000\nxl_max_files = 100\n",
    );
    let (c_ds1, out_ds1, err_ds1) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base_sha,
    ]);
    assert_eq!(c_ds1, 0, "{out_ds1}\n{err_ds1}");
    assert!(out_ds1.contains("size_class=XS\n"), "{out_ds1}");

    // 2. `review-ledger` honors `review.max_iterations`
    write_lf(
        &repo.join(".b3/config.toml"),
        "[review]\nmax_iterations = 8\n",
    );
    let cfg_ledger = canonical_test_artifact(&repo, "evidence/cfg-ledger.md");
    let (c_rl, out_rl, err_rl) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r,
        "--action",
        "init",
        "--ledger-path",
        &cfg_ledger,
        "--base-sha",
        &base_sha,
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(c_rl, 0, "{out_rl}\n{err_rl}");
    assert!(out_rl.contains("max_passes=8 "), "{out_rl}");
    let led_txt = fs::read_to_string(&cfg_ledger).unwrap();
    assert!(led_txt.contains("max_passes=8\n"), "{led_txt}");

    // 3. `review-inventory` honors `review.max_files_per_unit` and `review.max_loc_per_unit`
    // Add 6 files (each 25 lines -> 150 LOC total across 2 subdirs of `src/pkg`)
    let mut lines_25 = String::new();
    for i in 1..=25 {
        lines_25.push_str(&format!("pub fn f_{i}() -> i32 {{ {i} }}\n"));
    }
    fs::remove_file(repo.join("src/mod_a/sub_a/f1.rs")).unwrap();
    for sub in ["sub_a", "sub_b"] {
        for idx in 1..=3 {
            write_lf(&repo.join(format!("src/pkg/{sub}/m{idx}.rs")), &lines_25);
        }
    }
    // Reset to clean base, then commit or stage? review-inventory compares base_sha to working tree cleanly.
    fs::remove_file(repo.join(".b3/config.toml")).unwrap();
    let (c_inv_def, out_inv_def, err_inv_def) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r,
        "--base-sha",
        &base_sha,
    ]);
    assert_eq!(c_inv_def, 0, "{out_inv_def}\n{err_inv_def}");
    assert!(out_inv_def.contains("unit_count=1\n"), "{out_inv_def}");

    // With max_files_per_unit = 5, 6 files under src/pkg must split into 2 units
    write_lf(
        &repo.join(".b3/config.toml"),
        "[review]\nmax_files_per_unit = 5\n",
    );
    let (c_inv_f, out_inv_f, err_inv_f) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r,
        "--base-sha",
        &base_sha,
    ]);
    assert_eq!(c_inv_f, 0, "{out_inv_f}\n{err_inv_f}");
    assert!(out_inv_f.contains("unit_count=2\n"), "{out_inv_f}");

    // With max_loc_per_unit = 100 (and default max_files_per_unit=100), 150 LOC across 2 subdirs (75 LOC each) splits into 2 units
    write_lf(
        &repo.join(".b3/config.toml"),
        "[review]\nmax_loc_per_unit = 100\n",
    );
    let (c_inv_l, out_inv_l, err_inv_l) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r,
        "--base-sha",
        &base_sha,
    ]);
    assert_eq!(c_inv_l, 0, "{out_inv_l}\n{err_inv_l}");
    assert!(out_inv_l.contains("unit_count=2\n"), "{out_inv_l}");

    // 4. `check-wave --partition` honors `parallel.max_concurrency` and `parallel.execution_mode`
    let wave_repo = tmp.path.join("wave-repo");
    clone_seeded_git_repo(&wave_repo);
    for name in ["a", "b", "c"] {
        write_lf(
            &wave_repo.join(format!("src/{name}.rs")),
            &format!("pub fn {name}() {{}}\n"),
        );
    }
    git_in(&wave_repo, &["add", "."]);
    git_in(&wave_repo, &["commit", "-qm", "wave seed"]);
    let wr = wave_repo.to_str().unwrap();

    // 4a. parallel.max_concurrency = 2
    write_lf(
        &wave_repo.join(".b3/config.toml"),
        "[parallel]\nmax_concurrency = 2\nexecution_mode = \"auto\"\n",
    );
    let (c_w2, out_w2, err_w2) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        wr,
        "--partition",
        "--wave-specs",
        "A=src/a.rs;B=src/b.rs;C=src/c.rs",
    ]);
    assert_eq!(c_w2, 0, "{out_w2}\n{err_w2}");
    assert!(out_w2.contains("max_concurrency=2\n"), "{out_w2}");
    assert!(out_w2.contains("admitted_tasks=A,B\n"), "{out_w2}");
    assert!(out_w2.contains("deferred_tasks=C\n"), "{out_w2}");
    assert!(
        out_w2.contains("wave|1|PARALLEL|agents=2|tasks=A,B|reason=independent_ready_tasks\n"),
        "{out_w2}"
    );
    assert!(
        out_w2.contains("wave|2|SEQUENTIAL|agents=1|tasks=C|reason=bounded_concurrency\n"),
        "{out_w2}"
    );

    // Overrides can throttle the project cap but cannot schedule beyond it.
    for (requested, admitted, deferred) in [("1", "A", "B,C"), ("8", "A,B", "C")] {
        let (code, out, err) = run_b3(&[
            "guard",
            "check-wave",
            "--repo-root",
            wr,
            "--partition",
            "--max-concurrency",
            requested,
            "--wave-specs",
            "A=src/a.rs;B=src/b.rs;C=src/c.rs",
        ]);
        assert_eq!(code, 0, "{out}\n{err}");
        assert!(
            out.contains(&format!("admitted_tasks={admitted}\n")),
            "{out}"
        );
        assert!(
            out.contains(&format!("deferred_tasks={deferred}\n")),
            "{out}"
        );
    }

    // 4b. parallel.execution_mode = "sequential"
    write_lf(
        &wave_repo.join(".b3/config.toml"),
        "[parallel]\nmax_concurrency = 4\nexecution_mode = \"sequential\"\n",
    );
    let (c_ws, out_ws, err_ws) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        wr,
        "--partition",
        "--wave-specs",
        "A=src/a.rs;B=src/b.rs;C=src/c.rs",
    ]);
    assert_eq!(c_ws, 0, "{out_ws}\n{err_ws}");
    assert!(out_ws.contains("max_concurrency=1\n"), "{out_ws}");
    assert!(out_ws.contains("execution_mode=sequential\n"), "{out_ws}");
    assert!(
        out_ws.contains("WAVE_SEQUENTIAL: waves=3 max_parallel=1 reason=bounded_concurrency"),
        "{out_ws}"
    );

    // A numeric cap does not override the separately configured sequential mode.
    let (c_ws_cap, out_ws_cap, err_ws_cap) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        wr,
        "--partition",
        "--max-concurrency",
        "8",
        "--wave-specs",
        "C=src/c.rs;A=src/a.rs;B=src/b.rs",
    ]);
    assert_eq!(c_ws_cap, 0, "{out_ws_cap}\n{err_ws_cap}");
    assert!(
        out_ws_cap.contains("execution_mode=sequential\n"),
        "{out_ws_cap}"
    );
    assert!(out_ws_cap.contains("available_slots=1\n"), "{out_ws_cap}");
    assert!(out_ws_cap.contains("admitted_tasks=C\n"), "{out_ws_cap}");
    assert!(out_ws_cap.contains("deferred_tasks=A,B\n"), "{out_ws_cap}");

    // 4c. parallel.execution_mode = "isolated"
    write_lf(
        &wave_repo.join(".b3/config.toml"),
        "[parallel]\nmax_concurrency = 4\nexecution_mode = \"isolated\"\n",
    );
    let (c_wi, out_wi, err_wi) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        wr,
        "--partition",
        "--wave-specs",
        "A=src/a.rs;B=src/b.rs;C=src/c.rs",
    ]);
    assert_eq!(c_wi, 0, "{out_wi}\n{err_wi}");
    assert!(
        out_wi.contains("preferred_isolation=ISOLATED_WRITES\n"),
        "{out_wi}"
    );
    assert!(out_wi.contains("WAVE_OK: disjoint"), "{out_wi}");
}

#[test]
fn scoped_autofix_mechanical_boundaries_and_failing_lint_receipt() {
    let tmp = TempDirGuard::new("guard-autofix-mech");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(&repo.join("src/scoped.ts"), "export const scoped = 1;\n");
    write_lf(&repo.join("src/outside.ts"), "export const outside = 1;\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed scoped autofix"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();

    // 1. Clean edit inside allowed-paths passes mechanical-check
    write_lf(
        &repo.join("src/scoped.ts"),
        "export const scoped: number = 2;\n",
    );
    let (ok_c, ok_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
        "--allowed-paths",
        "src/scoped.ts",
    ]);
    assert_eq!(ok_c, 0, "{ok_out}");
    assert!(ok_out.contains("MECHANICAL_OK"), "{ok_out}");

    // 2. Out-of-scope edit violates allowed-paths -> scope_creep, exit 2
    write_lf(
        &repo.join("src/outside.ts"),
        "export const outside: number = 2;\n",
    );
    let (sc_c, sc_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
        "--allowed-paths",
        "src/scoped.ts",
    ]);
    assert_eq!(sc_c, 2, "{sc_out}");
    assert!(sc_out.contains("MECHANICAL_FINDINGS"), "{sc_out}");
    assert!(sc_out.contains("scope_creep=src/outside.ts"), "{sc_out}");
    git_in(&repo, &["checkout", "--", "src/outside.ts"]);

    // 3. Leftover test isolation marker (only/debug breakpoint) -> leftovers, exit 2
    let marker_only = concat!(".on", "ly(");
    let marker_dbg = concat!("de", "bugger");
    let leftover_body = format!(
        "export const scoped = 2;\nit{marker_only}'isolated', () => {{}});\n{marker_dbg};\n"
    );
    write_lf(&repo.join("src/scoped.ts"), &leftover_body);
    let (lo_c, lo_out, _) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
        "--allowed-paths",
        "src/scoped.ts",
    ]);
    assert_eq!(lo_c, 2, "{lo_out}");
    assert!(lo_out.contains("MECHANICAL_FINDINGS"), "{lo_out}");
    assert!(
        lo_out.contains("leftovers=") && !lo_out.contains("leftovers=none"),
        "{lo_out}"
    );
    assert!(lo_out.contains(marker_only), "{lo_out}");
    assert!(lo_out.contains(marker_dbg), "{lo_out}");

    // Restore clean scoped edit and confirm failing lint command records failure & fails verify-check
    write_lf(
        &repo.join("src/scoped.ts"),
        "export const scoped: number = 2;\n",
    );
    let fail_lint_cmd = verify_cmd_fail(2, "lint error: unused import");
    let receipt_rel_s = canonical_test_artifact(&repo, "evidence/lint-fail.verify");
    let receipt_rel = receipt_rel_s.as_str();
    let (vr_c, vr_out, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--task-id",
        "T1",
        "--verify-cmd",
        &fail_lint_cmd,
        "--receipt-path",
        receipt_rel,
        "--relevant-paths",
        "src/scoped.ts",
    ]);
    assert_eq!(vr_c, 1, "failing lint verify-run must exit 1: {vr_out}");
    assert!(vr_out.contains("VERIFY_FAIL: exit=2"), "{vr_out}");

    let (vc_c, vc_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        receipt_rel,
        "--expected-cmd",
        &fail_lint_cmd,
    ]);
    assert_ne!(
        vc_c, 0,
        "verify-check must reject failed lint receipt: {vc_out}"
    );
    assert!(
        vc_out.contains("VERIFY_FAILED_RECEIPT: exit=2 status=FAIL"),
        "{vc_out}"
    );
}

#[test]
fn no_lint_symbol_check_deterministic_fallback_dangling_and_advisory() {
    let tmp = TempDirGuard::new("guard-sym-fallback");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(
        &repo.join("src/provider.ts"),
        "export function helperApi() { return 1; }\nexport function keepApi() { return 2; }\n",
    );
    write_lf(
        &repo.join("src/consumer.ts"),
        "import { helperApi } from './provider';\nexport const result = helperApi();\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed symbol fallback"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();

    // 1. Introducing an unused internal symbol reports SYMBOL_ADVISORY cleanly (exit 0)
    write_lf(
        &repo.join("src/provider.ts"),
        "export function helperApi() { return 1; }\nexport function keepApi() { return 2; }\nfunction internalUnused() { return 9; }\n",
    );
    let (adv_c, adv_out, _) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
    ]);
    assert_eq!(adv_c, 0, "unused internal symbol must exit 0: {adv_out}");
    assert!(adv_out.contains("SYMBOL_ADVISORY"), "{adv_out}");
    assert!(adv_out.contains("dangling_refs=none"), "{adv_out}");
    assert!(
        adv_out.contains("orphan_internal=src/provider.ts:internalUnused"),
        "{adv_out}"
    );

    // 2. Deleting a symbol still referenced elsewhere exits 2 with dangling_refs
    write_lf(
        &repo.join("src/provider.ts"),
        "export function keepApi() { return 2; }\n",
    );
    let (dan_c, dan_out, _) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base,
    ]);
    assert_eq!(dan_c, 2, "dangling ref must exit 2: {dan_out}");
    assert!(dan_out.contains("SYMBOL_FINDINGS"), "{dan_out}");
    assert!(dan_out.contains("exported_removed=helperApi"), "{dan_out}");
    assert!(dan_out.contains("dangling_refs=helperApi(1f)"), "{dan_out}");
}

#[test]
fn t015_symbol_arrow_forms_preserve_advisory_consumer_scope() {
    let tmp = TempDirGuard::new("t015-symbol");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let supported = [
        ("parentLabel", "export const parentLabel = (x) => x;"),
        ("localParent", "const localParent = (x) => x;"),
        ("plainLabel", "export const plainLabel = x => x;"),
        ("localPlain", "let localPlain = x => x;"),
        ("underParam", "const underParam = _ => _;"),
        ("dollarParam", "const dollarParam = $ => $;"),
        ("asyncParen", "export const asyncParen = async (x) => x;"),
        ("asyncPlain", "export const asyncPlain = async x => x;"),
        ("asyncNoSpace", "export const asyncNoSpace = async(x) => x;"),
        ("asyncName", "export const asyncName = async => async;"),
        ("asyncDollar", "export const asyncDollar = async $p => $p;"),
        (
            "functionExpr",
            "export const functionExpr = function (x) { return x; };",
        ),
        (
            "asyncFunction",
            "export const asyncFunction = async function (x) { return x; };",
        ),
        (
            "functionSpace",
            "export const functionSpace = function\u{a0}(x) { return x; };",
        ),
        ("genericFunction", "export const genericFunction = function<T>(x: T): T { return x; };"),
        ("asyncGenericFunction", "export const asyncGenericFunction = async function<T>(x: T): Promise<T> { return x; };"),
        ("typedParam", "export const typedParam = (x: number) => x;"),
    ];
    let negatives = [
        ("genericArrow", "const genericArrow = <T>(x: T) => x;"),
        ("nonArrow", "const nonArrow = x + 1;"),
        ("nestedArrow", "const nestedArrow = wrap(x => x);"),
        ("asyncCall", "const asyncCall = asyncNamed(x);"),
        ("asyncDollarCall", "const asyncDollarCall = async$(x);"),
        ("functionDollar", "const functionDollar = function$;"),
        ("functionUnicode", "const functionUnicode = function\u{e9};"),
        ("inlineComment", "// const inlineComment = x => x;"),
        (
            "inlineString",
            "const text = \"const inlineString = x => x\";",
        ),
    ];
    let forms = supported
        .iter()
        .chain(negatives.iter())
        .map(|(_, line)| *line)
        .collect::<Vec<_>>()
        .join("\n");
    let refs = supported
        .iter()
        .chain(negatives.iter())
        .map(|(name, _)| format!("// lexical reference: {name}\n"))
        .collect::<String>();
    write_lf(&repo.join("forms.ts"), &(forms + "\n"));
    write_lf(&repo.join("refs.ts"), &refs);
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed forms"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    let root = repo.to_str().unwrap();
    let symbol = |base: &str| {
        run_b3(&[
            "guard",
            "symbol-check",
            "--repo-root",
            root,
            "--base-sha",
            base,
        ])
    };
    write_lf(&repo.join("forms.ts"), "// declarations removed\n");
    let (rc, out, err) = symbol(&base);
    assert_eq!(rc, 2, "{out}\n{err}");
    let removed = extract_kv(&out, "removed_symbols").unwrap();
    let exported = extract_kv(&out, "exported_removed").unwrap();
    let dangling = extract_kv(&out, "dangling_refs").unwrap();
    let mut expected: Vec<_> = supported.iter().map(|(name, _)| *name).collect();
    expected.sort_unstable();
    assert_eq!(removed, expected.join(","), "{out}");
    let mut expected_exports: Vec<_> = supported
        .iter()
        .filter(|(_, line)| line.starts_with("export "))
        .map(|(name, _)| *name)
        .collect();
    expected_exports.sort_unstable();
    assert_eq!(exported, expected_exports.join(","), "{out}");
    assert_eq!(
        dangling,
        expected
            .iter()
            .map(|name| format!("{name}(1f)"))
            .collect::<Vec<_>>()
            .join(","),
        "{out}"
    );
    git_in(&repo, &["restore", "forms.ts"]);

    // Newly added local arrows remain non-blocking advisories.
    write_lf(&repo.join("new.ts"),
        "const unusedPlain = x => x;\nlet unusedAsync = async $p => $p;\nexport const exportedPlain = _ => _;\nconst usedPlain = x => x;\nusedPlain(0);\n");
    let (rc, out, err) = symbol(&base);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert_eq!(
        extract_kv(&out, "orphan_internal"),
        Some("new.ts:unusedAsync,new.ts:unusedPlain"),
        "{out}"
    );
    assert!(out.contains("SYMBOL_ADVISORY"), "{out}");

    // Same spelling in another module is not module identity. This intentionally
    // demonstrates current advisory output, not a dependency closure guarantee.
    write_lf(
        &repo.join("format.mjs"),
        "export const label = n => String(n);\n",
    );
    write_lf(
        &repo.join("consumer.mjs"),
        "import { label } from './format.mjs';\nlabel(0);\n",
    );
    write_lf(
        &repo.join("index.mjs"),
        "export { label } from './format.mjs';\n",
    );
    write_lf(
        &repo.join("dynamic.mjs"),
        "export const dynamicCall = async path => (await import(path)).label(0);\n",
    );
    write_lf(
        &repo.join("unrelated.mjs"),
        "export const label = n => String(n);\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed consumer paths"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    write_lf(
        &repo.join("format.mjs"),
        "export const replacement = n => String(n);\n",
    );
    let (rc, out, err) = symbol(&base);
    assert_eq!(rc, 2, "{out}\n{err}");
    assert!(out.contains("exported_removed=label"), "{out}");
    // The same name is newly added by a change in another module. The lexical
    // guard suppresses the removal even though the original import is broken.
    write_lf(
        &repo.join("unrelated.mjs"),
        "export const label = (n) => String(n);\n",
    );
    let (rc, out, err) = symbol(&base);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(out.contains("SYMBOL_OK"), "{out}");
}

#[test]
fn t015_symbol_simple_ts_annotation_transition_preserves_real_removals() {
    let tmp = TempDirGuard::new("t015-ts-transition");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let root = repo.to_str().unwrap();
    let symbol = |base: &str| {
        run_b3(&[
            "guard",
            "symbol-check",
            "--repo-root",
            root,
            "--base-sha",
            base,
        ])
    };
    let transitions = [("forms.ts", "doubleText"), ("forms.tsx", "tripleText")];
    for (path, name) in transitions {
        write_lf(
            &repo.join(path),
            &format!("export const {name} = value => value + value;\n"),
        );
    }
    // Unchanged actual named consumers, not just unrelated lexical references.
    write_lf(
        &repo.join("consumer.ts"),
        "import { doubleText } from './forms.ts';\nimport { tripleText } from './forms.tsx';\ndoubleText('a');\ntripleText('a');\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "baseline bare arrows"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    for (path, name) in transitions {
        for annotated in [
            format!("export const {name}: (value: string) => string = value => value + value;\n"),
            format!("export const {name} = (value: string): string => value + value;\n"),
        ] {
            write_lf(&repo.join(path), &annotated);
            let (rc, out, err) = symbol(&base);
            assert_eq!(rc, 0, "{path}: {annotated}{out}\n{err}");
            assert_eq!(extract_kv(&out, "removed_symbols"), Some("none"), "{out}");
            assert_eq!(extract_kv(&out, "dangling_refs"), Some("none"), "{out}");
            git_in(&repo, &["restore", path]);
        }
    }

    // Commit each newly recognized declaration form with unchanged callers.
    write_lf(
        &repo.join("forms.ts"),
        "export const doubleText: (value: string) => string = value => value + value;\n",
    );
    write_lf(
        &repo.join("forms.tsx"),
        "export const tripleText = (value: string): string => value + value;\n",
    );
    // Conservative non-arrow and beyond-boundary controls stay unrecognized.
    let negatives = [
        ("typedValue", "const typedValue: string = 'text';"),
        (
            "namedCallable",
            "const namedCallable: (x: string) => string = callable;",
        ),
        (
            "typedFunction",
            "const typedFunction: (x: string) => string = function (x) { return x; };",
        ),
        (
            "genericReturn",
            "const genericReturn = (x: string): Promise<string> => Promise.resolve(x);",
        ),
        (
            "unionReturn",
            "const unionReturn = (x: string): string | number => x;",
        ),
        (
            "nestedReturn",
            "const nestedReturn = (x: string): (y: string) => string => y => x + y;",
        ),
        (
            "genericVariable",
            "const genericVariable: (x: string) => Promise<string> = x => Promise.resolve(x);",
        ),
        (
            "unionVariable",
            "const unionVariable: (x: string) => string | number = x => x;",
        ),
        (
            "nestedVariable",
            "const nestedVariable: (x: (y: string) => string) => string = x => x('a');",
        ),
        (
            "multiType",
            "const multiType:\n  (x: string) => string = x => x;",
        ),
    ];
    write_lf(
        &repo.join("negative.ts"),
        &(negatives
            .iter()
            .map(|(_, line)| *line)
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"),
    );
    write_lf(
        &repo.join("negative-refs.ts"),
        &negatives
            .iter()
            .map(|(name, _)| format!("// lexical reference: {name}\n"))
            .collect::<String>(),
    );
    write_lf(
        &repo.join("forms.js"),
        "export const ordinaryJs = value => value;\n",
    );
    write_lf(
        &repo.join("consumer.js"),
        "import { ordinaryJs } from './forms.js';\nordinaryJs('a');\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "typed forms and unchanged JS"]);
    let typed_base = git_in(&repo, &["rev-parse", "HEAD"]);

    // A genuine removal of the newly recognized typed arrows still blocks.
    for path in ["forms.ts", "forms.tsx", "negative.ts", "forms.js"] {
        write_lf(&repo.join(path), "// declarations removed\n");
    }
    let (rc, out, err) = symbol(&typed_base);
    assert_eq!(rc, 2, "{out}\n{err}");
    assert_eq!(
        extract_kv(&out, "removed_symbols"),
        Some("doubleText,ordinaryJs,tripleText"),
        "{out}"
    );
    assert_eq!(
        extract_kv(&out, "exported_removed"),
        Some("doubleText,ordinaryJs,tripleText"),
        "{out}"
    );
    assert_eq!(
        extract_kv(&out, "dangling_refs"),
        Some("doubleText(1f),ordinaryJs(1f),tripleText(1f)"),
        "{out}"
    );
}

#[test]
fn f01_checkpoint_path_respects_repo_case_sensitivity() {
    let tmp = TempDirGuard::new("f01-case");

    // 1. Case-sensitive repo (core.ignorecase = false):
    //    - `.B3/ship/tracked.txt` is included in verify-run/verify-check fingerprint (editing -> VERIFY_STALE)
    //    - `precommit --allowed-paths ".B3/ship/tracked.txt"` passes PRECOMMIT_OK
    let repo_cs = tmp.path.join("repo-cs");
    init_fresh_git_repo(&repo_cs);
    git_in(&repo_cs, &["config", "core.ignorecase", "false"]);
    write_lf(&repo_cs.join(".B3/ship/tracked.txt"), "v1\n");
    git_in(&repo_cs, &["add", ".B3/ship/tracked.txt"]);
    git_in(&repo_cs, &["commit", "-qm", "track uppercase .B3/ship"]);
    let r_cs = repo_cs.to_str().unwrap();

    let f01_cs_rec = canonical_test_artifact(&repo_cs, "evidence/f01-cs.verify");
    let (vr_c, vr_out, vr_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_cs,
        "--verify-cmd",
        "echo f01-cs",
        "--receipt-path",
        &f01_cs_rec,
        "--relevant-paths",
        ".B3/ship/tracked.txt",
    ]);
    assert_eq!(vr_c, 0, "{vr_out}\n{vr_err}");
    assert!(vr_out.contains("VERIFY_PASS:"), "{vr_out}");

    let (vc1_c, vc1_out, vc1_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_cs,
        "--receipt-path",
        &f01_cs_rec,
    ]);
    assert_eq!(vc1_c, 0, "{vc1_out}\n{vc1_err}");
    assert!(vc1_out.contains("VERIFY_VALID:"), "{vc1_out}");

    write_lf(&repo_cs.join(".B3/ship/tracked.txt"), "v2\n");
    let (vc2_c, vc2_out, vc2_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_cs,
        "--receipt-path",
        &f01_cs_rec,
    ]);
    assert_eq!(vc2_c, 2, "{vc2_out}\n{vc2_err}");
    assert!(vc2_out.contains("VERIFY_STALE"), "{vc2_out}");

    git_in(&repo_cs, &["add", ".B3/ship/tracked.txt"]);
    let (pc_cs_c, pc_cs_out, pc_cs_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_cs,
        "--allowed-paths",
        ".B3/ship/tracked.txt",
    ]);
    assert_eq!(pc_cs_c, 0, "{pc_cs_out}\n{pc_cs_err}");
    assert_eq!(pc_cs_out.trim(), "PRECOMMIT_OK");

    // Lowercase `.b3/ship/x.txt` is always blocked even with core.ignorecase = false
    let repo_cs_lower = tmp.path.join("repo-cs-lower");
    init_fresh_git_repo(&repo_cs_lower);
    git_in(&repo_cs_lower, &["config", "core.ignorecase", "false"]);
    write_lf(&repo_cs_lower.join(".b3/ship/x.txt"), "x\n");
    git_in(&repo_cs_lower, &["add", "-f", ".b3/ship/x.txt"]);
    let (pc_csl_c, _, pc_csl_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        repo_cs_lower.to_str().unwrap(),
        "--allowed-paths",
        ".b3/ship/x.txt",
    ]);
    assert_eq!(pc_csl_c, 1);
    assert!(
        pc_csl_err.contains("PRECOMMIT_FAIL: checkpoint staged"),
        "{pc_csl_err}"
    );

    // 2. Case-insensitive repo (core.ignorecase = true):
    //    - `.B3/ship/tracked.txt` is still included in verify-run/verify-check fingerprint (editing -> VERIFY_STALE)
    //    - `precommit` blocks staging `.B3/ship/tracked.txt` as `PRECOMMIT_FAIL: checkpoint staged`
    let repo_ci = tmp.path.join("repo-ci");
    init_fresh_git_repo(&repo_ci);
    git_in(&repo_ci, &["config", "core.ignorecase", "true"]);
    write_lf(&repo_ci.join(".B3/ship/tracked.txt"), "v1\n");
    git_in(&repo_ci, &["add", ".B3/ship/tracked.txt"]);
    git_in(&repo_ci, &["commit", "-qm", "track uppercase .B3/ship"]);
    let r_ci = repo_ci.to_str().unwrap();
    let f01_ci_rec = canonical_test_artifact(&repo_ci, "evidence/f01-ci.verify");

    let (vr_ci_c, vr_ci_out, vr_ci_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_ci,
        "--verify-cmd",
        "echo f01-ci",
        "--receipt-path",
        &f01_ci_rec,
        "--relevant-paths",
        ".B3/ship/tracked.txt",
    ]);
    assert_eq!(vr_ci_c, 0, "{vr_ci_out}\n{vr_ci_err}");
    assert!(vr_ci_out.contains("VERIFY_PASS:"), "{vr_ci_out}");

    let (vc1_ci_c, vc1_ci_out, vc1_ci_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_ci,
        "--receipt-path",
        &f01_ci_rec,
    ]);
    assert_eq!(vc1_ci_c, 0, "{vc1_ci_out}\n{vc1_ci_err}");
    assert!(vc1_ci_out.contains("VERIFY_VALID:"), "{vc1_ci_out}");

    write_lf(&repo_ci.join(".B3/ship/tracked.txt"), "v2\n");
    let (vc2_ci_c, vc2_ci_out, vc2_ci_err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_ci,
        "--receipt-path",
        &f01_ci_rec,
    ]);
    assert_eq!(vc2_ci_c, 2, "{vc2_ci_out}\n{vc2_ci_err}");
    assert!(vc2_ci_out.contains("VERIFY_STALE"), "{vc2_ci_out}");

    git_in(&repo_ci, &["add", ".B3/ship/tracked.txt"]);
    let (pc_ci_c, _, pc_ci_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_ci,
        "--allowed-paths",
        ".B3/ship/tracked.txt",
    ]);
    assert_eq!(pc_ci_c, 1);
    assert!(
        pc_ci_err.contains("PRECOMMIT_FAIL: checkpoint staged"),
        "{pc_ci_err}"
    );

    // Lowercase `.b3/ship/x.txt` is also blocked with core.ignorecase = true
    let repo_ci_lower = tmp.path.join("repo-ci-lower");
    init_fresh_git_repo(&repo_ci_lower);
    git_in(&repo_ci_lower, &["config", "core.ignorecase", "true"]);
    write_lf(&repo_ci_lower.join(".b3/ship/x.txt"), "x\n");
    git_in(&repo_ci_lower, &["add", "-f", ".b3/ship/x.txt"]);
    let (pc_cil_c, _, pc_cil_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        repo_ci_lower.to_str().unwrap(),
        "--allowed-paths",
        ".b3/ship/x.txt",
    ]);
    assert_eq!(pc_cil_c, 1);
    assert!(
        pc_cil_err.contains("PRECOMMIT_FAIL: checkpoint staged"),
        "{pc_cil_err}"
    );
}

fn verify_cmd_append_counter(counter_file: &Path, tag: &str) -> String {
    let p = counter_file.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        format!("Add-Content -Path '{p}' -Value '{tag}'; exit 0")
    } else {
        format!("printf '{tag}\\n' >> '{p}'")
    }
}

#[test]
fn adaptive_verify_reuse_scope_all_and_invalidation() {
    let tmp = TempDirGuard::new("adaptive-verify-reuse");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(&repo.join(".gitignore"), ".b3/\n");
    write_lf(&repo.join("src/a.ts"), "export const a = 1;\n");
    write_lf(&repo.join("src/b.ts"), "export const b = 2;\n");
    write_lf(&repo.join("package.json"), "{\"name\":\"app\",\"v\":1}\n");
    write_lf(&repo.join("eslint.config.mjs"), "export default [];\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed adaptive verify"]);
    let r_str = repo.to_str().unwrap();

    let counter = tmp.path.join("exec-count.log");
    let cmd = verify_cmd_append_counter(&counter, "run");

    let t1_v = canonical_test_artifact(&repo, "evidence/t1.verify");
    let full_v = canonical_test_artifact(&repo, "evidence/full.verify");
    let t2_v = canonical_test_artifact(&repo, "evidence/t2.verify");
    let full2_v = canonical_test_artifact(&repo, "evidence/full2.verify");
    let corrupt_v = canonical_test_artifact(&repo, "evidence/corrupt.verify");
    let failed_v = canonical_test_artifact(&repo, "evidence/failed.verify");
    let missing_v = canonical_test_artifact(&repo, "evidence/missing.verify");
    let t1_fresh_v = canonical_test_artifact(&repo, "evidence/t1-fresh.verify");
    let other_v = canonical_test_artifact(&repo, "evidence/other.verify");
    let t1_and_full_csv = format!("{t1_v},{full_v}");
    let reuse_candidates_csv = format!("{missing_v},{corrupt_v},{failed_v},{full2_v}");

    // 1. Fresh scoped execution on src/a.ts increments counter to 1
    let (c1, out1, err1) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &cmd,
        "--receipt-path",
        &t1_v,
        "--task-id",
        "T001",
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/a.ts",
    ]);
    assert_eq!(c1, 0, "{out1}\n{err1}");
    assert!(out1.contains("VERIFY_PASS:"), "{out1}");
    assert_eq!(fs::read_to_string(&counter).unwrap().lines().count(), 1);

    // 2. Identical command string with narrower scope=scoped MUST be rejected for --expected-scope full / --scope full --reuse-from
    let (sc_c, sc_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &t1_v,
        "--expected-cmd",
        &cmd,
        "--expected-scope",
        "full",
    ]);
    assert_eq!(sc_c, 1, "scoped receipt must not satisfy full: {sc_out}");
    assert!(
        sc_out.contains("VERIFY_MISMATCH: scope mismatch"),
        "{sc_out}"
    );

    // 3. Narrow receipt MUST be rejected when ALL is required (--relevant-paths ALL)
    let (all_c, all_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &t1_v,
        "--relevant-paths",
        "ALL",
    ]);
    assert_eq!(all_c, 1, "scoped receipt must not satisfy ALL: {all_out}");
    assert!(
        all_out.contains("VERIFY_SCOPE_MISMATCH: uncovered path (ALL)"),
        "{all_out}"
    );

    // 4. verify-run --scope full --reuse-from t1.verify refuses reuse and runs full check (counter -> 2)
    let (c2, out2, err2) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &cmd,
        "--receipt-path",
        &full_v,
        "--task-id",
        "TFULL",
        "--scope",
        "full",
        "--reuse-from",
        &t1_v,
    ]);
    assert_eq!(c2, 0, "{out2}\n{err2}");
    assert!(out2.contains("VERIFY_PASS:"), "{out2}");
    assert_eq!(fs::read_to_string(&counter).unwrap().lines().count(), 2);

    // 5. Compatible reuse: T002 (scoped on src/b.ts) reuses full.verify without executing cmd (counter stays 2)
    let (c3, out3, err3) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &cmd,
        "--receipt-path",
        &t2_v,
        "--task-id",
        "T002",
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/b.ts",
        "--reuse-from",
        &t1_and_full_csv,
    ]);
    assert_eq!(c3, 0, "{out3}\n{err3}");
    assert!(
        out3.contains(&format!("VERIFY_REUSED: receipt={t2_v} from={full_v}")),
        "{out3}"
    );
    assert_eq!(fs::read_to_string(&counter).unwrap().lines().count(), 2);

    // Materialized t2.verify is accepted by verify-check and precommit
    let (vc_t2, vc_t2_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &t2_v,
        "--expected-cmd",
        &cmd,
        "--relevant-paths",
        "src/b.ts",
        "--expected-scope",
        "scoped",
    ]);
    assert_eq!(vc_t2, 0, "{vc_t2_out}");

    // 6. Config/manifest change (eslint.config.mjs) invalidates full.verify -> reuse rejected -> re-executes (counter -> 3)
    write_lf(
        &repo.join("eslint.config.mjs"),
        "export default [{ rules: {} }];\n",
    );
    let (c4, out4, err4) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &cmd,
        "--receipt-path",
        &full2_v,
        "--task-id",
        "TFULL2",
        "--scope",
        "full",
        "--reuse-from",
        &full_v,
    ]);
    assert_eq!(c4, 0, "{out4}\n{err4}");
    assert!(out4.contains("VERIFY_PASS:"), "{out4}");
    assert_eq!(fs::read_to_string(&counter).unwrap().lines().count(), 3);

    // 7. Source edit invalidates receipt; corrupt/failed/missing candidates are skipped
    write_lf(&repo.join("src/a.ts"), "export const a = 99;\n");
    write_lf(std::path::Path::new(&corrupt_v), "bad=line\n");
    let fail_cmd = verify_cmd_fail(1, "boom");
    let _ = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &fail_cmd,
        "--receipt-path",
        &failed_v,
        "--task-id",
        "TFAIL",
    ]);
    let (c5, out5, err5) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &cmd,
        "--receipt-path",
        &t1_fresh_v,
        "--task-id",
        "T001",
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/a.ts",
        "--reuse-from",
        &reuse_candidates_csv,
    ]);
    assert_eq!(c5, 0, "{out5}\n{err5}");
    assert!(out5.contains("VERIFY_PASS:"), "{out5}");
    assert_eq!(fs::read_to_string(&counter).unwrap().lines().count(), 4);

    // 8. Different command string fails compatibility and re-executes (counter -> 5)
    let cmd_other = verify_cmd_append_counter(&counter, "other");
    let (c6, out6, err6) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &cmd_other,
        "--receipt-path",
        &other_v,
        "--task-id",
        "TOTHER",
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/a.ts",
        "--reuse-from",
        &t1_fresh_v,
    ]);
    assert_eq!(c6, 0, "{out6}\n{err6}");
    assert!(out6.contains("VERIFY_PASS:"), "{out6}");
    assert_eq!(fs::read_to_string(&counter).unwrap().lines().count(), 5);

    // 9. Reuse in place via `--reuse-from self` skips re-execution (counter stays 5)
    let (c7, out7, err7) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &cmd_other,
        "--receipt-path",
        &other_v,
        "--task-id",
        "TOTHER",
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/a.ts",
        "--reuse-from",
        "self",
    ]);
    assert_eq!(c7, 0, "{out7}\n{err7}");
    assert!(out7.contains("VERIFY_REUSED:"), "{out7}");
    assert_eq!(fs::read_to_string(&counter).unwrap().lines().count(), 5);
}

#[test]
fn adaptive_verify_multi_worker_batch_partial_failure_and_review_loop() {
    let tmp = TempDirGuard::new("adaptive-verify-wave");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(&repo.join(".gitignore"), ".b3/\n");
    write_lf(&repo.join("src/a.ts"), "export const a = 1;\n");
    write_lf(&repo.join("src/b.ts"), "export const b = 1;\n");
    write_lf(&repo.join("src/c.ts"), "export const c = 1;\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed wave"]);
    let base_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();

    // 1. Disjoint write partition check
    let (wc, wout, werr) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r_str,
        "--wave-specs",
        "T1=src/a.ts;T2=src/b.ts;T3=src/c.ts",
        "--expected-base-sha",
        &base_sha,
        "--partition",
    ]);
    assert_eq!(wc, 0, "{wout}\n{werr}");
    assert!(wout.contains("wave|1|PARALLEL|"), "{wout}");

    // 2. T1 and T2 succeed with disjoint writes while T3 fails; Parent batches shared check for T1+T2
    write_lf(&repo.join("src/a.ts"), "export const a = 2;\n");
    write_lf(&repo.join("src/b.ts"), "export const b = 2;\n");
    let counter = tmp.path.join("batch-count.log");
    let batch_cmd = verify_cmd_append_counter(&counter, "batch");

    let batch_rec = canonical_test_artifact(&repo, "evidence/batch-t1-t2.verify");
    let t1_rec = canonical_test_artifact(&repo, "evidence/t1.verify");
    let t2_rec = canonical_test_artifact(&repo, "evidence/t2.verify");
    let t3_rec = canonical_test_artifact(&repo, "evidence/t3.verify");
    let final_full_rec = canonical_test_artifact(&repo, "evidence/final-full.verify");
    let t1_local_rec = canonical_test_artifact(&repo, "evidence/t1-local.verify");

    let (bc, bout, berr) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &batch_cmd,
        "--receipt-path",
        &batch_rec,
        "--task-id",
        "BATCH-T1-T2",
        "--scope",
        "batch",
        "--relevant-paths",
        "src/a.ts,src/b.ts",
    ]);
    assert_eq!(bc, 0, "{bout}\n{berr}");
    assert_eq!(fs::read_to_string(&counter).unwrap().lines().count(), 1);

    // T1 and T2 materialize task receipts via --reuse-from without re-running
    for (tid, rec, path) in [
        ("T1", t1_rec.as_str(), "src/a.ts"),
        ("T2", t2_rec.as_str(), "src/b.ts"),
    ] {
        let (rc, rout, rerr) = run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            &batch_cmd,
            "--receipt-path",
            rec,
            "--task-id",
            tid,
            "--scope",
            "scoped",
            "--relevant-paths",
            path,
            "--reuse-from",
            &batch_rec,
        ]);
        assert_eq!(rc, 0, "{rout}\n{rerr}");
        assert!(rout.contains("VERIFY_REUSED:"), "{rout}");
    }
    assert_eq!(fs::read_to_string(&counter).unwrap().lines().count(), 1);

    // T3 fails (partial worker failure): T1 and T2 receipts stay valid and T1 can precommit cleanly
    write_lf(&repo.join("src/c.ts"), "export const c = 999;\n");
    let fail_cmd = verify_cmd_fail(2, "t3 failed");
    let (fc, _, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &fail_cmd,
        "--receipt-path",
        &t3_rec,
        "--task-id",
        "T3",
        "--relevant-paths",
        "src/c.ts",
    ]);
    assert_eq!(fc, 1);

    git_in(&repo, &["add", "src/a.ts"]);
    let (pc1, pout1, perr1) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/a.ts",
        "--require-verify-receipt",
        &t1_rec,
        "--expected-cmd",
        &batch_cmd,
        "--relevant-paths",
        "src/a.ts",
    ]);
    // Note: T1's materialized receipt inherits batch-t1-t2's relevant_paths (src/a.ts,src/b.ts),
    // and src/b.ts is still unstaged in WT until committed/isolated; check verify-check validity directly
    // and verify precommit succeeds once src/b.ts is also staged or T1 runs scoped verify!
    assert_eq!(
        pc1, 1,
        "expected unstaged src/b.ts in batch receipt scope: {pout1}\n{perr1}"
    );
    assert!(
        perr1.contains("unstaged changes in receipt scope (src/b.ts)"),
        "{perr1}"
    );

    git_in(&repo, &["add", "src/b.ts"]);
    let (pc_batch, pout_b, perr_b) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/a.ts,src/b.ts",
        "--require-verify-receipt",
        &t1_rec,
        "--expected-cmd",
        &batch_cmd,
        "--relevant-paths",
        "src/a.ts,src/b.ts",
    ]);
    assert_eq!(pc_batch, 0, "{pout_b}\n{perr_b}");
    git_in(&repo, &["commit", "-qm", "commit T1+T2 verified batch"]);

    // 3. Review-loop fix on src/a.ts invalidates prior batch/T1 receipts -> requires re-verification
    write_lf(&repo.join("src/a.ts"), "export const a = 3;\n");
    let (stale_c, stale_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &t1_rec,
    ]);
    assert_eq!(stale_c, 2, "{stale_out}");
    assert!(stale_out.contains("VERIFY_STALE:"), "{stale_out}");

    // 4. HIGH/CRITICAL full verification rejects batch receipt and executes full check (counter -> 2)
    let (full_c, full_out, full_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &batch_cmd,
        "--receipt-path",
        &final_full_rec,
        "--task-id",
        "FINAL",
        "--scope",
        "full",
        "--reuse-from",
        &batch_rec,
    ]);
    assert_eq!(full_c, 0, "{full_out}\n{full_err}");
    assert!(full_out.contains("VERIFY_PASS:"), "{full_out}");
    assert_eq!(fs::read_to_string(&counter).unwrap().lines().count(), 2);

    // 5. F05: Independent LOCAL receipt allows atomic commit of T1 while T2 remains dirty/uncommitted
    write_lf(&repo.join("src/a.ts"), "export const a = 4;\n");
    write_lf(&repo.join("src/b.ts"), "export const b = 4;\n");
    let local_cmd = verify_cmd_append_counter(&counter, "local-t1");
    let (lc, lout, lerr) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &local_cmd,
        "--receipt-path",
        &t1_local_rec,
        "--task-id",
        "T1",
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/a.ts",
    ]);
    assert_eq!(lc, 0, "{lout}\n{lerr}");
    git_in(&repo, &["add", "src/a.ts"]);
    let (pc_local, pl_out, pl_err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/a.ts",
        "--require-verify-receipt",
        &t1_local_rec,
        "--expected-cmd",
        &local_cmd,
        "--relevant-paths",
        "src/a.ts",
    ]);
    assert_eq!(
        pc_local, 0,
        "LOCAL receipt should permit atomic commit: {pl_out}\n{pl_err}"
    );
}

#[test]
fn adaptive_verify_command_env_and_full_scope_hardening() {
    let tmp = TempDirGuard::new("adaptive-verify-f01-f03");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(&repo.join(".gitignore"), ".b3/\n");
    write_lf(&repo.join("src/a.ts"), "export const a = 1;\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed hardening"]);
    let r_str = repo.to_str().unwrap();

    let sl_rec = canonical_test_artifact(&repo, "evidence/sl.verify");
    let ml_rec = canonical_test_artifact(&repo, "evidence/ml.verify");
    let legacy_rec = canonical_test_artifact(&repo, "evidence/legacy.verify");
    let env_seed_rec = canonical_test_artifact(&repo, "evidence/env-seed.verify");
    let legacy_env_rec = canonical_test_artifact(&repo, "evidence/legacy-env.verify");
    let legacy_reuse_rec = canonical_test_artifact(&repo, "evidence/legacy-reuse.verify");
    let f02_test_rec = canonical_test_artifact(&repo, "evidence/f02-test.verify");
    let f02_same_rec = canonical_test_artifact(&repo, "evidence/f02-same.verify");
    let f02_prod_rec = canonical_test_artifact(&repo, "evidence/f02-prod.verify");
    let f02_rf_rec = canonical_test_artifact(&repo, "evidence/f02-rustflags.verify");
    let bad_full_rec = canonical_test_artifact(&repo, "evidence/bad-full.verify");
    let tampered_full_rec = canonical_test_artifact(&repo, "evidence/tampered-full.verify");
    let batch_all_rec = canonical_test_artifact(&repo, "evidence/batch-all.verify");

    // F01: Exact command identity — newline normalization must NOT collide two distinct shell commands
    let single_line_cmd = "echo ok exit 1";
    let multi_line_cmd = "echo ok\nexit 1";
    let (c_sl, out_sl, err_sl) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        single_line_cmd,
        "--receipt-path",
        &sl_rec,
        "--task-id",
        "TF01",
        "--relevant-paths",
        "src/a.ts",
    ]);
    assert_eq!(c_sl, 0, "{out_sl}\n{err_sl}");

    let sl_raw = fs::read_to_string(&sl_rec).unwrap();
    assert!(sl_raw.contains("command_sha256="), "{sl_raw}");
    assert!(sl_raw.contains("env_hash="), "{sl_raw}");

    let (chk_ml, out_chk_ml, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &sl_rec,
        "--expected-cmd",
        multi_line_cmd,
    ]);
    assert_eq!(
        chk_ml, 1,
        "multiline cmd must not match single-line receipt: {out_chk_ml}"
    );
    assert!(
        out_chk_ml.contains("VERIFY_MISMATCH: command mismatch"),
        "{out_chk_ml}"
    );

    let (run_ml, out_run_ml, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        multi_line_cmd,
        "--receipt-path",
        &ml_rec,
        "--task-id",
        "TF01-ML",
        "--relevant-paths",
        "src/a.ts",
        "--reuse-from",
        &sl_rec,
    ]);
    assert_eq!(
        run_ml, 1,
        "multiline failing command must NOT reuse single-line receipt: {out_run_ml}"
    );
    assert!(out_run_ml.contains("VERIFY_FAIL:"), "{out_run_ml}");

    // Legacy receipt lacking command_sha256 / env_hash is rejected for reuse
    let legacy_no_hashes: String = sl_raw
        .lines()
        .filter(|l| !l.starts_with("command_sha256=") && !l.starts_with("env_hash="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(std::path::Path::new(&legacy_rec), &legacy_no_hashes);
    let counter = tmp.path.join("env-count.log");
    let env_cmd = verify_cmd_append_counter(&counter, "env");
    let (c_leg_seed, _, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &env_cmd,
        "--receipt-path",
        &env_seed_rec,
        "--relevant-paths",
        "src/a.ts",
    ]);
    assert_eq!(c_leg_seed, 0);
    let env_seed_raw = fs::read_to_string(&env_seed_rec).unwrap();
    let legacy_env_cmd: String = env_seed_raw
        .lines()
        .filter(|l| !l.starts_with("command_sha256=") && !l.starts_with("env_hash="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(std::path::Path::new(&legacy_env_rec), &legacy_env_cmd);
    let (c_leg_reuse, out_leg_reuse, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &env_cmd,
        "--receipt-path",
        &legacy_reuse_rec,
        "--relevant-paths",
        "src/a.ts",
        "--reuse-from",
        &legacy_env_rec,
    ]);
    assert_eq!(c_leg_reuse, 0);
    assert!(out_leg_reuse.contains("VERIFY_PASS:"), "{out_leg_reuse}");
    assert_eq!(fs::read_to_string(&counter).unwrap().lines().count(), 2);

    // F02: Execution environment compatibility
    let env_counter = tmp.path.join("f02-count.log");
    let f02_cmd = verify_cmd_append_counter(&env_counter, "f02");
    let (e1, e1_out, e1_err) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            &f02_cmd,
            "--receipt-path",
            &f02_test_rec,
            "--task-id",
            "TF02",
            "--relevant-paths",
            "src/a.ts",
        ],
        None,
        &[("NODE_ENV", "test")],
        &["RUSTFLAGS"],
    );
    assert_eq!(e1, 0, "{e1_out}\n{e1_err}");
    assert_eq!(fs::read_to_string(&env_counter).unwrap().lines().count(), 1);

    // Same env reuses receipt (count stays 1)
    let (e2, e2_out, _) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            &f02_cmd,
            "--receipt-path",
            &f02_same_rec,
            "--task-id",
            "TF02-SAME",
            "--relevant-paths",
            "src/a.ts",
            "--reuse-from",
            &f02_test_rec,
        ],
        None,
        &[("NODE_ENV", "test")],
        &["RUSTFLAGS"],
    );
    assert_eq!(e2, 0);
    assert!(e2_out.contains("VERIFY_REUSED:"), "{e2_out}");
    assert_eq!(fs::read_to_string(&env_counter).unwrap().lines().count(), 1);

    // Changed NODE_ENV rejects reuse and re-executes (count -> 2)
    let (e3, e3_out, _) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            &f02_cmd,
            "--receipt-path",
            &f02_prod_rec,
            "--task-id",
            "TF02-PROD",
            "--relevant-paths",
            "src/a.ts",
            "--reuse-from",
            &f02_test_rec,
        ],
        None,
        &[("NODE_ENV", "production")],
        &["RUSTFLAGS"],
    );
    assert_eq!(e3, 0);
    assert!(e3_out.contains("VERIFY_PASS:"), "{e3_out}");
    assert_eq!(fs::read_to_string(&env_counter).unwrap().lines().count(), 2);

    // Changed RUSTFLAGS rejects reuse and re-executes (count -> 3)
    let (e4, e4_out, _) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            &f02_cmd,
            "--receipt-path",
            &f02_rf_rec,
            "--task-id",
            "TF02-RF",
            "--relevant-paths",
            "src/a.ts",
            "--reuse-from",
            &f02_prod_rec,
        ],
        None,
        &[("NODE_ENV", "production"), ("RUSTFLAGS", "-D warnings")],
        &[],
    );
    assert_eq!(e4, 0);
    assert!(e4_out.contains("VERIFY_PASS:"), "{e4_out}");
    assert_eq!(fs::read_to_string(&env_counter).unwrap().lines().count(), 3);

    // F03: Native FULL <=> ALL enforcement
    let (f3_narrow, f3_narrow_out, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        "echo bad-full",
        "--receipt-path",
        &bad_full_rec,
        "--scope",
        "full",
        "--relevant-paths",
        "src/a.ts",
    ]);
    assert_eq!(f3_narrow, 1);
    assert!(
        f3_narrow_out
            .contains("VERIFY_RUN_FAIL: --scope full cannot be narrowed with --relevant-paths"),
        "{f3_narrow_out}"
    );

    // Tampered receipt claiming scope=full with narrow relevant_paths=src/a.ts fails verify-check
    let tampered_full = sl_raw.replace("scope=scoped", "scope=full");
    write_lf(std::path::Path::new(&tampered_full_rec), &tampered_full);
    let (f3_chk, f3_chk_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &tampered_full_rec,
    ]);
    assert_eq!(f3_chk, 1);
    assert!(
        f3_chk_out.contains("VERIFY_SCOPE_MISMATCH: full scope requires ALL relevant_paths"),
        "{f3_chk_out}"
    );

    // Batch receipt with ALL coverage still cannot satisfy --expected-scope full
    let (f3_batch_all, _, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        "echo batch-all",
        "--receipt-path",
        &batch_all_rec,
        "--scope",
        "batch",
    ]);
    assert_eq!(f3_batch_all, 0);
    let (f3_batch_chk, f3_batch_out, _) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &batch_all_rec,
        "--expected-scope",
        "full",
    ]);
    assert_eq!(f3_batch_chk, 1);
    assert!(
        f3_batch_out.contains("VERIFY_MISMATCH: scope mismatch"),
        "{f3_batch_out}"
    );
}

#[test]
fn precommit_reuses_verify_receipt_unstaged_and_ignores_out_of_scope_manifest() {
    let tmp = TempDirGuard::new("precommit-unstaged-reuse");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(&repo.join(".gitignore"), ".b3/\n");
    write_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n");
    write_lf(&repo.join("src/b.rs"), "pub fn b() -> i32 { 2 }\n");
    write_lf(&repo.join("package.json"), "{\"name\":\"demo\"}\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed"]);
    let r_str = repo.to_str().unwrap();

    let a_rec = canonical_test_artifact(&repo, "evidence/a.verify");
    let src_rec = canonical_test_artifact(&repo, "evidence/src.verify");

    // Verify scoped receipt on src/a.rs only
    write_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 10 }\n");
    let (vc, vout, verr) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &a_rec,
        "--task-id",
        "T1",
        "--relevant-paths",
        "src/a.rs",
    ]);
    assert_eq!(vc, 0, "{vout}\n{verr}");

    // Stage src/a.rs and dirty unrelated src/b.rs -> precommit must still succeed (outside receipt scope)
    git_in(&repo, &["add", "src/a.rs"]);
    write_lf(&repo.join("src/b.rs"), "pub fn b() -> i32 { 99 }\n");
    let (pc_ok, pout_ok, perr_ok) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/a.rs",
        "--require-verify-receipt",
        &a_rec,
        "--relevant-paths",
        "src/a.rs",
    ]);
    assert_eq!(
        pc_ok, 0,
        "unrelated src/b.rs should not block: {pout_ok}\n{perr_ok}"
    );

    // Unstaged edit to manifest package.json (outside receipt scope) still fails VERIFY_STALE on receipt
    // because include_manifests tracks package.json in receipt fingerprint, whereas untracked file inside
    // directory scope is caught as unstaged_in_scope when scoped to src/.
    write_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 11 }\n");
    let (pc_wt, _, perr_wt) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/a.rs",
        "--require-verify-receipt",
        &a_rec,
        "--relevant-paths",
        "src/a.rs",
    ]);
    assert_eq!(pc_wt, 1);
    assert!(
        perr_wt.contains("staged content differs from working tree"),
        "{perr_wt}"
    );

    // Re-verify on directory scope `src`, stage src/a.rs, then add untracked src/new.rs -> caught by vr.unstaged_in_scope
    let (vc2, _, _) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &src_rec,
        "--task-id",
        "T1",
        "--relevant-paths",
        "src",
    ]);
    assert_eq!(vc2, 0);
    git_in(&repo, &["add", "src/a.rs"]);
    write_lf(&repo.join("src/new.rs"), "pub fn n() {}\n");
    // Unstaged untracked file inside src triggers VERIFY_STALE or unstaged changes in receipt scope
    let (pc_un, _, perr_un) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/a.rs",
        "--require-verify-receipt",
        &src_rec,
        "--relevant-paths",
        "src",
    ]);
    assert_eq!(pc_un, 1);
    assert!(
        perr_un.contains("VERIFY_STALE") || perr_un.contains("unstaged changes in receipt scope"),
        "{perr_un}"
    );
}

#[test]
fn verify_run_input_stability_timeout_redaction_and_consumers() {
    let tmp = TempDirGuard::new("verify-reliability");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let r_str = repo.to_str().unwrap();
    ensure_test_run_dir(&repo, None, "ship");

    // Seed src/a.rs, docs/note.md, and .gitignore with target/
    write_lf(&repo.join(".gitignore"), "target/\n");
    write_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n");
    write_lf(&repo.join("docs/note.md"), "initial note\n");
    git_in(&repo, &["add", ".gitignore", "src/a.rs", "docs/note.md"]);
    git_in(&repo, &["commit", "-m", "seed files"]);

    // 1. In-scope mutation during verify (command still exits 0) -> INPUT_MUTATED + consumers fail closed
    let mut_rec = canonical_test_artifact(&repo, "evidence/mutated.verify");
    let mut_cmd = if cfg!(windows) {
        "Add-Content 'src/a.rs' '// mutated'; exit 0"
    } else {
        "printf '// mutated\\n' >> src/a.rs"
    };
    let (mc, mout, merr) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        mut_cmd,
        "--receipt-path",
        &mut_rec,
        "--task-id",
        "TMUT",
        "--relevant-paths",
        "src/a.rs",
    ]);
    assert_eq!(mc, 1, "{mout}\n{merr}");
    assert!(
        mout.contains("VERIFY_INPUT_MUTATED:") || merr.contains("VERIFY_INPUT_MUTATED:"),
        "{mout}\n{merr}"
    );
    let mut_body = fs::read_to_string(&mut_rec).unwrap();
    assert_eq!(extract_kv(&mut_body, "status"), Some("INPUT_MUTATED"));
    assert_eq!(extract_kv(&mut_body, "failure_kind"), Some("input_mutated"));
    let (vcc, _, vcerr) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &mut_rec,
        "--expected-cmd",
        mut_cmd,
        "--relevant-paths",
        "src/a.rs",
    ]);
    assert_eq!(vcc, 1);
    assert!(vcerr.contains("VERIFY_FAILED_RECEIPT:"), "{vcerr}");

    let sentinel = tmp.path.join("mut-reuse-sentinel.txt");
    let recheck_cmd = verify_cmd_touch_sentinel(&sentinel);
    let reused_dest = canonical_test_artifact(&repo, "evidence/mut-reused.verify");
    let (rc_re, ro, re) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &recheck_cmd,
        "--receipt-path",
        &reused_dest,
        "--task-id",
        "TMUT2",
        "--relevant-paths",
        "src/a.rs",
        "--reuse-from",
        &mut_rec,
    ]);
    assert_eq!(rc_re, 0, "{ro}\n{re}");
    assert!(
        sentinel.is_file(),
        "INPUT_MUTATED receipt must not be reused"
    );

    // 2. HEAD mutation during verify -> INPUT_MUTATED with head_changed=true
    let head_mut_rec = canonical_test_artifact(&repo, "evidence/head-mut.verify");
    let head_mut_cmd = if cfg!(windows) {
        "git commit --allow-empty -m 'mid-run' | Out-Null; exit 0"
    } else {
        "git commit --allow-empty -m 'mid-run' >/dev/null"
    };
    let (hmc, hm_out, hm_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        head_mut_cmd,
        "--receipt-path",
        &head_mut_rec,
        "--task-id",
        "THEAD",
    ]);
    assert_eq!(hmc, 1, "{hm_out}\n{hm_err}");
    assert!(
        hm_out.contains("head_changed=true") || hm_err.contains("head_changed=true"),
        "{hm_out}\n{hm_err}"
    );
    let hm_body = fs::read_to_string(&head_mut_rec).unwrap();
    assert_eq!(extract_kv(&hm_body, "status"), Some("INPUT_MUTATED"));

    // 3. Outside-scope independent edit + 4. Gitignored generated build artifact -> VERIFY_PASS
    let scoped_rec = canonical_test_artifact(&repo, "evidence/scoped-ok.verify");
    let scoped_cmd = if cfg!(windows) {
        "New-Item -ItemType Directory -Force -Path 'target' | Out-Null; Set-Content 'target/out.tmp' 'artifact'; Add-Content 'docs/note.md' 'outside-note'; exit 0"
    } else {
        "mkdir -p target && printf 'artifact\\n' > target/out.tmp && printf 'outside-note\\n' >> docs/note.md"
    };
    let (sc_c, sc_out, sc_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        scoped_cmd,
        "--receipt-path",
        &scoped_rec,
        "--task-id",
        "TSCOPE",
        "--relevant-paths",
        "src/a.rs",
    ]);
    assert_eq!(sc_c, 0, "{sc_out}\n{sc_err}");
    assert!(
        sc_out.contains("VERIFY_PASS:") || sc_err.contains("VERIFY_PASS:"),
        "{sc_out}\n{sc_err}"
    );
    let sc_body = fs::read_to_string(&scoped_rec).unwrap();
    assert_eq!(extract_kv(&sc_body, "status"), Some("PASS"));

    // 5 & 6. Timeout with partial log preservation + overwriting prior PASS receipt + consumers reject
    let overwrite_rec = canonical_test_artifact(&repo, "evidence/tmo-overwrite.verify");
    let quick_pass_cmd = if cfg!(windows) {
        "Write-Output 'ok'; exit 0"
    } else {
        "echo ok"
    };
    let (qp_c, _, qp_e) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        quick_pass_cmd,
        "--receipt-path",
        &overwrite_rec,
        "--task-id",
        "TTMO",
        "--timeout-ms",
        "0",
    ]);
    assert_eq!(qp_c, 0, "{qp_e}");
    assert_eq!(
        extract_kv(&fs::read_to_string(&overwrite_rec).unwrap(), "status"),
        Some("PASS")
    );

    let tmo_cmd = if cfg!(windows) {
        "Write-Output 'partial-progress-marker'; Start-Sleep -Seconds 10"
    } else {
        "printf 'partial-progress-marker\\n'; sleep 10"
    };
    let (tc, tout, terr) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        tmo_cmd,
        "--receipt-path",
        &overwrite_rec,
        "--task-id",
        "TTMO",
        "--timeout-ms",
        "1500",
    ]);
    assert_eq!(tc, 124, "{tout}\n{terr}");
    assert!(
        tout.contains("VERIFY_TIMEOUT:") || terr.contains("VERIFY_TIMEOUT:"),
        "{tout}\n{terr}"
    );
    let tmo_body = fs::read_to_string(&overwrite_rec).unwrap();
    assert_eq!(extract_kv(&tmo_body, "status"), Some("TIMEOUT"));
    assert_eq!(extract_kv(&tmo_body, "failure_kind"), Some("timeout"));
    assert_eq!(extract_kv(&tmo_body, "timeout_ms"), Some("1500"));
    let tmo_log = fs::read_to_string(format!("{overwrite_rec}.log")).unwrap();
    assert!(
        tmo_log.contains("partial-progress-marker"),
        "expected partial output in timeout log: {tmo_log}"
    );

    // Consumers: verify-check, precommit, review-ledger, merge-policy-check all reject TIMEOUT receipt
    let (vc_tmo, _, vce_tmo) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &overwrite_rec,
    ]);
    assert_eq!(vc_tmo, 1);
    assert!(vce_tmo.contains("VERIFY_FAILED_RECEIPT:"), "{vce_tmo}");

    write_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 2 }\n");
    git_in(&repo, &["add", "src/a.rs"]);
    let (pc_tmo, _, pce_tmo) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/a.rs",
        "--require-verify-receipt",
        &overwrite_rec,
    ]);
    assert_eq!(pc_tmo, 1);
    assert!(pce_tmo.contains("VERIFY_FAILED_RECEIPT:"), "{pce_tmo}");
    git_in(&repo, &["reset", "HEAD", "--", "src/a.rs"]);
    git_in(&repo, &["checkout", "--", "src/a.rs"]);

    let base_sha = git_in(&repo, &["rev-parse", "HEAD~1"]);
    let led_path = canonical_test_artifact(&repo, "evidence/review-ledger.md");
    assert_eq!(
        run_b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            r_str,
            "--action",
            "init",
            "--ledger-path",
            &led_path,
            "--base-sha",
            &base_sha,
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
            &led_path,
            "--unit-id",
            "U01",
            "--status",
            "REVIEWED",
            "--receipt-path",
            &overwrite_rec,
        ])
        .0,
        0
    );
    let (lc_tmo, _, le_tmo) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--ledger-path",
        &led_path,
    ]);
    assert_eq!(lc_tmo, 2, "{le_tmo}");
    assert!(le_tmo.contains("VERIFY_FAILED_RECEIPT:"), "{le_tmo}");

    let (mpc_tmo, _, mpe_tmo) = run_b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        r_str,
        "--ledger-path",
        &led_path,
        "--changed-paths",
        "src/a.rs",
        "--receipt-path",
        &overwrite_rec,
    ]);
    assert_eq!(mpc_tmo, 1, "{mpe_tmo}");
    assert!(mpe_tmo.contains("VERIFY_FAILED_RECEIPT:"), "{mpe_tmo}");

    // 7. Unavailable tool classification
    let missing_rec = canonical_test_artifact(&repo, "evidence/missing-tool.verify");
    let (mtc, mt_out, mt_err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        "nonexistent_b3_verify_tool_xyz_999 --version",
        "--receipt-path",
        &missing_rec,
        "--task-id",
        "TTOOL",
    ]);
    assert_eq!(mtc, 1, "{mt_out}\n{mt_err}");
    assert!(
        mt_out.contains("VERIFY_TOOL_UNAVAILABLE:") || mt_err.contains("VERIFY_TOOL_UNAVAILABLE:"),
        "{mt_out}\n{mt_err}"
    );
    let mt_body = fs::read_to_string(&missing_rec).unwrap();
    assert_eq!(extract_kv(&mt_body, "status"), Some("FAIL"));
    assert_eq!(
        extract_kv(&mt_body, "failure_kind"),
        Some("tool_unavailable")
    );

    // 8. Compact excerpt: <= 36 lines, late diagnostics, ANSI stripping, secret redaction, raw full log
    let diag_rec = canonical_test_artifact(&repo, "evidence/diag-redact.verify");
    let diag_cmd = if cfg!(windows) {
        "1..45 | ForEach-Object { Write-Output \"step-noise-$_\" }; Write-Output (\"$([char]27)[31merror: late broken symbol ghp_1234567890abcdef1234$([char]27)[0m\"); Write-Output \"info secret; SECRET=topsecretvalue123\"; 46..85 | ForEach-Object { Write-Output \"tail-noise-$_\" }; exit 2"
    } else {
        "i=1; while [ $i -le 45 ]; do echo \"step-noise-$i\"; i=$((i+1)); done; printf '\\033[31merror: late broken symbol ghp_1234567890abcdef1234\\033[0m\\n'; echo 'info secret; SECRET=topsecretvalue123'; i=46; while [ $i -le 85 ]; do echo \"tail-noise-$i\"; i=$((i+1)); done; exit 2"
    };
    let (dc, dout, derr) = raw_run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        diag_cmd,
        "--receipt-path",
        &diag_rec,
        "--task-id",
        "TDIAG",
    ]);
    assert_eq!(dc, 1, "{dout}\n{derr}");
    let combined = format!("{dout}\n{derr}");
    assert!(
        combined.lines().count() <= 36,
        "output lines exceeded 36: {}\n{combined}",
        combined.lines().count()
    );
    assert!(combined.contains("... [truncated: showing "), "{combined}");
    assert!(
        combined.contains("error: late broken symbol [REDACTED]"),
        "{combined}"
    );
    assert!(combined.contains("SECRET=[REDACTED]"), "{combined}");
    assert!(!combined.contains("ghp_1234567890abcdef1234"), "{combined}");
    assert!(!combined.contains("topsecretvalue123"), "{combined}");
    assert!(!combined.contains("[31m"), "{combined}");
    let raw_diag_log = fs::read_to_string(format!("{diag_rec}.log")).unwrap();
    assert!(
        raw_diag_log.contains("ghp_1234567890abcdef1234")
            && raw_diag_log.contains("topsecretvalue123"),
        "raw log on disk must remain complete and unredacted"
    );
}

#[test]
fn verify_run_reuse_interruption_write_failure_and_env_provenance() {
    use std::process::Command;
    use std::time::{Duration, Instant};

    let tmp = TempDirGuard::new("verify-reuse-int-env");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let r_str = repo.to_str().unwrap();
    ensure_test_run_dir(&repo, None, "ship");
    write_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n");
    git_in(&repo, &["add", "src/a.rs"]);
    git_in(&repo, &["commit", "-m", "seed a.rs"]);
    let head_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    // 1. Same-command receipt reuse (--reuse-from self and candidate) skips re-execution
    let reuse_sentinel = tmp.path.join("reuse-sentinel.txt");
    let reuse_cmd = verify_cmd_touch_sentinel(&reuse_sentinel);
    let cand_rec = canonical_test_artifact(&repo, "evidence/reuse-cand.verify");
    let dest_rec = canonical_test_artifact(&repo, "evidence/reuse-dest.verify");

    let (c1, o1, e1) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &reuse_cmd,
        "--receipt-path",
        &cand_rec,
        "--task-id",
        "TR1",
        "--relevant-paths",
        "src/a.rs",
    ]);
    assert_eq!(c1, 0, "{o1}\n{e1}");
    assert!(reuse_sentinel.is_file());
    fs::remove_file(&reuse_sentinel).unwrap();

    let (c_self, o_self, e_self) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &reuse_cmd,
        "--receipt-path",
        &cand_rec,
        "--task-id",
        "TR1",
        "--relevant-paths",
        "src/a.rs",
        "--reuse-from",
        "self",
    ]);
    assert_eq!(c_self, 0, "{o_self}\n{e_self}");
    assert!(o_self.contains("VERIFY_REUSED:"), "{o_self}\n{e_self}");
    assert!(
        !reuse_sentinel.exists(),
        "--reuse-from self must not re-run command"
    );

    let (c_copy, o_copy, e_copy) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &reuse_cmd,
        "--receipt-path",
        &dest_rec,
        "--task-id",
        "TR2",
        "--relevant-paths",
        "src/a.rs",
        "--reuse-from",
        &cand_rec,
    ]);
    assert_eq!(c_copy, 0, "{o_copy}\n{e_copy}");
    assert!(o_copy.contains("VERIFY_REUSED:"), "{o_copy}\n{e_copy}");
    assert!(
        !reuse_sentinel.exists(),
        "--reuse-from candidate must not re-run command"
    );

    // 2. Interruption mid-run: prior PASS receipt at destination is invalidated before spawn
    let int_rec = canonical_test_artifact(&repo, "evidence/interrupt.verify");
    let seed_cmd = if cfg!(windows) {
        "Write-Output 'seed'; exit 0"
    } else {
        "echo seed"
    };
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            seed_cmd,
            "--receipt-path",
            &int_rec,
            "--task-id",
            "TINT",
        ])
        .0,
        0
    );
    assert!(Path::new(&int_rec).is_file());

    let started_sentinel = tmp.path.join("int-started.txt");
    let s_path = started_sentinel.to_string_lossy().replace('\\', "/");
    let sleep_cmd = if cfg!(windows) {
        format!("Set-Content '{s_path}' '1'; Start-Sleep -Seconds 6")
    } else {
        format!("touch '{s_path}'; sleep 6")
    };
    let mut child = Command::new(common::b3_bin())
        .args([
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            &sleep_cmd,
            "--receipt-path",
            &int_rec,
            "--task-id",
            "TINT",
            "--timeout-ms",
            "30000",
        ])
        .env("B3_STATE_DIR", common::default_test_state_dir())
        .spawn()
        .expect("spawn verify-run for interruption");

    let dl = Instant::now() + Duration::from_secs(10);
    while !started_sentinel.is_file() && Instant::now() < dl {
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(started_sentinel.is_file(), "child never started sleep cmd");
    let _ = child.kill();
    let _ = child.wait();
    assert!(
        !Path::new(&int_rec).exists(),
        "stale PASS receipt must be removed before fresh command spawns"
    );
    let (vci, _, vei) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &int_rec,
    ]);
    assert_eq!(vci, 1);
    assert!(vei.contains("VERIFY_MISSING:"), "{vei}");

    // 3. Write failure mid-run (destination blocked by directory): fails closed without PASS receipt
    let wf_rec = canonical_test_artifact(&repo, "evidence/writefail.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            seed_cmd,
            "--receipt-path",
            &wf_rec,
            "--task-id",
            "TWF",
        ])
        .0,
        0
    );
    let wf_dir_cmd = if cfg!(windows) {
        format!("New-Item -ItemType Directory -Force -Path '{wf_rec}' | Out-Null; exit 0")
    } else {
        format!("mkdir -p '{wf_rec}'")
    };
    let (wfc, _, wfe) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &wf_dir_cmd,
        "--receipt-path",
        &wf_rec,
        "--task-id",
        "TWF",
    ]);
    assert_ne!(wfc, 0, "receipt directory collision must fail closed");
    assert!(wfe.contains("VERIFY_RUN_FAIL:"), "{wfe}");
    assert!(!Path::new(&wf_rec).is_file());
    let (vcwf, _, vewf) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &wf_rec,
    ]);
    assert_eq!(vcwf, 1, "{vewf}");

    // Log write failure also leaves no PASS receipt behind
    let lwf_rec = canonical_test_artifact(&repo, "evidence/logfail.verify");
    let lwf_log = canonical_test_artifact(&repo, "evidence/logfail.verify.log");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            seed_cmd,
            "--receipt-path",
            &lwf_rec,
            "--log-path",
            &lwf_log,
            "--task-id",
            "TLWF",
        ])
        .0,
        0
    );
    let lwf_dir_cmd = if cfg!(windows) {
        format!("New-Item -ItemType Directory -Force -Path '{lwf_log}' | Out-Null; exit 2")
    } else {
        format!("mkdir -p '{lwf_log}'; exit 2")
    };
    let (lwfc, _, lwfe) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &lwf_dir_cmd,
        "--receipt-path",
        &lwf_rec,
        "--log-path",
        &lwf_log,
        "--task-id",
        "TLWF",
    ]);
    assert_ne!(lwfc, 0);
    assert!(lwfe.contains("VERIFY_RUN_FAIL:"), "{lwfe}");
    assert!(!Path::new(&lwf_rec).exists());

    // 4. Changed environment fails current-env consumers while preserving historical provenance
    let env_sentinel = tmp.path.join("env-reexec-sentinel.txt");
    let env_cmd = verify_cmd_touch_sentinel(&env_sentinel);
    let env_rec = canonical_test_artifact(&repo, "evidence/env-base.verify");
    let env_dest = canonical_test_artifact(&repo, "evidence/env-dest.verify");
    let (ec0, eo0, ee0) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            &env_cmd,
            "--receipt-path",
            &env_rec,
            "--task-id",
            "TENV",
            "--relevant-paths",
            "src/a.rs",
        ],
        None,
        &[],
        &["NODE_ENV"],
    );
    assert_eq!(ec0, 0, "{eo0}\n{ee0}");
    fs::remove_file(&env_sentinel).unwrap();

    let changed_envs = [("NODE_ENV", "changed-env-regression")];
    let (vc_env, _, ve_env) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &env_rec,
            "--relevant-paths",
            "src/a.rs",
        ],
        None,
        &changed_envs,
        &[],
    );
    assert_eq!(vc_env, 1);
    assert!(
        ve_env.contains("VERIFY_MISMATCH: execution environment mismatch"),
        "{ve_env}"
    );

    write_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 42 }\n");
    git_in(&repo, &["add", "src/a.rs"]);
    // Restore working tree & HEAD? Wait: keep src/a.rs unchanged so only env mismatches precommit!
    git_in(&repo, &["reset", "HEAD", "--", "src/a.rs"]);
    git_in(&repo, &["checkout", "--", "src/a.rs"]);
    write_lf(&repo.join("src/unrelated.txt"), "u\n");
    git_in(&repo, &["add", "src/unrelated.txt"]);
    let (pc_env, _, pe_env) = run_b3_env(
        &[
            "guard",
            "precommit",
            "--repo-root",
            r_str,
            "--allowed-paths",
            "src/unrelated.txt",
            "--require-verify-receipt",
            &env_rec,
        ],
        None,
        &changed_envs,
        &[],
    );
    assert_eq!(pc_env, 1);
    assert!(
        pe_env.contains("VERIFY_MISMATCH: execution environment mismatch"),
        "{pe_env}"
    );
    git_in(&repo, &["reset", "HEAD", "--", "src/unrelated.txt"]);
    let _ = fs::remove_file(repo.join("src/unrelated.txt"));

    let (re_env, ro_env, rerr_env) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            &env_cmd,
            "--receipt-path",
            &env_dest,
            "--task-id",
            "TENV2",
            "--relevant-paths",
            "src/a.rs",
            "--reuse-from",
            &env_rec,
        ],
        None,
        &changed_envs,
        &[],
    );
    assert_eq!(re_env, 0, "{ro_env}\n{rerr_env}");
    assert!(
        ro_env.contains("VERIFY_PASS:"),
        "changed env must force fresh run: {ro_env}"
    );
    assert!(
        env_sentinel.is_file(),
        "changed env must re-execute command"
    );

    let (vh_env, vho_env, vhe_env) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r_str,
            "--receipt-path",
            &env_rec,
            "--target-commit-sha",
            &head_sha,
            "--relevant-paths",
            "src/a.rs",
        ],
        None,
        &changed_envs,
        &[],
    );
    assert_eq!(vh_env, 0, "{vho_env}\n{vhe_env}");
    assert!(vho_env.contains("VERIFY_VALID:"), "{vho_env}");
}

#[test]
fn verify_run_pre_exec_invalidation_without_post_exec_unchecked_delete() {
    let tmp = TempDirGuard::new_non_git("verify-pre-exec-only");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let r_str = repo.to_str().unwrap();
    ensure_test_run_dir(&repo, None, "ship");
    write_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n");
    git_in(&repo, &["add", "src/a.rs"]);
    git_in(&repo, &["commit", "-qm", "add a"]);
    let saved_head = fs::read_to_string(repo.join(".git/HEAD")).unwrap();

    // 1. Pre-execution invalidation removes stale PASS receipt before post-exec fingerprint failure
    let rec_a = canonical_test_artifact(&repo, "evidence/pre-inval-a.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &rec_a,
            "--task-id",
            "TA",
            "--relevant-paths",
            "src/a.rs",
        ])
        .0,
        0
    );
    assert!(Path::new(&rec_a).is_file());

    let corrupt_head_cmd = if cfg!(windows) {
        "Set-Content '.git/HEAD' 'corrupt-head' -NoNewline; exit 0".to_string()
    } else {
        "printf 'corrupt-head' > .git/HEAD".to_string()
    };
    let (fa_c, fa_o, fa_e) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &corrupt_head_cmd,
        "--receipt-path",
        &rec_a,
        "--task-id",
        "TA",
        "--relevant-paths",
        "src/a.rs",
    ]);
    assert_ne!(
        fa_c, 0,
        "corrupted HEAD must fail post-exec fp: {fa_o}\n{fa_e}"
    );
    assert!(
        !Path::new(&rec_a).exists(),
        "pre-execution invalidation must have removed prior PASS receipt"
    );
    write_lf(&repo.join(".git/HEAD"), &saved_head);
    let (vca, _, vea) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &rec_a,
    ]);
    assert_eq!(vca, 1);
    assert!(vea.contains("VERIFY_MISSING:"), "{vea}");

    // 2. Post-exec fingerprint error fails closed WITHOUT unchecked remove_file on a post-exec replacement
    let rec_b = canonical_test_artifact(&repo, "evidence/pre-inval-b.verify");
    assert_eq!(
        run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r_str,
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &rec_b,
            "--task-id",
            "TB",
            "--relevant-paths",
            "src/a.rs",
        ])
        .0,
        0
    );
    let rec_b_slash = rec_b.replace('\\', "/");
    let replace_and_fail_cmd = if cfg!(windows) {
        format!(
            "Set-Content '{rec_b_slash}' 'replacement-during-exec' -NoNewline; Set-Content '.git/HEAD' 'corrupt-head' -NoNewline; exit 0"
        )
    } else {
        format!(
            "printf 'replacement-during-exec' > '{rec_b_slash}'; printf 'corrupt-head' > .git/HEAD"
        )
    };
    let (fb_c, fb_o, fb_e) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        &replace_and_fail_cmd,
        "--receipt-path",
        &rec_b,
        "--task-id",
        "TB",
        "--relevant-paths",
        "src/a.rs",
    ]);
    assert_ne!(
        fb_c, 0,
        "post-exec fp failure must fail closed: {fb_o}\n{fb_e}"
    );
    assert_eq!(
        fs::read_to_string(&rec_b).ok().as_deref(),
        Some("replacement-during-exec"),
        "post-exec failure path must not blindly unlink destination file written during execution"
    );
    write_lf(&repo.join(".git/HEAD"), &saved_head);
    let (vcb, _, veb) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r_str,
        "--receipt-path",
        &rec_b,
    ]);
    assert_eq!(vcb, 1);
    assert!(veb.contains("VERIFY_CORRUPT:"), "{veb}");
}

#[test]
fn audit_regressions_a1_a2_a3_and_wave_root_diag() {
    let tmp = TempDirGuard::new("guard-audit-reg");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let r_str = repo.to_str().unwrap();

    // A2 + A3: Multi-token --obsoletes matches bracketed [id] path & batched symbol-check catches removed symbols.
    write_lf(
        &repo.join("app/users/[id]/page.tsx"),
        "export const page = () => legacyAlphaToken();\n",
    );
    write_lf(
        &repo.join("src/caller.rs"),
        "pub fn use_removed() { old_sym_one(); }\n",
    );
    write_lf(
        &repo.join("src/defs.rs"),
        "pub fn old_sym_one() {}\npub fn old_sym_two() {}\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-q", "-m", "seed route and symbols"]);
    let base_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    write_lf(&repo.join("src/defs.rs"), "pub fn remaining() {}\n");
    write_lf(&repo.join("src/new_only.rs"), "pub fn keep() {}\n");

    let (mc_c, mc_o, mc_e) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/defs.rs,src/new_only.rs",
        "--obsoletes",
        "legacyAlphaToken,otherMissingToken",
    ]);
    assert_eq!(mc_c, 2, "obsoletes in [id] path must block: {mc_o}\n{mc_e}");
    assert!(
        mc_o.contains("obsolete_hits=legacyAlphaToken(1f)"),
        "expected bracketed path obsolete hit: {mc_o}"
    );

    let (sc_c, sc_o, sc_e) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base_sha,
    ]);
    assert_eq!(sc_c, 2, "dangling symbol must fail: {sc_o}\n{sc_e}");
    assert!(sc_o.contains("old_sym_one"), "expected old_sym_one: {sc_o}");

    // A1: --dirty-digests must fail closed when digest target is replaced by a directory (sha256_file_hex Err).
    let digest_dir_target = repo.join("src/new_only_dir");
    fs::create_dir_all(&digest_dir_target).unwrap();
    let (dd_c, dd_o, dd_e) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/defs.rs,src/new_only.rs,src/new_only_dir",
        "--dirty-digests",
        "src/new_only_dir=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    ]);
    assert_ne!(
        dd_c, 0,
        "directory at --dirty-digests path must fail closed: {dd_o}\n{dd_e}"
    );

    // A8: --active-reads / --wave-reads task with '.' must emit intended 'cannot use root' diagnostic.
    let (wv_c, wv_o, wv_e) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r_str,
        "--wave-specs",
        "T2=src/defs.rs",
        "--active-specs",
        "T1=src/caller.rs",
        "--wave-reads",
        "T2=.",
    ]);
    assert_ne!(wv_c, 0, "wave-reads '.' must fail: {wv_o}\n{wv_e}");
    assert!(
        wv_o.contains("cannot use root '.'") || wv_e.contains("cannot use root '.'"),
        "expected shadowed '.' diagnostic: {wv_o}\n{wv_e}"
    );
}

#[test]
fn f04_adversarial_grep_config_binary_and_metadata_framing() {
    let tmp = TempDirGuard::new("guard-f04-grep");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let r_str = repo.to_str().unwrap();

    // Adversarial user/repo git config: grep.lineNumber, column, heading, break
    for (k, v) in [
        ("grep.lineNumber", "true"),
        ("grep.column", "true"),
        ("grep.heading", "true"),
        ("grep.break", "true"),
        ("color.grep", "always"),
        ("color.ui", "always"),
    ] {
        git_in(&repo, &["config", k, v]);
    }

    // Seed bracketed [id] file with match on line 77, binary file (NUL byte), and symbol files
    let padded_route = format!(
        "{}export const h = () => obsoleteRealToken();\n",
        "\n".repeat(76)
    );
    write_lf(&repo.join("app/routes/[id]/handler.ts"), &padded_route);
    let bin_path = repo.join("assets/bin_ref.rs");
    fs::create_dir_all(bin_path.parent().unwrap()).unwrap();
    fs::write(
        &bin_path,
        b"// header\n\x00\x01obsoleteBinaryOnly removed_bin_ref();\n",
    )
    .unwrap();
    write_lf(
        &repo.join("src/f04_syms.rs"),
        "pub fn removed_bin_ref() {}\npub fn keep_f04() {}\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-q", "-m", "seed f04 fixtures"]);
    let base_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    // Modify working tree: remove removed_bin_ref, add two internal helpers (one called, one orphan)
    write_lf(
        &repo.join("src/f04_syms.rs"),
        "fn f04_used_helper() {}\nfn f04_orphan_helper() {}\npub fn keep_f04() { f04_used_helper(); }\n",
    );

    // 1. mechanical-check --obsoletes in working tree with line-number token "77" (must NOT false-positive on line 77 metadata)
    let (mc_wt_c, mc_wt_o, mc_wt_e) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--allowed-paths",
        "src/f04_syms.rs",
        "--obsoletes",
        "77,obsoleteRealToken,obsoleteBinaryOnly",
    ]);
    assert_eq!(
        mc_wt_c, 2,
        "expected obsolete hits in WT: {mc_wt_o}\n{mc_wt_e}"
    );
    assert!(
        mc_wt_o.contains("obsoleteRealToken(1f)") && mc_wt_o.contains("obsoleteBinaryOnly(1f)"),
        "expected both text [id] and binary obsolete hits in WT: {mc_wt_o}"
    );
    assert!(
        !mc_wt_o.contains("77("),
        "line-number token '77' must not false-positive from grep.lineNumber/column metadata: {mc_wt_o}"
    );

    // 2. symbol-check in working tree catches binary dangling_ref and accurate orphan_internal vs used helper
    let (sc_wt_c, sc_wt_o, sc_wt_e) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base_sha,
    ]);
    assert_eq!(
        sc_wt_c, 2,
        "expected dangling binary ref in WT: {sc_wt_o}\n{sc_wt_e}"
    );
    assert!(
        sc_wt_o.contains("dangling_refs=removed_bin_ref(1f)"),
        "expected removed_bin_ref(1f): {sc_wt_o}"
    );
    assert!(
        sc_wt_o.contains("orphan_internal=src/f04_syms.rs:f04_orphan_helper"),
        "expected only f04_orphan_helper in orphan_internal: {sc_wt_o}"
    );
    assert!(
        !sc_wt_o.contains("f04_used_helper"),
        "f04_used_helper called twice must not be orphan: {sc_wt_o}"
    );

    // 3. Commit and re-verify commit-scoped (--target-ref HEAD) parsing for both mechanical-check and symbol-check
    git_in(&repo, &["add", "src/f04_syms.rs"]);
    git_in(&repo, &["commit", "-q", "-m", "commit f04 change"]);

    let (mc_hd_c, mc_hd_o, mc_hd_e) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base_sha,
        "--target-ref",
        "HEAD",
        "--allowed-paths",
        "src/f04_syms.rs",
        "--obsoletes",
        "77,obsoleteRealToken,obsoleteBinaryOnly",
    ]);
    assert_eq!(
        mc_hd_c, 2,
        "expected obsolete hits at HEAD: {mc_hd_o}\n{mc_hd_e}"
    );
    assert!(
        mc_hd_o.contains("obsoleteRealToken(1f)") && mc_hd_o.contains("obsoleteBinaryOnly(1f)"),
        "expected both text [id] and binary obsolete hits at HEAD: {mc_hd_o}"
    );
    assert!(
        !mc_hd_o.contains("77("),
        "line-number token '77' must not false-positive at HEAD: {mc_hd_o}"
    );

    let (sc_hd_c, sc_hd_o, sc_hd_e) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r_str,
        "--base-sha",
        &base_sha,
        "--target-ref",
        "HEAD",
    ]);
    assert_eq!(
        sc_hd_c, 2,
        "expected dangling binary ref at HEAD: {sc_hd_o}\n{sc_hd_e}"
    );
    assert!(
        sc_hd_o.contains("dangling_refs=removed_bin_ref(1f)"),
        "expected removed_bin_ref(1f) at HEAD: {sc_hd_o}"
    );
    assert!(
        sc_hd_o.contains("orphan_internal=src/f04_syms.rs:f04_orphan_helper")
            && !sc_hd_o.contains("f04_used_helper"),
        "expected accurate orphan_internal at HEAD: {sc_hd_o}"
    );
}

#[test]
fn verify_run_bounded_single_line_and_byte_budget_preserves_raw_log() {
    let tmp = TempDirGuard::new("verify-bounded-cli");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(&repo.join("src/a.ts"), "export const a = 1;\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed"]);
    let r_str = repo.to_str().unwrap();

    // 1. 64KB single-line failure is bounded in CLI output while preserving full raw .log on disk.
    let single_rec = canonical_test_artifact(&repo, "evidence/single64k.verify");
    let single_cmd = if cfg!(windows) {
        "[Console]::Out.WriteLine(('error: ' + ('x' * 65536))); exit 2"
    } else {
        "awk 'BEGIN{s=\"error: \"; for(i=0;i<65536;i++) s=s \"x\"; print s}'; exit 2"
    };
    let (sc, sout, serr) = raw_run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        single_cmd,
        "--receipt-path",
        &single_rec,
        "--task-id",
        "TSINGLE",
    ]);
    assert_eq!(sc, 1, "single 64KB fail must exit 1: {sout}\n{serr}");
    let single_msg = if serr.is_empty() { sout } else { serr };
    assert!(single_msg.contains("VERIFY_FAIL: exit=2 "), "{single_msg}");
    assert!(single_msg.contains("excerpt_bytes="), "{single_msg}");
    assert!(single_msg.contains("raw_bytes="), "{single_msg}");
    assert!(single_msg.contains("...[truncated "), "{single_msg}");
    assert!(single_msg.contains("B omitted; full log:"), "{single_msg}");
    assert!(
        single_msg.len() <= 8192 + 512,
        "CLI failure output exceeded bound: {} B",
        single_msg.len()
    );
    for line in single_msg.lines().skip(1) {
        assert!(
            line.len() <= 512,
            "excerpt line exceeded 512 B: {} B",
            line.len()
        );
    }
    let single_log = fs::read_to_string(format!("{single_rec}.log")).expect("read raw log");
    assert!(
        single_log.len() >= 65_536,
        "raw log was truncated: {} B",
        single_log.len()
    );

    // 2. <=35 lines exceeding 8192 total bytes still triggers byte-budget bounding & preserves raw log.
    let wide_rec = canonical_test_artifact(&repo, "evidence/wide30.verify");
    let wide_cmd = if cfg!(windows) {
        "0..24 | ForEach-Object { if ($_ -eq 12) { 'error: middle failure ' + ('d' * 430) } else { ('line-' + $_ + ' ' + ('w' * 440)) } }; 'final tail summary'; exit 3"
    } else {
        "awk 'BEGIN{for(i=0;i<25;i++){s=\"\"; for(j=0;j<440;j++) s=s \"w\"; if(i==12) print \"error: middle failure \" s; else print \"line-\" i \" \" s} print \"final tail summary\"}'; exit 3"
    };
    let (wc, wout, werr) = raw_run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r_str,
        "--verify-cmd",
        wide_cmd,
        "--receipt-path",
        &wide_rec,
        "--task-id",
        "TWIDE",
    ]);
    assert_eq!(wc, 1, "wide fail must exit 1: {wout}\n{werr}");
    let wide_msg = if werr.is_empty() { wout } else { werr };
    assert!(wide_msg.contains("VERIFY_FAIL: exit=3 "), "{wide_msg}");
    assert!(wide_msg.contains("error: middle failure"), "{wide_msg}");
    assert!(wide_msg.contains("final tail summary"), "{wide_msg}");
    assert!(wide_msg.contains("B omitted; full log:"), "{wide_msg}");
    let excerpt_only: String = wide_msg.lines().skip(1).collect::<Vec<_>>().join("\n");
    assert!(
        excerpt_only.len() <= 8192,
        "excerpt exceeded 8192 B: {}",
        excerpt_only.len()
    );
    let wide_log = fs::read_to_string(format!("{wide_rec}.log")).expect("read wide raw log");
    assert_eq!(wide_log.lines().count(), 26, "{wide_log}");
}

#[test]
fn context_cache_reuse_from_boundaries_and_fallback() {
    let tmp = TempDirGuard::new("guard-ctx-reuse");
    let repo = tmp.path.join("repo-a");
    clone_seeded_git_repo(&repo);
    write_lf(
        &repo.join("src/contracts/order.ts"),
        "export interface Order { id: string; }\n",
    );
    write_lf(
        &repo.join("src/orders/handler.ts"),
        "export function handleOrder(id: string): string { return id; }\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "init a"]);
    let head_a = git_in(&repo, &["rev-parse", "HEAD"]);
    let r_str = repo.to_str().unwrap();

    let run1_dir = ensure_test_run_dir(&repo, None, "ship");
    let sum_path = run1_dir.join("ctx/sum.md");
    let sum_s = sum_path.to_string_lossy().replace('\\', "/");
    write_lf(&sum_path, "# Iter 1 Summary\n");
    let ctx1_path = run1_dir.join("ctx/iter1.ctx");
    let ctx1_s = ctx1_path.to_string_lossy().replace('\\', "/");

    // 1. --action record --reuse-from must fail closed (CONTEXT_ERROR, exit 1).
    let (rec_bad_c, rec_bad_out, rec_bad_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "record",
        "--cache-path",
        &ctx1_s,
        "--scope-id",
        "rl-iter1",
        "--anchor-paths",
        "src/contracts/order.ts",
        "--reuse-from",
        &ctx1_s,
    ]);
    assert_eq!(rec_bad_c, 1, "{rec_bad_out}\n{rec_bad_err}");
    assert!(
        rec_bad_err.contains("CONTEXT_ERROR:"),
        "{rec_bad_out}\n{rec_bad_err}"
    );

    // Record valid cache in Run 1 (with persisted scope_paths).
    let (rc, rout, rerr) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "record",
        "--cache-path",
        &ctx1_s,
        "--scope-id",
        "rl-iter1",
        "--anchor-paths",
        "src/contracts/order.ts",
        "--scope-paths",
        "src/contracts,src/orders/handler.ts",
        "--summary-ref",
        &sum_s,
        "--graph-index-sha",
        &head_a,
    ]);
    assert_eq!(rc, 0, "{rout}\n{rerr}");
    let ctx1_raw_before = fs::read_to_string(&ctx1_path).unwrap();
    let ctx1_mtime_before = fs::metadata(&ctx1_path).unwrap().modified().unwrap();
    assert!(ctx1_raw_before.contains("scope_paths=src/contracts,src/orders/handler.ts"));
    assert!(ctx1_raw_before.contains("scope_hash="));

    // Create Run 2 in the same repo for cross-run reuse.
    let (nr_c, nr_out, nr_err) = raw_run_b3(&[
        "guard",
        "new-run",
        "--repo-root",
        r_str,
        "--slug",
        "reuse2",
        "--namespace",
        "ship",
    ]);
    assert_eq!(nr_c, 0, "{nr_out}\n{nr_err}");
    let (rr_c, rr_out, rr_err) = raw_run_b3(&[
        "guard",
        "resolve-run",
        "--repo-root",
        r_str,
        "--run-id",
        nr_out.trim(),
        "--namespace",
        "ship",
    ]);
    assert_eq!(rr_c, 0, "{rr_out}\n{rr_err}");
    let run2_dir = Path::new(rr_out.trim());
    let run2_missing = run2_dir
        .join("ctx/iter2.ctx")
        .to_string_lossy()
        .replace('\\', "/");
    let run1_missing = run1_dir
        .join("ctx/missing.ctx")
        .to_string_lossy()
        .replace('\\', "/");

    // 2. Valid cross-run reuse hit returns CONTEXT_REUSE_HIT exit 0 without mutating source cache.
    let reuse_csv = format!("{run1_missing},{ctx1_s}");
    let (hit_c, hit_out, hit_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--cache-path",
        &run2_missing,
        "--reuse-from",
        &reuse_csv,
        "--scope-id",
        "rl-iter1",
        "--anchor-paths",
        "src/contracts/order.ts",
        "--scope-paths",
        "src/contracts/order.ts,src/orders/handler.ts",
    ]);
    assert_eq!(hit_c, 0, "{hit_out}\n{hit_err}");
    assert!(hit_out.starts_with("CONTEXT_REUSE_HIT:"), "{hit_out}");
    assert!(hit_out.contains("reuse_source="), "{hit_out}");
    assert!(hit_out.contains("summary_ref="), "{hit_out}");
    assert!(hit_out.contains("live_lsp_eligible=true"), "{hit_out}");
    assert_eq!(fs::read_to_string(&ctx1_path).unwrap(), ctx1_raw_before);
    assert_eq!(
        fs::metadata(&ctx1_path).unwrap().modified().unwrap(),
        ctx1_mtime_before
    );

    // Also works without --cache-path.
    let (hit2_c, hit2_out, hit2_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--reuse-from",
        &ctx1_s,
        "--scope-id",
        "rl-iter1",
    ]);
    assert_eq!(hit2_c, 0, "{hit2_out}\n{hit2_err}");
    assert!(hit2_out.starts_with("CONTEXT_REUSE_HIT:"), "{hit2_out}");

    // Missing --scope-id and incompatible --scope-paths fail closed with CONTEXT_REUSE_MISS (exit 2).
    let (ns_c, _, ns_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--reuse-from",
        &ctx1_s,
    ]);
    assert_eq!(ns_c, 2, "{ns_err}");
    assert!(ns_err.starts_with("CONTEXT_REUSE_MISS:"), "{ns_err}");
    assert!(ns_err.contains("missing_scope_id"), "{ns_err}");

    let (ws_c, _, ws_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--reuse-from",
        &ctx1_s,
        "--scope-id",
        "rl-iter1",
        "--scope-paths",
        "src",
    ]);
    assert_eq!(ws_c, 2, "{ws_err}");
    assert!(ws_err.starts_with("CONTEXT_REUSE_MISS:"), "{ws_err}");
    assert!(ws_err.contains("scope_paths_mismatch"), "{ws_err}");

    // 3. Dirty watched file (even when --scope-paths omitted) and untracked watched file -> CONTEXT_REUSE_MISS (exit 2).
    write_lf(
        &repo.join("src/orders/handler.ts"),
        "export function handleOrder(id: string): string { return id + '!'; }\n",
    );
    let (dirty_omit_c, _, dirty_omit_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--reuse-from",
        &ctx1_s,
        "--scope-id",
        "rl-iter1",
    ]);
    assert_eq!(dirty_omit_c, 2, "{dirty_omit_err}");
    assert!(
        dirty_omit_err.starts_with("CONTEXT_REUSE_MISS:")
            && dirty_omit_err.contains("scope_changed")
            && dirty_omit_err.contains("watched_dirty"),
        "{dirty_omit_err}"
    );
    let (dirty_c, _, dirty_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--reuse-from",
        &ctx1_s,
        "--scope-id",
        "rl-iter1",
        "--scope-paths",
        "src/contracts/order.ts,src/orders/handler.ts",
    ]);
    assert_eq!(dirty_c, 2, "{dirty_err}");
    assert!(dirty_err.starts_with("CONTEXT_REUSE_MISS:"), "{dirty_err}");
    assert!(dirty_err.contains("watched_dirty"), "{dirty_err}");
    assert!(dirty_err.contains("live_lsp_eligible=true"), "{dirty_err}");
    git_in(&repo, &["checkout", "--", "src/orders/handler.ts"]);

    write_lf(
        &repo.join("src/contracts/new_contract.ts"),
        "export interface NewC { id: string; }\n",
    );
    let (unt_c, _, unt_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--reuse-from",
        &ctx1_s,
        "--scope-id",
        "rl-iter1",
        "--scope-paths",
        "src/contracts",
    ]);
    assert_eq!(unt_c, 2, "{unt_err}");
    assert!(unt_err.starts_with("CONTEXT_REUSE_MISS:"), "{unt_err}");
    assert!(unt_err.contains("watched_dirty"), "{unt_err}");
    fs::remove_file(repo.join("src/contracts/new_contract.ts")).unwrap();

    // 4. Cross-repo path, symlink/junction, malformed cache, and tampered summary -> CONTEXT_REUSE_MISS (exit 2).
    let other_repo = tmp.path.join("repo-b");
    init_fresh_git_repo(&other_repo);
    write_lf(
        &other_repo.join("src/contracts/order.ts"),
        "export interface Order { id: string; }\n",
    );
    git_in(&other_repo, &["add", "."]);
    git_in(&other_repo, &["commit", "-qm", "init b"]);
    let other_head = git_in(&other_repo, &["rev-parse", "HEAD"]);
    let other_run = ensure_test_run_dir(&other_repo, None, "ship");
    let other_ctx = other_run
        .join("ctx/other.ctx")
        .to_string_lossy()
        .replace('\\', "/");
    let (oc, oout, oerr) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        other_repo.to_str().unwrap(),
        "--action",
        "record",
        "--cache-path",
        &other_ctx,
        "--scope-id",
        "rl-iter1",
        "--anchor-paths",
        "src/contracts/order.ts",
        "--graph-index-sha",
        &other_head,
    ]);
    assert_eq!(oc, 0, "{oout}\n{oerr}");
    let (xr_c, _, xr_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--reuse-from",
        &other_ctx,
        "--scope-id",
        "rl-iter1",
    ]);
    assert_eq!(xr_c, 2, "{xr_err}");
    assert!(xr_err.starts_with("CONTEXT_REUSE_MISS:"), "{xr_err}");
    assert!(xr_err.contains("cross_repo_or_invalid_path"), "{xr_err}");

    // Symlink/junction candidate fails closed with CONTEXT_REUSE_MISS (exit 2).
    let outside_ctx = tmp.path.join("outside-reuse");
    fs::create_dir_all(&outside_ctx).unwrap();
    fs::write(outside_ctx.join("esc.ctx"), &ctx1_raw_before).unwrap();
    let junc = run1_dir.join("linked-reuse");
    create_dir_link(&junc, &outside_ctx);
    let esc_s = junc.join("esc.ctx").to_string_lossy().replace('\\', "/");
    let (jc, _, jerr) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--reuse-from",
        &esc_s,
        "--scope-id",
        "rl-iter1",
    ]);
    assert_eq!(jc, 2, "{jerr}");
    assert!(jerr.starts_with("CONTEXT_REUSE_MISS:"), "{jerr}");
    remove_dir_link_only(&junc);

    // Tampered summary_ref fails closed with CONTEXT_REUSE_MISS (exit 2).
    write_lf(&sum_path, "# Tampered\n");
    let (ts_c, _, ts_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--reuse-from",
        &ctx1_s,
        "--scope-id",
        "rl-iter1",
    ]);
    assert_eq!(ts_c, 2, "{ts_err}");
    assert!(ts_err.starts_with("CONTEXT_REUSE_MISS:"), "{ts_err}");
    assert!(ts_err.contains("summary_changed"), "{ts_err}");
    write_lf(&sum_path, "# Iter 1 Summary\n");

    // 5. Stale graph_index_sha emits CONTEXT_REUSE_MISS with graph_stale=true and live_lsp_eligible=true.
    write_lf(&repo.join("docs/notes.md"), "unrelated commit\n");
    git_in(&repo, &["add", "docs/notes.md"]);
    git_in(&repo, &["commit", "-qm", "c2"]);
    let (sg_c, _, sg_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--reuse-from",
        &ctx1_s,
        "--scope-id",
        "rl-iter1",
        "--anchor-paths",
        "src/contracts/order.ts",
    ]);
    assert_eq!(sg_c, 2, "{sg_err}");
    assert!(sg_err.starts_with("CONTEXT_REUSE_MISS:"), "{sg_err}");
    assert!(sg_err.contains("graph_stale=true"), "{sg_err}");
    assert!(sg_err.contains("live_lsp_eligible=true"), "{sg_err}");

    // 6. R003/F02: graph_index_sha=none cache still rejects committed scope_paths change when WT == c0.
    let ctx_ng_path = run2_dir.join("ctx/iter2_nograph.ctx");
    let ctx_ng_s = ctx_ng_path.to_string_lossy().replace('\\', "/");
    let (rc_ng, rout_ng, rerr_ng) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "record",
        "--cache-path",
        &ctx_ng_s,
        "--scope-id",
        "rl-iter1",
        "--anchor-paths",
        "src/contracts/order.ts",
        "--scope-paths",
        "src/contracts,src/orders/handler.ts",
        "--summary-ref",
        &sum_s,
        "--graph-index-sha",
        "none",
    ]);
    assert_eq!(rc_ng, 0, "{rout_ng}\n{rerr_ng}");

    let orig_handler = fs::read_to_string(repo.join("src/orders/handler.ts")).unwrap();
    write_lf(
        &repo.join("src/orders/handler.ts"),
        "export function handleOrder(id: string): string { return id + ':v2'; }\n",
    );
    git_in(&repo, &["add", "src/orders/handler.ts"]);
    git_in(&repo, &["commit", "-qm", "c3-handler"]);
    // Revert unstaged WT back to old content while HEAD contains c3-handler.
    write_lf(&repo.join("src/orders/handler.ts"), &orig_handler);
    let (wtr_c, _, wtr_err) = run_b3(&[
        "guard",
        "context-cache",
        "--repo-root",
        r_str,
        "--action",
        "check",
        "--reuse-from",
        &ctx_ng_s,
        "--scope-id",
        "rl-iter1",
        "--anchor-paths",
        "src/contracts/order.ts",
        "--scope-paths",
        "src/contracts/order.ts,src/orders/handler.ts",
    ]);
    assert_eq!(wtr_c, 2, "{wtr_err}");
    assert!(wtr_err.starts_with("CONTEXT_REUSE_MISS:"), "{wtr_err}");
    assert!(wtr_err.contains("watched_dirty"), "{wtr_err}");
}

#[test]
fn v24_adaptive_verify_scope_recommendation_and_auto_reuse() {
    let tmp = TempDirGuard::new("v24-adaptive-verify");
    let repo = tmp.path.join("repo");
    let base = common::init_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // 1. Localized single-file non-contract edit -> scoped (localized_scope)
    write_lf(
        &repo.join("src/math/add.ts"),
        "export const add = (a: number, b: number) => a + b;\n",
    );
    let (c1, out1, err1) = run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c1, 0, "{out1}\n{err1}");
    assert!(out1.contains("recommended_verify_scope=scoped\n"), "{out1}");
    assert!(
        out1.contains("verify_scope_reason=localized_scope"),
        "{out1}"
    );

    // 2. Shared contract change -> escalates to full (shared_contract_change)
    write_lf(
        &repo.join("src/contracts/order.ts"),
        "export interface Order { id: string }\n",
    );
    let (c2, out2, err2) = run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c2, 0, "{out2}\n{err2}");
    assert!(out2.contains("recommended_verify_scope=full\n"), "{out2}");
    assert!(
        out2.contains("verify_scope_reason=shared_contract_change"),
        "{out2}"
    );

    // 3. Manifest/lockfile change (including bun.lockb) -> escalates to full (manifest_or_config_change) even if NOISE_ONLY
    fs::remove_file(repo.join("src/math/add.ts")).unwrap();
    fs::remove_file(repo.join("src/contracts/order.ts")).unwrap();
    write_lf(&repo.join("bun.lockb"), "lock v1\n");
    let (c3, out3, err3) = run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c3, 0, "{out3}\n{err3}");
    assert!(out3.contains("size_class=NOISE_ONLY\n"), "{out3}");
    assert!(out3.contains("recommended_verify_scope=full\n"), "{out3}");
    assert!(
        out3.contains("verify_scope_reason=manifest_or_config_change"),
        "{out3}"
    );

    // 3b. Multi-module (>=3) non-13-ext code change (.kt) -> escalates to full (multi_module_code_change)
    fs::remove_file(repo.join("bun.lockb")).unwrap();
    write_lf(&repo.join("mod_a/a.kt"), "fun a() = 1\n");
    write_lf(&repo.join("mod_b/b.kt"), "fun b() = 2\n");
    write_lf(&repo.join("mod_c/c.kt"), "fun c() = 3\n");
    let (c3b, out3b, err3b) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c3b, 0, "{out3b}\n{err3b}");
    assert!(out3b.contains("recommended_verify_scope=full\n"), "{out3b}");
    assert!(
        out3b.contains("verify_scope_reason=multi_module_code_change"),
        "{out3b}"
    );

    // 3c. CRITICAL risk path -> escalates to full (critical_risk)
    fs::remove_file(repo.join("mod_a/a.kt")).unwrap();
    fs::remove_file(repo.join("mod_b/b.kt")).unwrap();
    fs::remove_file(repo.join("mod_c/c.kt")).unwrap();
    write_lf(
        &repo.join("src/auth/login.ts"),
        "export const login = () => true;\n",
    );
    let (c3c, out3c, err3c) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c3c, 0, "{out3c}\n{err3c}");
    assert!(out3c.contains("risk_level=CRITICAL\n"), "{out3c}");
    assert!(out3c.contains("recommended_verify_scope=full\n"), "{out3c}");
    assert!(
        out3c.contains("verify_scope_reason=critical_risk"),
        "{out3c}"
    );

    // 3d. F01: Tracked source inside a discovery-noise dir (e.g. target/custom.rs with auth content,
    //     or node_modules/vendor/auth.js) MUST remain in review_files, undergo content-based risk
    //     scanning, trigger CRITICAL + mandatory b3-security-reviewer, and escalate verify scope.
    fs::remove_file(repo.join("src/auth/login.ts")).unwrap();
    write_lf(&repo.join("docs/readme.md"), "# note\n");
    write_lf(
        &repo.join("target/custom_helper.rs"),
        "pub fn check_session(token: &str) { let _ = jwt.verify(token); }\n",
    );
    let (c3d, out3d, err3d) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c3d, 0, "{out3d}\n{err3d}");
    assert!(
        out3d.contains("review_files=") && out3d.contains("target/custom_helper.rs"),
        "F01: tracked source under target/ must remain in review_files: {out3d}"
    );
    assert!(
        out3d.contains("risk_level=CRITICAL\n")
            && out3d.contains("b3-security-reviewer")
            && out3d.contains("recommended_verify_scope=full\n"),
        "F01: content-based risk scan on tracked target/custom_helper.rs must trigger CRITICAL + b3-security-reviewer + full: {out3d}"
    );
    fs::remove_file(repo.join("target/custom_helper.rs")).unwrap();
    // Noise artifact (.min.js) under auth/ alongside benign doc must be promoted into review_files
    // and preserve CRITICAL & specialist across `diff-scope` and `review-inventory` (F01/R2/SEC-01R),
    // AND executable noise with dangerous content (`eval(`) under a neutral path (`src/util/x.min.js`)
    // even as the SOLE changed file must be promoted into review_files + review-ledger units (never NOISE_ONLY).
    write_lf(&repo.join("src/auth/bundle.min.js"), "var a=1;\n");
    let (c3e, out3e, err3e) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c3e, 0, "{out3e}\n{err3e}");
    assert!(
        out3e.contains("review_files=")
            && out3e.contains("src/auth/bundle.min.js")
            && out3e.contains("noise_files=none")
            && out3e.contains("risk_level=CRITICAL\n")
            && out3e.contains("b3-security-reviewer")
            && out3e.contains("recommended_verify_scope=full\n"),
        "F01/SEC-01R: CRITICAL noise artifact must promote to review_files + preserve specialist + full: {out3e}"
    );
    let (c3inv, out3inv, err3inv) = run_b3(&[
        "guard",
        "review-inventory",
        "--repo-root",
        r,
        "--base-sha",
        &base,
    ]);
    assert_eq!(c3inv, 0, "{out3inv}\n{err3inv}");
    assert!(
        out3inv.contains("risk_level=CRITICAL\n")
            && out3inv.contains("b3-security-reviewer")
            && out3inv.contains("src/auth/bundle.min.js"),
        "R2/SEC-01R: review-inventory must assign CRITICAL noise artifact to review unit + specialist: {out3inv}"
    );
    fs::remove_file(repo.join("src/auth/bundle.min.js")).unwrap();
    fs::remove_file(repo.join("docs/readme.md")).unwrap();
    write_lf(
        &repo.join("src/util/x.min.js"),
        "function run(u){return eval(u);}\n",
    );
    let (c3f, out3f, err3f) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c3f, 0, "{out3f}\n{err3f}");
    assert!(
        out3f.contains("review_files=src/util/x.min.js")
            && out3f.contains("noise_files=none")
            && !out3f.contains("size_class=NOISE_ONLY")
            && out3f.contains("risk_level=CRITICAL\n")
            && out3f.contains("b3-security-reviewer")
            && out3f.contains("recommended_verify_scope=full\n"),
        "SEC-01/SEC-01R: sole executable noise file with eval() must promote to review_files + CRITICAL + security specialist + full: {out3f}"
    );
    // Verify `review-ledger init --review-independence INDEPENDENT` + `review-ledger check`
    // rejects unreviewed CRITICAL noise file on unit/specialist/receipt coverage (not independence=UNKNOWN),
    // AND covers tracked/committed `git diff -U0`, non-UTF-8 Latin-1 bytes, and untracked path-flagged noise LOC.
    let sec_ledger = canonical_test_artifact(&repo, "review-loop/ledger.md");
    let (cl_init, ol_init, el_init) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r,
        "--action",
        "init",
        "--ledger-path",
        &sec_ledger,
        "--base-sha",
        &base,
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(cl_init, 0, "{ol_init}\n{el_init}");
    let (cl_chk, ol_chk, el_chk) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r,
        "--action",
        "check",
        "--ledger-path",
        &sec_ledger,
        "--base-sha",
        &base,
    ]);
    assert_ne!(
        cl_chk, 0,
        "SEC-01R-3: review-ledger check must NOT pass on unreviewed CRITICAL executable noise file:\n{ol_chk}\n{el_chk}"
    );
    let combined_chk = format!("{ol_chk}\n{el_chk}");
    assert!(
        !combined_chk.contains("review_independence_unknown_blocks_high_risk")
            && combined_chk.contains("LEDGER_INCOMPLETE"),
        "SEC-01R-3: must fail on unit/specialist/receipt coverage rather than independence=UNKNOWN:\n{combined_chk}"
    );
    let _ = fs::remove_file(&sec_ledger);

    // SEC-01R-1: Non-UTF-8 (Latin-1) untracked executable noise with eval() still triggers CRITICAL promotion.
    fs::remove_file(repo.join("src/util/x.min.js")).unwrap();
    let latin1_js = repo.join("src/util/latin1.min.js");
    fs::create_dir_all(latin1_js.parent().unwrap()).unwrap();
    fs::write(
        &latin1_js,
        b"// \xff latin1\nfunction run(u){return eval(u);}\n",
    )
    .unwrap();
    let (c3l, out3l, err3l) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c3l, 0, "{out3l}\n{err3l}");
    assert!(
        out3l.contains("review_files=src/util/latin1.min.js")
            && out3l.contains("risk_level=CRITICAL\n")
            && out3l.contains("b3-security-reviewer"),
        "SEC-01R-1: Latin-1 untracked executable noise with eval() must promote + trigger CRITICAL: {out3l}"
    );
    // Tracked/staged `git diff -U0` path also promotes CRITICAL executable noise.
    git_in(&repo, &["add", "src/util/latin1.min.js"]);
    let (c3t, out3t, err3t) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c3t, 0, "{out3t}\n{err3t}");
    assert!(
        out3t.contains("review_files=src/util/latin1.min.js")
            && out3t.contains("risk_level=CRITICAL\n")
            && out3t.contains("b3-security-reviewer"),
        "SEC-01R-3: tracked executable noise via git diff -U0 must promote + trigger CRITICAL: {out3t}"
    );
    git_in(&repo, &["rm", "-qf", "src/util/latin1.min.js"]);

    // SEC-01R-1a/1b: Binary/NUL executable noise (including filename containing `" and "`) must fail
    // closed as CRITICAL + b3-security-reviewer + full + review_files across untracked AND tracked paths.
    let nul_js = repo.join("src/util/a and b.min.js");
    fs::create_dir_all(nul_js.parent().unwrap()).unwrap();
    fs::write(&nul_js, b"/*\0*/function run(u){return eval(u);}\n").unwrap();
    let (c3nu, out3nu, err3nu) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c3nu, 0, "{out3nu}\n{err3nu}");
    assert!(
        out3nu.contains("review_files=src/util/a and b.min.js")
            && out3nu.contains("risk_level=CRITICAL\n")
            && out3nu.contains("b3-security-reviewer")
            && out3nu.contains("recommended_verify_scope=full\n"),
        "SEC-01R-1a: untracked NUL/binary executable noise must fail closed as CRITICAL + specialist + full: {out3nu}"
    );
    git_in(&repo, &["add", "src/util/a and b.min.js"]);
    let (c3nt, out3nt, err3nt) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c3nt, 0, "{out3nt}\n{err3nt}");
    assert!(
        out3nt.contains("review_files=src/util/a and b.min.js")
            && out3nt.contains("risk_level=CRITICAL\n")
            && out3nt.contains("b3-security-reviewer")
            && out3nt.contains("recommended_verify_scope=full\n"),
        "SEC-01R-1b: tracked NUL/binary executable noise with ' and ' in name must fail closed as CRITICAL + specialist + full: {out3nt}"
    );
    git_in(&repo, &["rm", "-qf", "src/util/a and b.min.js"]);

    // SEC-01R-2: Untracked path-flagged non-exec noise (e.g. src/auth/app.min.css) preserves real LOC count.
    write_lf(
        &repo.join("src/auth/app.min.css"),
        "body{color:red}\n.btn{display:block}\n.hdr{margin:0}\n",
    );
    let (c3c2, out3c2, err3c2) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(c3c2, 0, "{out3c2}\n{err3c2}");
    assert!(
        out3c2.contains("review_files=src/auth/app.min.css")
            && out3c2.contains("lines=3\n")
            && out3c2.contains("risk_level=CRITICAL\n"),
        "SEC-01R-2: untracked path-flagged noise file must preserve real line count upon promotion: {out3c2}"
    );
    fs::remove_file(repo.join("src/auth/app.min.css")).unwrap();

    // 4. verify-run --reuse-from auto reuses compatible fresh sibling receipt, skips corrupt sibling,
    //    and fails closed (re-runs) on scope upgrade, command mismatch, or mutated source.
    write_lf(&repo.join("src/app.rs"), "pub fn ok() -> i32 { 1 }\n");
    git_in(&repo, &["add", "src/app.rs"]);
    git_in(&repo, &["commit", "-qm", "add app"]);

    let t1_rec = canonical_test_artifact(&repo, "evidence/T001.verify");
    let t1_log = canonical_test_artifact(&repo, "logs/T001.log");
    let corrupt_rec = canonical_test_artifact(&repo, "evidence/000-corrupt.verify");
    write_lf(Path::new(&corrupt_rec), "corrupt_non_kv_garbage\n");

    let t2_rec = canonical_test_artifact(&repo, "evidence/T002.verify");
    let t2_log = canonical_test_artifact(&repo, "logs/T002.log");
    let t3_rec = canonical_test_artifact(&repo, "evidence/T003.verify");
    let t3_log = canonical_test_artifact(&repo, "logs/T003.log");

    // Seed a SCOPED receipt first; asking --scope full must NOT reuse scoped receipt!
    let (vr0, vout0, verr0) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T000",
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/app.rs",
        "--receipt-path",
        &t3_rec,
        "--log-path",
        &t3_log,
        "--verify-cmd",
        "echo verify_ok_v24",
    ]);
    assert_eq!(vr0, 0, "{vout0}\n{verr0}");

    // Asking --scope full with --reuse-from auto must fail closed on scoped T003.verify and run fresh!
    let (vr1, vout1, verr1) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T001",
        "--scope",
        "full",
        "--receipt-path",
        &t1_rec,
        "--log-path",
        &t1_log,
        "--reuse-from",
        "auto",
        "--verify-cmd",
        "echo verify_ok_v24",
    ]);
    assert_eq!(vr1, 0, "{vout1}\n{verr1}");
    assert!(
        vout1.starts_with("VERIFY_PASS:"),
        "scoped sibling must never satisfy --scope full: {vout1}"
    );

    // T002 asks for scoped verification on src/app.rs with --reuse-from auto -> must reuse FULL T001.verify (or T003.verify)!
    let (vr2, vout2, verr2) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T002",
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/app.rs",
        "--receipt-path",
        &t2_rec,
        "--log-path",
        &t2_log,
        "--reuse-from",
        "auto",
        "--verify-cmd",
        "echo verify_ok_v24",
    ]);
    assert_eq!(vr2, 0, "{vout2}\n{verr2}");
    assert!(
        vout2.starts_with("VERIFY_REUSED:") && vout2.contains("T001.verify"),
        "expected auto reuse from sibling T001.verify: {vout2}"
    );

    // Command mismatch must fail closed and run fresh!
    let (vr_cmd, vout_cmd, verr_cmd) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T002",
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/app.rs",
        "--receipt-path",
        &t2_rec,
        "--log-path",
        &t2_log,
        "--reuse-from",
        "auto",
        "--verify-cmd",
        "echo verify_different_cmd",
    ]);
    assert_eq!(vr_cmd, 0, "{vout_cmd}\n{verr_cmd}");
    assert!(
        vout_cmd.starts_with("VERIFY_PASS:"),
        "different command must not reuse sibling receipt: {vout_cmd}"
    );

    // Mutate src/app.rs -> --reuse-from auto MUST fail closed on stale siblings and execute fresh!
    write_lf(&repo.join("src/app.rs"), "pub fn ok() -> i32 { 2 }\n");
    let (vr3, vout3, verr3) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T002",
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/app.rs",
        "--receipt-path",
        &t2_rec,
        "--log-path",
        &t2_log,
        "--reuse-from",
        "auto",
        "--verify-cmd",
        "echo verify_ok_v24",
    ]);
    assert_eq!(vr3, 0, "{vout3}\n{verr3}");
    assert!(
        vout3.starts_with("VERIFY_PASS:"),
        "mutated file must not reuse stale sibling receipt: {vout3}"
    );
}

#[test]
fn f08_delta_review_preserves_critical_noise_across_risk_transitions() {
    let tmp = TempDirGuard::new("f08-delta-noise");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&repo).unwrap();
    git_in(&repo, &["init", "-q"]);
    git_in(&repo, &["config", "user.name", "Test"]);
    git_in(&repo, &["config", "user.email", "t@t.com"]);
    write_lf(&repo.join("src/util/x.min.js"), "var a = 1;\n");
    write_lf(&repo.join("src/util/benign.min.js"), "var b = 1;\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "base"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    let r = repo.to_str().unwrap();

    let snapshot = || -> String {
        let (c, out, err) = run_b3(&["guard", "snapshot", "--repo-root", r]);
        assert_eq!(c, 0, "snapshot failed: {out}\n{err}");
        out.trim().to_string()
    };

    // 1. Benign -> CRITICAL noise in delta: preserved in both review_files and delta_files.
    write_lf(&repo.join("src/util/benign.min.js"), "var b = 2;\n");
    let snap_benign = snapshot();
    write_lf(
        &repo.join("src/util/x.min.js"),
        "var a = 1;\nfunction run(u){return eval(u);}\n// v1\n",
    );
    let (c1, out1, err1) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--prev-sha",
        &snap_benign,
    ]);
    assert_eq!(c1, 0, "{out1}\n{err1}");
    assert!(
        out1.contains("review_files=src/util/x.min.js\n")
            && out1.contains("delta_files=src/util/x.min.js\n")
            && out1.contains("risk_level=CRITICAL\n")
            && out1.contains("b3-security-reviewer")
            && out1.contains("recommended_verify_scope=full\n"),
        "F08(1) benign->CRITICAL noise must be preserved in delta_files: {out1}"
    );

    // 2. CRITICAL -> CRITICAL with only a benign line edited in delta: still preserved in delta_files.
    let snap_crit = snapshot();
    write_lf(
        &repo.join("src/util/x.min.js"),
        "var a = 1;\nfunction run(u){return eval(u);}\n// v2\n",
    );
    let (c2, out2, err2) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--prev-sha",
        &snap_crit,
    ]);
    assert_eq!(c2, 0, "{out2}\n{err2}");
    assert!(
        out2.contains("review_files=src/util/x.min.js\n")
            && out2.contains("delta_files=src/util/x.min.js\n")
            && out2.contains("risk_level=CRITICAL\n"),
        "F08(2) retained CRITICAL noise touched on benign line must stay in delta_files: {out2}"
    );

    // 3. CRITICAL -> downgraded benign-looking noise (e.g. `eval(` replaced with `Function(` while still
    //    changed vs base): MUST stay promoted in review_files + delta_files + CRITICAL + specialist + full!
    let snap_before_fix = snapshot();
    write_lf(
        &repo.join("src/util/x.min.js"),
        "function run(u){return Function(u)();}\n",
    );
    let (c3, out3, err3) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--prev-sha",
        &snap_before_fix,
    ]);
    assert_eq!(c3, 0, "{out3}\n{err3}");
    assert!(
        !out3.contains("size_class=NOISE_ONLY\n")
            && out3.contains("review_files=src/util/x.min.js\n")
            && out3.contains("delta_files=src/util/x.min.js\n")
            && !out3.contains("delta_files=src/util/benign.min.js")
            && out3.contains("risk_level=CRITICAL\n")
            && out3.contains("b3-security-reviewer")
            && out3.contains("recommended_verify_scope=full\n"),
        "F08(3)/SEC-01 downgraded CRITICAL->noise must remain in review_files & delta_files with CRITICAL/specialist/full: {out3}"
    );

    // 3b. CRITICAL noise reverted completely to base while another benign noise file remains changed:
    //     MUST emit CLEAN_AFTER_FIX (never NOISE_ONLY) + CRITICAL + b3-security-reviewer + full!
    write_lf(
        &repo.join("src/util/x.min.js"),
        "function run(u){return eval(u);}\n",
    );
    let snap_before_revert_with_noise = snapshot();
    write_lf(&repo.join("src/util/x.min.js"), "var a = 1;\n");
    let (c3b, out3b, err3b) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--prev-sha",
        &snap_before_revert_with_noise,
    ]);
    assert_eq!(c3b, 0, "{out3b}\n{err3b}");
    assert!(
        out3b.contains("size_class=CLEAN_AFTER_FIX\n")
            && out3b.contains("noise_files=src/util/benign.min.js\n")
            && out3b.contains("delta_files=src/util/x.min.js\n")
            && out3b.contains("risk_level=CRITICAL\n")
            && out3b.contains("b3-security-reviewer")
            && out3b.contains("recommended_verify_scope=full\n"),
        "F08(3b)/SEC-01 reverted CRITICAL noise alongside remaining benign noise must not downgrade to NOISE_ONLY/LOW: {out3b}"
    );

    // 4. CRITICAL -> reverted completely to base (CLEAN_AFTER_FIX): must NOT return EMPTY_DIFF and must preserve CRITICAL risk!
    write_lf(&repo.join("src/util/benign.min.js"), "var b = 1;\n");
    write_lf(
        &repo.join("src/util/x.min.js"),
        "function run(u){return eval(u);}\n",
    );
    let snap_before_revert = snapshot();
    write_lf(&repo.join("src/util/x.min.js"), "var a = 1;\n");
    let (c4, out4, err4) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--prev-sha",
        &snap_before_revert,
    ]);
    assert_eq!(
        c4, 0,
        "F08(4) reverted CRITICAL noise must be CLEAN_AFTER_FIX, not EMPTY_DIFF: {out4}\n{err4}"
    );
    assert!(
        out4.contains("size_class=CLEAN_AFTER_FIX\n")
            && out4.contains("delta_files=src/util/x.min.js\n")
            && out4.contains("risk_level=CRITICAL\n")
            && out4.contains("b3-security-reviewer")
            && out4.contains("recommended_verify_scope=full\n"),
        "F08(4) CLEAN_AFTER_FIX must retain CRITICAL noise delta + security specialist + full verify scope: {out4}"
    );

    // 5. Binary/NUL executable noise added in delta fails closed as CRITICAL and stays in delta_files.
    let snap_clean = snapshot();
    fs::write(repo.join("src/util/x.min.js"), b"/*\0*/var x=1;\n").unwrap();
    let (c5, out5, err5) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--prev-sha",
        &snap_clean,
    ]);
    assert_eq!(c5, 0, "{out5}\n{err5}");
    assert!(
        out5.contains("review_files=src/util/x.min.js\n")
            && out5.contains("delta_files=src/util/x.min.js\n")
            && out5.contains("risk_level=CRITICAL\n")
            && out5.contains("b3-security-reviewer"),
        "F08(5) binary/NUL executable noise in delta must fail closed in delta_files: {out5}"
    );

    // 6. Benign non-CRITICAL noise edited in delta stays excluded from delta_files.
    write_lf(&repo.join("src/util/x.min.js"), "var a = 1;\n");
    let snap_clean2 = snapshot();
    write_lf(&repo.join("src/util/benign.min.js"), "var b = 3;\n");
    let (c6, out6, err6) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--prev-sha",
        &snap_clean2,
    ]);
    assert_eq!(c6, 0, "{out6}\n{err6}");
    assert!(
        out6.contains("size_class=NOISE_ONLY\n")
            && out6.contains("noise_files=src/util/benign.min.js\n")
            && out6.contains("delta_files=none\n"),
        "F08(6) benign noise must remain excluded from delta_files: {out6}"
    );
}

#[test]
fn f13_delta_manifest_lockfile_and_contract_changes_preserve_full_verify_scope() {
    let tmp = TempDirGuard::new("f13-delta-verify-scope");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&repo).unwrap();
    git_in(&repo, &["init", "-q"]);
    git_in(&repo, &["config", "user.name", "Test"]);
    git_in(&repo, &["config", "user.email", "t@t.com"]);
    write_lf(
        &repo.join("package.json"),
        "{\"name\":\"app\",\"version\":\"1.0.0\"}\n",
    );
    write_lf(&repo.join("bun.lockb"), "lock v0\n");
    write_lf(&repo.join("package-lock.json"), "{\"lockfileVersion\":3}\n");
    write_lf(
        &repo.join("src/contracts/order.ts"),
        "export interface Order { id: string }\n",
    );
    write_lf(&repo.join("docs/readme.md"), "# docs v0\n");
    write_lf(
        &repo.join("src/math/add.ts"),
        "export const add = (a: number, b: number) => a + b;\n",
    );
    write_lf(&repo.join("src/util/benign.min.js"), "var b = 1;\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "base"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    let r = repo.to_str().unwrap();

    let snapshot = || -> String {
        let (c, out, err) = run_b3(&["guard", "snapshot", "--repo-root", r]);
        assert_eq!(c, 0, "snapshot failed: {out}\n{err}");
        out.trim().to_string()
    };

    // 1. Reverted manifest (`package.json`) alone -> CLEAN_AFTER_FIX + full (`manifest_or_config_change`).
    write_lf(
        &repo.join("package.json"),
        "{\"name\":\"app\",\"version\":\"1.0.1-rc1\"}\n",
    );
    let snap_pkg = snapshot();
    write_lf(
        &repo.join("package.json"),
        "{\"name\":\"app\",\"version\":\"1.0.0\"}\n",
    );
    let (c1, out1, err1) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--prev-sha",
        &snap_pkg,
    ]);
    assert_eq!(c1, 0, "{out1}\n{err1}");
    assert!(
        out1.contains("size_class=CLEAN_AFTER_FIX\n")
            && out1.contains("delta_files=package.json\n")
            && out1.contains("recommended_verify_scope=full\n")
            && out1.contains("verify_scope_reason=manifest_or_config_change"),
        "F13(1): reverted package.json alone must preserve full verify scope: {out1}"
    );

    // 2. Reverted manifest (`package.json`) alongside benign doc diff -> full (`manifest_or_config_change`).
    write_lf(&repo.join("docs/readme.md"), "# docs v1 updated\n");
    write_lf(
        &repo.join("package.json"),
        "{\"name\":\"app\",\"version\":\"1.0.2-rc1\"}\n",
    );
    let snap_pkg_doc = snapshot();
    write_lf(
        &repo.join("package.json"),
        "{\"name\":\"app\",\"version\":\"1.0.0\"}\n",
    );
    let (c2, out2, err2) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--prev-sha",
        &snap_pkg_doc,
    ]);
    assert_eq!(c2, 0, "{out2}\n{err2}");
    assert!(
        out2.contains("review_files=docs/readme.md\n")
            && out2.contains("delta_files=package.json\n")
            && out2.contains("recommended_verify_scope=full\n")
            && out2.contains("verify_scope_reason=manifest_or_config_change"),
        "F13(2): reverted package.json alongside docs must preserve full verify scope: {out2}"
    );
    write_lf(&repo.join("docs/readme.md"), "# docs v0\n");

    // 3. Reverted lockfile (`bun.lockb`) alone -> CLEAN_AFTER_FIX (NOT EMPTY_DIFF!) + delta_files + full.
    write_lf(&repo.join("bun.lockb"), "lock v1-changed\n");
    let snap_lock = snapshot();
    write_lf(&repo.join("bun.lockb"), "lock v0\n");
    let (c3, out3, err3) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--prev-sha",
        &snap_lock,
    ]);
    assert_eq!(
        c3, 0,
        "F13(3): reverted lockfile alone must not be EMPTY_DIFF: {out3}\n{err3}"
    );
    assert!(
        out3.contains("size_class=CLEAN_AFTER_FIX\n")
            && out3.contains("delta_files=bun.lockb\n")
            && out3.contains("recommended_verify_scope=full\n")
            && out3.contains("verify_scope_reason=manifest_or_config_change"),
        "F13(3): reverted bun.lockb alone must remain visible in delta_files and preserve full verify scope: {out3}"
    );

    // 4. Reverted lockfile (`package-lock.json`) alongside localized source edit -> delta_files + full.
    write_lf(
        &repo.join("src/math/add.ts"),
        "export const add = (a: number, b: number) => a + b + 0;\n",
    );
    write_lf(
        &repo.join("package-lock.json"),
        "{\"lockfileVersion\":4,\"changed\":true}\n",
    );
    let snap_lock_src = snapshot();
    write_lf(&repo.join("package-lock.json"), "{\"lockfileVersion\":3}\n");
    let (c4, out4, err4) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--prev-sha",
        &snap_lock_src,
    ]);
    assert_eq!(c4, 0, "{out4}\n{err4}");
    assert!(
        out4.contains("review_files=src/math/add.ts\n")
            && out4.contains("delta_files=package-lock.json\n")
            && out4.contains("recommended_verify_scope=full\n")
            && out4.contains("verify_scope_reason=manifest_or_config_change"),
        "F13(4): reverted package-lock.json alongside localized code must stay visible in delta_files and preserve full verify scope: {out4}"
    );
    write_lf(
        &repo.join("src/math/add.ts"),
        "export const add = (a: number, b: number) => a + b;\n",
    );

    // 5. Reverted shared contract (`src/contracts/order.ts`) alone AND alongside benign doc -> full (`shared_contract_change`).
    write_lf(
        &repo.join("src/contracts/order.ts"),
        "export interface Order { id: string; total: number }\n",
    );
    let snap_contract = snapshot();
    write_lf(
        &repo.join("src/contracts/order.ts"),
        "export interface Order { id: string }\n",
    );
    let (c5a, out5a, err5a) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--prev-sha",
        &snap_contract,
    ]);
    assert_eq!(c5a, 0, "{out5a}\n{err5a}");
    assert!(
        out5a.contains("size_class=CLEAN_AFTER_FIX\n")
            && out5a.contains("delta_files=src/contracts/order.ts\n")
            && out5a.contains("recommended_verify_scope=full\n")
            && out5a.contains("verify_scope_reason=shared_contract_change"),
        "F13(5a): reverted shared contract alone must preserve full verify scope: {out5a}"
    );

    write_lf(&repo.join("docs/readme.md"), "# docs v2\n");
    let (c5b, out5b, err5b) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--prev-sha",
        &snap_contract,
    ]);
    assert_eq!(c5b, 0, "{out5b}\n{err5b}");
    assert!(
        out5b.contains("review_files=docs/readme.md\n")
            && out5b.contains("delta_files=docs/readme.md,src/contracts/order.ts\n")
            && out5b.contains("recommended_verify_scope=full\n")
            && out5b.contains("verify_scope_reason=shared_contract_change"),
        "F13(5b): reverted shared contract alongside docs must preserve full verify scope: {out5b}"
    );
    write_lf(&repo.join("docs/readme.md"), "# docs v0\n");

    // 6. Benign non-manifest noise (`src/util/benign.min.js`) reverted alone still returns EMPTY_DIFF (exit 2).
    write_lf(&repo.join("src/util/benign.min.js"), "var b = 222;\n");
    let snap_benign = snapshot();
    write_lf(&repo.join("src/util/benign.min.js"), "var b = 1;\n");
    let (c6, _, err6) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--prev-sha",
        &snap_benign,
    ]);
    assert_eq!(
        c6, 2,
        "F13(6): benign non-manifest noise revert alone stays EMPTY_DIFF: {err6}"
    );
    assert!(err6.contains("EMPTY_DIFF"), "{err6}");
}

#[test]
fn v241_unit1_ledger_case_insensitive_findings_budget_and_non_utf8_untracked_guards() {
    let tmp = TempDirGuard::new("v241-u1-guards");
    let repo = tmp.path.join("repo");
    fs::create_dir_all(&repo).unwrap();
    git_in(&repo, &["init", "-q"]);
    git_in(&repo, &["config", "user.name", "Test"]);
    git_in(&repo, &["config", "user.email", "t@t.com"]);
    write_lf(&repo.join("src/app.rs"), "pub fn v() -> i32 { 1 }\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "base"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    let r = repo.to_str().unwrap();

    // A5: Untracked non-UTF-8 SQL/JS files must NOT silently bypass scope/mechanical risk checks.
    fs::create_dir_all(repo.join("migrations")).unwrap();
    fs::write(
        repo.join("migrations/001.sql"),
        b"-- \xe9 latin1 comment\nDROP TABLE users;\n",
    )
    .unwrap();
    let (ds_c, ds_out, ds_err) =
        run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(ds_c, 0, "{ds_out}\n{ds_err}");
    assert!(
        ds_out.contains("risk_level=CRITICAL\n") && ds_out.contains("lines=2\n"),
        "A5: untracked non-UTF-8 SQL with DROP TABLE must trigger CRITICAL and real LOC: {ds_out}"
    );
    let (mc_c, mc_out, mc_err) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--allowed-paths",
        "migrations/001.sql",
    ]);
    assert_eq!(mc_c, 2, "A5: mechanical-check must catch DROP TABLE in untracked non-UTF-8 file: {mc_out}\n{mc_err}");
    assert!(
        format!("{mc_out}\n{mc_err}").contains("destructive_sql:migrations/001.sql:2"),
        "{mc_out}\n{mc_err}"
    );
    fs::remove_file(repo.join("migrations/001.sql")).unwrap();

    // A1 + A8: Lowercase unresolved finding tag (`R001:open(P0)`) must block REVIEWED,
    // and EXHAUSTED budget_status cannot be reset back to OK.
    write_lf(&repo.join("src/app.rs"), "pub fn v() -> i32 { 2 }\n");
    let lp = canonical_test_artifact(&repo, "review-loop/ledger.md");
    let (ic, io, ie) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r,
        "--action",
        "init",
        "--ledger-path",
        &lp,
        "--base-sha",
        &base,
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(ic, 0, "{io}\n{ie}");
    let (uc_open, uo_open, ue_open) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r,
        "--action",
        "update",
        "--ledger-path",
        &lp,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--findings",
        "R001:open(P0)",
    ]);
    assert_ne!(
        uc_open, 0,
        "A1: lowercase 'open' finding tag must block REVIEWED update: {uo_open}\n{ue_open}"
    );
    let (uc_ex, _, ue_ex) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r,
        "--action",
        "update",
        "--ledger-path",
        &lp,
        "--budget-status",
        "EXHAUSTED",
    ]);
    assert_eq!(uc_ex, 0, "{ue_ex}");
    let (uc_ok, uo_ok, ue_ok) = run_b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        r,
        "--action",
        "update",
        "--ledger-path",
        &lp,
        "--budget-status",
        "OK",
    ]);
    assert_ne!(
        uc_ok, 0,
        "A8: EXHAUSTED budget_status must not reset to OK: {uo_ok}\n{ue_ok}"
    );
}

#[test]
fn f07_git_diff_quoted_and_unicode_paths_preserve_scope_mechanical_and_symbol_checks() {
    let _guard = TempDirGuard::new("f07-guards-prod");
    let repo = _guard.path.to_path_buf();
    let _base_init = init_fresh_git_repo(&repo);
    let r = repo.to_str().unwrap();

    let normal_file = "src/normal_mod.rs";
    let space_file = "src/space mod.rs";
    let vn_file = "src/tài liệu tiếng Việt.rs";
    let deleted_vn = "src/đã xóa file.rs";
    let added_vn = "src/mới thêm file.rs";

    write_lf(
        &repo.join(normal_file),
        "pub fn normal_keep() {}\npub fn normal_removed() {}\n",
    );
    write_lf(&repo.join(space_file), "pub fn space_removed() {}\n");
    write_lf(&repo.join(vn_file), "pub fn vn_removed() {}\n");
    write_lf(&repo.join(deleted_vn), "pub fn deleted_vn_removed() {}\n");
    write_lf(
        &repo.join("src/caller.rs"),
        "pub fn c() { vn_removed(); }\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "base"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    write_lf(
        &repo.join(normal_file),
        "pub fn normal_keep() {}\ndebugger;\n",
    );
    write_lf(
        &repo.join(space_file),
        "debugger;\npub fn space_fn() { let _ = verifyToken(); }\n",
    );
    write_lf(
        &repo.join(vn_file),
        "debugger;\npub fn vn_fn() { let _ = requestAnimationFrame(); }\n",
    );
    fs::remove_file(repo.join(deleted_vn)).unwrap();
    write_lf(&repo.join(added_vn), "debugger;\npub fn added_vn_fn() {}\n");
    git_in(&repo, &["add", added_vn]);

    let (sc, sout, serr) = run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(sc, 0, "{sout}\n{serr}");
    let rf = extract_kv(&sout, "review_files").unwrap_or("");
    for expected in [added_vn, deleted_vn, normal_file, space_file, vn_file] {
        assert!(
            rf.split(',').any(|p| p == expected),
            "missing '{expected}' in review_files={rf}"
        );
    }
    let sigs = extract_kv(&sout, "risk_signals").unwrap_or("");
    assert!(
        sigs.contains("auth_security") && sigs.contains("perf_hot_path"),
        "missing content risk signals in {sout}"
    );

    let (mc, mout, merr) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &base,
    ]);
    assert_eq!(mc, 2, "{mout}\n{merr}");
    for expected in [added_vn, normal_file, space_file, vn_file] {
        assert!(
            mout.contains(&format!("{expected}:")),
            "mechanical-check missing '{expected}' in:\n{mout}"
        );
    }

    let (yc, yout, yerr) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r,
        "--base-sha",
        &base,
    ]);
    assert_eq!(yc, 2, "{yout}\n{yerr}");
    let rem = extract_kv(&yout, "removed_symbols").unwrap_or("");
    for sym in [
        "normal_removed",
        "space_removed",
        "vn_removed",
        "deleted_vn_removed",
    ] {
        assert!(
            rem.split(',').any(|s| s == sym),
            "symbol-check missed removed symbol '{sym}':\n{yout}"
        );
    }
    assert!(
        yout.contains("vn_removed(1f)"),
        "symbol-check missed dangling_refs for vn_removed:\n{yout}"
    );
}

#[cfg(unix)]
#[test]
fn f07_unix_real_git_embedded_quotes_and_unicode_filenames() {
    let _guard = TempDirGuard::new("f07-unix-quotes");
    let repo = _guard.path.to_path_buf();
    let _base_init = init_fresh_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // Positive integration fixture: embedded quotes + Unicode + spaces without control chars.
    let quoted_vn = "src/tài \"liệu\" file.rs";
    let quoted_del = "src/del \"quoted\" mod.rs";
    write_lf(&repo.join(quoted_vn), "pub fn vn_quote_removed() {}\n");
    write_lf(
        &repo.join(quoted_del),
        "pub fn del_quote_removed() { let _ = verifyToken(); }\n",
    );
    write_lf(
        &repo.join("src/caller_q.rs"),
        "pub fn cq() { vn_quote_removed(); }\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "base"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    write_lf(
        &repo.join(quoted_vn),
        "debugger;\npub fn vn_quote_fn() { let _ = verifyToken(); }\n",
    );
    fs::remove_file(repo.join(quoted_del)).unwrap();

    let (sc, sout, serr) = run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", &base]);
    assert_eq!(sc, 0, "{sout}\n{serr}");
    let sigs = extract_kv(&sout, "risk_signals").unwrap_or("");
    assert!(
        sigs.contains("auth_security"),
        "missing auth_security for embedded quotes filename:\n{sout}"
    );

    let (mc, mout, merr) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &base,
    ]);
    assert_eq!(mc, 2, "{mout}\n{merr}");
    assert!(
        mout.contains(quoted_vn),
        "mechanical-check missed '{quoted_vn}' in:\n{mout}"
    );

    let (yc, yout, yerr) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r,
        "--base-sha",
        &base,
    ]);
    assert_eq!(yc, 2, "{yout}\n{yerr}");
    let rem = extract_kv(&yout, "removed_symbols").unwrap_or("");
    assert!(
        rem.split(',').any(|s| s == "vn_quote_removed")
            && rem.split(',').any(|s| s == "del_quote_removed")
            && yout.contains("vn_quote_removed(1f)"),
        "symbol-check missed removed symbols:\n{yout}"
    );
}

#[cfg(unix)]
#[test]
fn f08_unix_literal_tab_filename_rejected_by_control_char_validation() {
    let _guard = TempDirGuard::new("f08-unix-literal-tab");
    let repo = _guard.path.to_path_buf();
    let _base_init = init_fresh_git_repo(&repo);
    let r = repo.to_str().unwrap();

    let tab_tracked = "src/tab\tfile.rs";
    write_lf(&repo.join(tab_tracked), "pub fn t0() {}\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "base"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);

    write_lf(&repo.join(tab_tracked), "pub fn t1() {}\n");
    let (mc_t, mout_t, merr_t) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &base,
    ]);
    assert_eq!(mc_t, 1, "tracked tab stdout={mout_t}\nstderr={merr_t}");
    assert!(
        format!("{mout_t}\n{merr_t}").contains("MECHANICAL_FAIL: unsupported_literal_git_path"),
        "expected unsupported_literal_git_path for tracked literal-tab file: {mout_t}\n{merr_t}"
    );

    // Revert tracked change so the untracked cases exercise `ls-files --others -z` directly.
    git_in(&repo, &["checkout", "--", tab_tracked]);

    let tab_untracked = "src/untracked\tfile.rs";
    write_lf(&repo.join(tab_untracked), "pub fn u0() {}\n");
    for (sub, prefix) in [
        ("diff-scope", "GIT_ERROR"),
        ("mechanical-check", "MECHANICAL_FAIL"),
        ("symbol-check", "SYMBOL_FAIL"),
    ] {
        let (code, out, err) = run_b3(&["guard", sub, "--repo-root", r, "--base-sha", &base]);
        assert_eq!(code, 1, "{sub}: out={out}\nerr={err}");
        assert!(
            format!("{out}\n{err}").contains(&format!("{prefix}: unsupported_literal_git_path")),
            "{sub}: expected '{prefix}: unsupported_literal_git_path', got out={out}\nerr={err}"
        );
    }
}

const NODE_EVENTS_REPORTER_DATA_URL: &str = "data:text/javascript;base64,ZXhwb3J0IGRlZmF1bHQgYXN5bmMgZnVuY3Rpb24qKHMpe2ZvciBhd2FpdChjb25zdCBlIG9mIHMpaWYoZS50eXBlPT09J3Rlc3Q6c3RhcnQnfHxlLnR5cGU9PT0ndGVzdDpwYXNzJ3x8ZS50eXBlPT09J3Rlc3Q6ZmFpbCd8fGUudHlwZT09PSd0ZXN0OnN1bW1hcnknKXlpZWxkIEpTT04uc3RyaW5naWZ5KGUpKydcbid9";

fn node_available() -> bool {
    std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn v292_required_case_proof_portable_b3_schema_and_disambiguation() {
    let tmp = TempDirGuard::new("v292-portable-proof");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    init_fresh_git_repo(&repo);
    write_lf(
        &repo.join("src/calc.rs"),
        "pub fn add(a: i32, b: i32) -> i32 { a + b }\n",
    );
    git_in(&repo, &["add", "src/calc.rs"]);
    git_in(&repo, &["commit", "-m", "add calc"]);

    let r = repo.to_str().unwrap();
    let state_s = state.to_str().unwrap();
    let env = [("B3_STATE_DIR", state_s)];
    let (nc, _, nerr) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            r,
            "--slug",
            "v292-portable",
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(nc, 0, "{nerr}");
    let (rc, run_dir_raw, rerr) =
        run_b3_env(&["guard", "resolve-run", "--repo-root", r], None, &env, &[]);
    assert_eq!(rc, 0, "{rerr}");
    let run_dir = run_dir_raw.trim();

    // Portable b3-test-results-v1 report written via B3_VERIFY_RESULTS_PATH (outside repo, auto-cleaned)
    let report_json = r#"{"schema":"b3-test-results-v1","runner":"custom-pilot","complete":true,"suite_failed":false,"cases":[{"file":"tests/calc.test","suite":["math"],"case":"handles zero","status":"pass","params":"x=0","shard":"1/2","attempt":1},{"file":"tests/calc.test","suite":["math"],"case":"handles zero","status":"pass","params":"x=1","shard":"2/2","attempt":1},{"file":"tests/calc.test","suite":["math"],"case":"unrelated skipped","status":"skip"}]}"#;
    let write_cmd = if cfg!(windows) {
        format!(
            "Set-Content -Path $env:B3_VERIFY_RESULTS_PATH -Value '{}'; Write-Output 'ok'",
            report_json.replace('\'', "''")
        )
    } else {
        format!(
            "printf '%s\\n' '{}' > \"$B3_VERIFY_RESULTS_PATH\"; echo ok",
            report_json
        )
    };

    // 1. Ambiguous without params/shard -> UNPROVEN(ambiguous_duplicate_target)
    let rec_ambig = format!("{run_dir}/evidence/T_AMBIG.verify");
    let (c1, o1, e1) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_AMBIG",
            "--verify-cmd",
            &write_cmd,
            "--required-case",
            "file=tests/calc.test|suite=math|case=handles zero",
            "--test-results-format",
            "b3-test-results-v1",
            "--receipt-path",
            &rec_ambig,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(c1, 1, "ambiguous duplicate must fail closed: {o1}\n{e1}");
    assert!(
        format!("{o1}\n{e1}").contains("VERIFY_CASE_UNPROVEN")
            && format!("{o1}\n{e1}").contains("ambiguous_duplicate_target"),
        "expected ambiguous_duplicate_target: {o1}\n{e1}"
    );

    // 2. Disambiguated with params + shard + attempt -> PASS, log_path=none (short output discarded)
    let rec_ok = format!("{run_dir}/evidence/T_OK.verify");
    let req_spec =
        "file=tests/calc.test|suite=math|case=handles zero|params=x=0|shard=1/2|attempt=1";
    let (c2, o2, e2) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_OK",
            "--verify-cmd",
            &write_cmd,
            "--required-case",
            req_spec,
            "--test-results-format",
            "b3-test-results-v1",
            "--receipt-path",
            &rec_ok,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(c2, 0, "disambiguated required case must pass: {o2}\n{e2}");
    assert!(
        o2.contains("VERIFY_PASS:") && o2.contains("proven_cases=1"),
        "{o2}"
    );
    let rcpt_body = fs::read_to_string(&rec_ok).unwrap();
    assert!(
        rcpt_body.contains("log_path=none"),
        "no permanent raw log for short pass:\n{rcpt_body}"
    );
    assert!(
        rcpt_body.contains("proven_cases_format=custom-pilot"),
        "{rcpt_body}"
    );
    assert!(rcpt_body.contains("proven_cases_sha256="), "{rcpt_body}");

    // 3. Receipt reuse works for matching required case and skips reuse for an unproven case
    let rec_reuse = format!("{run_dir}/evidence/T_REUSE.verify");
    let (c3, o3, e3) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_REUSE",
            "--verify-cmd",
            &write_cmd,
            "--required-case",
            req_spec,
            "--test-results-format",
            "b3-test-results-v1",
            "--reuse-from",
            &rec_ok,
            "--receipt-path",
            &rec_reuse,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        c3, 0,
        "matching required-case receipt should reuse: {o3}\n{e3}"
    );
    assert!(o3.contains("VERIFY_REUSED:"), "{o3}");
    let (vc_ok, vo_ok, ve_ok) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            &rec_reuse,
            "--required-case",
            req_spec,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        vc_ok, 0,
        "reused receipt must pass verify-check: {vo_ok}\n{ve_ok}"
    );
    // Negative --reuse-from control: same verify-cmd (matching cmd_sha) but requesting an unproven
    // required case (`params=stock=1`) must NOT reuse `rec_ok` and must fail VERIFY_CASE_UNPROVEN.
    let rec_no_reuse = format!("{run_dir}/evidence/T_NOREUSE.verify");
    let (c3n, o3n, e3n) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_NOREUSE",
            "--verify-cmd",
            &write_cmd,
            "--required-case",
            "file=tests/api.test.js|suite=Orders::Retry|case=replays once|params=stock=1|shard=1/2|attempt=1",
            "--test-results-format",
            "b3-test-results-v1",
            "--reuse-from",
            &rec_ok,
            "--receipt-path",
            &rec_no_reuse,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        c3n, 1,
        "same-cmd unproven required case must NOT reuse rec_ok: {o3n}\n{e3n}"
    );
    assert!(
        !o3n.contains("VERIFY_REUSED:") && format!("{o3n}\n{e3n}").contains("VERIFY_CASE_UNPROVEN"),
        "{o3n}\n{e3n}"
    );

    // 3b. Runtime CLI incomplete_test_report control (truncated node:test stream missing terminal test:summary)
    let trunc_stream =
        r#"{"type":"test:start","data":{"name":"c1","nesting":0,"file":"tests/api.test.js"}}"#;
    let trunc_cmd = if cfg!(windows) {
        format!(
            "Write-Output '{}'; exit 0",
            trunc_stream.replace('\'', "''")
        )
    } else {
        format!("printf '%s\\n' '{}'", trunc_stream)
    };
    let (ctr, otr, etr) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_TRUNC",
            "--verify-cmd",
            &trunc_cmd,
            "--required-case",
            "file=tests/api.test.js|case=c1",
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &format!("{run_dir}/evidence/T_TRUNC.verify"),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        ctr, 1,
        "truncated node:test stream must fail UNPROVEN: {otr}\n{etr}"
    );
    assert!(
        format!("{otr}\n{etr}").contains("VERIFY_CASE_UNPROVEN")
            && format!("{otr}\n{etr}").contains("incomplete_test_report"),
        "{otr}\n{etr}"
    );

    // 4. Unsupported results format / missing format leaves criterion unproven (never PASS)
    let rec_unsup = format!("{run_dir}/evidence/T_UNSUP.verify");
    let plain_cmd = if cfg!(windows) {
        "Write-Output 'all green'; exit 0"
    } else {
        "echo 'all green'"
    };
    let (c4, o4, e4) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_UNSUP",
            "--verify-cmd",
            plain_cmd,
            "--required-case",
            req_spec,
            "--test-results-format",
            "unsupported-runner",
            "--receipt-path",
            &rec_unsup,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(c4, 1, "unsupported runner must fail closed: {o4}\n{e4}");
    assert!(
        format!("{o4}\n{e4}").contains("unsupported_results_format"),
        "{o4}\n{e4}"
    );

    // 5. Plain command receipt remains valid for command-only checks, but rejected when required-case is demanded
    let rec_plain = format!("{run_dir}/evidence/T_PLAIN.verify");
    let (c5, o5, e5) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_PLAIN",
            "--verify-cmd",
            plain_cmd,
            "--receipt-path",
            &rec_plain,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(c5, 0, "plain command receipt stays valid: {o5}\n{e5}");
    let (c5a, o5a, e5a) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            &rec_plain,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        c5a, 0,
        "plain verify-check passes on plain command receipt: {o5a}\n{e5a}"
    );
    let (c5b, o5b, e5b) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            &rec_plain,
            "--required-case",
            req_spec,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        c5b, 1,
        "plain receipt cannot satisfy required-case check: {o5b}\n{e5b}"
    );
    assert!(
        format!("{o5b}\n{e5b}").contains("VERIFY_CASE_UNPROVEN"),
        "{o5b}\n{e5b}"
    );

    // 6. Tampered proven_cases without matching sha256 fails as VERIFY_CORRUPT
    let tampered = rcpt_body.replace("handles zero", "forged case");
    let rec_tampered = format!("{run_dir}/evidence/T_TAMPER.verify");
    write_lf(Path::new(&rec_tampered), &tampered);
    let (c6, o6, e6) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            &rec_tampered,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(c6, 1, "tampered proven_cases must fail: {o6}\n{e6}");
    assert!(
        format!("{o6}\n{e6}").contains("VERIFY_CORRUPT"),
        "{o6}\n{e6}"
    );
}

#[test]
fn v292_node_native_test_runner_pilot_positive_and_negative_controls() {
    if !node_available() {
        eprintln!("SKIP: node binary not available in PATH");
        return;
    }
    let tmp = TempDirGuard::new("v292-node-pilot");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    init_fresh_git_repo(&repo);

    write_lf(
        &repo.join("tests/controls.test.mjs"),
        r#"import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

describe('alpha', () => {
  it('proven target', () => { assert.equal(2 + 2, 4); });
  it.skip('skipped target', () => { assert.equal(1, 2); });
  it.todo('todo target');
});

describe('beta', () => {
  it('proven target', () => { assert.equal(3 + 3, 6); });
});

describe('dups', () => {
  it('dup case', () => { assert.equal(1, 1); });
  it('dup case', () => { assert.equal(1, 1); });
});
"#,
    );
    write_lf(
        &repo.join("tests/empty.test.mjs"),
        "// synthetic empty file\n",
    );
    write_lf(
        &repo.join("tests/failing_suite.test.mjs"),
        r#"import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

describe('mixed', () => {
  it('passing target', () => { assert.equal(1, 1); });
  it('failing sibling', () => { assert.equal(1, 2); });
});
"#,
    );
    // Forward the real Node runner's byte streams unchanged, also retaining an
    // independent measurement of the exact command output outside the repo.
    write_lf(
        &repo.join("tests/capture-node-events.mjs"),
        r#"import { spawnSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
const [reporter, ...args] = process.argv.slice(2);
const child = spawnSync(process.execPath, ['--test', '--test-reporter=' + reporter, ...args]);
if (child.error) throw child.error;
const prefix = process.env.B3_TEST_NODE_CAPTURE_PREFIX;
writeFileSync(prefix + '.stdout', child.stdout);
writeFileSync(prefix + '.stderr', child.stderr);
process.stdout.write(child.stdout);
process.stderr.write(child.stderr);
process.exitCode = child.status ?? 1;
"#,
    );
    git_in(&repo, &["add", "tests/"]);
    git_in(&repo, &["commit", "-m", "add node test fixtures"]);

    let r = repo.to_str().unwrap();
    let state_s = state.to_str().unwrap();
    let env = [("B3_STATE_DIR", state_s)];
    let (nc, _, nerr) = run_b3_env(
        &["guard", "new-run", "--repo-root", r, "--slug", "v292-node"],
        None,
        &env,
        &[],
    );
    assert_eq!(nc, 0, "{nerr}");
    let (rc, run_dir_raw, rerr) =
        run_b3_env(&["guard", "resolve-run", "--repo-root", r], None, &env, &[]);
    assert_eq!(rc, 0, "{rerr}");
    let run_dir = run_dir_raw.trim();

    let node_cmd = |extra: &str| -> String {
        format!("node --test '--test-reporter={NODE_EVENTS_REPORTER_DATA_URL}' {extra}")
    };

    // Positive: proven target + unrelated skip/todo in same suite -> PASS;
    // event paths can make even a small test inventory exceed the log cap.
    let capture_prefix = tmp.path.join("observed-node-events");
    let capture_str = capture_prefix.to_str().unwrap();
    let pass_env = [
        ("B3_STATE_DIR", state_s),
        ("B3_TEST_NODE_CAPTURE_PREFIX", capture_str),
    ];
    let capture_cmd = format!(
        "node tests/capture-node-events.mjs '{NODE_EVENTS_REPORTER_DATA_URL}' tests/controls.test.mjs"
    );
    let rec_pass = format!("{run_dir}/evidence/T_PASS.verify");
    let target_alpha = "file=tests/controls.test.mjs|suite=alpha|case=proven target";
    let (c_pass, o_pass, e_pass) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_PASS",
            "--verify-cmd",
            &capture_cmd,
            "--required-case",
            target_alpha,
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &rec_pass,
        ],
        None,
        &pass_env,
        &[],
    );
    assert_eq!(
        c_pass, 0,
        "proven target with unrelated skip must PASS: {o_pass}\n{e_pass}"
    );
    assert!(
        o_pass.contains("VERIFY_PASS:") && o_pass.contains("proven_cases=1"),
        "{o_pass}"
    );
    let pass_body = fs::read_to_string(&rec_pass).unwrap();
    assert!(pass_body.lines().any(|line| line == "status=PASS"));
    assert!(pass_body.lines().any(|line| line == "exit_code=0"));
    assert!(pass_body
        .lines()
        .any(|line| line == "proven_cases_format=node-test-events"));
    assert!(pass_body.lines().any(|line| line
        == r#"proven_cases=[{"file":"tests/controls.test.mjs","suite":["alpha"],"case":"proven target"}]"#));
    let expected_cases =
        b3::guard::test_proof::parse_required_cases(&[target_alpha.to_string()]).unwrap();
    let expected_case_hash = b3::guard::test_proof::hash_proven_cases(&expected_cases);
    assert!(pass_body
        .lines()
        .any(|line| line == format!("proven_cases_sha256={expected_case_hash}")));
    let raw_stdout = fs::read_to_string(capture_prefix.with_extension("stdout")).unwrap();
    let raw_stderr = fs::read_to_string(capture_prefix.with_extension("stderr")).unwrap();
    let lines: Vec<&str> = raw_stdout.lines().chain(raw_stderr.lines()).collect();
    let joined = lines.join("\n");
    assert!(!joined.is_empty(), "real Node event stream required");
    // verify-run counts normalized lines joined by LF, excluding the last LF.
    // The existing compact PASS boundaries are 8192 bytes / 35 lines.
    let retained = joined.len() > 8192 || lines.len() > 35;
    let log_path = pass_body
        .lines()
        .find_map(|line| line.strip_prefix("log_path="))
        .unwrap();
    let log_hash = pass_body
        .lines()
        .find_map(|line| line.strip_prefix("log_sha256="));
    let expected_log = format!("{rec_pass}.log");
    if retained {
        assert_ne!(
            log_path, "none",
            "over-budget PASS must retain its measured output"
        );
        assert_eq!(
            fs::canonicalize(log_path).unwrap(),
            fs::canonicalize(&expected_log).unwrap(),
            "{pass_body}"
        );
        assert_eq!(
            fs::read_to_string(&expected_log).unwrap(),
            format!("{joined}\n"),
            "retained log must equal the emitted Node output"
        );
        assert_eq!(
            log_hash.unwrap(),
            b3::fs::sha256_file_hex(std::path::Path::new(&expected_log)).unwrap(),
            "{pass_body}"
        );
    } else {
        assert_eq!(log_path, "none", "{pass_body}");
        assert!(log_hash.is_none() && !std::path::Path::new(&expected_log).exists());
    }
    eprintln!(
        "Node PASS retention witness: {} joined bytes, {} lines, retained={retained}",
        joined.len(),
        lines.len()
    );

    // Negative controls via real Node native test runner:
    let neg_cases = [
        (
            "T_EMPTY_SEL",
            node_cmd("--test-name-pattern=no_such_test tests/controls.test.mjs"),
            target_alpha,
            "synthetic_file_pass",
        ),
        (
            "T_SYNTH_FILE",
            node_cmd("tests/empty.test.mjs"),
            "file=tests/empty.test.mjs|case=empty.test.mjs",
            "synthetic_file_pass",
        ),
        (
            "T_SKIPPED",
            node_cmd("tests/controls.test.mjs"),
            "file=tests/controls.test.mjs|suite=alpha|case=skipped target",
            "target_skipped",
        ),
        (
            "T_TODO",
            node_cmd("tests/controls.test.mjs"),
            "file=tests/controls.test.mjs|suite=alpha|case=todo target",
            "target_todo",
        ),
        (
            "T_GREEN_SIB",
            node_cmd("tests/controls.test.mjs"),
            "file=tests/controls.test.mjs|suite=alpha|case=never existed",
            "target_not_executed_green_sibling",
        ),
        (
            "T_WRONG_FILE",
            node_cmd("tests/controls.test.mjs"),
            "file=tests/other.test.mjs|suite=alpha|case=proven target",
            "wrong_file",
        ),
        (
            "T_WRONG_SUITE",
            node_cmd("tests/controls.test.mjs"),
            "file=tests/controls.test.mjs|suite=gamma|case=proven target",
            "wrong_suite",
        ),
        (
            "T_AMBIG_DUP",
            node_cmd("tests/controls.test.mjs"),
            "file=tests/controls.test.mjs|suite=dups|case=dup case",
            "ambiguous_duplicate_target",
        ),
    ];

    for (tid, cmd, req, expect_tok) in neg_cases {
        let rcpt = format!("{run_dir}/evidence/{tid}.verify");
        let (code, out, err) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r,
                "--task-id",
                tid,
                "--verify-cmd",
                &cmd,
                "--required-case",
                req,
                "--test-results-format",
                "node-test-events",
                "--receipt-path",
                &rcpt,
            ],
            None,
            &env,
            &[],
        );
        let comb = format!("{out}\n{err}");
        assert_eq!(code, 1, "{tid}: expected exit 1, got {code}: {comb}");
        assert!(
            comb.contains("VERIFY_CASE_UNPROVEN") && comb.contains(expect_tok),
            "{tid}: expected VERIFY_CASE_UNPROVEN + '{expect_tok}', got: {comb}"
        );
        // verify-check must also reject the UNPROVEN receipt
        let (vc, vo, ve) = run_b3_env(
            &[
                "guard",
                "verify-check",
                "--repo-root",
                r,
                "--receipt-path",
                &rcpt,
            ],
            None,
            &env,
            &[],
        );
        assert_eq!(
            vc, 1,
            "{tid}: verify-check must reject UNPROVEN receipt: {vo}\n{ve}"
        );
        assert!(
            format!("{vo}\n{ve}").contains("VERIFY_CASE_UNPROVEN"),
            "{vo}\n{ve}"
        );
    }

    // Failing required suite still FAILS (VERIFY_FAIL) even when the required target case itself passed
    let rec_fail_suite = format!("{run_dir}/evidence/T_FAIL_SUITE.verify");
    let (cf, of, ef) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_FAIL_SUITE",
            "--verify-cmd",
            &node_cmd("tests/failing_suite.test.mjs"),
            "--required-case",
            "file=tests/failing_suite.test.mjs|suite=mixed|case=passing target",
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &rec_fail_suite,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        cf, 1,
        "failing suite must fail even when target passed: {of}\n{ef}"
    );
    assert!(format!("{of}\n{ef}").contains("VERIFY_FAIL:"), "{of}\n{ef}");

    // Stale evidence invalidation + precommit integration
    write_lf(
        &repo.join("tests/controls.test.mjs"),
        "// modified after verify\n",
    );
    let (vs, vso, vse) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            &rec_pass,
            "--required-case",
            target_alpha,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        vs, 2,
        "edited file must invalidate required-case receipt as VERIFY_STALE: {vso}\n{vse}"
    );
    assert!(
        format!("{vso}\n{vse}").contains("VERIFY_STALE"),
        "{vso}\n{vse}"
    );
}

fn node_sqlite_available() -> bool {
    std::process::Command::new("node")
        .args([
            "-e",
            "import('node:sqlite').then(()=>process.exit(0)).catch(()=>process.exit(1))",
        ])
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn v292_three_stage_replays_ui_and_sqlite_prove_narrow_rerun_misses_regression() {
    if !node_available() {
        eprintln!("SKIP: node binary not available in PATH");
        return;
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tmp = TempDirGuard::new("v292-3stage-replays");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    init_fresh_git_repo(&repo);

    for (src_rel, dst_rel) in [
        (
            "tests/fixtures/v292/ui-selector-race/selector.mjs",
            "ui/selector.mjs",
        ),
        (
            "tests/fixtures/v292/ui-selector-race/selector.test.mjs",
            "ui/selector.test.mjs",
        ),
        (
            "tests/fixtures/v292/sqlite-order-tx/inventory.mjs",
            "db/inventory.mjs",
        ),
        (
            "tests/fixtures/v292/sqlite-order-tx/inventory.test.mjs",
            "db/inventory.test.mjs",
        ),
    ] {
        let body = fs::read_to_string(manifest.join(src_rel)).expect("read replay fixture");
        write_lf(&repo.join(dst_rel), &body);
    }
    git_in(&repo, &["add", "ui/", "db/"]);
    git_in(
        &repo,
        &["commit", "-m", "add isolated 3-stage replay fixtures"],
    );

    let r = repo.to_str().unwrap();
    let state_s = state.to_str().unwrap();
    let env = [("B3_STATE_DIR", state_s)];
    let (nc, _, nerr) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            r,
            "--slug",
            "v292-replays",
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(nc, 0, "{nerr}");
    let (rc, run_dir_raw, rerr) =
        run_b3_env(&["guard", "resolve-run", "--repo-root", r], None, &env, &[]);
    assert_eq!(rc, 0, "{rerr}");
    let run_dir = run_dir_raw.trim();

    let stage_node_cmd = |stage: &str, pattern: Option<&str>, file: &str| -> String {
        let pat_flag = match pattern {
            Some(p) => format!(" '--test-name-pattern={p}'"),
            None => String::new(),
        };
        if cfg!(windows) {
            format!(
                "$env:REPLAY_STAGE='{stage}'; node --test '--test-reporter={NODE_EVENTS_REPORTER_DATA_URL}'{pat_flag} {file}"
            )
        } else {
            format!(
                "REPLAY_STAGE='{stage}' node --test '--test-reporter={NODE_EVENTS_REPORTER_DATA_URL}'{pat_flag} {file}"
            )
        }
    };

    // === REPLAY 1: Async UI A->B->A ===
    let ui_orig = "file=ui/selector.test.mjs|suite=ui selector A->B->A race|case=ignores late error from B after switching back to A";
    let ui_race = "file=ui/selector.test.mjs|suite=ui selector A->B->A race|case=ignores stale success from earlier A after A->B->A reselection";
    let ui_ctrl = "file=ui/selector.test.mjs|suite=ui selector A->B->A race|case=valid control updates state for normal selection";

    // Stage 0 (buggy): original late-error test FAILS (RED)
    let (c, o, e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "UI_S0",
            "--verify-cmd",
            &stage_node_cmd("stage0", Some("ignores late error"), "ui/selector.test.mjs"),
            "--required-case",
            ui_orig,
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &format!("{run_dir}/evidence/UI_S0.verify"),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(c, 1, "UI stage0 original bug must be RED: {o}\n{e}");
    assert!(format!("{o}\n{e}").contains("VERIFY_FAIL:"), "{o}\n{e}");
    let ui_s0_log =
        fs::read_to_string(format!("{run_dir}/evidence/UI_S0.verify.log")).unwrap_or_default();
    let ui_s0_all = format!("{o}\n{e}\n{ui_s0_log}");
    assert!(
        ui_s0_all.contains("ignores late error from B after switching back to A")
            && ui_s0_all.contains("\"code\":\"ERR_ASSERTION\"")
            && ui_s0_all.contains("\"actual\":\"error\",\"expected\":\"ready\""),
        "UI stage0 RED must show expected late-error assertion signature:\n{ui_s0_all}"
    );

    // Stage 1 (intermediate regression): rerunning ONLY original failure PASSES (misses stale A regression!)
    let (c, o, e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "UI_S1_NARROW",
            "--verify-cmd",
            &stage_node_cmd("stage1", Some("ignores late error"), "ui/selector.test.mjs"),
            "--required-case",
            ui_orig,
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &format!("{run_dir}/evidence/UI_S1_NARROW.verify"),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        c, 0,
        "UI stage1 narrow rerun passes and misses stale A defect: {o}\n{e}"
    );

    // Stage 1 with related race preservation control CATCHES the intermediate regression!
    let (c, o, e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "UI_S1_PAIR",
            "--verify-cmd",
            &stage_node_cmd("stage1", None, "ui/selector.test.mjs"),
            "--required-case",
            ui_orig,
            "--required-case",
            ui_race,
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &format!("{run_dir}/evidence/UI_S1_PAIR.verify"),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        c, 1,
        "UI stage1 with related race control must CATCH stale A regression: {o}\n{e}"
    );
    assert!(format!("{o}\n{e}").contains("VERIFY_FAIL:"), "{o}\n{e}");
    let ui_s1_log =
        fs::read_to_string(format!("{run_dir}/evidence/UI_S1_PAIR.verify.log")).unwrap_or_default();
    let ui_s1_all = format!("{o}\n{e}\n{ui_s1_log}");
    assert!(
        ui_s1_all.contains("ignores stale success from earlier A after A->B->A reselection")
            && ui_s1_all.contains("\"code\":\"ERR_ASSERTION\"")
            && ui_s1_all.contains("\"version\":\"v1-stale\"")
            && ui_s1_all.contains("\"version\":\"v2-current\""),
        "UI stage1 pair RED must show expected stale-response assertion signature:\n{ui_s1_all}"
    );

    // Stage 2 (final): all 3 cases PASS & prove via verify-check!
    let ui_s2_rcpt = format!("{run_dir}/evidence/UI_S2.verify");
    let (c, o, e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "UI_S2",
            "--verify-cmd",
            &stage_node_cmd("stage2", None, "ui/selector.test.mjs"),
            "--required-case",
            ui_orig,
            "--required-case",
            ui_race,
            "--required-case",
            ui_ctrl,
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &ui_s2_rcpt,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(c, 0, "UI stage2 final must PASS all 3 cases: {o}\n{e}");
    assert!(o.contains("proven_cases=3"), "{o}");
    let (vc, vo, ve) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            &ui_s2_rcpt,
            "--required-case",
            ui_orig,
            "--required-case",
            ui_race,
            "--required-case",
            ui_ctrl,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(vc, 0, "UI stage2 verify-check must pass: {vo}\n{ve}");

    // === REPLAY 2: SQLite rollback + retry at zero stock ===
    if !node_sqlite_available() {
        eprintln!("SKIP: node:sqlite not available in this Node runtime");
        return;
    }
    let db_orig = "file=db/inventory.test.mjs|suite=sqlite order transaction and idempotent retry|case=rolls back stock decrement after partial write failure";
    let db_retry = "file=db/inventory.test.mjs|suite=sqlite order transaction and idempotent retry|case=replays previously successful request at zero stock with exactly one effect";
    let db_ctrl = "file=db/inventory.test.mjs|suite=sqlite order transaction and idempotent retry|case=rejects brand-new request when stock is zero";

    // Stage 0 (buggy): rollback test FAILS (RED)
    let (c, o, e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "DB_S0",
            "--verify-cmd",
            &stage_node_cmd(
                "stage0",
                Some("rolls back stock decrement"),
                "db/inventory.test.mjs",
            ),
            "--required-case",
            db_orig,
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &format!("{run_dir}/evidence/DB_S0.verify"),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(c, 1, "SQLite stage0 original bug must be RED: {o}\n{e}");
    assert!(format!("{o}\n{e}").contains("VERIFY_FAIL:"), "{o}\n{e}");
    let db_s0_log =
        fs::read_to_string(format!("{run_dir}/evidence/DB_S0.verify.log")).unwrap_or_default();
    let db_s0_all = format!("{o}\n{e}\n{db_s0_log}");
    assert!(
        db_s0_all.contains("rolls back stock decrement after partial write failure")
            && db_s0_all.contains("\"code\":\"ERR_ASSERTION\"")
            && db_s0_all.contains("\"actual\":0,\"expected\":1"),
        "SQLite stage0 RED must show expected rollback assertion signature:\n{db_s0_all}"
    );

    // Stage 1 (intermediate regression): rerunning ONLY rollback test PASSES (misses zero-stock retry rejection!)
    let (c, o, e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "DB_S1_NARROW",
            "--verify-cmd",
            &stage_node_cmd(
                "stage1",
                Some("rolls back stock decrement"),
                "db/inventory.test.mjs",
            ),
            "--required-case",
            db_orig,
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &format!("{run_dir}/evidence/DB_S1_NARROW.verify"),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        c, 0,
        "SQLite stage1 narrow rerun passes and misses zero-stock retry defect: {o}\n{e}"
    );

    // Stage 1 with related idempotent-retry control CATCHES the intermediate regression!
    let (c, o, e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "DB_S1_PAIR",
            "--verify-cmd",
            &stage_node_cmd("stage1", None, "db/inventory.test.mjs"),
            "--required-case",
            db_orig,
            "--required-case",
            db_retry,
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &format!("{run_dir}/evidence/DB_S1_PAIR.verify"),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        c, 1,
        "SQLite stage1 with retry control must CATCH zero-stock replay rejection: {o}\n{e}"
    );
    assert!(format!("{o}\n{e}").contains("VERIFY_FAIL:"), "{o}\n{e}");
    let db_s1_log =
        fs::read_to_string(format!("{run_dir}/evidence/DB_S1_PAIR.verify.log")).unwrap_or_default();
    let db_s1_all = format!("{o}\n{e}\n{db_s1_log}");
    assert!(
        db_s1_all.contains("replays previously successful request at zero stock with exactly one effect")
            && db_s1_all.contains("\"code\":\"ERR_ASSERTION\"")
            && db_s1_all.contains("\"actual\":false,\"expected\":true"),
        "SQLite stage1 pair RED must show expected zero-stock replay assertion signature:\n{db_s1_all}"
    );

    // Stage 2 (final): all 3 cases PASS & validate via verify-check!
    let db_s2_rcpt = format!("{run_dir}/evidence/DB_S2.verify");
    let (c, o, e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "DB_S2",
            "--verify-cmd",
            &stage_node_cmd("stage2", None, "db/inventory.test.mjs"),
            "--required-case",
            db_orig,
            "--required-case",
            db_retry,
            "--required-case",
            db_ctrl,
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &db_s2_rcpt,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(c, 0, "SQLite stage2 final must PASS all 3 cases: {o}\n{e}");
    assert!(o.contains("proven_cases=3"), "{o}");
    let (vc, vo, ve) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            &db_s2_rcpt,
            "--required-case",
            db_orig,
            "--required-case",
            db_retry,
            "--required-case",
            db_ctrl,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(vc, 0, "SQLite stage2 verify-check must pass: {vo}\n{ve}");
}

#[test]
fn v292_same_task_id_across_runs_preserves_owner_state_and_legitimate_reads() {
    let tmp = TempDirGuard::new("v292-cross-run-owner");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n");
    git_in(&repo, &["add", "src/a.rs"]);
    git_in(&repo, &["commit", "-m", "init a"]);

    let r = repo.to_str().unwrap();
    let state_s = state.to_str().unwrap();
    let env = [("B3_STATE_DIR", state_s)];

    // Create Run 1 (active) and write valid proven receipt for T001
    let (c1, _, e1) = run_b3_env(
        &["guard", "new-run", "--repo-root", r, "--slug", "run-a"],
        None,
        &env,
        &[],
    );
    assert_eq!(c1, 0, "{e1}");
    let (_, run1_raw, _) = run_b3_env(&["guard", "resolve-run", "--repo-root", r], None, &env, &[]);
    let run1 = run1_raw.trim().to_string();

    let report = r#"{"schema":"b3-test-results-v1","runner":"pilot","complete":true,"suite_failed":false,"cases":[{"file":"tests/a.test","case":"works","status":"pass"}]}"#;
    let cmd = if cfg!(windows) {
        format!("Write-Output '{}'", report.replace('\'', "''"))
    } else {
        format!("printf '%s\\n' '{}'", report)
    };
    let req = "file=tests/a.test|case=works";
    let rcpt1 = format!("{run1}/evidence/T001.verify");
    let (vr1, vo1, ve1) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T001",
            "--verify-cmd",
            &cmd,
            "--required-case",
            req,
            "--test-results-format",
            "b3-test-results-v1",
            "--receipt-path",
            &rcpt1,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(vr1, 0, "{vo1}\n{ve1}");
    let before = fs::read_to_string(&rcpt1).unwrap();

    // Now create Run 2 (active pointer moves to run-b) with the SAME task ID T001
    let (c2, _, e2) = run_b3_env(
        &["guard", "new-run", "--repo-root", r, "--slug", "run-b"],
        None,
        &env,
        &[],
    );
    assert_eq!(c2, 0, "{e2}");
    let (_, run2_raw, _) = run_b3_env(&["guard", "resolve-run", "--repo-root", r], None, &env, &[]);
    let run2 = run2_raw.trim().to_string();
    assert_ne!(run1, run2);

    // Cross-run write attempt from Run 2 targeting Run 1's T001 receipt is REJECTED (#102 cross-run ownership!)
    let (vbad, obad, ebad) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T001",
            "--verify-cmd",
            &cmd,
            "--required-case",
            req,
            "--test-results-format",
            "b3-test-results-v1",
            "--receipt-path",
            &rcpt1,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        vbad, 1,
        "cross-run write to Run 1 T001 while Run 2 is active must fail closed: {obad}\n{ebad}"
    );
    assert!(
        format!("{obad}\n{ebad}").contains("STATE_OWNERSHIP"),
        "expected STATE_OWNERSHIP rejection: {obad}\n{ebad}"
    );
    let after = fs::read_to_string(&rcpt1).unwrap();
    assert_eq!(
        before, after,
        "rejected foreign write must leave owner receipt byte-for-byte unchanged"
    );

    // Legitimate owner read (verify-check) on Run 1's T001 AND Run 2's independent T001 still work cleanly!
    let (vc1, vco1, vce1) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            &rcpt1,
            "--required-case",
            req,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        vc1, 0,
        "legitimate owner read must still succeed: {vco1}\n{vce1}"
    );

    let rcpt2 = format!("{run2}/evidence/T001.verify");
    let (vr2, vo2, ve2) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T001",
            "--verify-cmd",
            &cmd,
            "--required-case",
            req,
            "--test-results-format",
            "b3-test-results-v1",
            "--reuse-from",
            &rcpt1,
            "--receipt-path",
            &rcpt2,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        vr2, 0,
        "Run 2 T001 independent reuse must succeed: {vo2}\n{ve2}"
    );
    assert!(vo2.contains("VERIFY_REUSED:"), "{vo2}");
}

#[test]
fn v292_review_security_hardening_results_file_replay_stray_flags_and_corrupt_fields() {
    let tmp = TempDirGuard::new("v292-sec-hardening");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n");
    git_in(&repo, &["add", "src/a.rs"]);
    git_in(&repo, &["commit", "-m", "init"]);

    let r = repo.to_str().unwrap();
    let state_s = state.to_str().unwrap();
    let env = [("B3_STATE_DIR", state_s)];
    let (nc, _, nerr) = run_b3_env(
        &["guard", "new-run", "--repo-root", r, "--slug", "v292-sec"],
        None,
        &env,
        &[],
    );
    assert_eq!(nc, 0, "{nerr}");
    let (_, run_dir_raw, _) =
        run_b3_env(&["guard", "resolve-run", "--repo-root", r], None, &env, &[]);
    let run_dir = run_dir_raw.trim();

    let report = r#"{"schema":"b3-test-results-v1","runner":"pilot","complete":true,"suite_failed":false,"cases":[{"file":"tests/a.test","case":"works","status":"pass"}]}"#;
    let req = "file=tests/a.test|case=works";
    let ok_cmd = if cfg!(windows) {
        "Write-Output ok; exit 0"
    } else {
        "echo ok"
    };

    // F6: --test-results-format or --test-results-file without --required-case fails fast
    let (c_stray, o_stray, e_stray) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_STRAY",
            "--verify-cmd",
            ok_cmd,
            "--test-results-format",
            "b3-test-results-v1",
            "--receipt-path",
            &format!("{run_dir}/evidence/T_STRAY.verify"),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        c_stray, 1,
        "stray --test-results-format without --required-case must fail: {o_stray}\n{e_stray}"
    );
    assert!(
        format!("{o_stray}\n{e_stray}").contains("require --required-case"),
        "{o_stray}\n{e_stray}"
    );

    // F1 + SEC-01: pre-existing static file in spool/temp dir CANNOT be replayed by `echo ok`
    let results_file = tmp
        .path
        .join("preexisting.jsonl")
        .to_string_lossy()
        .replace('\\', "/");
    write_lf(Path::new(&results_file), report);
    let (c_replay, o_replay, e_replay) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_REPLAY",
            "--verify-cmd",
            ok_cmd,
            "--required-case",
            req,
            "--test-results-format",
            "b3-test-results-v1",
            "--test-results-file",
            &results_file,
            "--receipt-path",
            &format!("{run_dir}/evidence/T_REPLAY.verify"),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(c_replay, 1, "stale pre-existing --test-results-file must be cleared and fail as UNPROVEN: {o_replay}\n{e_replay}");
    assert!(
        format!("{o_replay}\n{e_replay}").contains("VERIFY_CASE_UNPROVEN")
            && format!("{o_replay}\n{e_replay}").contains("missing_results_file"),
        "{o_replay}\n{e_replay}"
    );

    // Positive: fresh write via $B3_VERIFY_RESULTS_PATH when --test-results-file is set binds
    // B3_VERIFY_RESULTS_PATH directly to --test-results-file (CL-F4) without unused temp files.
    let write_explicit_cmd = if cfg!(windows) {
        format!(
            "Set-Content -Path $env:B3_VERIFY_RESULTS_PATH -Value '{}'; Write-Output ok",
            report.replace('\'', "''")
        )
    } else {
        format!(
            "printf '%s\\n' '{}' > \"$B3_VERIFY_RESULTS_PATH\"; echo ok",
            report
        )
    };
    let rec_fresh = format!("{run_dir}/evidence/T_FRESH.verify");
    let (c_fresh, o_fresh, e_fresh) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_FRESH",
            "--verify-cmd",
            &write_explicit_cmd,
            "--required-case",
            req,
            "--test-results-format",
            "b3-test-results-v1",
            "--test-results-file",
            &results_file,
            "--receipt-path",
            &rec_fresh,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        c_fresh, 0,
        "fresh --test-results-file write via $B3_VERIFY_RESULTS_PATH must pass: {o_fresh}\n{e_fresh}"
    );
    assert!(
        o_fresh.contains("VERIFY_PASS:") && o_fresh.contains("proven_cases=1"),
        "{o_fresh}"
    );

    // SEC-02: invalid --test-results-file targeting an existing valid receipt must fail BEFORE
    // invalidating the destination receipt (and reject internal b3-spool-* / b3-test-results-* names).
    let internal_spool_target = tmp
        .path
        .join("b3-test-results-123-456.jsonl")
        .to_string_lossy()
        .replace('\\', "/");
    write_lf(Path::new(&internal_spool_target), "keep-internal\n");
    let (c_pre, o_pre, e_pre) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_FRESH",
            "--verify-cmd",
            ok_cmd,
            "--required-case",
            req,
            "--test-results-format",
            "b3-test-results-v1",
            "--test-results-file",
            &internal_spool_target,
            "--receipt-path",
            &rec_fresh,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        c_pre, 1,
        "internal b3-test-results-* path must fail: {o_pre}\n{e_pre}"
    );
    assert!(
        Path::new(&rec_fresh).exists() && Path::new(&internal_spool_target).exists(),
        "invalid --test-results-file must fail BEFORE deleting prior valid receipt or internal spool file"
    );

    // SEC-R1-01: Windows trailing-dot/space, ADS `:`, and existing directory must be rejected
    // BEFORE deleting prior valid destination receipt.
    let existing_dir_target = tmp.path.join("results-dir");
    fs::create_dir_all(&existing_dir_target).unwrap();
    for bad_alias in [
        format!("{results_file}."),
        format!("{results_file}.b3-lock."),
        format!("{results_file}:ads"),
        existing_dir_target.to_string_lossy().replace('\\', "/"),
    ] {
        let (ca, oa, ea) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r,
                "--task-id",
                "T_FRESH",
                "--verify-cmd",
                ok_cmd,
                "--required-case",
                req,
                "--test-results-format",
                "b3-test-results-v1",
                "--test-results-file",
                &bad_alias,
                "--receipt-path",
                &rec_fresh,
            ],
            None,
            &env,
            &[],
        );
        assert_eq!(ca, 1, "unsafe alias '{bad_alias}' must fail: {oa}\n{ea}");
    }
    assert!(
        Path::new(&rec_fresh).exists(),
        "rejected trailing-dot/ADS/directory --test-results-file must preserve prior valid receipt"
    );

    // SEC-01 + R2-1: --test-results-file inside repo checkout, UNC, drive-relative, '..', OR any B3 state
    // file outside .spool (progress.md, receipts, evidence/) is rejected fail-closed WITHOUT deleting target!
    let protected_progress = format!("{run_dir}/progress.md");
    write_lf(Path::new(&protected_progress), "# Protected Progress\n");
    let protected_ev_jsonl = format!("{run_dir}/evidence/foreign.jsonl");
    write_lf(Path::new(&protected_ev_jsonl), "keep-me\n");
    for bad_path in [
        "results.jsonl".to_string(),
        "../escape.jsonl".to_string(),
        r"\\attacker\share\r.jsonl".to_string(),
        "C:rel.jsonl".to_string(),
        protected_progress.clone(),
        rec_fresh.clone(),
        protected_ev_jsonl.clone(),
    ] {
        let (cb, ob, eb) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                r,
                "--task-id",
                "T_BADPATH",
                "--verify-cmd",
                ok_cmd,
                "--required-case",
                req,
                "--test-results-format",
                "b3-test-results-v1",
                "--test-results-file",
                &bad_path,
                "--receipt-path",
                &format!("{run_dir}/evidence/T_BADPATH.verify"),
            ],
            None,
            &env,
            &[],
        );
        assert_eq!(
            cb, 1,
            "unsafe --test-results-file '{bad_path}' must fail: {ob}\n{eb}"
        );
        assert!(
            format!("{ob}\n{eb}").contains("VERIFY_RUN_FAIL"),
            "{ob}\n{eb}"
        );
    }
    assert!(
        Path::new(&protected_progress).exists()
            && Path::new(&rec_fresh).exists()
            && Path::new(&protected_ev_jsonl).exists(),
        "rejected --test-results-file targeting B3 state must NEVER delete protected state files"
    );

    // SEC-07: tabbed runner name is sanitized so written receipt passes verify-check without self-corruption
    let report_tab = r#"{"schema":"b3-test-results-v1","runner":"pilot\tv1","complete":true,"suite_failed":false,"cases":[{"file":"tests/a.test","case":"works","status":"pass"}]}"#;
    let tab_cmd = if cfg!(windows) {
        format!(
            "Set-Content -Path $env:B3_VERIFY_RESULTS_PATH -Value '{}'; Write-Output ok",
            report_tab.replace('\'', "''")
        )
    } else {
        format!(
            "printf '%s\\n' '{}' > \"$B3_VERIFY_RESULTS_PATH\"; echo ok",
            report_tab
        )
    };
    let rec_tab = format!("{run_dir}/evidence/T_TAB.verify");
    let (ct, ot, et) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_TAB",
            "--verify-cmd",
            &tab_cmd,
            "--required-case",
            req,
            "--test-results-format",
            "b3-test-results-v1",
            "--receipt-path",
            &rec_tab,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(ct, 0, "tabbed runner verify-run must pass: {ot}\n{et}");
    let (ctv, otv, etv) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            &rec_tab,
            "--required-case",
            req,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        ctv, 0,
        "tabbed runner receipt must pass verify-check without self-corruption: {otv}\n{etv}"
    );

    // SEC-07: PASS receipt with unproven_reason or missing proven_cases_format -> VERIFY_CORRUPT
    let valid_body = fs::read_to_string(&rec_fresh).unwrap();
    let rec_bad_ur = format!("{run_dir}/evidence/T_BAD_UR.verify");
    write_lf(
        Path::new(&rec_bad_ur),
        &format!("{valid_body}unproven_reason=spoof\n"),
    );
    let (cu, ou, eu) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            &rec_bad_ur,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        cu, 1,
        "PASS receipt with unproven_reason must fail VERIFY_CORRUPT: {ou}\n{eu}"
    );
    assert!(
        format!("{ou}\n{eu}").contains("VERIFY_CORRUPT"),
        "{ou}\n{eu}"
    );

    let no_fmt = valid_body
        .lines()
        .filter(|l| !l.starts_with("proven_cases_format="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let rec_no_fmt = format!("{run_dir}/evidence/T_NO_FMT.verify");
    write_lf(Path::new(&rec_no_fmt), &no_fmt);
    let (cf, of, ef) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            &rec_no_fmt,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        cf, 1,
        "proven_cases without proven_cases_format must fail VERIFY_CORRUPT: {of}\n{ef}"
    );
    assert!(
        format!("{of}\n{ef}").contains("VERIFY_CORRUPT"),
        "{of}\n{ef}"
    );

    // F4: b3 guard fingerprint --required-case produces identical hash for KV and JSON forms
    let (fk1, fp1, fe1) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/a.rs",
        "--criteria",
        "AC1: works",
        "--required-case",
        "file=tests/a.test|suite=S1|case=works",
    ]);
    assert_eq!(fk1, 0, "{fp1}\n{fe1}");
    let (fk2, fp2, fe2) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/a.rs",
        "--criteria",
        "AC1: works",
        "--required-case",
        r#"{"file":"tests/a.test","suite":["S1"],"case":"works"}"#,
    ]);
    assert_eq!(fk2, 0, "{fp2}\n{fe2}");
    assert_eq!(
        fp1.trim(),
        fp2.trim(),
        "KV and JSON required_case forms must hash identically"
    );

    // SEC-04 + F3: verify-run with TMP/TEMP pointed inside repo_root must still place
    // B3_VERIFY_RESULTS_PATH in the isolated spool dir and never trigger INPUT_MUTATED.
    let in_repo_tmp = repo.join("tmp_inside");
    fs::create_dir_all(&in_repo_tmp).unwrap();
    let in_repo_tmp_s = in_repo_tmp.to_string_lossy().replace('\\', "/");
    let write_env_cmd = if cfg!(windows) {
        format!(
            "Set-Content -Path $env:B3_VERIFY_RESULTS_PATH -Value '{}'; Write-Output ok",
            report.replace('\'', "''")
        )
    } else {
        format!(
            "printf '%s\\n' '{}' > \"$B3_VERIFY_RESULTS_PATH\"; echo ok",
            report
        )
    };
    let env_in_repo_tmp = [
        ("B3_STATE_DIR", state_s),
        ("TMP", in_repo_tmp_s.as_str()),
        ("TEMP", in_repo_tmp_s.as_str()),
        ("TMPDIR", in_repo_tmp_s.as_str()),
    ];
    let (c_tmp, o_tmp, e_tmp) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_TMP_ISO",
            "--verify-cmd",
            &write_env_cmd,
            "--required-case",
            req,
            "--test-results-format",
            "b3-test-results-v1",
            "--receipt-path",
            &format!("{run_dir}/evidence/T_TMP_ISO.verify"),
        ],
        None,
        &env_in_repo_tmp,
        &[],
    );
    assert_eq!(
        c_tmp, 0,
        "in-repo TMP/TEMP must not leak B3_VERIFY_RESULTS_PATH into repo or trigger INPUT_MUTATED: {o_tmp}\n{e_tmp}"
    );
    assert!(
        o_tmp.contains("VERIFY_PASS:") && o_tmp.contains("proven_cases=1"),
        "{o_tmp}\n{e_tmp}"
    );
}

#[test]
fn v292_r1_scoped_receipt_must_track_its_required_test() {
    if !node_available() {
        eprintln!("SKIP: requires Node.js");
        return;
    }
    let tmp = TempDirGuard::new("v292-case-scope");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("src/widget.js"), "export default 1;\n");
    let test_file = repo.join("tests/widget.test.mjs");
    write_lf(
        &test_file,
        "import {test} from 'node:test'; test('renders', () => {});\n",
    );
    git_in(&repo, &["add", "src/widget.js", "tests/widget.test.mjs"]);
    git_in(&repo, &["commit", "-m", "seed scoped proof"]);
    let r = repo.to_str().unwrap();
    let receipt = canonical_test_artifact(&repo, "evidence/T001.verify");
    let req = "file=tests/widget.test.mjs|case=renders";
    let cmd = format!(
        "node --test '--test-reporter={NODE_EVENTS_REPORTER_DATA_URL}' tests/widget.test.mjs"
    );
    let (code, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd,
        "--relevant-paths",
        "src/widget.js",
        "--required-case",
        req,
        "--test-results-format",
        "node-test-events",
        "--receipt-path",
        &receipt,
    ]);
    // Expanding the effective read scope or explicitly rejecting an incomplete scope is safe.
    if code != 0 {
        let diag = format!("{out}\n{err}").to_ascii_lowercase();
        assert!(
            diag.contains("scope") || diag.contains("relevant-paths"),
            "{diag}"
        );
        return;
    }
    let check = || {
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            &receipt,
            "--required-case",
            req,
        ])
    };
    assert_eq!(check().0, 0, "unchanged required case should be fresh");
    write_lf(
        &test_file,
        "import {test} from 'node:test'; test.skip('renders', () => {});\n",
    );
    let (code, out, err) = check();
    assert_ne!(
        code, 0,
        "receipt survived changing only the required test: {out}\n{err}"
    );
}

#[test]
fn v292_r1_node_directives_have_priority_over_event_type() {
    use b3::guard::test_proof::*;
    let tmp = TempDirGuard::new("v292-directives");
    let target = RequiredTestCase::parse("file=a.mjs|case=target").unwrap();
    let check = |raw: &str| {
        let report = parse_node_test_events(&tmp.path, raw);
        evaluate_required_cases(std::slice::from_ref(&target), &report, 0)
    };
    let skipped = concat!(
        r#"{"type":"test:start","data":{"name":"target","file":"a.mjs","nesting":0}}"#,
        "\n",
        r#"{"type":"test:pass","data":{"name":"target","file":"a.mjs","nesting":0,"details":{"type":"test"},"skip":" "}}"#,
        "\n",
        r#"{"type":"test:summary","data":{"success":true,"counts":{"tests":1,"passed":0,"skipped":1,"todo":0,"failed":0,"cancelled":0}}}"#
    );
    assert!(matches!(
        check(skipped),
        RequiredCaseProofOutcome::Unproven { .. }
    ));
    let todo = skipped
        .replace(r#""skipped":1,"todo":0"#, r#""skipped":0,"todo":1"#)
        .replace(r#""skip":" ""#, r#""todo":" ""#);
    assert!(matches!(
        check(&todo),
        RequiredCaseProofOutcome::Unproven { .. }
    ));
}

#[test]
fn v292_r1_node_unrelated_expected_todo_is_not_a_suite_failure() {
    use b3::guard::test_proof::*;
    let tmp = TempDirGuard::new("v292-todo");
    let target = RequiredTestCase::parse("file=a.mjs|case=target").unwrap();
    let events = concat!(
        r#"{"type":"test:start","data":{"name":"known","file":"a.mjs","nesting":0}}"#,
        "\n",
        r#"{"type":"test:fail","data":{"name":"known","file":"a.mjs","nesting":0,"details":{"type":"test"},"todo":"known issue"}}"#,
        "\n",
        r#"{"type":"test:start","data":{"name":"target","file":"a.mjs","nesting":0}}"#,
        "\n",
        r#"{"type":"test:pass","data":{"name":"target","file":"a.mjs","nesting":0,"details":{"type":"test"}}}"#,
        "\n",
        r#"{"type":"test:summary","data":{"success":true,"counts":{"tests":2,"passed":1,"skipped":0,"todo":1,"failed":0,"cancelled":0}}}"#
    );
    let report = parse_node_test_events(&tmp.path, events);
    assert!(matches!(
        evaluate_required_cases(&[target], &report, 0),
        RequiredCaseProofOutcome::Proven { .. }
    ));
}

#[test]
fn v292_r1_node_summary_must_close_the_target_stream() {
    use b3::guard::test_proof::*;
    let tmp = TempDirGuard::new("v292-terminal-summary");
    let req = RequiredTestCase::parse("file=a.mjs|case=target").unwrap();
    let pair = concat!(
        r#"{"type":"test:start","data":{"name":"target","nesting":0,"file":"a.mjs"}}"#,
        "\n",
        r#"{"type":"test:pass","data":{"name":"target","nesting":0,"details":{"type":"test"},"file":"a.mjs"}}"#
    );
    let summary = r#"{"type":"test:summary","data":{"success":true,"counts":{"tests":1,"passed":1,"failed":0,"cancelled":0,"skipped":0,"todo":0}}}"#;
    let proof = |raw: &str| {
        let report = parse_node_test_events(&tmp.path, raw);
        evaluate_required_cases(std::slice::from_ref(&req), &report, 0)
    };
    let ok = format!("{pair}\n{summary}");
    assert!(matches!(
        proof(&ok),
        RequiredCaseProofOutcome::Proven { .. }
    ));
    let partial = format!("{}\n{pair}", ok.replace("target", "sibling"));
    let malformed = format!("{pair}\n{}", r#"{"type":"test:summary","data":{}}"#);
    for raw in [partial, malformed] {
        assert!(
            !matches!(proof(&raw), RequiredCaseProofOutcome::Proven { .. }),
            "{raw}"
        );
    }
}

#[test]
fn v292_r1_portable_results_do_not_downgrade_invalid_flags() {
    use b3::guard::test_proof::*;
    let tmp = TempDirGuard::new("v292-results-types");
    let req = RequiredTestCase::parse("file=a.mjs|case=target").unwrap();
    let good = r#"{"schema":"b3-test-results-v1","complete":true,"suite_failed":false,"cases":[{"file":"a.mjs","case":"target","status":"pass","synthetic":false}]}"#;
    for key in ["suite_failed", "synthetic"] {
        let raw = good.replace(&format!("\"{key}\":false"), &format!("\"{key}\":\"true\""));
        let report = parse_b3_test_results_v1(&tmp.path, &raw);
        let proof = evaluate_required_cases(std::slice::from_ref(&req), &report, 0);
        assert!(
            !matches!(proof, RequiredCaseProofOutcome::Proven { .. }),
            "{raw}"
        );
    }
}

#[test]
fn v292_r1_unusable_results_format_must_preserve_existing_file() {
    let tmp = TempDirGuard::new("v292-results-owner");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let receipt = canonical_test_artifact(&repo, "evidence/T001.verify");
    let other = tmp.path.join("peer-results.jsonl");
    write_lf(&other, "peer data\n");
    let (code, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        repo.to_str().unwrap(),
        "--task-id",
        "T001",
        "--verify-cmd",
        "echo ok",
        "--required-case",
        "file=a.mjs|case=target",
        "--test-results-format",
        "unsupported-format",
        "--test-results-file",
        other.to_str().unwrap(),
        "--receipt-path",
        &receipt,
    ]);
    assert_ne!(code, 0, "{out}\n{err}");
    assert_eq!(
        fs::read_to_string(&other).as_deref().ok(),
        Some("peer data\n")
    );
}

#[test]
fn v292_r1_selector_preserves_delimiters_in_the_file_field() {
    use b3::guard::test_proof::RequiredTestCase;
    let spec = r#"{"file":"tests/input|suite=second","case":"target"}"#;
    if let Ok(original) = RequiredTestCase::parse(spec) {
        let roundtrip = RequiredTestCase::parse(&original.cli_selector()).unwrap();
        assert_eq!(original, roundtrip, "file bytes became suite metadata");
    }
}

#[test]
fn v292_r1_sibling_controls_scope_delete_unrelated_legacy_reuse_precommit_and_live_node_todo() {
    if !node_available() {
        eprintln!("SKIP: requires Node.js");
        return;
    }
    let tmp = TempDirGuard::new("v292-r1-siblings");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("src/widget.js"), "export default 1;\n");
    write_lf(&repo.join("src/unrelated.js"), "export const u = 1;\n");
    let test_file = repo.join("tests/widget.test.mjs");
    write_lf(
        &test_file,
        "import {test} from 'node:test';\n\
         test('expected todo', { todo: 'known issue' }, () => { throw new Error('expected'); });\n\
         test('ws skip', { skip: ' ' }, () => {});\n\
         test('ws todo', { todo: ' ' }, () => {});\n\
         test('renders', () => {});\n",
    );
    git_in(
        &repo,
        &[
            "add",
            "src/widget.js",
            "src/unrelated.js",
            "tests/widget.test.mjs",
        ],
    );
    git_in(&repo, &["commit", "-m", "seed r1 siblings"]);

    let r = repo.to_str().unwrap();
    let rec = canonical_test_artifact(&repo, "evidence/T001.verify");
    let req_ok = "file=tests/widget.test.mjs|case=renders";
    let cmd = format!(
        "node --test '--test-reporter={NODE_EVENTS_REPORTER_DATA_URL}' tests/widget.test.mjs"
    );

    // R1-2 live Node runtime: unrelated failing expected-TODO does NOT fail valid target!
    let (c_ok, o_ok, e_ok) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd,
        "--relevant-paths",
        "src/widget.js",
        "--required-case",
        req_ok,
        "--test-results-format",
        "node-test-events",
        "--receipt-path",
        &rec,
    ]);
    assert_eq!(
        c_ok, 0,
        "live Node target must pass despite unrelated failing expected-TODO: {o_ok}\n{e_ok}"
    );
    assert!(
        o_ok.contains("VERIFY_PASS:") && o_ok.contains("proven_cases=1"),
        "{o_ok}"
    );

    // R1-2 live Node runtime: whitespace-only skip/todo targets are rejected as UNPROVEN
    for (tid, case_name, exp_reason) in [
        ("T_WS_SKIP", "ws skip", "target_skipped"),
        ("T_WS_TODO", "ws todo", "target_todo"),
    ] {
        let (cw, ow, ew) = run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            tid,
            "--verify-cmd",
            &cmd,
            "--required-case",
            &format!("file=tests/widget.test.mjs|case={case_name}"),
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &canonical_test_artifact(&repo, &format!("evidence/{tid}.verify")),
        ]);
        assert_eq!(
            cw, 1,
            "live Node '{case_name}' must be UNPROVEN: {ow}\n{ew}"
        );
        assert!(
            format!("{ow}\n{ew}").contains(exp_reason),
            "expected {exp_reason} for '{case_name}': {ow}\n{ew}"
        );
    }

    // R1-1 positive control: editing an UNRELATED file keeps the scoped receipt VERIFY_VALID
    write_lf(&repo.join("src/unrelated.js"), "export const u = 2;\n");
    let (cu, ou, eu) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &rec,
        "--required-case",
        req_ok,
    ]);
    assert_eq!(
        cu, 0,
        "unrelated file edit must preserve scoped receipt freshness: {ou}\n{eu}"
    );

    // R1-1 write-ownership check: precommit --allowed-paths src/widget.js still blocks staging test file
    write_lf(
        &test_file,
        "import {test} from 'node:test'; test('renders', () => {});\n",
    );
    git_in(&repo, &["add", "tests/widget.test.mjs"]);
    let (cp_own, op_own, ep_own) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/widget.js",
    ]);
    assert_eq!(
        cp_own, 1,
        "write ownership must NOT expand to required-case test file: {op_own}\n{ep_own}"
    );
    git_in(&repo, &["reset", "HEAD", "tests/widget.test.mjs"]);
    git_in(&repo, &["checkout", "--", "tests/widget.test.mjs"]);

    // R1-1 legacy/narrow receipt lacking test file in relevant_paths is rejected by
    // verify-check, --reuse-from, and precommit!
    let rec_body = fs::read_to_string(&rec).unwrap();
    let rec_narrow = canonical_test_artifact(&repo, "evidence/T_NARROW.verify");
    let narrowed_body = rec_body
        .lines()
        .map(|l| {
            if l.starts_with("relevant_paths=") {
                "relevant_paths=src/widget.js".to_string()
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(Path::new(&rec_narrow), &narrowed_body);

    let (cn_vc, on_vc, en_vc) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &rec_narrow,
        "--required-case",
        req_ok,
    ]);
    assert_eq!(
        cn_vc, 1,
        "legacy narrow receipt must fail verify-check: {on_vc}\n{en_vc}"
    );
    assert!(
        format!("{on_vc}\n{en_vc}").contains("VERIFY_SCOPE_MISMATCH"),
        "{on_vc}\n{en_vc}"
    );

    let rec_reuse_narrow = canonical_test_artifact(&repo, "evidence/T_REUSE_NARROW.verify");
    let (cn_ru, on_ru, en_ru) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T_REUSE_NARROW",
        "--verify-cmd",
        &cmd,
        "--relevant-paths",
        "src/widget.js",
        "--required-case",
        req_ok,
        "--test-results-format",
        "node-test-events",
        "--reuse-from",
        &rec_narrow,
        "--receipt-path",
        &rec_reuse_narrow,
    ]);
    assert_eq!(
        cn_ru, 0,
        "fresh execution should succeed after skipping narrow reuse: {on_ru}\n{en_ru}"
    );
    assert!(
        !on_ru.contains("VERIFY_REUSED:") && on_ru.contains("VERIFY_PASS:"),
        "narrow legacy receipt must NOT be reused: {on_ru}\n{en_ru}"
    );

    write_lf(&repo.join("src/widget.js"), "export default 1; // staged\n");
    git_in(&repo, &["add", "src/widget.js"]);
    let (cn_pc, on_pc, en_pc) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/widget.js",
        "--require-verify-receipt",
        &rec_narrow,
        "--required-case",
        req_ok,
    ]);
    assert_eq!(
        cn_pc, 1,
        "precommit must reject narrow legacy receipt: {on_pc}\n{en_pc}"
    );
    assert!(
        format!("{on_pc}\n{en_pc}").contains("VERIFY_SCOPE_MISMATCH"),
        "{on_pc}\n{en_pc}"
    );
    git_in(&repo, &["reset", "HEAD", "src/widget.js"]);
    git_in(&repo, &["checkout", "--", "src/widget.js"]);

    // R1-1 delete control: deleting tests/widget.test.mjs invalidates the fresh receipt
    fs::remove_file(&test_file).unwrap();
    let (cd, od, ed) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &rec,
        "--required-case",
        req_ok,
    ]);
    assert_ne!(
        cd, 0,
        "deleting required test file must invalidate receipt: {od}\n{ed}"
    );
}

#[test]
fn v292_r1_concurrent_results_file_exclusive_ownership_with_signal_barrier() {
    if !node_available() {
        eprintln!("SKIP: requires Node.js");
        return;
    }
    let tmp = TempDirGuard::new("v292-r1-concurrent-results");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("src/a.js"), "export const a = 1;\n");
    git_in(&repo, &["add", "src/a.js"]);
    git_in(&repo, &["commit", "-m", "seed"]);

    let r = repo.to_string_lossy().replace('\\', "/");
    let state_s = state.to_string_lossy().replace('\\', "/");
    let env = [("B3_STATE_DIR", state_s.as_str())];
    let (nc, _, nerr) = run_b3_env(
        &["guard", "new-run", "--repo-root", &r, "--slug", "v292-conc"],
        None,
        &env,
        &[],
    );
    assert_eq!(nc, 0, "{nerr}");
    let (_, run_dir_raw, _) = run_b3_env(
        &["guard", "resolve-run", "--repo-root", &r],
        None,
        &env,
        &[],
    );
    let run_dir = run_dir_raw.trim();

    let shared_results = tmp
        .path
        .join("shared-worker-results.jsonl")
        .to_string_lossy()
        .replace('\\', "/");
    let ready_flag = tmp.path.join("w1.ready");
    let release_flag = tmp.path.join("w1.release");
    let helper_js = tmp.path.join("w1-barrier.mjs");
    write_lf(
        &helper_js,
        &format!(
            "import fs from 'node:fs';\n\
             const ready = \"{ready}\";\n\
             const release = \"{release}\";\n\
             const outPath = process.env.B3_VERIFY_RESULTS_PATH;\n\
             fs.writeFileSync(outPath, JSON.stringify({{schema:'b3-test-results-v1',runner:'w1',complete:true,suite_failed:false,cases:[{{file:'tests/a.test.mjs',case:'w1_target',status:'pass'}}]}}));\n\
             fs.writeFileSync(ready, 'ready');\n\
             const sab = new Int32Array(new SharedArrayBuffer(4));\n\
             const deadline = Date.now() + 20000;\n\
             while (!fs.existsSync(release) && Date.now() < deadline) {{ Atomics.wait(sab, 0, 0, 10); }}\n",
            ready = ready_flag.to_string_lossy().replace('\\', "/"),
            release = release_flag.to_string_lossy().replace('\\', "/"),
        ),
    );

    let rec1 = format!("{run_dir}/evidence/W1.verify");
    let rec2 = format!("{run_dir}/evidence/W2.verify");
    let w1_cmd = format!("node '{}'", helper_js.to_string_lossy().replace('\\', "/"));
    let b3_bin = env!("CARGO_BIN_EXE_b3");
    let mut child1 = std::process::Command::new(b3_bin)
        .args([
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "W1",
            "--verify-cmd",
            &w1_cmd,
            "--required-case",
            "file=tests/a.test.mjs|case=w1_target",
            "--test-results-format",
            "b3-test-results-v1",
            "--test-results-file",
            &shared_results,
            "--receipt-path",
            &rec1,
        ])
        .env("B3_STATE_DIR", &state_s)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn worker 1");

    // Wait on explicit signal file (ready_flag) rather than blind sleep.
    let start = std::time::Instant::now();
    while !ready_flag.exists()
        && child1.try_wait().unwrap().is_none()
        && start.elapsed() < std::time::Duration::from_secs(15)
    {
        std::thread::yield_now();
    }
    if !ready_flag.exists() {
        let out = child1.wait_with_output().expect("wait failed worker 1");
        panic!(
            "worker 1 failed to signal ready_flag (status={:?}):\nstdout={}\nstderr={}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // While Worker 1 holds the exclusive lock and has already written its results, Worker 2
    // targets the SAME --test-results-file: must fail closed without touching Worker 1's file!
    let (c2, o2, e2) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "W2",
            "--verify-cmd",
            "echo ok",
            "--required-case",
            "file=tests/a.test.mjs|case=w1_target",
            "--test-results-format",
            "b3-test-results-v1",
            "--test-results-file",
            &shared_results,
            "--receipt-path",
            &rec2,
        ],
        None,
        &env,
        &[],
    );
    // Always release Worker 1 before asserting so child1 never hangs on failure.
    write_lf(&release_flag, "go");
    let out1 = child1.wait_with_output().expect("wait worker 1");
    let o1 = String::from_utf8_lossy(&out1.stdout);
    let e1 = String::from_utf8_lossy(&out1.stderr);

    assert_eq!(
        c2, 1,
        "concurrent worker 2 must be rejected on locked --test-results-file: {o2}\n{e2}"
    );
    assert!(
        format!("{o2}\n{e2}").contains("exclusively locked"),
        "worker 2 must report exclusive lock conflict: {o2}\n{e2}"
    );
    assert!(
        out1.status.success() && o1.contains("VERIFY_PASS:") && o1.contains("proven_cases=1"),
        "worker 1 must preserve its results and pass cleanly: {o1}\n{e1}"
    );
    assert!(
        !Path::new(&format!("{shared_results}.b3-lock")).exists(),
        "exclusive lock file must be cleaned up after worker 1 exits"
    );
}

#[test]
fn v292_r2_required_test_must_not_be_ignored_under_all() {
    if !node_available() {
        eprintln!("SKIP: requires Node.js");
        return;
    }
    let tmp = TempDirGuard::new("v292-r2-paths");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("src/widget.js"), "export default 1;\n");
    let test_file = repo.join("tests/widget.test.mjs");
    write_lf(
        &test_file,
        "import {test} from 'node:test'; test('renders', () => {});\n",
    );
    git_in(&repo, &["add", "src/widget.js", "tests/widget.test.mjs"]);
    git_in(&repo, &["commit", "-m", "seed scoped proof"]);
    let r = repo.to_str().unwrap();
    let receipt = canonical_test_artifact(&repo, "evidence/T001.verify");
    let req = "file=tests/widget.test.mjs|case=renders";
    let cmd = format!(
        "node --test '--test-reporter={NODE_EVENTS_REPORTER_DATA_URL}' tests/widget.test.mjs"
    );
    let (code, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd,
        "--ignore-dirty-paths",
        "tests/widget.test.mjs",
        "--required-case",
        req,
        "--test-results-format",
        "node-test-events",
        "--receipt-path",
        &receipt,
    ]);
    // Reject the overlap up front or keep the required test in the effective fingerprint.
    if code != 0 {
        let diag = format!("{out}\n{err}").to_ascii_lowercase();
        assert!(
            diag.contains("scope") || diag.contains("ignore") || diag.contains("excluded"),
            "{diag}"
        );
        return;
    }
    let check = || {
        run_b3(&[
            "guard",
            "verify-check",
            "--ignore-dirty-paths",
            "tests/widget.test.mjs",
            "--repo-root",
            r,
            "--receipt-path",
            &receipt,
            "--required-case",
            req,
        ])
    };
    assert_eq!(check().0, 0, "unchanged required case should be fresh");
    write_lf(
        &test_file,
        "import {test} from 'node:test'; test.skip('renders', () => {});\n",
    );
    let (code, out, err) = check();
    assert_ne!(
        code, 0,
        "receipt survived changing only the required test: {out}\n{err}"
    );
}

#[test]
fn v292_r2_node_empty_skip_and_todo_reasons_are_not_passes() {
    use b3::guard::test_proof::*;
    let tmp = TempDirGuard::new("v292-r2-directives");
    let target = RequiredTestCase::parse("file=a.mjs|case=target").unwrap();
    let check = |raw: &str| {
        let report = parse_node_test_events(&tmp.path, raw);
        evaluate_required_cases(std::slice::from_ref(&target), &report, 0)
    };
    let skipped = concat!(
        r#"{"type":"test:start","data":{"name":"target","file":"a.mjs","nesting":0}}"#,
        "\n",
        r#"{"type":"test:pass","data":{"name":"target","file":"a.mjs","nesting":0,"details":{"type":"test"},"skip":""}}"#,
        "\n",
        r#"{"type":"test:summary","data":{"success":true,"counts":{"tests":1,"passed":0,"skipped":1,"todo":0,"failed":0,"cancelled":0}}}"#
    );
    assert!(matches!(
        check(skipped),
        RequiredCaseProofOutcome::Unproven { .. }
    ));
    let todo = skipped
        .replace(r#""skipped":1,"todo":0"#, r#""skipped":0,"todo":1"#)
        .replace(r#""skip":"""#, r#""todo":"""#);
    assert!(matches!(
        check(&todo),
        RequiredCaseProofOutcome::Unproven { .. }
    ));
}

#[test]
fn v292_r2_node_root_counts_must_agree_with_observed_test() {
    use b3::guard::test_proof::*;
    let tmp = TempDirGuard::new("v292-r2-summary");
    let req = RequiredTestCase::parse("file=a.mjs|case=target").unwrap();
    let pair = concat!(
        r#"{"type":"test:start","data":{"name":"target","nesting":0,"file":"a.mjs"}}"#,
        "\n",
        r#"{"type":"test:pass","data":{"name":"target","nesting":0,"details":{"type":"test"},"file":"a.mjs"}}"#
    );
    let summary = r#"{"type":"test:summary","data":{"success":true,"counts":{"tests":1,"passed":1,"failed":0,"cancelled":0,"skipped":0,"todo":0}}}"#;
    let proof = |raw: &str| {
        let report = parse_node_test_events(&tmp.path, raw);
        evaluate_required_cases(std::slice::from_ref(&req), &report, 0)
    };
    let ok = format!("{pair}\n{summary}");
    assert!(matches!(
        proof(&ok),
        RequiredCaseProofOutcome::Proven { .. }
    ));
    // One real leaf was observed, but the global summary says no tests ran.
    let zero = ok
        .replace(r#""tests":1"#, r#""tests":0"#)
        .replace(r#""passed":1"#, r#""passed":0"#);
    assert!(
        !matches!(proof(&zero), RequiredCaseProofOutcome::Proven { .. }),
        "{zero}"
    );
}

#[test]
fn v292_r2_sibling_controls_ignore_paths_live_empty_directives_and_multifile_summary() {
    use b3::guard::test_proof::*;

    if !node_available() {
        eprintln!("SKIP: requires Node.js");
        return;
    }

    // --- R2-1 siblings: parent-dir ignore, scoped ignore, reuse-from, precommit, unrelated ok ---
    let tmp = TempDirGuard::new("v292-r2-siblings");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("src/widget.js"), "export default 1;\n");
    write_lf(&repo.join("src/unrelated.js"), "export const u = 0;\n");
    write_lf(
        &repo.join("tests/widget.test.mjs"),
        "import { test } from 'node:test';\ntest('renders', () => {});\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "seed r2 siblings"]);
    let r = repo.to_str().unwrap();
    let req = "file=tests/widget.test.mjs|case=renders";
    let cmd = format!(
        "node --test '--test-reporter={NODE_EVENTS_REPORTER_DATA_URL}' tests/widget.test.mjs"
    );
    let receipt = canonical_test_artifact(&repo, "evidence/T001.verify");
    let reuse_receipt = canonical_test_artifact(&repo, "evidence/T002.verify");

    // Parent directory ignore (`tests/`), exact ignore, and `.` all fail closed at issuance.
    for ign in ["tests/", "tests", "tests/widget.test.mjs", "."] {
        let (code, out, err) = run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T001",
            "--verify-cmd",
            &cmd,
            "--relevant-paths",
            "src/widget.js",
            "--ignore-dirty-paths",
            ign,
            "--required-case",
            req,
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &receipt,
        ]);
        assert_ne!(code, 0, "expected verify-run rejection for ignore={ign}");
        let diag = format!("{out}\n{err}");
        if ign == "." {
            assert!(
                diag.contains("invalid ignore-dirty path"),
                "unexpected diagnostic for ignore={ign}: {diag}"
            );
        } else {
            assert!(
                diag.contains("ignore-dirty-paths") && diag.contains("required_case"),
                "unexpected diagnostic for ignore={ign}: {diag}"
            );
        }
    }

    // Positive control: unrelated ignore path still succeeds at issuance & verify-check.
    let (code, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd,
        "--relevant-paths",
        "src/widget.js",
        "--ignore-dirty-paths",
        "src/unrelated.js",
        "--required-case",
        req,
        "--test-results-format",
        "node-test-events",
        "--receipt-path",
        &receipt,
    ]);
    assert_eq!(code, 0, "unrelated ignore must pass: {out}\n{err}");

    let (code, out, err) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        r,
        "--receipt-path",
        &receipt,
        "--ignore-dirty-paths",
        "src/unrelated.js",
        "--required-case",
        req,
    ]);
    assert_eq!(
        code, 0,
        "unrelated ignore verify-check must pass: {out}\n{err}"
    );

    // verify-check, --reuse-from, and precommit must all reject ignoring proven/required test dir.
    for ign in ["tests/", "tests/widget.test.mjs", "."] {
        let (code, out, err) = run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            &receipt,
            "--ignore-dirty-paths",
            ign,
            "--required-case",
            req,
        ]);
        assert_ne!(code, 0, "verify-check must reject ignore={ign}");
        let diag = format!("{out}\n{err}");
        let expected_match = if ign == "." {
            diag.contains("invalid ignore-dirty path")
        } else {
            diag.contains("ignore_dirty_paths")
        };
        assert!(
            expected_match,
            "unexpected verify-check diag for ignore={ign}: {diag}"
        );

        let (code, out, err) = run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T002",
            "--verify-cmd",
            &cmd,
            "--reuse-from",
            &receipt,
            "--ignore-dirty-paths",
            ign,
            "--receipt-path",
            &reuse_receipt,
        ]);
        let diag = format!("{out}\n{err}");
        if ign == "." {
            assert_ne!(code, 0, "reuse-from must fail closed for ignore=.");
            assert!(
                diag.contains("invalid ignore-dirty path"),
                "unexpected reuse-from diag for ignore=.: {diag}"
            );
        } else {
            // Candidate receipt has proven_cases under tests/, so reuse MUST be skipped (never VERIFY_REUSED).
            assert!(
                !diag.contains("VERIFY_REUSED"),
                "reuse-from must NOT reuse proven_cases receipt when ignore={ign}: {diag}"
            );
            // Passing --required-case explicitly must fail closed at issuance.
            let (rc_code, rc_out, rc_err) = run_b3(&[
                "guard",
                "verify-run",
                "--repo-root",
                r,
                "--task-id",
                "T002",
                "--verify-cmd",
                &cmd,
                "--reuse-from",
                &receipt,
                "--ignore-dirty-paths",
                ign,
                "--required-case",
                req,
                "--test-results-format",
                "node-test-events",
                "--receipt-path",
                &reuse_receipt,
            ]);
            assert_ne!(
                rc_code, 0,
                "reuse-from with --required-case must reject ignore={ign}"
            );
            assert!(
                format!("{rc_out}\n{rc_err}").contains("ignore-dirty-paths"),
                "unexpected reuse-from --required-case diag for ignore={ign}: {rc_out}\n{rc_err}"
            );
        }
    }

    // precommit rejects ignoring the receipt's proven_cases test dir while preserving unrelated ignore.
    write_lf(&repo.join("src/widget.js"), "export default 2;\n");
    let (code, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd,
        "--relevant-paths",
        "src/widget.js",
        "--required-case",
        req,
        "--test-results-format",
        "node-test-events",
        "--receipt-path",
        &receipt,
    ]);
    assert_eq!(code, 0, "re-verify after edit failed: {out}\n{err}");
    git_in(&repo, &["add", "src/widget.js"]);
    let (code, out, err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/widget.js",
        "--require-verify-receipt",
        &receipt,
        "--ignore-dirty-paths",
        "tests/",
    ]);
    assert_ne!(code, 0, "precommit must reject ignoring proven_cases dir");
    assert!(
        format!("{out}\n{err}").contains("ignore_dirty_paths"),
        "unexpected precommit diag: {out}\n{err}"
    );
    let (code, out, err) = run_b3(&[
        "guard",
        "precommit",
        "--repo-root",
        r,
        "--allowed-paths",
        "src/widget.js",
        "--require-verify-receipt",
        &receipt,
        "--ignore-dirty-paths",
        "src/unrelated.js",
    ]);
    assert_eq!(
        code, 0,
        "precommit with unrelated ignore must pass: {out}\n{err}"
    );

    // --- R2-2 siblings: live Node t.skip('') / t.todo('') rejected; unrelated todo allowed ---
    write_lf(
        &repo.join("tests/directives.test.mjs"),
        concat!(
            "import { test } from 'node:test';\n",
            "test('empty_skip', (t) => { t.skip(''); });\n",
            "test('empty_todo', (t) => { t.todo(''); });\n",
            "test('real_pass', () => {});\n",
        ),
    );
    let dir_cmd = format!(
        "node --test '--test-reporter={NODE_EVENTS_REPORTER_DATA_URL}' tests/directives.test.mjs"
    );
    let dir_receipt = canonical_test_artifact(&repo, "evidence/TDIR.verify");
    for target in ["empty_skip", "empty_todo"] {
        let (code, out, err) = run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "TDIR",
            "--verify-cmd",
            &dir_cmd,
            "--required-case",
            &format!("file=tests/directives.test.mjs|case={target}"),
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &dir_receipt,
        ]);
        assert_ne!(code, 0, "live Node empty-string {target} must be unproven");
        assert!(
            format!("{out}\n{err}").contains("VERIFY_CASE_UNPROVEN"),
            "unexpected diag for {target}: {out}\n{err}"
        );
    }
    let (code, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "TDIR",
        "--verify-cmd",
        &dir_cmd,
        "--required-case",
        "file=tests/directives.test.mjs|case=real_pass",
        "--test-results-format",
        "node-test-events",
        "--receipt-path",
        &dir_receipt,
    ]);
    assert_eq!(
        code, 0,
        "unrelated empty-string skip/todo must not block proven real_pass: {out}\n{err}"
    );

    // --- R2-3 siblings: live multi-file suite summary passes; contradictory counts fail closed ---
    write_lf(
        &repo.join("tests/mf_a.test.mjs"),
        "import { describe, it } from 'node:test';\ndescribe('SuiteA', () => { it('okA', () => {}); });\n",
    );
    write_lf(
        &repo.join("tests/mf_b.test.mjs"),
        "import { describe, it } from 'node:test';\ndescribe('SuiteB', () => { it('okB', () => {}); });\n",
    );
    let mf_cmd = format!(
        "node --test '--test-reporter={NODE_EVENTS_REPORTER_DATA_URL}' tests/mf_a.test.mjs tests/mf_b.test.mjs"
    );
    let mf_receipt = canonical_test_artifact(&repo, "evidence/TMF.verify");
    let (code, out, err) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        r,
        "--task-id",
        "TMF",
        "--verify-cmd",
        &mf_cmd,
        "--required-case",
        "file=tests/mf_a.test.mjs|suite=SuiteA|case=okA",
        "--required-case",
        "file=tests/mf_b.test.mjs|suite=SuiteB|case=okB",
        "--test-results-format",
        "node-test-events",
        "--receipt-path",
        &mf_receipt,
    ]);
    assert_eq!(code, 0, "multi-file Node summary must pass: {out}\n{err}");

    let req_c = RequiredTestCase::parse("file=a.mjs|case=target").unwrap();
    let mismatch_outcome = concat!(
        r#"{"type":"test:start","data":{"name":"target","nesting":0,"file":"a.mjs"}}"#,
        "\n",
        r#"{"type":"test:pass","data":{"name":"target","nesting":0,"details":{"type":"test"},"file":"a.mjs"}}"#,
        "\n",
        r#"{"type":"test:summary","data":{"success":true,"counts":{"tests":1,"passed":0,"skipped":1,"todo":0,"failed":0,"cancelled":0}}}"#
    );
    let rep = parse_node_test_events(&tmp.path, mismatch_outcome);
    assert!(!rep.complete);
    assert_eq!(
        rep.incomplete_reason.as_deref(),
        Some("contradictory_summary_counts")
    );
    assert!(matches!(
        evaluate_required_cases(std::slice::from_ref(&req_c), &rep, 0),
        RequiredCaseProofOutcome::Unproven { ref reason } if reason.contains("contradictory_summary_counts")
    ));

    // SEC-R2-1: Case-variant ignore path rejected on Windows/macOS.
    if cfg!(windows) || cfg!(target_os = "macos") {
        let (code, out, err) = run_b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "TCASE",
            "--verify-cmd",
            &cmd,
            "--relevant-paths",
            "src/widget.js",
            "--ignore-dirty-paths",
            "TESTS/widget.test.mjs",
            "--required-case",
            req,
            "--test-results-format",
            "node-test-events",
            "--receipt-path",
            &canonical_test_artifact(&repo, "evidence/TCASE.verify"),
        ]);
        assert_ne!(
            code, 0,
            "case-variant ignore must be rejected on case-insensitive FS"
        );
        assert!(
            format!("{out}\n{err}").contains("ignore-dirty-paths"),
            "unexpected diag: {out}\n{err}"
        );
    }

    // SEC-R2-2: Contradictory per-file counts.tests=0 with real leaf test fails closed,
    // and a skipped nesting=0 non-file record is never misclassified as synthetic_file_pass.
    let zero_file_summary = concat!(
        r#"{"type":"test:start","data":{"name":"real_test","nesting":0,"file":"a.mjs"}}"#,
        "\n",
        r#"{"type":"test:pass","data":{"name":"real_test","nesting":0,"skip":true,"details":{"type":"test"},"file":"a.mjs"}}"#,
        "\n",
        r#"{"type":"test:summary","data":{"success":true,"file":"a.mjs","counts":{"tests":0,"passed":0,"skipped":0,"todo":0,"failed":0,"cancelled":0}}}"#,
        "\n",
        r#"{"type":"test:summary","data":{"success":true,"counts":{"tests":1,"passed":1,"skipped":0,"todo":0,"failed":0,"cancelled":0}}}"#
    );
    let rep_zf = parse_node_test_events(&tmp.path, zero_file_summary);
    assert!(!rep_zf.complete);
    assert_eq!(
        rep_zf.incomplete_reason.as_deref(),
        Some("contradictory_summary_counts")
    );
    assert!(
        rep_zf.records.iter().all(|rec| !rec.synthetic_file_pass),
        "skipped non-file nesting=0 test must never be tagged synthetic_file_pass"
    );
}
/// A native process, not a mocked receipt, holds the verification command at a signal
/// barrier while an equivalent auto-reuse request arrives. The barrier is bounded so
/// the RED baseline cannot hang if it launches the second command.
#[test]
fn v299_t005_equivalent_execution_ownership_signal_barrier() {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let tmp = TempDirGuard::new("v299-t005-owner");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("src/a.txt"), "seed\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "seed"]);

    let r = repo.to_string_lossy().replace('\\', "/");
    let state_s = state.to_string_lossy().replace('\\', "/");
    let env = [("B3_STATE_DIR", state_s.as_str())];
    let (nc, nout, nerr) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            &r,
            "--slug",
            "v299-owner",
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(nc, 0, "{nout}\n{nerr}");
    let (rc, rout, rerr) = run_b3_env(
        &["guard", "resolve-run", "--repo-root", &r],
        None,
        &env,
        &[],
    );
    assert_eq!(rc, 0, "{rout}\n{rerr}");
    let run_dir = rout.trim();
    let owner_receipt = format!("{run_dir}/evidence/owner.verify");
    let contender_receipt = format!("{run_dir}/evidence/contender.verify");

    // Prior unrelated, valid contender evidence must not be overwritten or deleted
    // merely because a new request finds an equivalent execution already in progress.
    let (pc, pout, perr) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--verify-cmd",
            "echo prior",
            "--receipt-path",
            &contender_receipt,
            "--scope",
            "full",
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(pc, 0, "{pout}\n{perr}");
    let prior = fs::read(&contender_receipt).expect("prior contender receipt");

    // Each actual shell creates one unique PID-labelled marker. Shared
    // append-only lines could race when the distinct controls start together.
    // The per-fixture safety bounds are deliberately separate from production
    // defaults. A missed release is an explicit failure, never a silent PASS.
    const OWNER_TIMEOUT_MS: &str = "120000";
    const DISTINCT_TIMEOUT_MS: &str = "121000";
    let observe_limit = Duration::from_secs(60);
    let marker = tmp.path.join("executions");
    fs::create_dir(&marker).expect("private execution marker directory");
    let release = tmp.path.join("release");
    struct ReleaseOnDrop<'a>(&'a Path);
    impl Drop for ReleaseOnDrop<'_> {
        fn drop(&mut self) {
            let _ = fs::write(self.0, b"go");
        }
    }
    let _release_on_drop = ReleaseOnDrop(&release);
    let mark = marker.to_string_lossy().replace('\\', "/");
    let gate = release.to_string_lossy().replace('\\', "/");
    let cmd = if cfg!(windows) {
        let m = mark.replace('\'', "''");
        let g = gate.replace('\'', "''");
        format!("$m = Join-Path '{m}' (\"$PID.marker.\" + [DateTime]::UtcNow.Ticks); try {{ $f = [IO.File]::Open($m, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None); $f.Dispose() }} catch {{ Write-Output 'fixture marker creation failed'; exit 91 }}; $deadline = [DateTime]::UtcNow.AddSeconds(90); while (!(Test-Path -LiteralPath '{g}') -and [DateTime]::UtcNow -lt $deadline) {{ Start-Sleep -Milliseconds 20 }}; if (!(Test-Path -LiteralPath '{g}')) {{ Write-Output 'fixture release not observed'; exit 91 }}; Write-Output 'owner-probe'")
    } else {
        let m = mark.replace('\'', "'\\''");
        let g = gate.replace('\'', "'\\''");
        format!("mktemp '{m}/'\"$$\"'.marker.XXXXXXXX' >/dev/null || exit 91; i=0; while [ ! -e '{g}' ] && [ \"$i\" -lt 4500 ]; do sleep 0.02; i=$((i+1)); done; if [ ! -e '{g}' ]; then printf 'fixture release not observed\\n' >&2; exit 91; fi; printf 'owner-probe\\n'")
    };
    let count = || {
        fs::read_dir(&marker)
            .expect("execution markers")
            .map(|entry| entry.expect("marker entry"))
            .filter(|entry| entry.file_type().expect("marker type").is_file())
            .count()
    };
    let wait_marker = |child: &mut std::process::Child, expected: usize| {
        let start = Instant::now();
        while count() < expected
            && child.try_wait().expect("control poll").is_none()
            && start.elapsed() < observe_limit
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        count() == expected && child.try_wait().expect("held control poll").is_none()
    };
    let spawn = |receipt: &str| {
        Command::new(env!("CARGO_BIN_EXE_b3"))
            .args([
                "guard",
                "verify-run",
                "--repo-root",
                &r,
                "--scope",
                "full",
                "--verify-cmd",
                &cmd,
                "--receipt-path",
                receipt,
                "--reuse-from",
                "auto",
                "--timeout-ms",
                OWNER_TIMEOUT_MS,
            ])
            .env("B3_STATE_DIR", &state_s)
            .env_remove("B3_T005_FIXTURE_ENV")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start native verification")
    };

    let mut owner = spawn(&owner_receipt);
    if !wait_marker(&mut owner, 1) {
        write_lf(&release, "go");
        let out = owner.wait_with_output().expect("wait owner startup");
        panic!(
            "owner never entered command: {:?} {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let mut contender = spawn(&contender_receipt);
    let wait = Instant::now();
    while count() < 2
        && contender.try_wait().expect("contender poll").is_none()
        && owner.try_wait().expect("owner held poll").is_none()
        && wait.elapsed() < observe_limit
    {
        std::thread::sleep(Duration::from_millis(10));
    }
    let observed = count();
    let owner_held = owner.try_wait().expect("owner pre-release poll").is_none();
    let contender_exited = contender
        .try_wait()
        .expect("contender pre-release poll")
        .is_some();
    let prior_while_active = fs::read(&contender_receipt).ok();
    write_lf(&release, "go");
    let owner_out = owner.wait_with_output().expect("wait owner");
    let contender_out = contender.wait_with_output().expect("wait contender");
    let owner_text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&owner_out.stdout),
        String::from_utf8_lossy(&owner_out.stderr)
    );
    let contender_text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&contender_out.stdout),
        String::from_utf8_lossy(&contender_out.stderr)
    );
    assert!(
        owner_out.status.success() && owner_text.contains("VERIFY_PASS:"),
        "{owner_text}"
    );
    assert_eq!(
        observed, 1,
        "equivalent request executed twice: {contender_text}"
    );
    assert_eq!(
        count(),
        1,
        "equivalent command executed after owner release"
    );
    assert!(
        !contender_out.status.success() && contender_text.contains("VERIFY_RUNNING"),
        "{contender_text}"
    );
    assert!(
        owner_held && contender_exited,
        "equivalent contender must decline while owner remains held: {owner_text}
{contender_text}"
    );
    assert_eq!(prior_while_active.as_deref(), Some(prior.as_slice()));
    assert_eq!(fs::read(&contender_receipt).unwrap(), prior);

    let retry = spawn(&contender_receipt).wait_with_output().expect("retry");
    let retry_text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&retry.stdout),
        String::from_utf8_lossy(&retry.stderr)
    );
    assert!(
        retry.status.success() && retry_text.contains("VERIFY_REUSED"),
        "{retry_text}"
    );
    assert_eq!(
        count(),
        1,
        "validated completed reuse must not rerun command"
    );

    // Overlap non-equivalent requests with a second active owner; each must
    // execute, not merely decline completed reuse after owner publication.
    fs::remove_file(&release).expect("reset private barrier");
    let alt = format!("{cmd}; echo second-identity");
    let request = |name: &str,
                   command: &str,
                   scope: &str,
                   timeout: &str,
                   extra: &[&str],
                   different_env: bool| {
        let receipt = format!("{run_dir}/evidence/{name}.verify");
        let mut proc = Command::new(env!("CARGO_BIN_EXE_b3"));
        proc.args([
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--scope",
            scope,
            "--verify-cmd",
            command,
            "--receipt-path",
            &receipt,
            "--reuse-from",
            "auto",
            "--timeout-ms",
            timeout,
        ])
        .args(extra)
        .env("B3_STATE_DIR", &state_s)
        .env_remove("B3_T005_FIXTURE_ENV");
        if different_env {
            proc.env("B3_T005_FIXTURE_ENV", "different");
        }
        proc.stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start native identity control")
    };
    let describe = |o: &std::process::Output| {
        format!(
            "{}\n{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        )
    };
    let mut main = request("identity-main", &alt, "full", OWNER_TIMEOUT_MS, &[], false);
    let mut expected = 2;
    let main_started = wait_marker(&mut main, expected);
    let claims = fs::read_dir(run_dir)
        .expect("verified run directory")
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with(".verify-active-")
        })
        .collect::<Vec<_>>();
    let claim_count = claims.len();
    // Capture the owner-created claim, not a guessed identity, for simulated
    // abandoned/malformed controls after the actual owner finishes.
    let (claim_path, claim_token) = if claims.len() == 1 {
        let path = claims[0].path();
        (path.clone(), fs::read(&path).unwrap_or_default())
    } else {
        (tmp.path.join("missing-claim"), Vec::new())
    };
    // A distinct command may run with a distinct destination, but cannot
    // acquire the already reserved native receipt/log publication target.
    let destination_conflict = request(
        "identity-main",
        "echo destination-control",
        "full",
        OWNER_TIMEOUT_MS,
        &[],
        false,
    )
    .wait_with_output()
    .expect("wait destination boundary");
    assert_eq!(
        destination_conflict.status.code(),
        Some(2),
        "{}",
        describe(&destination_conflict)
    );
    assert!(describe(&destination_conflict).contains("artifact destination is reserved"));
    assert!(!Path::new(&format!("{run_dir}/evidence/identity-main.verify")).exists());
    let altered_cmd = format!("{alt}; echo distinct-command");
    let result_a = tmp
        .path
        .join("identity-results-a.jsonl")
        .to_string_lossy()
        .replace('\\', "/");
    let result_b = tmp
        .path
        .join("identity-results-b.jsonl")
        .to_string_lossy()
        .replace('\\', "/");
    let controls = [
        (
            "identity-command",
            altered_cmd.as_str(),
            "full",
            OWNER_TIMEOUT_MS,
            &[][..],
            false,
        ),
        (
            "identity-env",
            alt.as_str(),
            "full",
            OWNER_TIMEOUT_MS,
            &[][..],
            true,
        ),
        (
            "identity-scope",
            alt.as_str(),
            "scoped",
            OWNER_TIMEOUT_MS,
            &["--relevant-paths", "src/a.txt"][..],
            false,
        ),
        (
            "identity-case",
            alt.as_str(),
            "full",
            OWNER_TIMEOUT_MS,
            &[
                "--required-case",
                "file=src/a.txt|case=unproven",
                "--test-results-format",
                "b3-test-results-v1",
            ][..],
            false,
        ),
        (
            "identity-case-format",
            alt.as_str(),
            "full",
            OWNER_TIMEOUT_MS,
            &[
                "--required-case",
                "file=src/a.txt|case=unproven",
                "--test-results-format",
                "node-test-events",
            ][..],
            false,
        ),
        (
            "identity-case-results-a",
            alt.as_str(),
            "full",
            OWNER_TIMEOUT_MS,
            &[
                "--required-case",
                "file=src/a.txt|case=unproven",
                "--test-results-format",
                "b3-test-results-v1",
                "--test-results-file",
                result_a.as_str(),
            ][..],
            false,
        ),
        (
            "identity-case-results-b",
            alt.as_str(),
            "full",
            OWNER_TIMEOUT_MS,
            &[
                "--required-case",
                "file=src/a.txt|case=unproven",
                "--test-results-format",
                "b3-test-results-v1",
                "--test-results-file",
                result_b.as_str(),
            ][..],
            false,
        ),
        (
            "identity-timeout",
            alt.as_str(),
            "full",
            DISTINCT_TIMEOUT_MS,
            &[][..],
            false,
        ),
    ];
    let mut children = Vec::new();
    for (name, command, scope, timeout, opts, env_delta) in controls {
        children.push((
            name,
            request(name, command, scope, timeout, opts, env_delta),
        ));
    }
    // One shared observation deadline for the cohort, rather than independent
    // per-child cutoffs that can misattribute late aggregate markers.
    expected += children.len();
    let start = Instant::now();
    while count() < expected
        && main.try_wait().expect("main held poll").is_none()
        && children
            .iter_mut()
            .all(|(_, child)| child.try_wait().expect("cohort held poll").is_none())
        && start.elapsed() < observe_limit
    {
        std::thread::sleep(Duration::from_millis(10));
    }
    let observed_before_release = count();
    let cohort_held = main.try_wait().expect("main pre-release poll").is_none()
        && children.iter_mut().all(|(_, child)| {
            child
                .try_wait()
                .expect("control pre-release poll")
                .is_none()
        });
    // Every marker was created by an actual unique shell, exactly once, and
    // every requested control must still be held when the parent releases it.
    // Always release and join before asserting, including failed observation.
    write_lf(&release, "go");
    let main_out = main.wait_with_output().expect("wait identity-main");
    let outputs: Vec<_> = children
        .into_iter()
        .map(|(name, child)| (name, child.wait_with_output().expect("wait control")))
        .collect();
    assert!(
        main_started && main_out.status.success(),
        "{}",
        describe(&main_out)
    );
    assert_eq!(claim_count, 1, "one initial claim");
    assert!(!claim_token.is_empty());
    assert_eq!(
        observed_before_release,
        expected,
        "all distinct command markers must be observed before release: {:?}",
        outputs
            .iter()
            .map(|(name, output)| (*name, describe(output)))
            .collect::<Vec<_>>()
    );
    assert!(
        cohort_held,
        "the owner and every distinct control must remain held until release: {:?}",
        outputs
            .iter()
            .map(|(name, output)| (*name, describe(output)))
            .collect::<Vec<_>>()
    );
    for (name, output) in outputs {
        if name.starts_with("identity-case") {
            assert!(
                !output.status.success() && describe(&output).contains("VERIFY_CASE_UNPROVEN"),
                "{}",
                describe(&output)
            );
        } else {
            assert!(
                output.status.success() && describe(&output).contains("VERIFY_PASS:"),
                "{}",
                describe(&output)
            );
        }
    }
    assert_eq!(count(), expected);
    assert!(
        !claim_path.exists(),
        "owner must release its claim after publication"
    );

    // A crash-stranded claim is simulated using the exact owner-created bytes
    // inside this fixture. Its presence does not certify completed evidence.
    fs::write(&claim_path, &claim_token).expect("simulate abandoned owner claim");
    let abandoned = request(
        "identity-abandoned",
        &alt,
        "full",
        OWNER_TIMEOUT_MS,
        &[],
        false,
    )
    .wait_with_output()
    .expect("wait abandoned");
    assert!(
        !abandoned.status.success() && describe(&abandoned).contains("VERIFY_RUNNING"),
        "{}",
        describe(&abandoned)
    );
    assert_eq!(fs::read(&claim_path).unwrap(), claim_token);
    assert_eq!(count(), expected);
    assert!(!Path::new(&format!("{run_dir}/evidence/identity-abandoned.verify")).exists());
    fs::write(&claim_path, b"malformed").expect("simulate malformed claim");
    let malformed = request(
        "identity-malformed",
        &alt,
        "full",
        OWNER_TIMEOUT_MS,
        &[],
        false,
    )
    .wait_with_output()
    .expect("wait malformed");
    assert!(
        !malformed.status.success() && describe(&malformed).contains("VERIFY_RUN_FAIL"),
        "{}",
        describe(&malformed)
    );
    assert_eq!(fs::read(&claim_path).unwrap(), b"malformed");
    assert_eq!(count(), expected);
    fs::remove_file(&claim_path).expect("remove simulated claim from private fixture");
    let outside = tmp.path.join("claim-link-target");
    fs::create_dir(&outside).unwrap();
    write_lf(&outside.join("untouched"), "preserve");
    create_dir_link(&claim_path, &outside);
    let linked = request(
        "identity-linked",
        &alt,
        "full",
        OWNER_TIMEOUT_MS,
        &[],
        false,
    )
    .wait_with_output()
    .expect("wait linked");
    assert!(
        !linked.status.success() && describe(&linked).contains("VERIFY_RUN_FAIL"),
        "{}",
        describe(&linked)
    );
    assert_eq!(
        fs::read_to_string(outside.join("untouched"))
            .unwrap()
            .trim(),
        "preserve"
    );
    assert_eq!(count(), expected);
    remove_dir_link_only(&claim_path);

    // A failed command releases its claim, but never becomes reusable PASS.
    let failure_cmd = format!("{alt}; exit 7");
    for name in ["identity-fail-a", "identity-fail-b"] {
        let failed = request(name, &failure_cmd, "full", OWNER_TIMEOUT_MS, &[], false)
            .wait_with_output()
            .expect("wait failed control");
        expected += 1;
        assert!(
            !failed.status.success() && describe(&failed).contains("VERIFY_FAIL:"),
            "{}",
            describe(&failed)
        );
        assert_eq!(count(), expected);
    }

    // A changed effective tree is distinct. The overlapping old execution must
    // fail on drift rather than certify the fresh revision.
    fs::remove_file(&release).expect("reset private tree barrier");
    let tree_cmd = format!("{alt}; echo tree-control");
    let mut old_tree = request(
        "identity-tree-old",
        &tree_cmd,
        "full",
        OWNER_TIMEOUT_MS,
        &[],
        false,
    );
    expected += 1;
    let old_started = wait_marker(&mut old_tree, expected);
    write_lf(&repo.join("src/a.txt"), "changed\n");
    let mut new_tree = request(
        "identity-tree-new",
        &tree_cmd,
        "full",
        OWNER_TIMEOUT_MS,
        &[],
        false,
    );
    expected += 1;
    let new_started = wait_marker(&mut new_tree, expected);
    let old_held = old_tree
        .try_wait()
        .expect("old tree pre-release poll")
        .is_none();
    write_lf(&release, "go");
    let old_out = old_tree.wait_with_output().expect("wait old tree");
    let new_out = new_tree.wait_with_output().expect("wait new tree");
    assert!(
        old_started && new_started && old_held,
        "{}\n{}",
        describe(&old_out),
        describe(&new_out)
    );
    assert!(
        !old_out.status.success() && describe(&old_out).contains("INPUT_MUTATED"),
        "{}",
        describe(&old_out)
    );
    assert!(
        new_out.status.success() && describe(&new_out).contains("VERIFY_PASS:"),
        "{}",
        describe(&new_out)
    );
    assert_eq!(count(), expected);

    // Exercise the missed-release branch without a real safety-deadline wait.
    // It must produce actual failed verification, never a false completed PASS.
    fs::remove_file(&release).expect("reset private missed-release barrier");
    let missed_release_cmd = if cfg!(windows) {
        cmd.replace("AddSeconds(90)", "AddSeconds(0)")
    } else {
        cmd.replace("-lt 4500", "-lt 0")
    };
    assert_ne!(missed_release_cmd, cmd);
    let missed = request(
        "identity-missed-release",
        &missed_release_cmd,
        "full",
        OWNER_TIMEOUT_MS,
        &[],
        false,
    )
    .wait_with_output()
    .expect("wait missed release control");
    expected += 1;
    assert!(
        !missed.status.success() && describe(&missed).contains("VERIFY_FAIL:"),
        "{}",
        describe(&missed)
    );
    let missed_receipt =
        fs::read_to_string(format!("{run_dir}/evidence/identity-missed-release.verify"))
            .expect("missed-release terminal receipt");
    assert_eq!(extract_kv(&missed_receipt, "status"), Some("FAIL"));
    assert_eq!(extract_kv(&missed_receipt, "exit_code"), Some("91"));
    assert_eq!(count(), expected);
    write_lf(&release, "go");
}

#[test]
fn v299_t011_extensionless_cargo_config_invalidates_native_receipts() {
    use std::process::Command;

    let tmp = TempDirGuard::new("v299-t011-cargo-config");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    write_lf(
        &repo.join("Cargo.toml"),
        "[package]\nname = \"t011-probe\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write_lf(&repo.join("src/lib.rs"), "pub fn untouched() {}\n");
    write_lf(
        &repo.join("Cargo.lock"),
        "version = 3\n\n[[package]]\nname = \"t011-probe\"\nversion = \"0.1.0\"\n",
    );
    let cfg = repo.join(".cargo/config");
    let valid = "[net]\noffline = true\n";
    let invalid = "[net\n";
    write_lf(&cfg, valid);
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed cargo fixture"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    let r = repo.to_str().unwrap();
    let cmd = "cargo metadata --locked --offline --no-deps --format-version 1";
    let direct = || {
        Command::new("cargo")
            .args([
                "metadata",
                "--locked",
                "--offline",
                "--no-deps",
                "--format-version",
                "1",
            ])
            .current_dir(&repo)
            .output()
            .unwrap()
    };
    let initial = direct();
    assert!(
        initial.status.success(),
        "valid legacy Cargo config: {:?}",
        initial
    );

    let run = |name: &str, reuse: Option<&str>| {
        let receipt = canonical_test_artifact(&repo, &format!("evidence/{name}.verify"));
        let mut args = vec![
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--verify-cmd",
            cmd,
            "--receipt-path",
            &receipt,
            "--scope",
            "scoped",
            "--relevant-paths",
            "src/lib.rs",
        ];
        if let Some(prior) = reuse {
            args.extend(["--reuse-from", prior]);
        }
        let (rc, out, err) = run_b3(&args);
        (receipt, rc, format!("{out}\n{err}"))
    };
    let check = |receipt: &str| {
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            receipt,
            "--expected-cmd",
            cmd,
            "--expected-scope",
            "scoped",
            "--relevant-paths",
            "src/lib.rs",
        ])
    };
    let scope = |base: &str| {
        let (rc, out, err) = run_b3(&["guard", "diff-scope", "--repo-root", r, "--base-sha", base]);
        assert_eq!(rc, 0, "{out}\n{err}");
        out
    };
    let stale = |receipt: &str| {
        let (rc, out, err) = check(receipt);
        assert_eq!(rc, 2, "expected stale legacy config receipt: {out}\n{err}");
        assert!(out.contains("VERIFY_STALE:"), "{out}\n{err}");
    };
    let fresh = |receipt: &str| {
        let (rc, out, err) = check(receipt);
        assert_eq!(rc, 0, "{out}\n{err}");
        assert!(out.contains("VERIFY_VALID:"), "{out}");
    };

    let (receipt, rc, out) = run("valid", None);
    assert_eq!(rc, 0, "{out}");
    fresh(&receipt);

    // This is a real command semantic change, not only a simulated path.
    write_lf(&cfg, invalid);
    let raw = direct();
    assert!(
        !raw.status.success(),
        "Cargo ignored invalid extensionless config: {:?}",
        raw
    );
    assert!(
        String::from_utf8_lossy(&raw.stderr).contains("config"),
        "{raw:?}"
    );
    stale(&receipt);
    let (_, fail_rc, fail_out) = run("bad-config", Some(&receipt));
    assert_ne!(fail_rc, 0, "{fail_out}");
    assert!(
        fail_out.contains("VERIFY_FAIL:") && !fail_out.contains("VERIFY_REUSED:"),
        "{fail_out}"
    );
    let diff = scope(&base);
    assert!(
        diff.contains("recommended_verify_scope=full")
            && diff.contains("verify_scope_reason=manifest_or_config_change"),
        "{diff}"
    );

    write_lf(&cfg, valid);
    let (restored, rc, out) = run("restored", None);
    assert_eq!(rc, 0, "{out}");
    fresh(&restored);

    // Conservative manifest inventory includes nested config and index/WT sides.
    let nested = repo.join("nested/.cargo/config");
    write_lf(&nested, valid);
    stale(&restored);
    assert!(scope(&base).contains("recommended_verify_scope=full"));
    git_in(&repo, &["add", "nested/.cargo/config"]);
    let (staged, rc, out) = run("staged", None);
    assert_eq!(rc, 0, "{out}");
    fresh(&staged);
    write_lf(&nested, "[net]\noffline = false\n");
    stale(&staged);
    git_in(&repo, &["add", "nested/.cargo/config"]);
    git_in(&repo, &["commit", "-qm", "nested legacy config"]);
    stale(&restored);
    let nested_base = git_in(&repo, &["rev-parse", "HEAD"]);
    let (tracked, rc, out) = run("tracked", None);
    assert_eq!(rc, 0, "{out}");
    fresh(&tracked);

    fs::rename(&nested, repo.join("nested/.cargo/config.toml")).unwrap();
    stale(&tracked);
    assert!(scope(&nested_base).contains("recommended_verify_scope=full"));
    let (renamed, rc, out) = run("renamed", None);
    assert_eq!(rc, 0, "{out}");
    fs::remove_file(repo.join("nested/.cargo/config.toml")).unwrap();
    stale(&renamed);
    assert!(scope(&nested_base).contains("recommended_verify_scope=full"));
    git_in(&repo, &["add", "-A"]);
    git_in(&repo, &["commit", "-qm", "remove nested config"]);

    let (unrelated, rc, out) = run("unrelated", None);
    assert_eq!(rc, 0, "{out}");
    let unrelated_base = git_in(&repo, &["rev-parse", "HEAD"]);
    write_lf(&repo.join("src/other/config"), "unrelated text\n");
    fresh(&unrelated);
    let unrelated_scope = scope(&unrelated_base);
    assert!(
        !unrelated_scope.contains("verify_scope_reason=manifest_or_config_change"),
        "{unrelated_scope}"
    );
    let (_, rc, out) = run("unrelated-reuse", Some(&unrelated));
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("VERIFY_REUSED:"), "{out}");
}

#[test]
fn v299_t012_explicit_parser_and_results_path_reuse_contract() {
    let tmp = TempDirGuard::new("v299-t012-parser");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("tests/probe.test"), "alpha\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed parser probe"]);
    let r = repo.to_str().unwrap();
    let counter = tmp.path.join("executions");
    let report = r#"{"schema":"b3-test-results-v1","runner":"neutral-fixture","complete":true,"suite_failed":false,"cases":[{"file":"tests/probe.test","case":"alpha","status":"pass"}]}"#;
    let write_cmd = if cfg!(windows) {
        format!(
            "Set-Content -LiteralPath $env:B3_VERIFY_RESULTS_PATH -Value '{}'",
            report.replace('\'', "''")
        )
    } else {
        format!("printf '%s\\n' '{}' > \"$B3_VERIFY_RESULTS_PATH\"", report)
    };
    // The standalone counter helper exits before a subsequent Windows
    // report writer can execute. Use a marker without an early exit.
    let marker_path = counter.to_string_lossy().replace('\\', "/");
    let marker_cmd = if cfg!(windows) {
        format!(
            "Add-Content -LiteralPath '{}' -Value 'run'",
            marker_path.replace('\'', "''")
        )
    } else {
        format!(
            "printf 'run\\n' >> '{}'",
            marker_path.replace('\'', "'\\''")
        )
    };
    let cmd = format!("{marker_cmd}; {write_cmd}");
    let case = "file=tests/probe.test|case=alpha";
    let path = |name: &str| canonical_test_artifact(&repo, &format!("evidence/{name}.verify"));
    let count = || fs::read_to_string(&counter).map_or(0, |s| s.lines().count());
    let run = |dest: &str, parser: &str, reuse: Option<&str>, file: Option<&str>| {
        let mut args = vec![
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--verify-cmd",
            &cmd,
            "--task-id",
            "T012",
            "--receipt-path",
            dest,
            "--scope",
            "scoped",
            "--relevant-paths",
            "tests/probe.test",
            "--required-case",
            case,
            "--test-results-format",
            parser,
        ];
        if let Some(p) = reuse {
            args.extend(["--reuse-from", p]);
        }
        if let Some(p) = file {
            args.extend(["--test-results-file", p]);
        }
        run_b3(&args)
    };
    let check = |dest: &str| {
        run_b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            dest,
            "--expected-cmd",
            &cmd,
            "--expected-scope",
            "scoped",
            "--relevant-paths",
            "tests/probe.test",
            "--required-case",
            case,
        ])
    };
    let source = path("source");
    let (rc, out, err) = run(&source, "b3-test-results-v1", None, None);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert_eq!(count(), 1);
    let original = fs::read_to_string(&source).unwrap();
    assert!(original.contains("proven_cases_format=neutral-fixture\n"));
    assert!(original.contains("proven_cases_parser=b3-test-results-v1\n"));
    assert_eq!(check(&source).0, 0);

    // Native canonical parser aliases preserve proof reuse; runner label is not
    // overwritten with the parser identity.
    let alias = path("alias");
    let (rc, out, err) = run(&alias, "B3-TEST-RESULTS-V1", Some(&source), None);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(out.contains("VERIFY_REUSED:"), "{out}");
    assert_eq!(count(), 1);
    let alias_body = fs::read_to_string(&alias).unwrap();
    assert!(alias_body.contains("proven_cases_format=neutral-fixture\n"));
    assert!(alias_body.contains("proven_cases_parser=b3-test-results-v1\n"));

    // Same command and case, incompatible requested parser: baseline reused
    // the neutral proof even though actual Node event parsing is unproven.
    let mismatch = path("mismatch");
    let (rc, out, err) = run(&mismatch, "node-test-events", Some(&source), None);
    assert_eq!(rc, 1, "{out}\n{err}");
    assert!(
        out.contains("VERIFY_CASE_UNPROVEN") && !out.contains("VERIFY_REUSED:"),
        "{out}"
    );
    assert_eq!(count(), 2);

    // Legacy case proof remains valid for inspection but cannot prove an
    // explicit parser identity. Only the replacement's actual proof is stamped.
    let legacy = path("legacy");
    let legacy_body = original.replace("proven_cases_parser=b3-test-results-v1\n", "");
    write_lf(Path::new(&legacy), &legacy_body);
    assert_eq!(check(&legacy).0, 0);
    // An unspecified parser asks for case proof alone; retain the supported
    // historical contract rather than blanket-invalidating receipts.
    let (rc, out, err) = run(&path("legacy-proof-only"), "", Some(&legacy), None);
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(out.contains("VERIFY_REUSED:"), "{out}");
    assert_eq!(count(), 2);
    let (rc, out, err) = run(
        &path("legacy-dest"),
        "b3-test-results-v1",
        Some(&legacy),
        None,
    );
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(
        out.contains("VERIFY_PASS:") && !out.contains("VERIFY_REUSED:"),
        "{out}"
    );
    assert_eq!(count(), 3);
    assert_eq!(fs::read_to_string(&legacy).unwrap(), legacy_body);

    let malformed = path("malformed");
    for parser in ["unsupported", "NODE-TEST-EVENTS", "node-test-events"] {
        write_lf(
            Path::new(&malformed),
            &original.replace(
                "proven_cases_parser=b3-test-results-v1",
                &format!("proven_cases_parser={parser}"),
            ),
        );
        let (rc, out, err) = check(&malformed);
        assert_ne!(rc, 0, "{out}\n{err}");
        assert!(
            out.contains("VERIFY_CORRUPT: invalid proven_cases_parser"),
            "{out}"
        );
    }
    let (rc, out, err) = run(
        &path("malformed-dest"),
        "b3-test-results-v1",
        Some(&malformed),
        None,
    );
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(
        out.contains("VERIFY_PASS:") && !out.contains("VERIFY_REUSED:"),
        "{out}"
    );
    assert_eq!(count(), 4);

    // A raw result path is an actual output obligation, not proof material
    // that can be reconstructed from case receipt metadata.
    let results = tmp.path.join("fresh-results.json");
    let dest = path("explicit");
    let (rc, out, err) = run(
        &dest,
        "b3-test-results-v1",
        Some(&source),
        Some(results.to_str().unwrap()),
    );
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(
        out.contains("VERIFY_PASS:") && !out.contains("VERIFY_REUSED:"),
        "{out}"
    );
    assert_eq!(count(), 5);
    assert_eq!(fs::read_to_string(&results).unwrap().trim(), report);
    let prior = fs::read(&dest).unwrap();
    let unsafe_path = repo.join("tests/probe.test");
    let raw_input = fs::read(&unsafe_path).unwrap();
    let (rc, out, err) = run(
        &dest,
        "b3-test-results-v1",
        Some(&source),
        Some(unsafe_path.to_str().unwrap()),
    );
    assert_ne!(rc, 0, "{out}\n{err}");
    assert!(
        !out.contains("VERIFY_REUSED:") && !out.contains("VERIFY_PASS:"),
        "{out}"
    );
    assert_eq!(count(), 5);
    assert_eq!(fs::read(&dest).unwrap(), prior);
    assert_eq!(fs::read(&unsafe_path).unwrap(), raw_input);
    assert_eq!(fs::read_to_string(&source).unwrap(), original);
}

// v16 independent CLI controls: never infer authority from arbitrary generation,
// a status digest, the caller's choice of namespace, or an unsupported writer mode.
fn v2910_recovery_fixture_snapshot(root: &Path) -> Vec<(std::path::PathBuf, Option<Vec<u8>>)> {
    fn walk(root: &Path, dir: &Path, entries: &mut Vec<(std::path::PathBuf, Option<Vec<u8>>)>) {
        for entry in fs::read_dir(dir).expect("fixture state directory") {
            let entry = entry.expect("fixture state entry");
            let path = entry.path();
            let rel = path.strip_prefix(root).unwrap().to_path_buf();
            let ty = entry.file_type().unwrap();
            assert!(!ty.is_symlink(), "unexpected fixture link: {rel:?}");
            if ty.is_dir() {
                entries.push((rel, None));
                walk(root, &path, entries);
            } else {
                entries.push((rel, Some(fs::read(path).unwrap())));
            }
        }
    }

    let mut entries = Vec::new();
    walk(root, root, &mut entries);
    entries.sort();
    entries
}

#[test]
fn v2910_f10_recovery_cli_rejects_unbound_identity_and_unsupported_execution() {
    let tmp = TempDirGuard::new_non_git("v16-recovery-cli");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let state_root = tmp.path.join("state");
    let state = state_root.to_str().unwrap();
    let root = repo.to_str().unwrap();
    let run = ensure_test_run_dir(&repo, Some(&state_root), "ship");
    let peer_repo = tmp.path.join("peer-repo");
    clone_seeded_git_repo(&peer_repo);
    let peer = ensure_test_run_dir(&peer_repo, Some(&state_root), "research-ship");
    let run_id = run.file_name().unwrap().to_str().unwrap();
    let peer_id = peer.file_name().unwrap().to_str().unwrap();
    let receipt = run.join("evidence/T001.verify");
    let log = run.join("logs/T001.log");
    let peer_receipt = peer.join("evidence/T001.verify");
    let marker = tmp.path.join("unexpected-child");
    let receipt = receipt.to_str().unwrap();
    let log = log.to_str().unwrap();
    let peer_receipt = peer_receipt.to_str().unwrap();
    let raw_path = run.join("logs/raw-results.json");
    let raw_path = raw_path.to_str().unwrap();
    let touch = verify_cmd_touch_sentinel(&marker);
    // A successful short log is intentionally omitted. Force the existing
    // raw-byte retention threshold so this positive also checks log custody.
    let child_cmd = if cfg!(windows) {
        format!(
            "{}; [Console]::Out.WriteLine(('P' * 16384)); exit 0",
            touch.trim_end_matches("; exit 0")
        )
    } else {
        format!("{touch}; printf '%16384s' P")
    };
    let generation = "0".repeat(64);
    let invoke = |args: &[&str]| {
        run_b3_env(
            args,
            Some(&repo),
            &[("B3_STATE_DIR", state)],
            &["B3_RUN_ID"],
        )
    };
    let query = |action: &str, ns: &str, id: &str, extra: &[&str]| {
        let mut args = vec![
            "guard",
            "verify-recovery",
            "--repo-root",
            root,
            "--namespace",
            ns,
            "--run-id",
            id,
            "--action",
            action,
        ];
        args.extend_from_slice(extra);
        invoke(&args)
    };
    let before = v2910_recovery_fixture_snapshot(&state_root);
    for action in ["preview", "recover"] {
        for (case, (ns, id, opts)) in [
            (
                "ship",
                run_id,
                vec!["--receipt-path", receipt, "--log-path", log],
            ),
            (
                "ship",
                run_id,
                vec![
                    "--generation",
                    "malformed-generation",
                    "--receipt-path",
                    receipt,
                    "--log-path",
                    log,
                ],
            ),
            (
                "ship",
                run_id,
                vec![
                    "--generation",
                    &generation,
                    "--receipt-path",
                    receipt,
                    "--log-path",
                    log,
                ],
            ),
            (
                "ship",
                "absent-run-id",
                vec![
                    "--generation",
                    &generation,
                    "--receipt-path",
                    receipt,
                    "--log-path",
                    log,
                ],
            ),
            (
                "research-ship",
                peer_id,
                vec![
                    "--generation",
                    &generation,
                    "--receipt-path",
                    receipt,
                    "--log-path",
                    log,
                ],
            ),
            (
                "ship",
                run_id,
                vec![
                    "--generation",
                    &generation,
                    "--receipt-path",
                    peer_receipt,
                    "--log-path",
                    log,
                ],
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let (rc, out, err) = query(action, ns, id, &opts);
            let diag = format!("{out}\n{err}");
            if case < 2 {
                assert_eq!(rc, 1, "{action} invalid generation: {diag}");
                assert!(
                    diag.contains("preview|recover with exact --generation"),
                    "{diag}"
                );
            } else {
                assert_eq!(rc, 2, "{action} unbound identity: {diag}");
                assert!(diag.contains("VERIFY_RECOVERY_FAIL"), "{diag}");
                if case == 2 && cfg!(windows) {
                    assert!(
                        diag.contains("unknown generation")
                            || diag.contains("not a recoverable V3 cohort"),
                        "{diag}"
                    );
                }
            }
            assert_eq!(v2910_recovery_fixture_snapshot(&state_root), before);
        }
    }
    for opts in [
        vec!["--reuse-from", "auto"],
        vec![
            "--required-case",
            "file=src/app.txt|case=probe",
            "--test-results-format",
            "b3-test-results-v1",
            "--test-results-file",
            raw_path,
        ],
    ] {
        let mut args = vec![
            "guard",
            "verify-run",
            "--repo-root",
            root,
            "--receipt-path",
            receipt,
            "--log-path",
            log,
            "--task-id",
            "T001",
            "--scope",
            "full",
            "--verify-cmd",
            &child_cmd,
            "--recoverable-prelaunch",
        ];
        args.extend(opts);
        let (rc, out, err) = invoke(&args);
        assert_eq!(rc, 2, "unsupported writer mode not refused: {out}\n{err}");
        assert!(
            format!("{out}\n{err}")
                .contains("recoverable-prelaunch requires Windows inline Parent"),
            "{out}\n{err}"
        );
        assert!(!marker.exists(), "rejected verification started a child");
        assert_eq!(v2910_recovery_fixture_snapshot(&state_root), before);
    }

    // Activation discriminator: the supported opt-in path must actually run
    // a normal child on Windows, not merely reject every invocation.
    let result = invoke(&[
        "guard",
        "verify-run",
        "--repo-root",
        root,
        "--receipt-path",
        receipt,
        "--log-path",
        log,
        "--task-id",
        "T001",
        "--scope",
        "full",
        "--verify-cmd",
        &child_cmd,
        "--recoverable-prelaunch",
    ]);
    if cfg!(windows) {
        assert_eq!(result.0, 0, "{result:?}");
        assert!(result.1.contains("VERIFY_PASS"), "{result:?}");
        assert!(
            marker.exists(),
            "supported verification never entered child"
        );
        assert!(Path::new(receipt).is_file());
        assert!(Path::new(log).is_file());
        let check = invoke(&[
            "guard",
            "verify-check",
            "--repo-root",
            root,
            "--receipt-path",
            receipt,
        ]);
        assert_eq!(check.0, 0, "{check:?}");
        assert!(check.1.contains("VERIFY_VALID"), "{check:?}");
    } else {
        assert_eq!(result.0, 2, "{result:?}");
        assert!(
            result
                .1
                .contains("recoverable-prelaunch requires Windows inline Parent"),
            "{result:?}"
        );
        assert!(!marker.exists(), "unsupported host entered child");
        assert_eq!(v2910_recovery_fixture_snapshot(&state_root), before);
    }
}

#[test]
fn v2910_f12_live_legacy_claim_cannot_be_recovered_by_digest() {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let tmp = TempDirGuard::new_non_git("v16-recovery-legacy");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let state_root = tmp.path.join("state");
    let state = state_root.to_str().unwrap();
    let root = repo.to_str().unwrap();
    let run = ensure_test_run_dir(&repo, Some(&state_root), "ship");
    let run_id = run.file_name().unwrap().to_str().unwrap();
    let receipt = run.join("evidence/T001.verify");
    let log = run.join("logs/T001.log");
    let marker = tmp.path.join("child-ready");
    let release = tmp.path.join("release");
    let receipt = receipt.to_str().unwrap();
    let log = log.to_str().unwrap();
    let mark = marker.to_string_lossy().replace('\\', "/");
    let gate = release.to_string_lossy().replace('\\', "/");
    let cmd = if cfg!(windows) {
        let mark = mark.replace('\'', "''");
        let gate = gate.replace('\'', "''");
        format!("Set-Content -LiteralPath '{mark}' 'ready'; $deadline=[DateTime]::UtcNow.AddSeconds(60); while (!(Test-Path -LiteralPath '{gate}') -and [DateTime]::UtcNow -lt $deadline) {{ Start-Sleep -Milliseconds 20 }}; if (!(Test-Path -LiteralPath '{gate}')) {{ exit 91 }}; Write-Output 'done'")
    } else {
        let mark = mark.replace('\'', "'\\''");
        let gate = gate.replace('\'', "'\\''");
        format!("printf ready > '{mark}'; i=0; while [ ! -e '{gate}' ] && [ \"$i\" -lt 3000 ]; do sleep 0.02; i=$((i+1)); done; if [ ! -e '{gate}' ]; then exit 91; fi; printf done")
    };
    struct ReleaseOnDrop<'a>(&'a Path);
    impl Drop for ReleaseOnDrop<'_> {
        fn drop(&mut self) {
            let _ = fs::write(self.0, b"go");
        }
    }
    let _release = ReleaseOnDrop(&release);
    let mut owner = Command::new(env!("CARGO_BIN_EXE_b3"))
        .current_dir(&repo)
        .env("B3_STATE_DIR", state)
        .env_remove("B3_RUN_ID")
        .args([
            "guard",
            "verify-run",
            "--repo-root",
            root,
            "--receipt-path",
            receipt,
            "--log-path",
            log,
            "--scope",
            "full",
            "--task-id",
            "T001",
            "--verify-cmd",
            &cmd,
            "--timeout-ms",
            "90000",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start native legacy verification");
    let started = Instant::now();
    while !marker.exists()
        && owner.try_wait().unwrap().is_none()
        && started.elapsed() < Duration::from_secs(30)
    {
        std::thread::sleep(Duration::from_millis(10));
    }
    let held = marker.exists() && owner.try_wait().unwrap().is_none();
    if !held {
        write_lf(&release, "go");
        let result = owner.wait_with_output().unwrap();
        panic!(
            "legacy child never held: {:?}, {}, {}",
            result.status,
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    }
    let claims: Vec<_> = fs::read_dir(&run)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".verify-dest-")
        })
        .map(|path| fs::read(path).unwrap())
        .collect();
    let invoke = |extra: &[&str]| {
        let mut args = vec![
            "guard",
            "verify-recovery",
            "--repo-root",
            root,
            "--run-id",
            run_id,
            "--namespace",
            "ship",
            "--receipt-path",
            receipt,
            "--log-path",
            log,
        ];
        args.extend_from_slice(extra);
        run_b3_env(
            &args,
            Some(&repo),
            &[("B3_STATE_DIR", state)],
            &["B3_RUN_ID"],
        )
    };
    let before = v2910_recovery_fixture_snapshot(&state_root);
    let status = invoke(&["--action", "status"]);
    let mut refusals = Vec::new();
    for claim in &claims {
        let digest = b3::fs::sha256_bytes_hex(claim);
        for action in ["preview", "recover"] {
            let result = invoke(&["--action", action, "--generation", &digest]);
            let after = v2910_recovery_fixture_snapshot(&state_root);
            refusals.push((result, after));
        }
    }
    let still_held = owner.try_wait().unwrap().is_none();
    write_lf(&release, "go");
    let result = owner.wait_with_output().expect("join legacy verification");
    assert_eq!(claims.len(), 2, "exact native receipt/log claim pair");
    assert!(held && still_held, "legacy child exited before refusal");
    assert_eq!(status.0, 2, "{status:?}");
    assert!(status.1.contains("ACTIVE_OR_ABANDONED"), "{status:?}");
    assert_eq!(refusals.len(), 4);
    for ((rc, out, err), after) in refusals {
        assert_eq!(rc, 2, "legacy claim was not refused: {out}\n{err}");
        assert!(
            format!("{out}\n{err}").contains("VERIFY_RECOVERY_FAIL"),
            "{out}\n{err}"
        );
        assert_eq!(after, before, "denied operation mutated managed state");
    }
    assert!(
        result.status.success(),
        "normal legacy owner must still finish: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let (rc, out, err) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            root,
            "--receipt-path",
            receipt,
        ],
        Some(&repo),
        &[("B3_STATE_DIR", state)],
        &["B3_RUN_ID"],
    );
    assert_eq!(rc, 0, "{out}\n{err}");
    assert!(out.contains("VERIFY_VALID"), "{out}\n{err}");
}

#[test]
fn v2911_r03_verify_run_rejects_zero_tests_and_all_ignored_while_allowing_non_test() {
    let tmp = TempDirGuard::new("v2911-r03-zero-test");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let state_tmp = TempDirGuard::new("v2911-r03-state");
    let state = state_tmp.path.to_str().unwrap();
    let root = repo.to_str().unwrap();
    write_lf(&repo.join("src/app.rs"), "pub fn v() -> i32 { 1 }\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "add app"]);
    let (rc_nr, run_id, err_nr) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            root,
            "--slug",
            "r03-zero",
        ],
        Some(&repo),
        &[("B3_STATE_DIR", state)],
        &["B3_RUN_ID"],
    );
    assert_eq!(rc_nr, 0, "{run_id}\n{err_nr}");
    let run_id = run_id.trim();
    let run_dir = fs::read_dir(state_tmp.path.clone())
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path().join("ship").join("runs").join(run_id))
        .find(|p| p.is_dir())
        .expect("locate new-run dir");

    // 1. Simulated Cargo 0-test pass (RC 0, 0 passed) -> MUST fail closed as UNPROVEN (RC 1)
    let rec_zero = run_dir.join("evidence/R03_ZERO.verify");
    let cmd_zero = if cfg!(windows) {
        "Write-Output 'test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s'"
    } else {
        "printf 'test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s\\n'"
    };
    let (c1, o1, e1) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            root,
            "--task-id",
            "R03_ZERO",
            "--scope",
            "targeted",
            "--verify-cmd",
            cmd_zero,
            "--receipt-path",
            rec_zero.to_str().unwrap(),
            "--relevant-paths",
            "src/app.rs",
        ],
        Some(&repo),
        &[("B3_STATE_DIR", state)],
        &["B3_RUN_ID"],
    );
    assert_eq!(c1, 1, "R03: 0-test cargo pass must be rejected: {o1}\n{e1}");
    let r1 = fs::read_to_string(&rec_zero).unwrap();
    assert!(
        r1.contains("status=UNPROVEN") && r1.contains("zero_tests_executed"),
        "expected UNPROVEN + zero_tests_executed:\n{r1}"
    );

    // 2. Simulated Cargo all-ignored pass -> MUST fail closed as UNPROVEN (RC 1)
    let rec_ign = run_dir.join("evidence/R03_IGN.verify");
    let cmd_ign = if cfg!(windows) {
        "Write-Output 'test result: ok. 0 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 0.00s'"
    } else {
        "printf 'test result: ok. 0 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 0.00s\\n'"
    };
    let (c2, o2, e2) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            root,
            "--task-id",
            "R03_IGN",
            "--scope",
            "targeted",
            "--verify-cmd",
            cmd_ign,
            "--receipt-path",
            rec_ign.to_str().unwrap(),
            "--relevant-paths",
            "src/app.rs",
        ],
        Some(&repo),
        &[("B3_STATE_DIR", state)],
        &["B3_RUN_ID"],
    );
    assert_eq!(c2, 1, "R03: all-ignored pass must be rejected: {o2}\n{e2}");
    let r2 = fs::read_to_string(&rec_ign).unwrap();
    assert!(
        r2.contains("status=UNPROVEN") && r2.contains("all_tests_ignored"),
        "expected UNPROVEN + all_tests_ignored:\n{r2}"
    );

    // 3. Multi-binary Cargo (one 0-test binary + one passing binary) -> MUST PASS (RC 0)
    let rec_multi = run_dir.join("evidence/R03_MULTI.verify");
    let cmd_multi = if cfg!(windows) {
        "Write-Output 'test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s'; Write-Output 'test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s'"
    } else {
        "printf 'test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\\ntest result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s\\n'"
    };
    let (c3, o3, e3) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            root,
            "--task-id",
            "R03_MULTI",
            "--scope",
            "targeted",
            "--verify-cmd",
            cmd_multi,
            "--receipt-path",
            rec_multi.to_str().unwrap(),
            "--relevant-paths",
            "src/app.rs",
        ],
        Some(&repo),
        &[("B3_STATE_DIR", state)],
        &["B3_RUN_ID"],
    );
    assert_eq!(
        c3, 0,
        "R03: multi-binary with >0 aggregate passed must PASS: {o3}\n{e3}"
    );
    assert!(o3.contains("VERIFY_PASS"), "{o3}");

    // 4. Legitimate non-test command -> MUST PASS (RC 0)
    let rec_nontest = run_dir.join("evidence/R03_NONTEST.verify");
    let (c4, o4, e4) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            root,
            "--task-id",
            "R03_NONTEST",
            "--scope",
            "targeted",
            "--verify-cmd",
            "git diff --check",
            "--receipt-path",
            rec_nontest.to_str().unwrap(),
            "--relevant-paths",
            "src/app.rs",
        ],
        Some(&repo),
        &[("B3_STATE_DIR", state)],
        &["B3_RUN_ID"],
    );
    assert_eq!(
        c4, 0,
        "R03: non-test git diff --check must PASS: {o4}\n{e4}"
    );
    assert!(o4.contains("VERIFY_PASS"), "{o4}");
}

#[test]
fn v2911_r04_r05_diff_scope_advisory_and_js_runner_cli() {
    let tmp = TempDirGuard::new("v2911-r04-r05");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let root = repo.to_str().unwrap();
    write_lf(
        &repo.join("package.json"),
        r#"{"name":"demo","devDependencies":{"vitest":"^3.0.0"},"scripts":{"test":"vitest run"}}"#,
    );
    write_lf(
        &repo.join("src/components/Button.tsx"),
        "export const Button = () => 1;\n",
    );
    write_lf(
        &repo.join("src/utils/format.ts"),
        "export const fmt = (v: string) => v;\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "seed vitest react app"]);
    let base_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    // Commit 1: edit format.ts
    write_lf(
        &repo.join("src/utils/format.ts"),
        "export const fmt = (v: string) => v.trim();\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "edit util"]);
    let prev_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    // Working-tree delta: edit Button.tsx only
    write_lf(
        &repo.join("src/components/Button.tsx"),
        "export const Button = () => 2;\n",
    );
    let (c1, o1, e1) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        root,
        "--base-sha",
        &base_sha,
        "--prev-sha",
        &prev_sha,
    ]);
    assert_eq!(c1, 0, "{o1}\n{e1}");
    assert!(
        o1.contains("delta_affected_modules=src/components")
            && o1.contains("delta_unchanged_modules=src/utils")
            && o1.contains("delta_review_hint=advisory_path_groups_only")
            && o1.contains("suggested_test_targets=vitest-related:src/components/Button.tsx"),
        "expected R04 advisory hint and R05 vitest-related target:\n{o1}"
    );

    // Config change (vitest.config.ts) must widen BOTH review hint AND suggested_test_targets to full!
    write_lf(
        &repo.join("vitest.config.ts"),
        "export default { test: {} };\n",
    );
    let (c2, o2, e2) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        root,
        "--base-sha",
        &base_sha,
        "--prev-sha",
        &prev_sha,
    ]);
    assert_eq!(c2, 0, "{o2}\n{e2}");
    assert!(
        o2.contains("delta_review_hint=widen_cumulative:manifest_or_config")
            && o2.contains("recommended_verify_scope=full")
            && o2.contains("suggested_test_targets=full"),
        "R04/R05: vitest.config.ts change must fail closed to full:\n{o2}"
    );
}

#[test]
fn v2911_w13_cross_workflow_regression_suite() {
    // T046 integrated cross-workflow check: Jest runner isolation + unknown-runner fallback + delta widening
    let tmp = TempDirGuard::new("v2911-w13-cross");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let root = repo.to_str().unwrap();
    write_lf(
        &repo.join("package.json"),
        r#"{"name":"jest-demo","devDependencies":{"jest":"^29.7.0"},"scripts":{"test":"jest"}}"#,
    );
    write_lf(
        &repo.join("src/Button.tsx"),
        "export const Button = () => 1;\n",
    );
    write_lf(&repo.join("src/Button.test.tsx"), "test('ok', () => {});\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "seed jest app"]);
    let base_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    write_lf(
        &repo.join("src/Button.test.tsx"),
        "test('ok2', () => {});\n",
    );
    let (c1, o1, e1) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        root,
        "--base-sha",
        &base_sha,
    ]);
    assert_eq!(c1, 0, "{o1}\n{e1}");
    assert!(
        o1.contains("suggested_test_targets=jest:src/Button.test.tsx") && !o1.contains("vitest:"),
        "T046/R05: Jest repo must emit jest: and never vitest::\n{o1}"
    );

    // Deleting a tracked file in delta must widen review hint & fail closed suggested_test_targets to full
    fs::remove_file(repo.join("src/Button.tsx")).unwrap();
    let (c2, o2, e2) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        root,
        "--base-sha",
        &base_sha,
        "--prev-sha",
        &base_sha,
    ]);
    assert_eq!(c2, 0, "{o2}\n{e2}");
    assert!(
        o2.contains("delta_review_hint=widen_cumulative:deleted_or_renamed")
            && o2.contains("suggested_test_targets=full"),
        "T046/R04: deleted file must widen review hint and fail closed to full:\n{o2}"
    );
}

#[test]
fn v2911_r08_multi_command_zero_test_jest_and_stale_reuse() {
    let tmp = TempDirGuard::new("v2911-r08-verify");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let root = repo.to_str().unwrap();
    write_lf(&repo.join("src/app.rs"), "pub fn f() -> i32 { 1 }\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "seed r08"]);

    // Helper: emit simulated runner stdout lines while referencing the runner command shape in a
    // single shell-command invocation (`if ($false) { ... }` / `if false; then ...; fi` parses as
    // a real command segment in detect_test_runners_depth while printing exact controlled output).
    let emit_with_shape = |shape: &str, lines: &[&str]| -> String {
        if cfg!(windows) {
            let ps_shape = shape.replace("&&", ";");
            let prints: Vec<String> = lines
                .iter()
                .map(|l| format!("Write-Output '{}'", l.replace('\'', "''")))
                .collect();
            format!("if ($false) {{ {ps_shape} }}; {}", prints.join("; "))
        } else {
            let prints: Vec<String> = lines
                .iter()
                .map(|l| format!("printf '%s\\n' '{}'", l.replace('\'', "'\\''")))
                .collect();
            format!("if false; then {shape}; fi; {}", prints.join("; "))
        }
    };

    // 1. Case B: Two Cargo invocations where second executes 0 -> UNPROVEN(zero_tests_executed).
    let rec_b = common::canonical_test_artifact(&repo, "evidence/r08-case-b.verify");
    let cmd_b = emit_with_shape(
        "cargo test --lib real && cargo test --test empty",
        &[
            "test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s",
            "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out; finished in 0.00s",
        ],
    );
    let (cb, ob, eb) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        root,
        "--verify-cmd",
        &cmd_b,
        "--receipt-path",
        &rec_b,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/app.rs",
    ]);
    assert_eq!(cb, 1, "Case B must fail closed: {ob}\n{eb}");
    assert!(
        ob.contains("VERIFY_CASE_UNPROVEN:") && ob.contains("reason=zero_tests_executed"),
        "{ob}\n{eb}"
    );

    // 2. Case D: Two Cargo invocations both executing >0 -> VERIFY_PASS + verify_gate_policy=r08-v1,
    //    AND fresh R08 receipt CAN be legitimately reused on unchanged inputs!
    let rec_d = common::canonical_test_artifact(&repo, "evidence/r08-case-d.verify");
    let rec_d_reuse = common::canonical_test_artifact(&repo, "evidence/r08-case-d-reuse.verify");
    let cmd_d = emit_with_shape(
        "cargo test --lib a && cargo test --test b",
        &[
            "test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s",
            "test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s",
        ],
    );
    let (cd, od, ed) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        root,
        "--verify-cmd",
        &cmd_d,
        "--receipt-path",
        &rec_d,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/app.rs",
    ]);
    assert_eq!(cd, 0, "Case D must pass: {od}\n{ed}");
    let raw_d = fs::read_to_string(&rec_d).unwrap();
    assert!(
        raw_d.contains("verify_gate_policy=r08-v1\n"),
        "R08 multi-command receipt must stamp verify_gate_policy=r08-v1:\n{raw_d}"
    );
    let (cdr, odr, edr) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        root,
        "--verify-cmd",
        &cmd_d,
        "--receipt-path",
        &rec_d_reuse,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/app.rs",
        "--reuse-from",
        &rec_d,
    ]);
    assert_eq!(cdr, 0, "R08 valid receipt must reuse cleanly: {odr}\n{edr}");
    assert!(odr.contains("VERIFY_REUSED:"), "{odr}");
    assert!(
        fs::read_to_string(&rec_d_reuse)
            .unwrap()
            .contains("verify_gate_policy=r08-v1\n"),
        "reused R08 receipt must preserve verify_gate_policy=r08-v1"
    );

    // 3. Stale pre-R08 receipt (same valid tree/env/cmd_sha, but missing verify_gate_policy=r08-v1)
    //    MUST be rejected by BOTH verify-check AND verify-run --reuse-from!
    let rec_pre = common::canonical_test_artifact(&repo, "evidence/r08-pre-legacy.verify");
    let rec_after_pre = common::canonical_test_artifact(&repo, "evidence/r08-after-pre.verify");
    let legacy_body: String = raw_d
        .lines()
        .filter(|l| !l.starts_with("verify_gate_policy="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(Path::new(&rec_pre), &legacy_body);

    let (cc, oc, ec) = run_b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        root,
        "--receipt-path",
        &rec_pre,
        "--expected-cmd",
        &cmd_d,
        "--expected-scope",
        "scoped",
        "--relevant-paths",
        "src/app.rs",
    ]);
    assert_eq!(
        cc, 1,
        "pre-R08 multi-command receipt must fail verify-check: {oc}\n{ec}"
    );
    assert!(
        oc.contains("VERIFY_MISMATCH: pre-R08 receipt lacks multi-command/jest"),
        "{oc}\n{ec}"
    );

    let (cr, or, er) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        root,
        "--verify-cmd",
        &cmd_d,
        "--receipt-path",
        &rec_after_pre,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/app.rs",
        "--reuse-from",
        &rec_pre,
    ]);
    assert_eq!(cr, 0, "{or}\n{er}");
    assert!(
        or.contains("VERIFY_PASS:") && !or.contains("VERIFY_REUSED:"),
        "pre-R08 multi-command receipt must NOT be reused: {or}"
    );

    // 4. Case J: Discovery + real execution -> UNPROVEN(no_test_results_observed).
    let rec_j = common::canonical_test_artifact(&repo, "evidence/r08-case-j.verify");
    let cmd_j = emit_with_shape(
        "cargo test -- --list && cargo test --lib real",
        &[
            "test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s",
        ],
    );
    let (cj, oj, ej) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        root,
        "--verify-cmd",
        &cmd_j,
        "--receipt-path",
        &rec_j,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/app.rs",
    ]);
    assert_eq!(cj, 1, "Case J must fail closed: {oj}\n{ej}");
    assert!(
        oj.contains("VERIFY_CASE_UNPROVEN:") && oj.contains("reason=no_test_results_observed"),
        "{oj}\n{ej}"
    );

    // 5. §6.3 Jest zero-test & multi-Jest masking -> UNPROVEN; Jest passing -> PASS.
    let rec_jest_bad = common::canonical_test_artifact(&repo, "evidence/r08-jest-bad.verify");
    let cmd_jest_bad = emit_with_shape(
        "npx jest a.test.ts && npx jest --passWithNoTests empty",
        &[
            "Tests:       2 passed, 2 total",
            "No tests found, exiting with code 0",
        ],
    );
    let (cjb, ojb, ejb) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        root,
        "--verify-cmd",
        &cmd_jest_bad,
        "--receipt-path",
        &rec_jest_bad,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/app.rs",
    ]);
    assert_eq!(
        cjb, 1,
        "multi-Jest with 0-test invocation must fail closed: {ojb}\n{ejb}"
    );
    assert!(
        ojb.contains("VERIFY_CASE_UNPROVEN:") && ojb.contains("reason=zero_tests_executed"),
        "{ojb}\n{ejb}"
    );

    let rec_jest_ok = common::canonical_test_artifact(&repo, "evidence/r08-jest-ok.verify");
    let cmd_jest_ok = emit_with_shape("npx jest a.test.ts", &["Tests:       2 passed, 2 total"]);
    let (cjo, ojo, ejo) = run_b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        root,
        "--verify-cmd",
        &cmd_jest_ok,
        "--receipt-path",
        &rec_jest_ok,
        "--scope",
        "scoped",
        "--relevant-paths",
        "src/app.rs",
    ]);
    assert_eq!(cjo, 0, "passing Jest must pass: {ojo}\n{ejo}");
    assert!(ojo.contains("VERIFY_PASS:"), "{ojo}");
}
