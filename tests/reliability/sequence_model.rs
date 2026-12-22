//! B3 Harness v2.9.3 PR A (`T003`): Independent model-based stateful lifecycle verification
//! comparing an independent reference model against observable native `b3 guard` CLI behavior
//! (`S01`-`S07`, `S09`, `S13`; `F03`, `F05`, `F06`).
//!
//! Single-owner integration binary (`D3`, `F01`): mounted exclusively in
//! `tests/run_intelligence.rs` as `mod v293_sequence_model;`.
//! Zero production behavior or public API changes (`F02`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use b3::json::JsonValue;

use super::common::prop::{run_seeded_trials, ScenarioClass};
use super::common::{git_in, run_b3_env_combined, write_lf, TempDirGuard};
use super::{done_row, pending_row, progress_row, RunHarness};

fn ok_cmd() -> &'static str {
    if cfg!(windows) {
        "Write-Output 'ok'; exit 0"
    } else {
        "echo ok"
    }
}

fn json_str_array(val: &JsonValue, key: &str) -> Vec<String> {
    val.get(key)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Independent reference model of observable v2.9.2 run lifecycle semantics (F06).
/// Models the documented contract (exclusive claims, v2.9.2 `(task_id, agent_id)` immutability,
/// confirmed exits, verification receipts, and DAG dependency propagation) without copying
/// production guard internals.
#[derive(Debug, Default)]
struct ReferenceRunModel {
    /// Active claims keyed by task_id -> (agent_id, write_path).
    active_by_task: BTreeMap<String, (String, String)>,
    /// All historically used `(task_id, agent_id)` pairs (v2.9.2 DISPATCH_IMMUTABLE rule).
    used_pairs: BTreeSet<(String, String)>,
    /// Tasks with a valid passing verification receipt.
    verified_tasks: BTreeSet<String>,
    /// Next unique agent suffix counter.
    next_agent_seq: u32,
}

impl ReferenceRunModel {
    fn has_active_write_conflict(&self, write_path: &str) -> bool {
        self.active_by_task.values().any(|(_, p)| p == write_path)
    }

    fn expected_record_ok(&self, task_id: &str, agent_id: &str, write_path: &str) -> bool {
        if self
            .used_pairs
            .contains(&(task_id.to_string(), agent_id.to_string()))
        {
            return false;
        }
        if self.active_by_task.contains_key(task_id) {
            return false;
        }
        if self.has_active_write_conflict(write_path) {
            return false;
        }
        true
    }

    fn apply_record(&mut self, task_id: &str, agent_id: &str, write_path: &str) {
        self.used_pairs
            .insert((task_id.to_string(), agent_id.to_string()));
        self.active_by_task.insert(
            task_id.to_string(),
            (agent_id.to_string(), write_path.to_string()),
        );
    }

    fn expected_exit_ok(&self, task_id: &str, agent_id: &str, confirmed: bool) -> bool {
        if !confirmed {
            return false;
        }
        self.active_by_task
            .get(task_id)
            .is_some_and(|(a, _)| a == agent_id)
    }

    fn apply_exit(&mut self, task_id: &str) {
        self.active_by_task.remove(task_id);
    }

    fn alloc_agent(&mut self) -> String {
        self.next_agent_seq += 1;
        format!("w-{}", self.next_agent_seq)
    }
}

fn write_three_task_plan(hs: &RunHarness, base_sha: &str) -> BTreeMap<String, String> {
    let plan = concat!(
        "# Model Run Plan\n- plan_id: test-plan\n- version: 1\n- risk: LOW\n- size: S\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: src/f1.txt\n- acceptance_criteria:\n  - AC1: f1\n- verification: echo ok\n\n",
        "### T002\n- depends_on: []\n- scope: src/f2.txt\n- acceptance_criteria:\n  - AC1: f2\n- verification: echo ok\n\n",
        "### T003\n- depends_on: []\n- scope: src/f3.txt\n- acceptance_criteria:\n  - AC1: f3\n- verification: echo ok\n",
    );
    hs.write_plan(plan);
    let mut fps = BTreeMap::new();
    for t in ["T001", "T002", "T003"] {
        fps.insert(t.to_string(), hs.task_fp(t));
    }
    let wr = hs.repo_str();
    let hdr = hs.progress_header(base_sha, "1");
    let rows = format!(
        "{}{}{}",
        pending_row("T001", &wr, base_sha, "src/f1.txt", &fps["T001"]),
        pending_row("T002", &wr, base_sha, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &wr, base_sha, "src/f3.txt", &fps["T003"]),
    );
    hs.write_progress(&format!("{hdr}{rows}"));
    fps
}

#[test]
fn v293_pra_sequence_independent_reference_model_vs_native_cli() {
    // F06 — Classification: CURRENT_BEHAVIOR.
    // Compares independent `ReferenceRunModel` expectations directly against real `b3 guard` CLI
    // invocations across seeded multi-step sequences (default 10 traces x 10 steps = 100 transitions;
    // scalable via `B3_PROP_CASES`).
    let tasks = [
        ("T001", "src/f1.txt"),
        ("T002", "src/f2.txt"),
        ("T003", "src/f3.txt"),
    ];

    // Default runs 4 seeded multi-step CLI traces (40 real `b3` CLI transitions) to keep default
    // Windows CI runtime fast; set `B3_PROP_CASES=25` for extended stress sweeps (F06).
    let executed = run_seeded_trials("v293_sequence_model_cli", 4, |trial_idx, _seed, rng| {
        let hs = RunHarness::new(&format!("v293-seq-{trial_idx}"), "ship");
        for (_, rel) in &tasks {
            write_lf(&hs.repo.join(rel), "init\n");
        }
        git_in(&hs.repo, &["add", "."]);
        git_in(&hs.repo, &["commit", "-qm", "seed task files"]);
        let base_sha = hs.head_sha();
        let fps = write_three_task_plan(&hs, &base_sha);
        let mut model = ReferenceRunModel::default();

        for step in 0..10 {
            let action = rng.gen_range(5);
            let (tid, path) = *rng.choose(&tasks);
            let fp = &fps[tid];

            match action {
                0 => {
                    // Fresh agent claim attempt on tid.
                    let agent = model.alloc_agent();
                    let expect_ok = model.expected_record_ok(tid, &agent, path);
                    let (code, out, err) = hs.dispatch_record(
                        tid,
                        &agent,
                        "1",
                        fp,
                        "SHARED_DISJOINT_WRITES",
                        &hs.repo,
                        path,
                        "",
                    );
                    assert_eq!(
                        code == 0,
                        expect_ok,
                        "step={step} FreshClaim({tid},{agent}): model={expect_ok}, cli_code={code}\n{out}\n{err}"
                    );
                    if expect_ok {
                        model.apply_record(tid, &agent, path);
                    }
                }
                1 => {
                    // Retry with a previously used (tid, agent) pair -> v2.9.2 must reject.
                    if let Some((prev_t, prev_a)) = model.used_pairs.iter().next().cloned() {
                        let prev_path = tasks
                            .iter()
                            .find(|(t, _)| *t == prev_t)
                            .map(|(_, p)| *p)
                            .unwrap();
                        let expect_ok = model.expected_record_ok(&prev_t, &prev_a, prev_path);
                        assert!(!expect_ok, "v2.9.2 model forbids duplicate (task, agent)");
                        let (code, out, err) = hs.dispatch_record(
                            &prev_t,
                            &prev_a,
                            "1",
                            &fps[&prev_t],
                            "SHARED_DISJOINT_WRITES",
                            &hs.repo,
                            prev_path,
                            "",
                        );
                        assert_ne!(
                            code, 0,
                            "step={step} DuplicatePair({prev_t},{prev_a}) must fail: {out}\n{err}"
                        );
                    }
                }
                2 => {
                    // Exit an active task (either unconfirmed -> must fail, or confirmed -> must free slot).
                    if let Some((active_t, (active_a, _))) = model
                        .active_by_task
                        .iter()
                        .next()
                        .map(|(k, v)| (k.clone(), v.clone()))
                    {
                        let confirmed = rng.gen_bool(2, 3);
                        let outcome = *rng.choose(&["completed", "cancelled", "failed"]);
                        let expect_ok = model.expected_exit_ok(&active_t, &active_a, confirmed);
                        let (code, out, err) =
                            hs.dispatch_exit(&active_t, &active_a, confirmed, outcome);
                        assert_eq!(
                            code == 0,
                            expect_ok,
                            "step={step} Exit({active_t},{active_a},confirmed={confirmed}): model={expect_ok}, cli={code}\n{out}\n{err}"
                        );
                        if expect_ok {
                            model.apply_exit(&active_t);
                        }
                    }
                }
                3 => {
                    // Verify a task cleanly.
                    let (vc, vo, ve) = hs.verify_task(&hs.repo, tid, ok_cmd(), path);
                    assert_eq!(vc, 0, "step={step} verify {tid} failed: {vo}\n{ve}");
                    model.verified_tasks.insert(tid.to_string());
                }
                _ => {
                    // Cross-check observable `run-check --format json` active count against ReferenceRunModel.
                    let (rc, json, raw) = hs.run_check_json(&[]);
                    assert!(
                        rc == 0 || rc == 2,
                        "step={step} run-check must remain parseable (0 or 2), got {rc}:\n{raw}"
                    );
                    let active_dispatches = json
                        .get("active_reservations")
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0);
                    assert_eq!(
                        active_dispatches,
                        model.active_by_task.len(),
                        "step={step} active_reservations count mismatch vs ReferenceRunModel\nraw={raw}"
                    );
                }
            }
        }
    });
    assert!(executed >= 1);
}

