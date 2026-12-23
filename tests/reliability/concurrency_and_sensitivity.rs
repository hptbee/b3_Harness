//! B3 Harness v2.9.3 PR A (`T004`): Deterministic `std::sync::Barrier` concurrency tests (`S08`),
//! real production-behavior sensitivity probes (`F06`), and seeded harness determinism self-tests.
//!
//! Single-owner integration binary (`D3`, `F01`): mounted exclusively in
//! `tests/plan_intelligence.rs` as `mod v293_concurrency_and_sensitivity;`.
//! Zero production behavior or public API changes (`F02`).

use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Barrier};
use std::thread;

use b3::guard::plan::{
    compute_graph, compute_invalidation, parse_plan_markdown, validate_plan, PlanCheckOptions,
};
use b3::guard::test_proof::{
    encode_proven_cases_field, evaluate_required_cases, hash_proven_cases,
    parse_and_verify_proven_cases_field, parse_node_test_events, RequiredCaseProofOutcome,
    RequiredTestCase,
};
use b3::json::parse_json;

use super::common::prop::{derive_trial_seed, parse_seed_str, run_seeded_trials, SeededRng};
use super::common::{
    clone_seeded_git_repo, ensure_test_run_dir, git_in, run_b3_env, run_b3_env_combined, write_lf,
    TempDirGuard,
};

fn ok_cmd() -> &'static str {
    if cfg!(windows) {
        "Write-Output 'ok'; exit 0"
    } else {
        "echo ok"
    }
}