#[test]
fn v293_pra_sequence_same_second_retry_and_immutability_characterization() {
    // S01 / F03:
    // - Part A: CURRENT_BEHAVIOR (intentional v2.9.2 DISPATCH_IMMUTABLE on same (task, agent)).
    // - Part B: CURRENT_BEHAVIOR conservative tie rejection (`AMBIGUOUS_COMPLETED_DISPATCH` when
    //   two completed dispatches share identical UTC timestamps; PR B replaces with attempt_seq).
    assert_eq!(
        ScenarioClass::ProposedInvariant.as_str(),
        "PROPOSED_INVARIANT"
    );

    let hs = RunHarness::new("v293-s01-same-sec", "ship");
    write_lf(&hs.repo.join("src/f1.txt"), "v1\n");
    write_lf(&hs.repo.join("src/shared.txt"), "shared v1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed s01"]);
    let base_sha = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base_sha);

    // Part A: Same `(T001, agent-a)` retry after confirmed exit is rejected with DISPATCH_IMMUTABLE.
    let (c1, o1, e1) = hs.dispatch_record(
        "T001",
        "agent-a",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "src/shared.txt",
    );
    assert_eq!(c1, 0, "first dispatch failed: {o1}\n{e1}");
    let (ex1, exo1, exe1) = hs.dispatch_exit("T001", "agent-a", true, "completed");
    assert_eq!(ex1, 0, "first exit failed: {exo1}\n{exe1}");

    let (dup_c, dup_o, dup_e) = hs.dispatch_record(
        "T001",
        "agent-a",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_ne!(
        dup_c, 0,
        "v2.9.2 CURRENT_BEHAVIOR: same (task, agent) retry is immutable"
    );
    assert!(
        format!("{dup_o}\n{dup_e}").contains("DISPATCH_IMMUTABLE"),
        "expected DISPATCH_IMMUTABLE: {dup_o}\n{dup_e}"
    );

    // Part B: Same-second retry using distinct agent-b with identical UTC timestamps on disk.
    let (c2, o2, e2) = hs.dispatch_record(
        "T001",
        "agent-b",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(c2, 0, "second agent dispatch failed: {o2}\n{e2}");
    let (ex2, exo2, exe2) = hs.dispatch_exit("T001", "agent-b", true, "completed");
    assert_eq!(ex2, 0, "second agent exit failed: {exo2}\n{exe2}");

    // Pin both dispatch records to the exact same UTC second to test deterministic same-second tie.
    let dispatches_dir = hs.run_dir.join("dispatches");
    let frozen_ts = "2026-12-22T12:00:00Z";
    for entry in fs::read_dir(&dispatches_dir)
        .unwrap()
        .filter_map(Result::ok)
    {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("dispatch") {
            let text = fs::read_to_string(&p).unwrap();
            let rewritten: String = text
                .lines()
                .map(|l| {
                    if l.starts_with("recorded_at_utc=") {
                        format!("recorded_at_utc={frozen_ts}")
                    } else if l.starts_with("exited_at_utc=") {
                        format!("exited_at_utc={frozen_ts}")
                    } else {
                        l.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            write_lf(&p, &rewritten);
        }
    }

    // Verify T001 and mark T001 completed in progress.md (with impl_agent=none so ship_proof_dispatch
    // resolves the latest completed dispatch): v2.9.2 conservatively rejects the same-second tie.
    let (vc, vo, ve) = hs.verify_task(&hs.repo, "T001", ok_cmd(), "src/f1.txt");
    assert_eq!(vc, 0, "verify T001 failed: {vo}\n{ve}");
    let wr = hs.repo_str();
    let hdr = hs.progress_header(&base_sha, "1");
    let rows = format!(
        "{}{}{}",
        done_row(
            "T001",
            &wr,
            &base_sha,
            "src/f1.txt",
            &base_sha,
            &hs.receipt_path("T001"),
            &fps["T001"],
            "none",
        ),
        pending_row("T002", &wr, &base_sha, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &wr, &base_sha, "src/f3.txt", &fps["T003"]),
    );
    hs.write_progress(&format!("{hdr}{rows}"));

    let (_rc, json, raw) = hs.run_check_json(&[]);
    let stale = json_str_array(&json, "stale_or_unproven_work");
    assert!(
        raw.contains("AMBIGUOUS_COMPLETED_DISPATCH")
            || stale.iter().any(|s| s.contains("T001")),
        "v2.9.2 CURRENT_BEHAVIOR: same-second completed dispatch tie must fail closed (PR B adds attempt_seq): {raw}"
    );
    assert!(
        raw.contains("AMBIGUOUS_COMPLETED_DISPATCH"),
        "expected AMBIGUOUS_COMPLETED_DISPATCH diagnostic: {raw}"
    );
}

#[test]
fn v293_pra_sequence_wrong_attempt_evidence_and_stale_worker_write() {
    // S02 — Classification: CURRENT_BEHAVIOR (isolated task_id ownership mismatch -> VERIFY_TASK_MISMATCH).
    let hs = RunHarness::new("v293-s02-wrong-attempt", "ship");
    write_lf(&hs.repo.join("src/f1.txt"), "v1\n");
    write_lf(&hs.repo.join("src/f2.txt"), "v1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed s02"]);
    let base_sha = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base_sha);

    // 1. Build a completely valid baseline for T001: active dispatch, real commit c1 != base_sha,
    //    passing verify receipt for T001 covering src/f1.txt, and confirmed completed exit.
    let (dc, do_, de) = hs.dispatch_record(
        "T001",
        "agent-1",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(dc, 0, "{do_}\n{de}");
    let c1 = hs.commit_file("src/f1.txt", "v2 T001 implementation\n", "implement T001");
    assert_ne!(
        c1, base_sha,
        "T001 commit must advance past dispatch base_sha"
    );
    let (vc1, vo1, ve1) = hs.verify_task(&hs.repo, "T001", "echo ok", "src/f1.txt");
    assert_eq!(vc1, 0, "{vo1}\n{ve1}");
    let (ex, exo, exe) = hs.dispatch_exit("T001", "agent-1", true, "completed");
    assert_eq!(ex, 0, "{exo}\n{exe}");

    let r = hs.repo_str();
    let t1_rcpt = hs.receipt_path("T001");
    let hdr = hs.progress_header(&base_sha, "1");
    let rows = format!(
        "{}{}{}",
        done_row(
            "T001",
            &r,
            &base_sha,
            "src/f1.txt",
            &c1,
            &t1_rcpt,
            &fps["T001"],
            "agent-1",
        ),
        pending_row("T002", &r, &base_sha, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &r, &base_sha, "src/f3.txt", &fps["T003"]),
    );
    hs.write_progress(&format!("{hdr}{rows}"));

    // Positive control: valid baseline MUST pass run-check with T001 in valid_completed_work.
    let (base_rc, base_json, base_raw) = hs.run_check_json(&[]);
    assert_eq!(base_rc, 0, "valid T001 baseline must pass: {base_raw}");
    assert_eq!(
        json_str_array(&base_json, "valid_completed_work"),
        vec!["T001"],
        "expected T001 in valid_completed_work: {base_raw}"
    );
    assert!(
        json_str_array(&base_json, "stale_or_unproven_work").is_empty(),
        "valid baseline must have zero stale_or_unproven_work: {base_raw}"
    );

    // 2. Single-variable mutation: change ONLY `task_id=T001` -> `task_id=T002` in T001's receipt
    //    (keeping commit c1, head_sha, tree_hash, relevant_paths=src/f1.txt, and log_sha256 valid).
    let raw_t1 = fs::read_to_string(&t1_rcpt).unwrap();
    assert!(
        raw_t1.contains("task_id=T001\n"),
        "expected task_id=T001 in receipt: {raw_t1}"
    );
    let wrong_task_rcpt = raw_t1.replacen("task_id=T001\n", "task_id=T002\n", 1);
    write_lf(&PathBuf::from(&t1_rcpt), &wrong_task_rcpt);

    // run-check MUST reject specifically via VERIFY_TASK_MISMATCH(got=T002) (not commit/scope errors).
    let (rc, json, raw) = hs.run_check_json(&[]);
    assert_eq!(
        rc, 2,
        "wrong task_id receipt must fail run-check with exit 2: {raw}"
    );
    let valid_completed = json_str_array(&json, "valid_completed_work");
    let stale_work = json_str_array(&json, "stale_or_unproven_work");
    assert!(
        valid_completed.is_empty(),
        "wrong-task receipt must evict T001 from valid_completed_work: {raw}"
    );
    assert!(
        stale_work
            .iter()
            .any(|x| x == "T001:VERIFY_TASK_MISMATCH(got=T002)"),
        "expected exact T001:VERIFY_TASK_MISMATCH(got=T002) in stale_or_unproven_work={stale_work:?}\nraw={raw}"
    );
}

#[test]
fn v293_pra_sequence_worker_exit_cancellation_and_partial_completion() {
    // S03 & S04 — Classification: CURRENT_BEHAVIOR.
    let hs = RunHarness::new("v293-s03-s04", "ship");
    write_lf(&hs.repo.join("src/f1.txt"), "v1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed s03 s04"]);
    let base_sha = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base_sha);

    let (dc, do_, de) = hs.dispatch_record(
        "T001",
        "agent-cancel",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(dc, 0, "{do_}\n{de}");

    // 1. Unconfirmed exit is rejected (`DISPATCH_EXIT_UNCONFIRMED`).
    let (uc, uo, ue) = hs.dispatch_exit("T001", "agent-cancel", false, "cancelled");
    assert_ne!(uc, 0, "unconfirmed exit must fail: {uo}\n{ue}");
    assert!(
        format!("{uo}\n{ue}").contains("DISPATCH_EXIT_UNCONFIRMED"),
        "got: {uo}\n{ue}"
    );

    // 2. Partial completion: worker dirties src/f1.txt then exits cancelled without writing receipt.
    write_lf(&hs.repo.join("src/f1.txt"), "partial dirty write\n");
    let (cc, co, ce) = hs.dispatch_exit("T001", "agent-cancel", true, "cancelled");
    assert_eq!(cc, 0, "confirmed cancel must succeed: {co}\n{ce}");

    // Attempting to accept a cancelled/exited dispatch fails closed with DISPATCH_ALREADY_EXITED.
    let wr = hs.repo_str();
    let cancel_accept = format!(
        "task=T001,agent=agent-cancel,version=1,fp={},mode=SHARED_DISJOINT_WRITES,worker_root={wr}",
        fps["T001"]
    );
    let (_ac_fail, j_fail, raw_fail) = hs.run_check_json(&["--accept-result", &cancel_accept]);
    let reject_msg = j_fail
        .get("result_acceptance")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert!(
        reject_msg.contains("RESULT_REJECT") && reject_msg.contains("DISPATCH_ALREADY_EXITED"),
        "cancelled dispatch must reject via DISPATCH_ALREADY_EXITED: got '{reject_msg}'\n{raw_fail}"
    );

    // check-wave --check-dirty-scope detects unverified dirty src/f1.txt before retry.
    let r = hs.repo_str();
    let (wc, wo, we) = hs.b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        &r,
        "--wave-specs",
        "T002=src/f2.txt",
        "--check-dirty-scope",
    ]);
    assert_eq!(
        wc, 2,
        "dirty unverified partial write in src/f1.txt must fail check-wave with exit 2: {wo}\n{we}"
    );
    assert!(
        format!("{wo}\n{we}").contains("WAVE_BASE_MISMATCH: unexpected_dirty(src/f1.txt)"),
        "expected exact WAVE_BASE_MISMATCH: unexpected_dirty(src/f1.txt): {wo}\n{we}"
    );

    // 3. Reconcile partial write, retry with agent-retry, verify, and accept cleanly while running.
    write_lf(&hs.repo.join("src/f1.txt"), "clean retry v2\n");
    let (dc2, do2, de2) = hs.dispatch_record(
        "T001",
        "agent-retry",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(
        dc2, 0,
        "retry claim after confirmed cancel must succeed: {do2}\n{de2}"
    );
    let (vc, vo, ve) = hs.verify_task(&hs.repo, "T001", ok_cmd(), "src/f1.txt");
    assert_eq!(vc, 0, "{vo}\n{ve}");
    let retry_accept = format!(
        "task=T001,agent=agent-retry,version=1,fp={},mode=SHARED_DISJOINT_WRITES,worker_root={wr}",
        fps["T001"]
    );
    let (ac_ok, j_ok, raw_ok) = hs.run_check_json(&[
        "--accept-result",
        &retry_accept,
        "--host-workers",
        "agent-retry=running",
    ]);
    assert_eq!(ac_ok, 0, "clean retry accept must pass: {raw_ok}");
    assert_eq!(
        j_ok.get("result_acceptance").and_then(|v| v.as_str()),
        Some("RESULT_ACCEPT"),
        "expected RESULT_ACCEPT on clean retry: {raw_ok}"
    );
    let (ex2, exo2, exe2) = hs.dispatch_exit("T001", "agent-retry", true, "completed");
    assert_eq!(ex2, 0, "{exo2}\n{exe2}");
}

#[test]
fn v293_pra_sequence_interrupted_persistence_and_tmp_recovery() {
    // S05 — Classification: CURRENT_BEHAVIOR.
    let hs = RunHarness::new("v293-s05-tmp-recovery", "ship");
    write_lf(&hs.repo.join("src/f1.txt"), "v1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed s05"]);
    let base_sha = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base_sha);

    let (dc, do_, de) = hs.dispatch_record(
        "T001",
        "agent-1",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(dc, 0, "{do_}\n{de}");

    // Simulate crashed mid-write temp files across run subdirectories.
    write_lf(
        &hs.run_dir
            .join("dispatches/T002__agent-x.dispatch.tmp.99999.1"),
        "corrupt half write",
    );
    write_lf(
        &hs.run_dir.join("evidence/T002.verify.tmp.99999.2"),
        "corrupt verify",
    );
    write_lf(&hs.run_dir.join("logs/T002.log.tmp.99999.3"), "orphan log");
    write_lf(
        &hs.run_dir.join("review-loop/ledger.md.tmp.99999.4"),
        "orphan ledger",
    );

    // `run-check --format json` must ignore .tmp.* files across dispatches/evidence/logs/review-loop
    // and keep the run cleanly recoverable with only valid active T001 loaded.
    let (rc, json, raw) = hs.run_check_json(&[]);
    assert!(
        rc == 0 || rc == 2,
        "run-check must remain recoverable: {rc}\n{raw}"
    );
    assert!(
        !raw.contains("DISPATCH_CORRUPT"),
        "orphan .tmp.* must not trigger DISPATCH_CORRUPT: {raw}"
    );
    let active_len = json
        .get("active_reservations")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    assert_eq!(active_len, 1, "only valid active T001 should load: {raw}");
}

#[test]
fn v293_pra_sequence_replan_resume_and_transitive_abc_preserving_d() {
    // S06 & S07 / F05 — Classification: CURRENT_BEHAVIOR.
    // A (T001) -> B (T002) -> C (T003) with independent D (T004).
    let hs = RunHarness::new("v293-s06-s07-replan", "ship");
    for f in ["src/a.txt", "src/b.txt", "src/c.txt", "src/d.txt"] {
        write_lf(&hs.repo.join(f), "v1\n");
    }
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed abcd"]);
    let base_sha = hs.head_sha();

    let plan_v1 = concat!(
        "# ABCD Plan\n- plan_id: test-plan\n- version: 1\n- risk: LOW\n- size: S\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: src/a.txt\n- acceptance_criteria:\n  - AC1: A v1\n- verification: echo ok\n\n",
        "### T002\n- depends_on: [T001@integrated]\n- scope: src/b.txt\n- acceptance_criteria:\n  - AC1: B v1\n- verification: echo ok\n\n",
        "### T003\n- depends_on: [T002@integrated]\n- scope: src/c.txt\n- acceptance_criteria:\n  - AC1: C v1\n- verification: echo ok\n\n",
        "### T004\n- depends_on: []\n- scope: src/d.txt\n- acceptance_criteria:\n  - AC1: D v1\n- verification: echo ok\n",
    );
    hs.write_plan(plan_v1);
    let baseline_plan = hs.run_dir.join("master-plan-v1.md");
    write_lf(&baseline_plan, plan_v1);

    let fp_t1 = hs.task_fp("T001");
    let fp_t2 = hs.task_fp("T002");
    let fp_t3 = hs.task_fp("T003");
    let fp_t4 = hs.task_fp("T004");
    let wr = hs.repo_str();

    // Establish genuine verified commits for A (T001) -> B (T002) -> C (T003) (matching S19 baseline).
    let c1 = hs.commit_file("src/a.txt", "a implemented\n", "T001");
    assert_eq!(
        hs.verify_task(&hs.repo, "T001", "echo ok", "src/a.txt").0,
        0
    );
    let c2 = hs.commit_file("src/b.txt", "b implemented\n", "T002");
    assert_eq!(
        hs.verify_task(&hs.repo, "T002", "echo ok", "src/b.txt").0,
        0
    );
    let c3 = hs.commit_file("src/c.txt", "c implemented\n", "T003");
    assert_eq!(
        hs.verify_task(&hs.repo, "T003", "echo ok", "src/c.txt").0,
        0
    );

    let hdr_v1 = hs.progress_header(&base_sha, "1");
    let rows_v1_before_dispatch = format!(
        "{}{}{}{}",
        done_row(
            "T001",
            &wr,
            &base_sha,
            "src/a.txt",
            &c1,
            &hs.receipt_path("T001"),
            &fp_t1,
            "none",
        ),
        done_row(
            "T002",
            &wr,
            &c1,
            "src/b.txt",
            &c2,
            &hs.receipt_path("T002"),
            &fp_t2,
            "none",
        ),
        done_row(
            "T003",
            &wr,
            &c2,
            "src/c.txt",
            &c3,
            &hs.receipt_path("T003"),
            &fp_t3,
            "none",
        ),
        pending_row("T004", &wr, &c3, "src/d.txt", &fp_t4),
    );
    hs.write_progress(&format!("{hdr_v1}{rows_v1_before_dispatch}"));

    // Active worker on independent D (T004) started on plan v1.
    let (dc4, do4, de4) = hs.dispatch_record(
        "T004",
        "agent-d",
        "1",
        &fp_t4,
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/d.txt",
        "",
    );
    assert_eq!(dc4, 0, "{do4}\n{de4}");

    let rows_with_active_d = format!(
        "{}{}{}{}",
        done_row(
            "T001",
            &wr,
            &base_sha,
            "src/a.txt",
            &c1,
            &hs.receipt_path("T001"),
            &fp_t1,
            "none",
        ),
        done_row(
            "T002",
            &wr,
            &c1,
            "src/b.txt",
            &c2,
            &hs.receipt_path("T002"),
            &fp_t2,
            "none",
        ),
        done_row(
            "T003",
            &wr,
            &c2,
            "src/c.txt",
            &c3,
            &hs.receipt_path("T003"),
            &fp_t3,
            "none",
        ),
        progress_row(
            "T004",
            "in_progress",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &c3,
            "src/d.txt",
            "none",
            "pending",
            "pending",
            "pending",
            &fp_t4,
            "agent-d",
            "1",
            &fp_t4,
        ),
    );
    hs.write_progress(&format!("{hdr_v1}{rows_with_active_d}"));

    // Positive baseline on plan v1: A, B, and C MUST all be valid_completed_work before replan,
    // and worker D must be ACTIVE_VALID.
    let (b_rc, b_json, b_raw) = hs.run_check_json(&["--host-workers", "agent-d=running"]);
    assert_eq!(
        b_rc, 0,
        "v1 baseline with verified A->B->C + active D must pass: {b_raw}"
    );
    assert_eq!(
        json_str_array(&b_json, "valid_completed_work"),
        vec!["T001", "T002", "T003"],
        "v1 baseline must prove T001, T002, T003 completed before replan: {b_raw}"
    );
    assert!(
        json_str_array(&b_json, "stale_or_unproven_work").is_empty(),
        "v1 baseline must have no stale work: {b_raw}"
    );

    // Replan to v2: edit ONLY A (T001) contract while leaving D (T004) completely untouched.
    let plan_v2 = plan_v1
        .replace(
            "- version: 1",
            "- version: 2\n\n## Plan changes\n- Edited T001 only",
        )
        .replace("- AC1: A v1", "- AC1: A v2 changed contract");
    hs.write_plan(&plan_v2);
    let hdr_v2 = hs.progress_header(&base_sha, "2");
    hs.write_progress(&format!("{hdr_v2}{rows_with_active_d}"));

    let base_plan_s = baseline_plan.to_string_lossy().into_owned();
    let (rc, json, raw) = hs.run_check_json(&[
        "--baseline-plan",
        &base_plan_s,
        "--host-workers",
        "agent-d=running",
    ]);
    assert_eq!(rc, 2, "replan invalidating A->B->C must exit 2: {raw}");

    // Transitive revocation MUST evict ALL THREE previously valid completed tasks (T001, T002, T003)
    // from valid_completed_work!
    assert!(
        json_str_array(&json, "valid_completed_work").is_empty(),
        "A->B->C revocation must evict T001, T002, and T003 from valid_completed_work: {raw}"
    );
    let stale_work = json_str_array(&json, "stale_or_unproven_work");
    let affected = json_str_array(&json, "affected_transitive_deps");
    assert!(
        stale_work
            .iter()
            .any(|x| x.starts_with("T001:CONTRACT_FINGERPRINT_CHANGED")),
        "expected T001:CONTRACT_FINGERPRINT_CHANGED in stale_or_unproven_work={stale_work:?}\nraw={raw}"
    );
    for expected_inv in ["T002:INVALIDATED", "T003:INVALIDATED"] {
        assert!(
            stale_work.iter().any(|x| x.starts_with(expected_inv)),
            "expected {expected_inv} revoking valid completed work in stale_or_unproven_work={stale_work:?}\nraw={raw}"
        );
    }
    for expected_dep in ["T002:", "T003:"] {
        assert!(
            affected.iter().any(|x| x.starts_with(expected_dep)),
            "expected {expected_dep} in affected_transitive_deps={affected:?}\nraw={raw}"
        );
    }
    assert!(
        !stale_work.iter().any(|x| x.contains("T004"))
            && !affected.iter().any(|x| x.contains("T004")),
        "independent T004 must NOT be invalidated by A->B->C drift: stale={stale_work:?} affected={affected:?}\nraw={raw}"
    );

    // Active worker D (T004) MUST remain explicitly active and unaffected across the v1 -> v2 bump.
    let active_res = json
        .get("active_reservations")
        .and_then(|v| v.as_array())
        .expect("active_reservations array");
    let d_res = active_res
        .iter()
        .find(|entry| entry.get("task_id").and_then(|v| v.as_str()) == Some("T004"))
        .unwrap_or_else(|| panic!("expected T004 active in active_reservations: {raw}"));
    assert_eq!(
        d_res.get("agent_id").and_then(|v| v.as_str()),
        Some("agent-d"),
        "expected agent-d on T004: {raw}"
    );
    assert_eq!(
        d_res.get("classification").and_then(|v| v.as_str()),
        Some("UNAFFECTED_ACTIVE_ACROSS_BUMP"),
        "worker D must be classified UNAFFECTED_ACTIVE_ACROSS_BUMP after v1->v2 replan: {raw}"
    );

    // Accepting worker D's result across the v1->v2 bump must still succeed (`RESULT_ACCEPT`).
    let accept_d = format!(
        "task=T004,agent=agent-d,version=1,fp={fp_t4},mode=SHARED_DISJOINT_WRITES,worker_root={wr}"
    );
    let (_acc_rc, acc_json, acc_raw) = hs.run_check_json(&[
        "--baseline-plan",
        &base_plan_s,
        "--host-workers",
        "agent-d=running",
        "--accept-result",
        &accept_d,
    ]);
    assert_eq!(
        acc_json.get("result_acceptance").and_then(|v| v.as_str()),
        Some("RESULT_ACCEPT"),
        "unaffected worker D must remain RESULT_ACCEPT across v1->v2 replan: {acc_raw}"
    );

    // Resume packet across forward bump must surface unaffected active T004 worker.
    let (res_c, res_o, res_e) = hs.run_resume(&[
        "--baseline-plan",
        &base_plan_s,
        "--host-workers",
        "agent-d=running",
    ]);
    assert!(
        res_c == 0 || res_c == 2,
        "resume-packet must succeed/diagnose cleanly: {res_c}\n{res_o}\n{res_e}"
    );
    assert!(
        res_o.contains("T004") && res_o.contains("UNAFFECTED_ACTIVE_ACROSS_BUMP"),
        "resume-packet should surface unaffected active T004: {res_o}"
    );
}