fn build_progress_for_tasks(
    run_id: &str,
    repo: &std::path::Path,
    base_sha: &str,
    tasks: &[(&str, &str, &str)],
) -> String {
    let wr = repo.to_string_lossy().replace('\\', "/");
    let raw_cd = git_in(repo, &["rev-parse", "--git-common-dir"]);
    let cd_path = if std::path::Path::new(&raw_cd).is_absolute() {
        std::path::PathBuf::from(raw_cd)
    } else {
        repo.join(raw_cd)
    };
    let cd_canon = fs::canonicalize(&cd_path).unwrap_or(cd_path);
    let cd_s = cd_canon.to_string_lossy();
    let cd_norm = cd_s
        .strip_prefix(r"\\?\")
        .unwrap_or(&cd_s)
        .replace('\\', "/");
    let branch = git_in(repo, &["symbolic-ref", "--short", "-q", "HEAD"]);
    let b3_home = super::common::repo_root()
        .to_string_lossy()
        .replace('\\', "/");

    let mut md = format!(
        "# Progress\n\
         - run_id: {run_id}\n\
         - product_root: {wr}\n\
         - repo_common_dir: {cd_norm}\n\
         - b3_home: {b3_home}\n\
         - branch: {branch}\n\
         - plan_id: conc-plan\n\
         - run_base_sha: {base_sha}\n\
         - plan_version: 1\n\
         - status: active\n\n\
         ## Task Table\n\
         | Task | Status | Stage | Mode | Worker Root | Base SHA | Scope | Commit | Verify Receipt | Review | Integration | Plan FP | Reason | Impl Agent | Dispatch Plan Version | Dispatch FP |\n\
         | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n"
    );
    for (tid, scope, fp) in tasks {
        md.push_str(&format!(
            "| {tid} | pending | execution | SHARED_DISJOINT_WRITES | {wr} | {base_sha} | {scope} | none | pending | pending | pending | {fp} | none | none | none | none |\n"
        ));
    }
    md
}

#[test]
fn v293_pra_sens_prop_harness_seed_determinism_and_repro_output() {
    // Classification: CURRENT_BEHAVIOR (verifies T001 deterministic PRNG + REPRO_SEED diagnostics).

    // 1. Cross-platform SplitMix64 and boundary-input generator determinism.
    let mut r1 = SeededRng::new(0x1234_5678_9ABC_DEF0);
    let mut r2 = SeededRng::new(0x1234_5678_9ABC_DEF0);
    for _ in 0..32 {
        assert_eq!(r1.next_u64(), r2.next_u64());
        assert_eq!(r1.gen_boundary_input(), r2.gen_boundary_input());
    }

    // 2. Deterministic seed derivation and seed parsing.
    assert_eq!(
        derive_trial_seed(0x42, "suite_a", 7),
        derive_trial_seed(0x42, "suite_a", 7)
    );
    assert_ne!(
        derive_trial_seed(0x42, "suite_a", 7),
        derive_trial_seed(0x42, "suite_a", 8)
    );
    assert_eq!(parse_seed_str("0x1a2b").unwrap(), 0x1a2b);
    assert_eq!(parse_seed_str("42").unwrap(), 42);
    assert!(parse_seed_str("not-a-seed").is_err());

    // 3. Failing trial emits exact REPRO_SEED=0x... and B3_TEST_SEED=0x... diagnostics.
    let caught = panic::catch_unwind(AssertUnwindSafe(|| {
        run_seeded_trials("v293_repro_diagnostic_probe", 3, |idx, _seed, _rng| {
            if idx == 0 {
                panic!("intentional probe failure");
            }
        });
    }));
    let payload = caught.expect_err("probe trial must panic");
    let msg = payload
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_else(|| "non-string".to_string());
    assert!(
        msg.contains("REPRO_SEED=0x") && msg.contains("B3_TEST_SEED=0x"),
        "failure message must contain replay seed directives: {msg}"
    );
}

#[test]
fn v293_pra_sens_barrier_concurrent_overlapping_claims() {
    // S08 — Classification: CURRENT_BEHAVIOR.
    // Synchronizes 4 threads with `std::sync::Barrier` (zero sleep guesses) racing to claim
    // overlapping write path `src/shared.txt`. Exactly 1 must win and 3 must fail closed.
    let tmp = TempDirGuard::new("v293-s08-barrier-claims");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();

    for f in ["src/shared.txt", "src/d1.txt", "src/d2.txt"] {
        write_lf(&repo.join(f), "v1\n");
    }
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed s08 files"]);
    let base_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    let run_dir = ensure_test_run_dir(&repo, Some(&state_dir), "ship");
    let run_id = run_dir.file_name().unwrap().to_string_lossy().into_owned();
    let plan_md = concat!(
        "# Concurrent Plan\n- plan_id: conc-plan\n- version: 1\n- risk: LOW\n- size: S\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: src/shared.txt\n- acceptance_criteria:\n  - AC1: c1\n- verification: echo ok\n\n",
        "### T002\n- depends_on: []\n- scope: src/shared.txt\n- acceptance_criteria:\n  - AC1: c2\n- verification: echo ok\n\n",
        "### T003\n- depends_on: []\n- scope: src/shared.txt\n- acceptance_criteria:\n  - AC1: c3\n- verification: echo ok\n\n",
        "### T004\n- depends_on: []\n- scope: src/shared.txt\n- acceptance_criteria:\n  - AC1: c4\n- verification: echo ok\n\n",
        "### T005\n- depends_on: []\n- scope: src/d1.txt\n- acceptance_criteria:\n  - AC1: d1\n- verification: echo ok\n\n",
        "### T006\n- depends_on: []\n- scope: src/d2.txt\n- acceptance_criteria:\n  - AC1: d2\n- verification: echo ok\n",
    );
    let plan_path = run_dir.join("master-plan.md");
    write_lf(&plan_path, plan_md);

    let r = repo.to_string_lossy().into_owned();
    let sd = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", sd.as_str())];
    let (pc, po, pe) = run_b3_env(
        &[
            "guard",
            "plan-check",
            "--repo-root",
            &r,
            "--plan-path",
            plan_path.to_str().unwrap(),
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(pc, 0, "plan-check failed: {po}\n{pe}");
    let fp_for = |tid: &str| -> String {
        let prefix = format!("task|{tid}|fp=");
        po.lines()
            .find_map(|l| l.strip_prefix(&prefix)?.split('|').next())
            .expect("task fp")
            .to_string()
    };

    let fp1 = fp_for("T001");
    let fp2 = fp_for("T002");
    let fp3 = fp_for("T003");
    let fp4 = fp_for("T004");
    let fp5 = fp_for("T005");
    let fp6 = fp_for("T006");

    let prog = build_progress_for_tasks(
        &run_id,
        &repo,
        &base_sha,
        &[
            ("T001", "src/shared.txt", &fp1),
            ("T002", "src/shared.txt", &fp2),
            ("T003", "src/shared.txt", &fp3),
            ("T004", "src/shared.txt", &fp4),
            ("T005", "src/d1.txt", &fp5),
            ("T006", "src/d2.txt", &fp6),
        ],
    );
    write_lf(&run_dir.join("progress.md"), &prog);

    // 1. Overlapping write-write race across 4 threads synchronized by Barrier.
    let barrier = Arc::new(Barrier::new(4));
    let racers = [
        ("T001", "race-1", fp1),
        ("T002", "race-2", fp2),
        ("T003", "race-3", fp3),
        ("T004", "race-4", fp4),
    ];
    let mut handles = Vec::new();
    for (tid, aid, fp) in racers {
        let b = Arc::clone(&barrier);
        let r_c = r.clone();
        let sd_c = sd.clone();
        let rid_c = run_id.clone();
        handles.push(thread::spawn(move || {
            b.wait();
            run_b3_env_combined(
                &[
                    "guard",
                    "run-dispatch",
                    "--repo-root",
                    &r_c,
                    "--namespace",
                    "ship",
                    "--run-id",
                    &rid_c,
                    "--action",
                    "record",
                    "--task-id",
                    tid,
                    "--agent-id",
                    aid,
                    "--plan-version",
                    "1",
                    "--fingerprint",
                    &fp,
                    "--mode",
                    "SHARED_DISJOINT_WRITES",
                    "--worker-root",
                    &r_c,
                    "--write-paths",
                    "src/shared.txt",
                ],
                None,
                &[("B3_STATE_DIR", sd_c.as_str())],
                &[],
            )
        }));
    }
    let results: Vec<(i32, String, String)> =
        handles.into_iter().map(|h| h.join().unwrap()).collect();
    let winners = results.iter().filter(|(code, _, _)| *code == 0).count();
    assert_eq!(
        winners, 1,
        "exactly 1 overlapping claim must win under Barrier race; results={results:?}"
    );
    let losers: Vec<_> = results.iter().filter(|(code, _, _)| *code != 0).collect();
    assert_eq!(losers.len(), 3, "expected 3 losing racers: {results:?}");
    for (code, out, err) in &losers {
        assert_eq!(
            *code, 2,
            "every losing overlapping claim must exit 2 (DISPATCH_CONFLICT), got {code}: {out}\n{err}"
        );
        assert!(
            format!("{out}\n{err}").contains("DISPATCH_CONFLICT:"),
            "every losing overlapping claim must report DISPATCH_CONFLICT: {out}\n{err}"
        );
    }

    // 2. Disjoint concurrent claims (T005 -> src/d1.txt, T006 -> src/d2.txt) must BOTH succeed.
    let disjoint_barrier = Arc::new(Barrier::new(2));
    let disjoint_racers = [
        ("T005", "disjoint-1", fp5, "src/d1.txt"),
        ("T006", "disjoint-2", fp6, "src/d2.txt"),
    ];
    let mut d_handles = Vec::new();
    for (tid, aid, fp, path) in disjoint_racers {
        let b = Arc::clone(&disjoint_barrier);
        let r_c = r.clone();
        let sd_c = sd.clone();
        let rid_c = run_id.clone();
        d_handles.push(thread::spawn(move || {
            b.wait();
            run_b3_env_combined(
                &[
                    "guard",
                    "run-dispatch",
                    "--repo-root",
                    &r_c,
                    "--namespace",
                    "ship",
                    "--run-id",
                    &rid_c,
                    "--action",
                    "record",
                    "--task-id",
                    tid,
                    "--agent-id",
                    aid,
                    "--plan-version",
                    "1",
                    "--fingerprint",
                    &fp,
                    "--mode",
                    "SHARED_DISJOINT_WRITES",
                    "--worker-root",
                    &r_c,
                    "--write-paths",
                    path,
                ],
                None,
                &[("B3_STATE_DIR", sd_c.as_str())],
                &[],
            )
        }));
    }
    let d_results: Vec<(i32, String, String)> =
        d_handles.into_iter().map(|h| h.join().unwrap()).collect();
    let d_winners = d_results.iter().filter(|(code, _, _)| *code == 0).count();
    assert_eq!(
        d_winners, 2,
        "both disjoint concurrent claims must succeed cleanly: {d_results:?}"
    );

    // 3. Verify run-check reloads exactly 3 active reservations (1 winner + 2 disjoint) with zero corruption.
    let (rc, ro, re) = run_b3_env(
        &[
            "guard",
            "run-check",
            "--repo-root",
            &r,
            "--namespace",
            "ship",
            "--format",
            "json",
        ],
        None,
        &envs,
        &[],
    );
    assert!(rc == 0 || rc == 2, "run-check failed: {rc}\n{ro}\n{re}");
    assert!(!ro.contains("DISPATCH_CORRUPT"), "got: {ro}");
    let parsed = parse_json(&ro).expect("valid run-check json");
    let active_len = parsed
        .get("active_reservations")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    assert_eq!(active_len, 3, "expected 3 active reservations: {ro}");

    // 4. PR B F03: Verify all 3 concurrent winners allocated strictly unique monotonic attempt_seq
    //    values {1, 2, 3} under lock and .attempt-seq high-water mark equals 3.
    let disp_dir = run_dir.join("dispatches");
    let mut seqs: Vec<u64> = Vec::new();
    for entry in fs::read_dir(&disp_dir).unwrap().filter_map(Result::ok) {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("dispatch") {
            let text = fs::read_to_string(&p).unwrap();
            let seq = text
                .lines()
                .find_map(|l| l.strip_prefix("attempt_seq="))
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or_else(|| panic!("missing attempt_seq in {}:\n{text}", p.display()));
            seqs.push(seq);
        }
    }
    seqs.sort_unstable();
    assert_eq!(
        seqs,
        vec![1, 2, 3],
        "concurrent winners must allocate unique monotonic attempt_seq 1..=3"
    );
    let hwm = fs::read_to_string(run_dir.join(".attempt-seq"))
        .expect("missing .attempt-seq high-water file");
    assert_eq!(hwm.trim(), "3", "expected .attempt-seq=3, got '{hwm}'");
}

#[test]
fn v293_pra_sens_barrier_concurrent_verify_spool_and_receipt_isolation() {
    // S08 — Classification: CURRENT_BEHAVIOR.
    // Concurrent `verify-run` calls on distinct tasks in the same run must isolate spools & receipts cleanly.
    let tmp = TempDirGuard::new("v293-s08-barrier-verify");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let run_dir = ensure_test_run_dir(&repo, Some(&state_dir), "ship");

    let r = repo.to_string_lossy().into_owned();
    let sd = state_dir.to_string_lossy().into_owned();
    let barrier = Arc::new(Barrier::new(2));
    let specs = [
        ("T001", "src/app.txt", run_dir.join("evidence/T001.verify")),
        (
            "T002",
            "docs/guide.md",
            run_dir.join("evidence/T002.verify"),
        ),
    ];
    let mut handles = Vec::new();
    for (tid, rel, rcpt) in &specs {
        let b = Arc::clone(&barrier);
        let r_c = r.clone();
        let sd_c = sd.clone();
        let rcpt_s = rcpt.to_string_lossy().into_owned();
        let tid_s = (*tid).to_string();
        let rel_s = (*rel).to_string();
        handles.push(thread::spawn(move || {
            b.wait();
            run_b3_env_combined(
                &[
                    "guard",
                    "verify-run",
                    "--repo-root",
                    &r_c,
                    "--task-id",
                    &tid_s,
                    "--verify-cmd",
                    ok_cmd(),
                    "--receipt-path",
                    &rcpt_s,
                    "--relevant-paths",
                    &rel_s,
                ],
                None,
                &[("B3_STATE_DIR", sd_c.as_str())],
                &[],
            )
        }));
    }
    for h in handles {
        let (c, o, e) = h.join().unwrap();
        assert_eq!(c, 0, "concurrent verify-run failed: {o}\n{e}");
    }

    // Both receipts must independently pass verify-check.
    for (_, rel, rcpt) in &specs {
        let (ck, cko, cke) = run_b3_env_combined(
            &[
                "guard",
                "verify-check",
                "--repo-root",
                &r,
                "--receipt-path",
                rcpt.to_str().unwrap(),
                "--relevant-paths",
                rel,
            ],
            None,
            &[("B3_STATE_DIR", sd.as_str())],
            &[],
        );
        assert_eq!(
            ck, 0,
            "verify-check after concurrent run failed: {cko}\n{cke}"
        );
    }
}

#[test]
fn v293_pra_sens_production_behavior_adversarial_sensitivity() {
    // F06 — Classification: CURRENT_BEHAVIOR.
    // Proves real production guards & public APIs detect adversarial boundary defects:
    // (1) prefix boundary `src/a` vs `src/a_b`, (2) transitive 2-hop invalidation `A->B->C` preserving `D`,
    // (3) required-case digest & summary tampering, and (4) verify receipt command/content tampering.
    let tmp = TempDirGuard::new("v293-sensitivity-prod");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    write_lf(&repo.join("src/a/one.rs"), "pub fn one() {}\n");
    write_lf(&repo.join("src/a_b/two.rs"), "pub fn two() {}\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed prefix dirs"]);

    let r = repo.to_string_lossy().into_owned();
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let sd = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", sd.as_str())];

    // 1. Prefix boundary sensitivity: `src/a` and `src/a_b` are disjoint (must PASS),
    //    while `src/a` and `src/a/one.rs` overlap (must FAIL).
    let (dc, do_, de) = run_b3_env_combined(
        &[
            "guard",
            "check-wave",
            "--repo-root",
            &r,
            "--wave-specs",
            "T001=src/a;T002=src/a_b",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        dc, 0,
        "prefix-adjacent disjoint dirs src/a vs src/a_b must pass check-wave: {do_}\n{de}"
    );

    let (oc, oo, oe) = run_b3_env_combined(
        &[
            "guard",
            "check-wave",
            "--repo-root",
            &r,
            "--wave-specs",
            "T001=src/a;T002=src/a/one.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        oc, 0,
        "overlapping dir src/a vs child src/a/one.rs must fail check-wave: {oo}\n{oe}"
    );

    // 2. Transitive invalidation sensitivity (`A -> B -> C` + independent `D`).
    let plan_md = concat!(
        "# Transitive Sensitivity\n- version: 1\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: src/a/one.rs\n- acceptance_criteria:\n  - AC1: A\n- verification: echo ok\n",
        "### T002\n- depends_on: [T001@integrated]\n- scope: src/b.rs\n- acceptance_criteria:\n  - AC1: B\n- verification: echo ok\n",
        "### T003\n- depends_on: [T002@integrated]\n- scope: src/c.rs\n- acceptance_criteria:\n  - AC1: C\n- verification: echo ok\n",
        "### T004\n- depends_on: []\n- scope: src/a_b/two.rs\n- acceptance_criteria:\n  - AC1: D\n- verification: echo ok\n",
    );
    let plan = parse_plan_markdown(plan_md, None);
    validate_plan(&plan, "ship").expect("valid transitive plan");
    let graph = compute_graph(&plan, "", "", "").expect("compute_graph");
    assert_eq!(
        graph.tasks[0].dependents_transitive,
        vec!["T002".to_string(), "T003".to_string()],
        "compute_graph must expose 2-hop transitive dependents of T001 while excluding D"
    );
    let opts = PlanCheckOptions {
        changed_tasks_csv: "T001",
        ..Default::default()
    };
    let inv = compute_invalidation(&plan, &graph, None, &opts).expect("compute_invalidation");
    let inv_ids: Vec<&str> = inv.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(
        inv_ids,
        vec!["T001", "T002", "T003"],
        "transitive invalidation must reach 2-hop C while excluding independent D"
    );
    assert_eq!(inv.unaffected, vec!["T004".to_string()]);

    // 3. Required-case digest & summary mismatch sensitivity.
    let rc = RequiredTestCase::parse("file=tests/x.mjs|case=works|attempt=1").unwrap();
    let enc = encode_proven_cases_field(std::slice::from_ref(&rc));
    let sha = hash_proven_cases(std::slice::from_ref(&rc));
    assert!(parse_and_verify_proven_cases_field(&enc, &sha).is_ok());
    let mut bad_sha = sha.clone();
    bad_sha.replace_range(0..1, if sha.starts_with('0') { "1" } else { "0" });
    assert!(
        parse_and_verify_proven_cases_field(&enc, &bad_sha).is_err(),
        "single-hex-char flip in proven_cases_sha256 must fail closed"
    );
    let mismatched_summary = concat!(
        r#"{"type":"test:pass","data":{"name":"works","nesting":0,"file":"tests/x.mjs","attempt":1,"details":{"type":"test"}}}"#,
        "\n",
        r#"{"type":"test:summary","data":{"success":true,"counts":{"tests":3,"passed":3,"failed":0,"cancelled":0,"skipped":0,"todo":0}}}"#,
        "\n",
    );
    let rep = parse_node_test_events(&repo, mismatched_summary);
    assert!(
        !matches!(
            evaluate_required_cases(&[rc], &rep, 0),
            RequiredCaseProofOutcome::Proven { .. }
        ),
        "inflated test:summary count must fail closed"
    );

    // 4. Verify-check command-mismatch sensitivity on a real receipt.
    let run_dir = ensure_test_run_dir(&repo, Some(&state_dir), "ship");
    let rcpt = run_dir.join("evidence/T001.verify");
    let (vc, vo, ve) = run_b3_env_combined(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "T001",
            "--verify-cmd",
            ok_cmd(),
            "--receipt-path",
            rcpt.to_str().unwrap(),
            "--relevant-paths",
            "src/a/one.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(vc, 0, "{vo}\n{ve}");
    let (bad_cmd_c, _, _) = run_b3_env_combined(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            &r,
            "--receipt-path",
            rcpt.to_str().unwrap(),
            "--relevant-paths",
            "src/a/one.rs",
            "--expected-cmd",
            "echo completely-different-command",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        bad_cmd_c, 0,
        "mismatched --expected-cmd must fail closed on verify-check"
    );
}

#[test]
fn v293_prc_barrier_concurrent_exit_and_claim_preserves_state() {
    let tmp = TempDirGuard::new("v293-prc-barrier-exit");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    write_lf(&repo.join("src/t1.txt"), "v1\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "seed t1"]);
    let base_sha = git_in(&repo, &["rev-parse", "HEAD"]);

    let run_dir = ensure_test_run_dir(&repo, Some(&state_dir), "ship");
    let run_id = run_dir.file_name().unwrap().to_string_lossy().into_owned();
    let plan_md = concat!(
        "# Concurrent Exit Plan\n- plan_id: conc-exit\n- version: 1\n- risk: LOW\n- size: S\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: src/t1.txt\n- acceptance_criteria:\n  - AC1: c1\n- verification: echo ok\n",
    );
    let plan_path = run_dir.join("master-plan.md");
    write_lf(&plan_path, plan_md);
    let r = repo.to_string_lossy().into_owned();
    let sd = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", sd.as_str())];
    let (pc, po, pe) = run_b3_env(
        &[
            "guard",
            "plan-check",
            "--repo-root",
            &r,
            "--plan-path",
            plan_path.to_str().unwrap(),
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(pc, 0, "plan-check failed: {po}\n{pe}");
    let fp1 = po
        .lines()
        .find_map(|l| l.strip_prefix("task|T001|fp=")?.split('|').next())
        .expect("task fp")
        .to_string();
    write_lf(
        &run_dir.join("progress.md"),
        &build_progress_for_tasks(&run_id, &repo, &base_sha, &[("T001", "src/t1.txt", &fp1)]),
    );

    // Record initial active attempt T001#1.
    let (rc0, o0, e0) = run_b3_env_combined(
        &[
            "guard",
            "run-dispatch",
            "--repo-root",
            &r,
            "--namespace",
            "ship",
            "--run-id",
            &run_id,
            "--action",
            "record",
            "--task-id",
            "T001",
            "--agent-id",
            "w1",
            "--plan-version",
            "1",
            "--fingerprint",
            &fp1,
            "--mode",
            "SHARED_DISJOINT_WRITES",
            "--worker-root",
            &r,
            "--write-paths",
            "src/t1.txt",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(rc0, 0, "{o0}\n{e0}");

    // Race 2 confirmed exits with conflicting outcomes + 1 duplicate active claim on T001.
    let barrier = Arc::new(Barrier::new(3));
    let mut handles = Vec::new();
    for kind in ["exit-completed", "exit-cancelled", "claim-dup"] {
        let b = Arc::clone(&barrier);
        let r_c = r.clone();
        let sd_c = sd.clone();
        let rid_c = run_id.clone();
        let fp_c = fp1.clone();
        handles.push(thread::spawn(move || {
            b.wait();
            let env_c = [("B3_STATE_DIR", sd_c.as_str())];
            match kind {
                "exit-completed" | "exit-cancelled" => {
                    let outcome = if kind == "exit-completed" {
                        "completed"
                    } else {
                        "cancelled"
                    };
                    (
                        kind,
                        run_b3_env_combined(
                            &[
                                "guard",
                                "run-dispatch",
                                "--repo-root",
                                &r_c,
                                "--namespace",
                                "ship",
                                "--run-id",
                                &rid_c,
                                "--action",
                                "exit",
                                "--task-id",
                                "T001",
                                "--agent-id",
                                "w1",
                                "--attempt-id",
                                "T001#1",
                                "--outcome",
                                outcome,
                                "--host-confirmed",
                            ],
                            None,
                            &env_c,
                            &[],
                        ),
                    )
                }
                _ => (
                    kind,
                    run_b3_env_combined(
                        &[
                            "guard",
                            "run-dispatch",
                            "--repo-root",
                            &r_c,
                            "--namespace",
                            "ship",
                            "--run-id",
                            &rid_c,
                            "--action",
                            "record",
                            "--task-id",
                            "T001",
                            "--agent-id",
                            "w2",
                            "--plan-version",
                            "1",
                            "--fingerprint",
                            &fp_c,
                            "--mode",
                            "SHARED_DISJOINT_WRITES",
                            "--worker-root",
                            &r_c,
                            "--write-paths",
                            "src/t1.txt",
                        ],
                        None,
                        &env_c,
                        &[],
                    ),
                ),
            }
        }));
    }
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let winning_exits: Vec<&str> = results
        .iter()
        .filter(|(k, (c, _, _))| k.starts_with("exit-") && *c == 0)
        .map(|(k, _)| k.strip_prefix("exit-").unwrap())
        .collect();
    assert_eq!(
        winning_exits.len(),
        1,
        "exactly one concurrent exit may win: {results:?}"
    );
    let winning_outcome = winning_exits[0];
    let (_, (claim_rc, claim_out, claim_err)) = results
        .iter()
        .find(|(k, _)| *k == "claim-dup")
        .expect("claim-dup result");

    // Inspect persisted dispatch files directly.
    let disp_dir = run_dir.join("dispatches");
    let mut disp_files: Vec<(String, String)> = fs::read_dir(&disp_dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (
                e.file_name().to_string_lossy().into_owned(),
                fs::read_to_string(e.path()).unwrap(),
            )
        })
        .collect();
    disp_files.sort_by(|a, b| a.0.cmp(&b.0));

    let att1 = disp_files
        .iter()
        .find(|(_, body)| body.contains("attempt_id=T001#1\n"))
        .map(|(_, body)| body.as_str())
        .expect("persisted T001#1 dispatch record");
    assert!(
        att1.contains("state=exited\n")
            && att1.contains(&format!("exit_outcome={winning_outcome}\n"))
            && att1
                .lines()
                .any(|l| l.starts_with("exited_at_utc=") && l != "exited_at_utc=none"),
        "T001#1 must persist winning exit outcome '{winning_outcome}':\n{att1}"
    );

    // Authoritative dispatch state must remain parseable and consistent across run-check.
    let (chk_rc, chk_out, chk_err) = run_b3_env_combined(
        &[
            "guard",
            "run-check",
            "--repo-root",
            &r,
            "--namespace",
            "ship",
            "--run-id",
            &run_id,
            "--format",
            "json",
        ],
        None,
        &envs,
        &[],
    );
    assert!(
        chk_rc == 0 || chk_rc == 2,
        "run-check must remain healthy after concurrent race (rc={chk_rc}): {chk_out}\n{chk_err}"
    );
    assert!(
        !chk_out.contains("DISPATCH_CORRUPT"),
        "concurrent race must never corrupt dispatch records: {chk_out}"
    );
    let chk_j = b3::json::parse_json_strict(&chk_out).expect("valid run-check json");
    let active_res = chk_j
        .get("active_reservations")
        .and_then(|v| v.as_array())
        .expect("active_reservations array");

    if *claim_rc == 2 {
        assert!(
            format!("{claim_out}\n{claim_err}").contains("DISPATCH_TASK_ALREADY_ACTIVE"),
            "rejected duplicate claim must fail with DISPATCH_TASK_ALREADY_ACTIVE: {claim_out}\n{claim_err}"
        );
        assert_eq!(
            disp_files.len(),
            1,
            "rejected duplicate claim must not persist a second dispatch: {disp_files:?}"
        );
        assert!(
            active_res.is_empty(),
            "active_reservations must be empty when w1 exited and w2 lost: {chk_out}"
        );
    } else if *claim_rc == 0 {
        assert!(
            claim_out.contains("attempt_id=T001#2"),
            "serialized post-exit claim must allocate T001#2: {claim_out}\n{claim_err}"
        );
        assert_eq!(
            disp_files.len(),
            2,
            "serialized post-exit claim must persist exactly 2 dispatches: {disp_files:?}"
        );
        let att2 = disp_files
            .iter()
            .find(|(_, body)| body.contains("attempt_id=T001#2\n"))
            .map(|(_, body)| body.as_str())
            .expect("persisted T001#2 dispatch record");
        assert!(
            att2.contains("state=active\n") && att2.contains("agent_id=w2\n"),
            "T001#2 must be active for w2:\n{att2}"
        );
        assert_eq!(
            active_res.len(),
            1,
            "exactly one active reservation must exist: {chk_out}"
        );
        let r0 = &active_res[0];
        assert_eq!(r0.get("task_id").and_then(|v| v.as_str()), Some("T001"));
        assert_eq!(r0.get("agent_id").and_then(|v| v.as_str()), Some("w2"));
        assert_eq!(
            r0.get("attempt_id").and_then(|v| v.as_str()),
            Some("T001#2")
        );
    } else {
        panic!("unexpected claim-dup result rc={claim_rc}: {claim_out}\n{claim_err}");
    }
}