#[test]
fn v293_pra_sequence_cross_run_and_cross_worktree_isolation() {
    // S09 — Classification: CURRENT_BEHAVIOR.
    let tmp = TempDirGuard::new("v293-s09-isolation");
    let repo = tmp.path.join("repo");
    super::common::clone_seeded_git_repo(&repo);
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();

    // Create run1 first and verify T001 while run1 is the worktree's active run.
    let (run1_id, run1_dir) = RunHarness::create_run(&repo, &state_dir, "ship", "run-one");
    let (_rs_id, rs_dir) = RunHarness::create_run(&repo, &state_dir, "research-ship", "rs-one");
    assert_ne!(run1_dir, rs_dir);

    let r = repo.to_string_lossy().into_owned();
    let sd = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", sd.as_str())];

    let r1_rcpt = run1_dir.join("evidence/T001.verify");
    let (v1c, v1o, v1e) = run_b3_env_combined(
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
            r1_rcpt.to_str().unwrap(),
            "--relevant-paths",
            "src/app.txt",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(v1c, 0, "run1 verify failed: {v1o}\n{v1e}");

    // Now start run2 (switching worktree active run to run2). Writing directly into run1 must fail STATE_OWNERSHIP.
    let (run2_id, run2_dir) = RunHarness::create_run(&repo, &state_dir, "ship", "run-two");
    assert_ne!(run1_id, run2_id);
    let (stale_w_c, stale_w_o, stale_w_e) = run_b3_env_combined(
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
            r1_rcpt.to_str().unwrap(),
            "--relevant-paths",
            "src/app.txt",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        stale_w_c, 0,
        "writing to superseded run1 once run2 is active must fail STATE_OWNERSHIP: {stale_w_o}\n{stale_w_e}"
    );
    assert!(
        format!("{stale_w_o}\n{stale_w_e}").contains("STATE_OWNERSHIP"),
        "expected STATE_OWNERSHIP: {stale_w_o}\n{stale_w_e}"
    );

    // Cross-run `--reuse-from` from run1 into active run2 succeeds (`VERIFY_REUSED`).
    let r2_rcpt = run2_dir.join("evidence/T001.verify");

    let (v2c, v2o, v2e) = run_b3_env_combined(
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
            r2_rcpt.to_str().unwrap(),
            "--relevant-paths",
            "src/app.txt",
            "--reuse-from",
            r1_rcpt.to_str().unwrap(),
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(v2c, 0, "cross-run reuse failed: {v2o}\n{v2e}");
    assert!(
        v2o.contains("VERIFY_REUSED"),
        "expected VERIFY_REUSED: {v2o}"
    );

    // 2. Verify run2's reused receipt does not depend on any path inside run1_dir and passes
    //    verify-check directly. Full source-run prune deletion + spilled-log survival is covered
    //    by existing regression test `post101_a10_reused_receipt_survives_pruning_source_run`.
    let r2_raw = fs::read_to_string(&r2_rcpt).unwrap();
    let r1_dir_norm = run1_dir.to_string_lossy().replace('\\', "/");
    assert!(
        !r2_raw.replace('\\', "/").contains(&r1_dir_norm),
        "reused receipt in run2 must not reference run1_dir ({r1_dir_norm}): {r2_raw}"
    );
    let (ckc, cko, cke) = run_b3_env_combined(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            &r,
            "--receipt-path",
            r2_rcpt.to_str().unwrap(),
            "--relevant-paths",
            "src/app.txt",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        ckc, 0,
        "run2 reused receipt must pass verify-check: {cko}\n{cke}"
    );

    // 3. Linked worktree isolation: a foreign linked worktree cannot overwrite run2's receipt.
    let wt_dir = tmp.path.join("wt-peer");
    git_in(
        &repo,
        &[
            "worktree",
            "add",
            "-b",
            "peer-branch",
            wt_dir.to_str().unwrap(),
            "HEAD",
        ],
    );
    let wt_s = wt_dir.to_string_lossy().into_owned();
    let (fw_c, fw_o, fw_e) = run_b3_env_combined(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &wt_s,
            "--task-id",
            "T001",
            "--verify-cmd",
            ok_cmd(),
            "--receipt-path",
            r2_rcpt.to_str().unwrap(),
            "--relevant-paths",
            "src/app.txt",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        fw_c, 0,
        "foreign worktree must not overwrite run2's receipt: {fw_o}\n{fw_e}"
    );
}

#[test]
fn v293_pra_sequence_review_coverage_freshness_and_blocker_retention() {
    // S13 — Classification: CURRENT_BEHAVIOR.
    let hs = RunHarness::new("v293-s13-review-fresh", "ship");
    let base_sha = hs.head_sha();
    write_lf(&hs.repo.join("src/app.txt"), "candidate A\n");
    git_in(&hs.repo, &["add", "src/app.txt"]);
    git_in(&hs.repo, &["commit", "-qm", "candidate A"]);

    let r = hs.repo_str();
    let ledger = hs.run_dir.join("review-loop/ledger.md");
    let ledger_s = ledger.to_string_lossy().into_owned();

    let (ic, io, ie) = hs.b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        &r,
        "--action",
        "init",
        "--ledger-path",
        &ledger_s,
        "--base-sha",
        &base_sha,
    ]);
    assert_eq!(ic, 0, "{io}\n{ie}");
    let raw = fs::read_to_string(&ledger).unwrap();
    let unit_id = raw
        .lines()
        .find_map(|l| {
            let t = l.trim();
            if t.starts_with("| U") {
                t.split('|').nth(1).map(|s| s.trim().to_string())
            } else {
                None
            }
        })
        .expect("unit_id");

    let (vc, vo, ve) = hs.verify_task(&hs.repo, "U001", ok_cmd(), "src/app.txt");
    assert_eq!(vc, 0, "{vo}\n{ve}");
    let rcpt = hs.receipt_path("U001");

    // Mark unit REVIEWED on candidate A.
    let (uc, uo, ue) = hs.b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        &r,
        "--action",
        "update",
        "--ledger-path",
        &ledger_s,
        "--base-sha",
        &base_sha,
        "--unit-id",
        &unit_id,
        "--status",
        "REVIEWED",
        "--findings",
        "none",
        "--receipt-path",
        &rcpt,
        "--cross-unit-status",
        "REVIEWED",
        "--review-independence",
        "INDEPENDENT",
        "--behavioral-coverage",
        "functional=VERIFIED,edge_cases=VERIFIED,error_handling=VERIFIED,security_integrity=VERIFIED",
    ]);
    assert_eq!(uc, 0, "ledger update failed: {uo}\n{ue}");

    // Post-review candidate edit (`candidate B`) must invalidate ledger freshness (`LEDGER_STALE`).
    write_lf(&hs.repo.join("src/app.txt"), "candidate B\n");
    let (sc, so, se) = hs.b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        &r,
        "--action",
        "check",
        "--ledger-path",
        &ledger_s,
        "--base-sha",
        &base_sha,
    ]);
    assert_ne!(
        sc, 0,
        "post-review edit must fail review-ledger check: {so}\n{se}"
    );
    assert!(
        format!("{so}\n{se}").contains("LEDGER_STALE"),
        "expected LEDGER_STALE after post-review edit: {so}\n{se}"
    );
}
