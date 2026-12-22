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

use super::common::prop::run_seeded_trials;
use super::common::{git_in, run_b3_env_combined, write_lf, TempDirGuard};
use super::{done_row, json_str_array, pending_row, progress_row, RunHarness};

fn ok_cmd() -> &'static str {
    if cfg!(windows) {
        "Write-Output 'ok'; exit 0"
    } else {
        "echo ok"
    }
}

fn dispatch_exit_attempt(
    hs: &RunHarness,
    task_id: &str,
    agent_id: &str,
    attempt_id: &str,
    confirmed: bool,
    outcome: &str,
) -> (i32, String, String) {
    let r = hs.repo_str();
    let mut args = vec![
        "guard",
        "run-dispatch",
        "--repo-root",
        &r,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
        "--action",
        "exit",
        "--task-id",
        task_id,
        "--agent-id",
        agent_id,
        "--attempt-id",
        attempt_id,
        "--outcome",
        outcome,
    ];
    if confirmed {
        args.push("--host-confirmed");
    }
    hs.b3(&args)
}

/// Extracts actual active `(task_id -> agent_id)` reservations from `run-check --format json`.
fn actual_active_reservations(json: &b3::json::JsonValue) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(arr) = json.get("active_reservations").and_then(|v| v.as_array()) {
        for entry in arr {
            if let (Some(tid), Some(aid)) = (
                entry.get("task_id").and_then(|v| v.as_str()),
                entry.get("agent_id").and_then(|v| v.as_str()),
            ) {
                out.insert(tid.to_string(), aid.to_string());
            }
        }
    }
    out
}

/// Extracts actual active `(task_id -> (agent_id, attempt_id))` reservations from `run-check --format json`.
fn actual_active_reservations_with_attempts(
    json: &b3::json::JsonValue,
) -> BTreeMap<String, (String, String)> {
    let mut out = BTreeMap::new();
    if let Some(arr) = json.get("active_reservations").and_then(|v| v.as_array()) {
        for entry in arr {
            if let (Some(tid), Some(aid)) = (
                entry.get("task_id").and_then(|v| v.as_str()),
                entry.get("agent_id").and_then(|v| v.as_str()),
            ) {
                let att = entry
                    .get("attempt_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                out.insert(tid.to_string(), (aid.to_string(), att));
            }
        }
    }
    out
}

/// Independent reference model of observable PR B (`AttemptAwareV2`) dispatch lifecycle semantics (F03, F06).
/// Models exclusive per-task active claims, monotonic per-run `attempt_seq`, post-exit same-agent retries,
/// and confirmed exits without copying production guard internals.
#[derive(Debug, Default)]
struct ReferenceRunModel {
    /// Active claims keyed by `task_id -> (agent_id, attempt_id)`.
    active_by_task: BTreeMap<String, (String, String)>,
    /// All historically used `(task_id, agent_id)` pairs (reusable after confirmed exit in PR B).
    used_pairs: BTreeSet<(String, String)>,
    /// Monotonic per-run attempt sequence counter.
    next_attempt_seq: u64,
    /// Next unique agent suffix counter.
    next_agent_seq: u32,
}

impl ReferenceRunModel {
    fn expected_record_ok(&self, task_id: &str, _agent_id: &str) -> bool {
        !self.active_by_task.contains_key(task_id)
    }

    fn apply_record(&mut self, task_id: &str, agent_id: &str) -> String {
        self.next_attempt_seq += 1;
        let att_id = format!("{task_id}#{}", self.next_attempt_seq);
        self.used_pairs
            .insert((task_id.to_string(), agent_id.to_string()));
        self.active_by_task
            .insert(task_id.to_string(), (agent_id.to_string(), att_id.clone()));
        att_id
    }

    fn expected_exit_ok(&self, task_id: &str, agent_id: &str, confirmed: bool) -> bool {
        confirmed
            && self
                .active_by_task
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
    // invocations across seeded multi-step sequences (default 4 traces x 10 steps = 40 transitions;
    // scalable via `B3_PROP_CASES`).
    let tasks = [
        ("T001", "src/f1.txt"),
        ("T002", "src/f2.txt"),
        ("T003", "src/f3.txt"),
    ];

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
                    let expect_ok = model.expected_record_ok(tid, &agent);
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
                        let att_id = model.apply_record(tid, &agent);
                        assert!(
                            out.contains(&format!("attempt_id={att_id}")),
                            "step={step} expected attempt_id={att_id} in stdout: {out}"
                        );
                    }
                }
                1 => {
                    // Retry with a previously used (tid, agent) pair -> in PR B AttemptAwareV2,
                    // succeeds iff task is not currently active, allocating monotonic attempt_seq.
                    if let Some((prev_t, prev_a)) = model.used_pairs.iter().next().cloned() {
                        let prev_path = tasks
                            .iter()
                            .find(|(t, _)| *t == prev_t)
                            .map(|(_, p)| *p)
                            .unwrap();
                        let expect_ok = model.expected_record_ok(&prev_t, &prev_a);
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
                        assert_eq!(
                            code == 0,
                            expect_ok,
                            "step={step} SameAgentRetry({prev_t},{prev_a}): model={expect_ok}, cli={code}\n{out}\n{err}"
                        );
                        if expect_ok {
                            let att_id = model.apply_record(&prev_t, &prev_a);
                            assert!(
                                out.contains(&format!("attempt_id={att_id}")),
                                "step={step} expected attempt_id={att_id} on retry: {out}"
                            );
                        }
                    }
                }
                2 => {
                    // Exit an active task (either unconfirmed -> must fail, or confirmed -> must free slot).
                    if let Some((active_t, (active_a, active_att))) = model
                        .active_by_task
                        .iter()
                        .next()
                        .map(|(k, v)| (k.clone(), v.clone()))
                    {
                        let confirmed = rng.gen_bool(2, 3);
                        let outcome = *rng.choose(&["completed", "cancelled", "failed"]);
                        let expect_ok = model.expected_exit_ok(&active_t, &active_a, confirmed);
                        let (code, out, err) = dispatch_exit_attempt(
                            &hs,
                            &active_t,
                            &active_a,
                            &active_att,
                            confirmed,
                            outcome,
                        );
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
                }
                _ => {
                    // Cross-check exact active (task_id, agent_id, attempt_id) identities against ReferenceRunModel.
                    let (rc, json, raw) = hs.run_check_json(&[]);
                    assert!(
                        rc == 0 || rc == 2,
                        "step={step} run-check must remain parseable (0 or 2), got {rc}:\n{raw}"
                    );
                    assert_eq!(
                        actual_active_reservations_with_attempts(&json),
                        model.active_by_task,
                        "step={step} active_reservations (agent_id, attempt_id) mismatch vs ReferenceRunModel\nraw={raw}"
                    );
                }
            }
        }

        // End-of-sequence oracle check: actual active (task_id, agent_id, attempt_id) must match model.
        let (rc, json, raw) = hs.run_check_json(&[]);
        assert!(
            rc == 0 || rc == 2,
            "final run-check must remain parseable (0 or 2), got {rc}:\n{raw}"
        );
        assert_eq!(
            actual_active_reservations_with_attempts(&json),
            model.active_by_task,
            "end-of-sequence active_reservations (agent_id, attempt_id) mismatch vs ReferenceRunModel\nraw={raw}"
        );
    });
    assert!(executed >= 1);
}

#[test]
fn v293_pra_sequence_same_second_retry_and_immutability_characterization() {
    // S01 / F03 (upgraded in PR B):
    // - Active duplicate `(T001, agent-a)` still fails closed (`DISPATCH_IMMUTABLE` / `DISPATCH_TASK_ALREADY_ACTIVE`).
    // - Post-exit same-agent retry `(T001, agent-a)` SUCCEEDS in `AttemptAwareV2`, allocating monotonic
    //   `attempt_seq=2`, `attempt_id=T001#2` while preserving attempt `#1` without overwrite.
    // - Same-second completed retries with identical UTC timestamps deterministically select the latest
    //   attempt by `attempt_seq` (no `AMBIGUOUS_COMPLETED_DISPATCH`) and do NOT leak prior-attempt reads.

    let hs = RunHarness::new("v293-s01-same-sec", "ship");
    write_lf(&hs.repo.join("src/f1.txt"), "v1\n");
    write_lf(&hs.repo.join("src/shared.txt"), "shared v1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed s01"]);
    let base_sha = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base_sha);

    // Part A: Active duplicate `(T001, agent-a)` fails closed; post-exit same-agent retry succeeds.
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
    assert!(
        o1.contains("attempt_seq=1") && o1.contains("attempt_id=T001#1"),
        "expected attempt_seq=1 attempt_id=T001#1 on first record: {o1}\n{e1}"
    );

    let (act_dup_c, act_dup_o, act_dup_e) = hs.dispatch_record(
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
        act_dup_c, 0,
        "active duplicate (T001, agent-a) must fail closed: {act_dup_o}\n{act_dup_e}"
    );

    let (ex1, exo1, exe1) = hs.dispatch_exit("T001", "agent-a", true, "completed");
    assert_eq!(ex1, 0, "first exit failed: {exo1}\n{exe1}");

    let (retry_c, retry_o, retry_e) = hs.dispatch_record(
        "T001",
        "agent-a",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(
        retry_c, 0,
        "PR B F03: post-exit same-agent retry must succeed with monotonic attempt_seq=2: {retry_o}\n{retry_e}"
    );
    assert!(
        retry_o.contains("attempt_seq=2") && retry_o.contains("attempt_id=T001#2"),
        "expected attempt_seq=2 attempt_id=T001#2: {retry_o}\n{retry_e}"
    );
    let (ex_retry, exo_retry, exe_retry) =
        dispatch_exit_attempt(&hs, "T001", "agent-a", "T001#2", true, "cancelled");
    assert_eq!(ex_retry, 0, "second exit failed: {exo_retry}\n{exe_retry}");

    // Part B: Same-second retry using distinct agent-b (attempt #3) on a fresh base commit
    // with identical UTC timestamps on disk.
    let retry_base = hs.commit_file(
        "src/retry_marker.txt",
        "base2\n",
        "advance base before attempt 3",
    );
    let (c3, o3, e3) = hs.dispatch_record(
        "T001",
        "agent-b",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(c3, 0, "third dispatch failed: {o3}\n{e3}");
    assert!(
        o3.contains("attempt_seq=3") && o3.contains("attempt_id=T001#3"),
        "expected attempt_seq=3 attempt_id=T001#3: {o3}\n{e3}"
    );
    let c_impl = hs.commit_file("src/f1.txt", "v2 by agent-b\n", "implement T001 attempt 3");
    let (vc, vo, ve) = hs.verify_task(&hs.repo, "T001", "echo ok", "src/f1.txt");
    assert_eq!(vc, 0, "verify T001 failed: {vo}\n{ve}");
    let (ex3, exo3, exe3) = hs.dispatch_exit("T001", "agent-b", true, "completed");
    assert_eq!(ex3, 0, "third exit failed: {exo3}\n{exe3}");

    // Verify all 3 historical dispatch files are preserved without overwrite.
    let dispatches_dir = hs.run_dir.join("dispatches");
    let disp_files: Vec<PathBuf> = fs::read_dir(&dispatches_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("dispatch"))
        .collect();
    assert_eq!(
        disp_files.len(),
        3,
        "all 3 historical dispatch attempts must be preserved: {disp_files:?}"
    );

    // Pin all 3 dispatch records to the exact same UTC second to test deterministic same-second tie-break.
    let frozen_ts = "2026-12-22T12:00:00Z";
    for p in &disp_files {
        let text = fs::read_to_string(p).unwrap();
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
        write_lf(p, &rewritten);
    }

    // Mutate src/shared.txt (read ONLY by attempt #1 on base_sha, NOT attempt #3 on retry_base):
    // attempt-bound read attribution must NOT falsely invalidate attempt #3.
    let _c_unrelated = hs.commit_file(
        "src/shared.txt",
        "shared v2 unrelated to attempt 3\n",
        "mutate attempt-1-only read",
    );

    let wr = hs.repo_str();
    let hdr = hs.progress_header(&base_sha, "1");
    let rows = format!(
        "{}{}{}",
        done_row(
            "T001",
            &wr,
            &retry_base,
            "src/f1.txt",
            &c_impl,
            &hs.receipt_path("T001"),
            &fps["T001"],
            "none",
        ),
        pending_row("T002", &wr, &base_sha, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &wr, &base_sha, "src/f3.txt", &fps["T003"]),
    );
    hs.write_progress(&format!("{hdr}{rows}"));

    let (rc, json, raw) = hs.run_check_json(&[]);
    assert_eq!(
        rc, 0,
        "PR B F03: same-second completed retries must resolve uniquely via attempt_seq=3 without prior-attempt read leak: {raw}"
    );
    assert_eq!(
        json_str_array(&json, "valid_completed_work"),
        vec!["T001"],
        "expected T001 in valid_completed_work: {raw}"
    );
    assert!(
        !raw.contains("AMBIGUOUS_COMPLETED_DISPATCH"),
        "same-second attempt_seq tie-break must eliminate AMBIGUOUS_COMPLETED_DISPATCH: {raw}"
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

    // 2. Single-entity mutation: change receipt ownership from T001 (T001#1) -> T002 (T002#1)
    //    (keeping commit c1, head_sha, tree_hash, relevant_paths=src/f1.txt, and log_sha256 valid).
    let raw_t1 = fs::read_to_string(&t1_rcpt).unwrap();
    assert!(
        raw_t1.contains("task_id=T001\n"),
        "expected task_id=T001 in receipt: {raw_t1}"
    );
    // First confirm internally-contradictory task_id=T002 + attempt_id=T001#1 fails closed (VERIFY_CORRUPT).
    let forged_conflict = raw_t1.replacen("task_id=T001\n", "task_id=T002\n", 1);
    write_lf(&PathBuf::from(&t1_rcpt), &forged_conflict);
    let (fc_rc, fc_json, fc_raw) = hs.run_check_json(&[]);
    assert_eq!(
        fc_rc, 2,
        "conflicting task_id/attempt_id must fail: {fc_raw}"
    );
    assert!(
        json_str_array(&fc_json, "stale_or_unproven_work")
            .iter()
            .any(|x| x.contains("VERIFY_CORRUPT")),
        "expected VERIFY_CORRUPT on contradictory task_id/attempt_id: {fc_raw}"
    );

    // Next test a coherent T002 receipt (`task_id=T002`, `attempt_id=T002#1`) evaluated against T001.
    let wrong_task_rcpt = raw_t1
        .replacen("task_id=T001\n", "task_id=T002\n", 1)
        .replacen("attempt_id=T001#1\n", "attempt_id=T002#1\n", 1);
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
    let abc_done_rows = format!(
        "{}{}{}",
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
    );
    hs.write_progress(&format!(
        "{hdr_v1}{abc_done_rows}{}",
        pending_row("T004", &wr, &c3, "src/d.txt", &fp_t4)
    ));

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
        "{abc_done_rows}{}",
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

    // 2. Verify run2's reused receipt does not depend on any live log path inside run1_dir
    //    (while recording explicit PR B reuse provenance metadata pointing to run1) and passes
    //    verify-check directly. Full source-run prune deletion + spilled-log survival is covered
    //    by `v293_prb_two_hop_reuse_provenance_prune_and_runner_attempt_orthogonality` and
    //    `post101_a10_reused_receipt_survives_pruning_source_run`.
    let r2_raw = fs::read_to_string(&r2_rcpt).unwrap();
    let r1_dir_norm = run1_dir.to_string_lossy().replace('\\', "/");
    let r2_log_line = r2_raw
        .lines()
        .find(|l| l.starts_with("log_path="))
        .expect("log_path line in reused receipt");
    assert!(
        !r2_log_line.replace('\\', "/").contains(&r1_dir_norm),
        "reused receipt log_path in run2 must not point into run1_dir ({r1_dir_norm}): {r2_log_line}\n{r2_raw}"
    );
    assert!(
        r2_raw.contains("verifier_kind=reused_receipt\n")
            && r2_raw.contains("reused_from_run_id=")
            && r2_raw.contains("origin_run_id="),
        "reused receipt in run2 must record explicit reuse provenance: {r2_raw}"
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
    // S13 — Classification: CURRENT_BEHAVIOR (post-review candidate edit triggers LEDGER_STALE;
    // A->B->A blocker retention and HIGH-risk independence are covered in review_convergence_acceptance).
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

#[test]
fn v293_prb_wrong_attempt_receipt_late_exit_and_superseded_worker() {
    // PR B F03: Positive baseline -> single-variable attempt mismatch -> late exit -> superseded worker write protection.
    let hs = RunHarness::new("v293-prb-wrong-attempt", "ship");
    write_lf(&hs.repo.join("src/f1.txt"), "v1\n");
    write_lf(&hs.repo.join("src/f2.txt"), "v1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed prb wrong attempt"]);
    let base_sha = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base_sha);

    // Attempt #1 cancelled.
    let (dc1, do1, de1) = hs.dispatch_record(
        "T001",
        "agent-1",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(dc1, 0, "{do1}\n{de1}");
    assert_eq!(hs.dispatch_exit("T001", "agent-1", true, "cancelled").0, 0);

    // Attempt #2 (same agent) commits, verifies, exits completed -> valid positive baseline.
    let (dc2, do2, de2) = hs.dispatch_record(
        "T001",
        "agent-1",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(dc2, 0, "same-agent retry #2 must succeed: {do2}\n{de2}");
    let c2 = hs.commit_file("src/f1.txt", "v2 attempt 2\n", "implement T001 attempt 2");
    let (vc2, vo2, ve2) = hs.verify_task(&hs.repo, "T001", "echo ok", "src/f1.txt");
    assert_eq!(vc2, 0, "{vo2}\n{ve2}");
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "agent-1", "T001#2", true, "completed").0,
        0
    );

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
            &c2,
            &t1_rcpt,
            &fps["T001"],
            "agent-1",
        ),
        pending_row("T002", &r, &base_sha, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &r, &base_sha, "src/f3.txt", &fps["T003"]),
    );
    hs.write_progress(&format!("{hdr}{rows}"));

    // Positive control: attempt #2 baseline PASSES.
    let (base_rc, base_json, base_raw) = hs.run_check_json(&[]);
    assert_eq!(base_rc, 0, "attempt #2 baseline must PASS: {base_raw}");
    assert_eq!(
        json_str_array(&base_json, "valid_completed_work"),
        vec!["T001"]
    );

    // Single-variable mutation: change ONLY attempt_seq=2 / attempt_id=T001#2 -> 1 / T001#1.
    let raw_rcpt = fs::read_to_string(&t1_rcpt).unwrap();
    assert!(
        raw_rcpt.contains("attempt_seq=2\n") && raw_rcpt.contains("attempt_id=T001#2\n"),
        "expected attempt #2 fields in receipt:\n{raw_rcpt}"
    );
    let mutated = raw_rcpt
        .replacen("attempt_seq=2\n", "attempt_seq=1\n", 1)
        .replacen("attempt_id=T001#2\n", "attempt_id=T001#1\n", 1);
    write_lf(&PathBuf::from(&t1_rcpt), &mutated);

    let (bad_rc, bad_json, bad_raw) = hs.run_check_json(&[]);
    assert_eq!(
        bad_rc, 2,
        "wrong-attempt receipt must fail run-check: {bad_raw}"
    );
    let stale = json_str_array(&bad_json, "stale_or_unproven_work");
    assert!(
        stale
            .iter()
            .any(|s| s.starts_with("T001:VERIFY_ATTEMPT_MISMATCH")),
        "expected T001:VERIFY_ATTEMPT_MISMATCH, got stale={stale:?}\n{bad_raw}"
    );
    // Restore valid receipt.
    write_lf(&PathBuf::from(&t1_rcpt), &raw_rcpt);

    // Start active attempt #3 (`agent-1`), verify with log, then test late exit & superseded worker write.
    let (dc3, do3, de3) = hs.dispatch_record(
        "T001",
        "agent-1",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(dc3, 0, "{do3}\n{de3}");
    let t1_log = format!("{t1_rcpt}.log");
    write_lf(&PathBuf::from(&t1_log), "attempt 3 sentinel log\n");
    let (vc3, vo3, ve3) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--attempt-id",
        "T001#3",
        "--verify-cmd",
        "echo attempt3",
        "--receipt-path",
        &t1_rcpt,
        "--log-path",
        &t1_log,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(vc3, 0, "attempt #3 verify-run failed: {vo3}\n{ve3}");
    let protected_rcpt = fs::read(&t1_rcpt).unwrap();
    let protected_log = fs::read(&t1_log).unwrap();

    // SEC-05: Exit omitting --attempt-id on a retried (T001, agent-1) pair MUST fail closed
    // with AMBIGUOUS_ATTEMPT_IDENTITY rather than closing active T001#3.
    let (ae_c, ae_o, ae_e) = hs.dispatch_exit("T001", "agent-1", true, "failed");
    assert_eq!(
        ae_c, 2,
        "ambiguous exit omitting --attempt-id on retried pair must fail with exit 2: {ae_o}\n{ae_e}"
    );
    assert!(
        format!("{ae_o}\n{ae_e}").contains("AMBIGUOUS_ATTEMPT_IDENTITY"),
        "expected AMBIGUOUS_ATTEMPT_IDENTITY on ambiguous exit: {ae_o}\n{ae_e}"
    );

    // Late exit targeting superseded T001#1 MUST fail with DISPATCH_ALREADY_EXITED and keep T001#3 active.
    let (le_c, le_o, le_e) = hs.b3(&[
        "guard",
        "run-dispatch",
        "--repo-root",
        &r,
        "--namespace",
        "ship",
        "--run-id",
        &hs.run_id,
        "--action",
        "exit",
        "--task-id",
        "T001",
        "--agent-id",
        "agent-1",
        "--attempt-id",
        "T001#1",
        "--host-confirmed",
        "--outcome",
        "failed",
    ]);
    assert_eq!(
        le_c, 2,
        "late exit for T001#1 must fail with exit 2: {le_o}\n{le_e}"
    );
    assert!(
        format!("{le_o}\n{le_e}").contains("DISPATCH_ALREADY_EXITED"),
        "expected DISPATCH_ALREADY_EXITED: {le_o}\n{le_e}"
    );

    // Superseded worker attempting verify-run with --attempt-id T001#1 (cancelled) OR T001#2
    // (completed, then superseded by #3) MUST fail STATE_OWNERSHIP and leave attempt #3's
    // receipt and log byte-identical. (T001#2 specifically guards against accepting completed-but-superseded writes.)
    for stale_aid in ["T001#1", "T001#2"] {
        let (sw_c, sw_o, sw_e) = hs.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "T001",
            "--attempt-id",
            stale_aid,
            "--verify-cmd",
            "echo superseded",
            "--receipt-path",
            &t1_rcpt,
            "--log-path",
            &t1_log,
            "--relevant-paths",
            "src/f1.txt",
        ]);
        assert_ne!(
            sw_c, 0,
            "superseded {stale_aid} verify-run must be rejected: {sw_o}\n{sw_e}"
        );
        assert!(
            format!("{sw_o}\n{sw_e}").contains("STATE_OWNERSHIP"),
            "expected STATE_OWNERSHIP for superseded {stale_aid} write: {sw_o}\n{sw_e}"
        );
        assert_eq!(
            fs::read(&t1_rcpt).unwrap(),
            protected_rcpt,
            "superseded {stale_aid} must not alter attempt #3 receipt"
        );
        assert_eq!(
            fs::read(&t1_log).unwrap(),
            protected_log,
            "superseded {stale_aid} must not alter attempt #3 log"
        );
    }

    // SEC-02: Env B3_DISPATCH_ATTEMPT_ID=T001#1 conflicting with CLI --attempt-id T001#3 MUST fail closed.
    let (env_c, env_o, env_e) = hs.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "T001",
            "--attempt-id",
            "T001#3",
            "--verify-cmd",
            "echo env_conflict",
            "--receipt-path",
            &t1_rcpt,
            "--log-path",
            &t1_log,
            "--relevant-paths",
            "src/f1.txt",
        ],
        &[("B3_DISPATCH_ATTEMPT_ID", "T001#1")],
        &[],
    );
    assert_ne!(
        env_c, 0,
        "conflicting B3_DISPATCH_ATTEMPT_ID vs --attempt-id must fail closed: {env_o}\n{env_e}"
    );
    assert!(
        format!("{env_o}\n{env_e}").contains("STATE_OWNERSHIP"),
        "expected STATE_OWNERSHIP on env/CLI attempt mismatch: {env_o}\n{env_e}"
    );
    assert_eq!(fs::read(&t1_rcpt).unwrap(), protected_rcpt);

    // P2 #5: --attempt-id without --task-id must fail closed.
    let (nt_c, nt_o, nt_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--attempt-id",
        "T001#3",
        "--verify-cmd",
        "echo no_task",
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_ne!(
        nt_c, 0,
        "--attempt-id without --task-id must fail closed: {nt_o}\n{nt_e}"
    );
    assert_eq!(fs::read(&t1_rcpt).unwrap(), protected_rcpt);

    // Accept-result targeting stale attempt_id=T001#1 while T001#3 is active MUST reject (never infer #3).
    let stale_accept = format!(
        "task=T001,agent=agent-1,attempt_id=T001#1,version=1,fp={},mode=SHARED_DISJOINT_WRITES,worker_root={r}",
        fps["T001"]
    );
    let (_ac_c, ac_j, ac_raw) = hs.run_check_json(&[
        "--accept-result",
        &stale_accept,
        "--host-workers",
        "agent-1=running",
    ]);
    let res_acc = ac_j
        .get("result_acceptance")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert!(
        res_acc.contains("RESULT_REJECT") && res_acc.contains("DISPATCH_ALREADY_EXITED"),
        "stale attempt_id=T001#1 must reject via DISPATCH_ALREADY_EXITED (never infer T001#3): '{res_acc}'\n{ac_raw}"
    );

    // SEC-05: Accept-result omitting attempt_id on a retried (T001, agent-1) pair in AttemptAwareV2
    // MUST reject via AMBIGUOUS_ATTEMPT_IDENTITY rather than silently binding to the newest attempt.
    let ambig_accept = format!(
        "task=T001,agent=agent-1,version=1,fp={},mode=SHARED_DISJOINT_WRITES,worker_root={r}",
        fps["T001"]
    );
    let (_amb_c, amb_j, amb_raw) = hs.run_check_json(&[
        "--accept-result",
        &ambig_accept,
        "--host-workers",
        "agent-1=running",
    ]);
    let amb_res = amb_j
        .get("result_acceptance")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert!(
        amb_res.contains("RESULT_REJECT") && amb_res.contains("AMBIGUOUS_ATTEMPT_IDENTITY"),
        "retried (T001, agent-1) omitting attempt_id must reject via AMBIGUOUS_ATTEMPT_IDENTITY: '{amb_res}'\n{amb_raw}"
    );

    // Confirm T001#3 is still active.
    assert_eq!(
        actual_active_reservations(&ac_j)
            .get("T001")
            .map(String::as_str),
        Some("agent-1"),
        "T001#3 must remain active after late exit/write/accept attempts: {ac_raw}"
    );
}

#[test]
fn v293_prb_missing_attempt_fields_and_legacy_downgrade_fail_closed() {
    // PR B F04: Missing attempt fields on AttemptAwareV2 receipt fail closed (never fallback to legacy),
    // and deleting .run-schema in a run with attempt-aware artifacts fails closed (RUN_SCHEMA_CORRUPT).
    let hs = RunHarness::new("v293-prb-f04-fail-closed", "ship");
    write_lf(&hs.repo.join("src/f1.txt"), "v1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed f04"]);
    let base_sha = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base_sha);

    assert_eq!(
        hs.dispatch_record(
            "T001",
            "agent-1",
            "1",
            &fps["T001"],
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/f1.txt",
            "",
        )
        .0,
        0
    );
    let c1 = hs.commit_file("src/f1.txt", "v2\n", "impl T001");
    assert_eq!(
        hs.verify_task(&hs.repo, "T001", "echo ok", "src/f1.txt").0,
        0
    );
    assert_eq!(hs.dispatch_exit("T001", "agent-1", true, "completed").0, 0);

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

    // Positive control.
    let (ok_rc, _, ok_raw) = hs.run_check_json(&[]);
    assert_eq!(ok_rc, 0, "positive baseline must PASS: {ok_raw}");

    // 1. Strip attempt_seq and attempt_id from T001.verify on an AttemptAwareV2 run -> MUST fail closed.
    let orig_rcpt = fs::read_to_string(&t1_rcpt).unwrap();
    let stripped: String = orig_rcpt
        .lines()
        .filter(|l| !l.starts_with("attempt_seq=") && !l.starts_with("attempt_id="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(&PathBuf::from(&t1_rcpt), &stripped);
    let (st_rc, st_json, st_raw) = hs.run_check_json(&[]);
    assert_eq!(
        st_rc, 2,
        "missing attempt fields must fail closed: {st_raw}"
    );
    let stale = json_str_array(&st_json, "stale_or_unproven_work");
    assert!(
        stale
            .iter()
            .any(|s| s.contains("VERIFY_ATTEMPT_MISSING") || s.contains("VERIFY_CORRUPT")),
        "expected VERIFY_ATTEMPT_MISSING on AttemptAwareV2 receipt: stale={stale:?}\n{st_raw}"
    );
    write_lf(&PathBuf::from(&t1_rcpt), &orig_rcpt);

    // 2. Delete .run-schema while attempt-aware dispatches exist -> mixed-version downgrade blocked.
    let schema_path = hs.run_dir.join(".run-schema");
    assert!(
        schema_path.is_file(),
        "new_run must materialize .run-schema at {}",
        schema_path.display()
    );
    fs::remove_file(&schema_path).unwrap();
    let (dg_rc, dg_out, dg_err) = hs.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &r,
        "--namespace",
        "ship",
        "--run-id",
        &hs.run_id,
        "--format",
        "json",
    ]);
    assert_ne!(
        dg_rc, 0,
        "deleting .run-schema in attempt-aware run must fail closed: {dg_out}\n{dg_err}"
    );
    assert!(
        format!("{dg_out}\n{dg_err}").contains("RUN_SCHEMA_CORRUPT"),
        "expected RUN_SCHEMA_CORRUPT on schema downgrade attempt: {dg_out}\n{dg_err}"
    );
}

#[test]
fn v293_prb_interrupted_allocation_and_dynamic_exit_reads() {
    // PR B F03: Interrupted allocation (.attempt-seq ahead of dispatch files) never reuses issued seq,
    // and dynamic --read-paths on exit are attributed only to the owning completed attempt.
    let hs = RunHarness::new("v293-prb-alloc-dyn-reads", "ship");
    write_lf(&hs.repo.join("src/f1.txt"), "v1\n");
    write_lf(&hs.repo.join("src/abandoned.txt"), "a1\n");
    write_lf(&hs.repo.join("src/dyn_dep.txt"), "d1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed alloc dyn reads"]);
    let base_sha = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base_sha);

    // Simulate interrupted allocation: {RUN_DIR}/.attempt-seq=5 with zero dispatch files on disk.
    write_lf(&hs.run_dir.join(".attempt-seq"), "5\n");

    let (c6, o6, e6) = hs.dispatch_record(
        "T001",
        "agent-1",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "src/abandoned.txt",
    );
    assert_eq!(c6, 0, "{o6}\n{e6}");
    assert!(
        o6.contains("attempt_seq=6") && o6.contains("attempt_id=T001#6"),
        "interrupted allocation must advance past high-water 5 to 6: {o6}\n{e6}"
    );
    assert_eq!(hs.dispatch_exit("T001", "agent-1", true, "cancelled").0, 0);

    // Attempt #7 completes with dynamic exit --read-paths src/dyn_dep.txt.
    let (c7, o7, e7) = hs.dispatch_record(
        "T001",
        "agent-1",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(c7, 0, "{o7}\n{e7}");
    assert!(
        o7.contains("attempt_seq=7") && o7.contains("attempt_id=T001#7"),
        "expected attempt_seq=7: {o7}\n{e7}"
    );
    let impl_sha = hs.commit_file("src/f1.txt", "v2\n", "impl T001 #7");
    assert_eq!(
        hs.verify_task(&hs.repo, "T001", "echo ok", "src/f1.txt").0,
        0
    );
    let r = hs.repo_str();
    let (ex7, exo7, exe7) = hs.b3(&[
        "guard",
        "run-dispatch",
        "--repo-root",
        &r,
        "--namespace",
        "ship",
        "--run-id",
        &hs.run_id,
        "--action",
        "exit",
        "--task-id",
        "T001",
        "--agent-id",
        "agent-1",
        "--attempt-id",
        "T001#7",
        "--host-confirmed",
        "--outcome",
        "completed",
        "--read-paths",
        "src/dyn_dep.txt",
    ]);
    assert_eq!(ex7, 0, "dynamic read exit failed: {exo7}\n{exe7}");

    // Mutate abandoned.txt (attempt #6 only) -> T001 must STAY valid.
    hs.commit_file("src/abandoned.txt", "a2\n", "mutate abandoned read");
    let hdr = hs.progress_header(&base_sha, "1");
    let rows = format!(
        "{}{}{}",
        done_row(
            "T001",
            &r,
            &base_sha,
            "src/f1.txt",
            &impl_sha,
            &hs.receipt_path("T001"),
            &fps["T001"],
            "agent-1",
        ),
        pending_row("T002", &r, &base_sha, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &r, &base_sha, "src/f3.txt", &fps["T003"]),
    );
    hs.write_progress(&format!("{hdr}{rows}"));
    let (ok_rc, ok_json, ok_raw) = hs.run_check_json(&[]);
    assert_eq!(
        ok_rc, 0,
        "mutating cancelled attempt #6 read must not invalidate #7: {ok_raw}"
    );
    assert_eq!(
        json_str_array(&ok_json, "valid_completed_work"),
        vec!["T001"]
    );

    // Mutate dyn_dep.txt (attempt #7 dynamic read) -> T001 MUST become stale.
    hs.commit_file("src/dyn_dep.txt", "d2\n", "mutate attempt #7 dynamic read");
    let (st_rc, st_json, st_raw) = hs.run_check_json(&[]);
    assert_eq!(
        st_rc, 2,
        "mutating dynamic exit read must invalidate T001: {st_raw}"
    );
    assert!(
        json_str_array(&st_json, "stale_or_unproven_work")
            .iter()
            .any(|s| s.contains("src/dyn_dep.txt")),
        "expected src/dyn_dep.txt freshness violation: {st_raw}"
    );
}

#[test]
fn v293_prb_two_hop_reuse_provenance_prune_and_runner_attempt_orthogonality() {
    // PR B R03/F03: 2-hop reuse (run1 -> run2 -> run3) preserves origin_run_id & origin_attempt_id,
    // keeps RequiredTestCase.attempt orthogonal to DispatchAttemptId, and survives run1 pruning.
    let hs1 = RunHarness::new("v293-prb-reuse-r1", "ship");
    write_lf(&hs1.repo.join("src/f1.txt"), "v1\n");
    write_lf(
        &hs1.repo.join("tests/sample.test.mjs"),
        "test('ok', ()=>{});\n",
    );
    git_in(&hs1.repo, &["add", "."]);
    git_in(&hs1.repo, &["commit", "-qm", "seed reuse"]);
    let base_sha = hs1.head_sha();
    let fps1 = write_three_task_plan(&hs1, &base_sha);
    assert_eq!(
        hs1.dispatch_record(
            "T001",
            "w1",
            "1",
            &fps1["T001"],
            "SHARED_DISJOINT_WRITES",
            &hs1.repo,
            "src/f1.txt",
            "",
        )
        .0,
        0
    );

    let r = hs1.repo_str();
    let rcpt1 = hs1.receipt_path("T001");
    let log1 = format!("{rcpt1}.log");
    // Emit valid b3-test-results-v1 payload proving RequiredTestCase.attempt = 2 alongside DispatchAttemptId = T001#1.
    let results_payload = r#"{"schema":"b3-test-results-v1","complete":true,"suite_failed":false,"cases":[{"file":"tests/sample.test.mjs","suite":["Auth"],"case":"checks token","attempt":2,"status":"pass"}]}"#;
    let verify_cmd = if cfg!(windows) {
        format!(
            "Set-Content -NoNewline -Path $env:B3_VERIFY_RESULTS_PATH -Value '{}'; Write-Output 'BIG_LOG_1'; Write-Output 'BIG_LOG_2'; exit 0",
            results_payload
        )
    } else {
        format!(
            "printf '%s' '{}' > \"$B3_VERIFY_RESULTS_PATH\" && echo BIG_LOG_1",
            results_payload
        )
    };
    let req_case = "file=tests/sample.test.mjs|suite=Auth|case=checks token|attempt=2";
    let (v1, vo1, ve1) = hs1.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--attempt-id",
        "T001#1",
        "--verify-cmd",
        &verify_cmd,
        "--receipt-path",
        &rcpt1,
        "--log-path",
        &log1,
        "--relevant-paths",
        "src/f1.txt",
        "--required-case",
        req_case,
        "--test-results-format",
        "b3-test-results-v1",
    ]);
    assert_eq!(v1, 0, "run1 verify-run failed: {vo1}\n{ve1}");
    let raw1 = fs::read_to_string(&rcpt1).unwrap();
    assert!(
        raw1.contains("attempt_id=T001#1\n")
            && raw1.contains("verifier_kind=fresh\n")
            && raw1.contains("fp_version=b3-fp-v1\n"),
        "run1 receipt missing PR B identity fields:\n{raw1}"
    );
    assert_eq!(hs1.dispatch_exit("T001", "w1", true, "completed").0, 0);
    // Mark run1 PASS so it is eligible for pruning later.
    write_lf(
        &hs1.run_dir.join("progress.md"),
        &format!("# Progress\n- run_id: {}\n- run_status: PASS\n", hs1.run_id),
    );

    // Run 2 reuses from Run 1.
    let (run2_id, run2_dir) = RunHarness::create_run(&hs1.repo, &hs1.state_dir, "ship", "reuse-r2");
    let rcpt2 = run2_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let log2 = format!("{rcpt2}.log");
    let (v2, vo2, ve2) = hs1.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &verify_cmd,
        "--receipt-path",
        &rcpt2,
        "--log-path",
        &log2,
        "--relevant-paths",
        "src/f1.txt",
        "--required-case",
        req_case,
        "--reuse-from",
        &rcpt1,
    ]);
    assert_eq!(v2, 0, "run2 reuse verify-run failed: {vo2}\n{ve2}");
    let raw2 = fs::read_to_string(&rcpt2).unwrap();
    assert!(
        raw2.contains("verifier_kind=reused_receipt\n")
            && raw2.contains(&format!("run_id={run2_id}\n"))
            && raw2.contains(&format!("reused_from_run_id={}\n", hs1.run_id))
            && raw2.contains("reused_from_attempt_id=T001#1\n")
            && raw2.contains(&format!("origin_run_id={}\n", hs1.run_id))
            && raw2.contains("origin_attempt_id=T001#1\n"),
        "run2 receipt missing reuse provenance:\n{raw2}"
    );

    // Run 3 reuses from Run 2 (2-hop reuse!).
    let (run3_id, run3_dir) = RunHarness::create_run(&hs1.repo, &hs1.state_dir, "ship", "reuse-r3");
    let rcpt3 = run3_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let log3 = format!("{rcpt3}.log");
    let (v3, vo3, ve3) = hs1.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &verify_cmd,
        "--receipt-path",
        &rcpt3,
        "--log-path",
        &log3,
        "--relevant-paths",
        "src/f1.txt",
        "--required-case",
        req_case,
        "--reuse-from",
        &rcpt2,
    ]);
    assert_eq!(v3, 0, "run3 2-hop reuse verify-run failed: {vo3}\n{ve3}");
    let raw3 = fs::read_to_string(&rcpt3).unwrap();
    assert!(
        raw3.contains("verifier_kind=reused_receipt\n")
            && raw3.contains(&format!("run_id={run3_id}\n"))
            && raw3.contains(&format!("reused_from_run_id={run2_id}\n"))
            && raw3.contains(&format!("origin_run_id={}\n", hs1.run_id))
            && raw3.contains("origin_attempt_id=T001#1\n"),
        "run3 2-hop reuse must preserve original origin_run_id and origin_attempt_id:\n{raw3}"
    );

    // Prune Run 1 (keep=0 PASS runs -> removes run1, keeps active run2/run3).
    let (pc, po, pe) = hs1.b3(&[
        "guard",
        "prune",
        "--repo-root",
        &r,
        "--namespace",
        "ship",
        "--keep",
        "0",
    ]);
    assert_eq!(pc, 0, "prune failed: {po}\n{pe}");
    assert!(
        !hs1.run_dir.exists(),
        "run1 must be pruned before checking run3 independence"
    );

    // Run 3 receipt must still pass verify-check with required_case (attempt=2) after run1 deletion!
    let (vc3, vco3, vce3) = hs1.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &rcpt3,
        "--expected-cmd",
        &verify_cmd,
        "--relevant-paths",
        "src/f1.txt",
        "--required-case",
        req_case,
    ]);
    assert_eq!(
        vc3, 0,
        "run3 2-hop reused receipt must stay valid after run1 prune: {vco3}\n{vce3}"
    );
}

#[test]
fn v293_prb_research_ship_attempt_identity_and_claim_invalidation() {
    // PR B R02/R06: Equivalent research-ship same-agent same-second retry + wrong-attempt rejection.
    let hs = RunHarness::new("v293-prb-res-attempt", "research-ship");
    write_lf(&hs.repo.join("docs/src1.md"), "source 1 v1\n");
    write_lf(&hs.repo.join("src/u1.txt"), "u1 v1\n");
    write_lf(&hs.repo.join("src/u2.txt"), "u2 v1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed research prb"]);
    let base_sha = hs.head_sha();

    let plan = concat!(
        "# Research Plan: PR B\n- plan_id: test-plan\n- version: 1\n- risk: LOW\n- size: S\n\n",
        "## Claims\n",
        "| claim_id | unit | class | dispute_status | required_sources |\n",
        "|---|---|---|---|---|\n",
        "| CL01 | U001 | verified | resolved | S001 |\n\n",
        "## Units\n",
        "### U001\n- question: Q1?\n- depends_on: []\n- implication: code\n- owned_files: src/u1.txt\n- claims: [CL01]\n- required_sources: S001\n- acceptance_criteria:\n  - AC1: u1\n- verification: echo ok\n\n",
        "### U002\n- question: Q2?\n- depends_on: [U001@G]\n- implication: code\n- owned_files: src/u2.txt\n- claims: []\n- required_sources: S001\n- acceptance_criteria:\n  - AC1: u2\n- verification: echo ok\n",
    );
    hs.write_plan(plan);
    hs.write_manifest("s1", "docs/src1.md");
    hs.write_evidence_index(&super::evidence_index(&[(
        "S001",
        "docs/src1.md",
        "evidence/s1.manifest",
    )]));
    let ev_path = hs.run_dir.join("evidence-index.md");
    let fp1 = hs.plan_fp_for(&hs.plan_path(), Some(&ev_path), "U001");
    let fp2 = hs.plan_fp_for(&hs.plan_path(), Some(&ev_path), "U002");
    let r = hs.repo_str();

    // Attempt #1 (`rw-1`) on U001 stage G -> cancelled.
    let (d1, do1, de1) = hs.dispatch_with_stage("U001", "rw-1", "1", &fp1, "G", "src/u1.txt");
    assert_eq!(d1, 0, "{do1}\n{de1}");
    assert_eq!(hs.dispatch_exit("U001", "rw-1", true, "cancelled").0, 0);

    // Attempt #2 (same agent `rw-1`) on U001 stage G -> commits, verifies, completes!
    let (d2, do2, de2) = hs.dispatch_with_stage("U001", "rw-1", "1", &fp1, "G", "src/u1.txt");
    assert_eq!(
        d2, 0,
        "research-ship same-agent retry #2 must succeed: {do2}\n{de2}"
    );
    assert!(
        do2.contains("attempt_seq=2") && do2.contains("attempt_id=U001#2"),
        "expected U001#2: {do2}\n{de2}"
    );
    let c1 = hs.commit_file("src/u1.txt", "u1 v2\n", "impl U001 #2");
    assert_eq!(
        hs.verify_task(&hs.repo, "U001", "echo ok", "src/u1.txt").0,
        0
    );
    assert_eq!(
        dispatch_exit_attempt(&hs, "U001", "rw-1", "U001#2", true, "completed").0,
        0
    );

    let rcpt1 = hs.receipt_path("U001");
    let header = hs.research_progress_header(&base_sha, "1");
    let (pre, _) = header.split_once("## Units").unwrap();
    let prog = format!(
        "{pre}## Units\n\
| id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs | review | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n\
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n\
| U001 | completed | G | SHARED_DISJOINT_WRITES | {r} | {base_sha} | src/u1.txt | integrated | ready | {fp1} | {c1} | {rcpt1},evidence/s1.manifest | PASS | rw-1 | 1 | {fp1} |\n\
| U002 | pending | G | SHARED_DISJOINT_WRITES | {r} | {base_sha} | src/u2.txt | pending | draft | {fp2} | none | none | none | none | none | none |\n"
    );
    hs.write_progress(&prog);

    // Positive control: U001 valid_completed_work, U002 eligible.
    let (ok_rc, ok_json, ok_raw) = hs.run_check_json(&[]);
    assert_eq!(
        ok_rc, 0,
        "research-ship attempt #2 baseline must PASS: {ok_raw}"
    );
    assert_eq!(
        json_str_array(&ok_json, "valid_completed_work"),
        vec!["U001"]
    );

    // Single-variable mutation: change attempt_seq=2/U001#2 -> 1/U001#1 -> VERIFY_ATTEMPT_MISMATCH.
    let orig = fs::read_to_string(&rcpt1).unwrap();
    let mutated = orig
        .replacen("attempt_seq=2\n", "attempt_seq=1\n", 1)
        .replacen("attempt_id=U001#2\n", "attempt_id=U001#1\n", 1);
    write_lf(&PathBuf::from(&rcpt1), &mutated);
    let (bad_rc, bad_json, bad_raw) = hs.run_check_json(&[]);
    assert_eq!(
        bad_rc, 2,
        "research-ship wrong-attempt receipt must fail closed: {bad_raw}"
    );
    assert!(
        json_str_array(&bad_json, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("U001:VERIFY_ATTEMPT_MISMATCH")),
        "expected U001:VERIFY_ATTEMPT_MISMATCH: {bad_raw}"
    );
}

#[test]
fn v293_prb_review_security_hardening_regressions() {
    // Regressions covering PR B independent correctness & security review findings:
    // SEC-01 (CR/control-char KV injection), SEC-03 (recursive schema-downgrade scan),
    // P1 #1 / SEC-04 (inline fallback with attempt-bound receipt + mandatory contract_fingerprint),
    // P1 #2 (2-hop origin_attempt_id propagation when Run 1 had no dispatch attempt),
    // P1 #3 / SEC-06 (same-agent retry preserves prior read freshness on same base_sha).
    let hs = RunHarness::new("v293-prb-sec-hardening", "ship");
    write_lf(&hs.repo.join("src/f1.txt"), "v1\n");
    write_lf(&hs.repo.join("src/f2.txt"), "v1\n");
    write_lf(&hs.repo.join("src/dep.txt"), "dep v1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed sec hardening"]);
    let base_sha = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base_sha);
    let r = hs.repo_str();

    // --- P1 #3 / SEC-06: Same-agent retry preserves prior completed attempt's reads on same base_sha ---
    // Run attempt #1 in a linked worktree at base_sha so hs.repo stays at base_sha when attempt #2 starts.
    let wt1 = hs.tmp.path.join("wt-a1");
    git_in(
        &hs.repo,
        &[
            "worktree",
            "add",
            "-b",
            "feat/a1",
            wt1.to_str().unwrap(),
            &base_sha,
        ],
    );
    assert_eq!(
        hs.dispatch_record(
            "T001",
            "agent-1",
            "1",
            &fps["T001"],
            "ISOLATED_WRITES",
            &wt1,
            "src/f1.txt",
            "src/dep.txt",
        )
        .0,
        0
    );
    write_lf(&wt1.join("src/f1.txt"), "v2\n");
    git_in(&wt1, &["add", "src/f1.txt"]);
    git_in(&wt1, &["commit", "-qm", "impl T001 #1"]);
    let impl_sha = git_in(&wt1, &["rev-parse", "HEAD"]);
    let wt1_canon = fs::canonicalize(&wt1).unwrap_or_else(|_| wt1.clone());
    let wt1_s = wt1_canon
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/");
    let hdr_wt1 = hs.progress_header(&base_sha, "1");
    hs.write_progress(&format!(
        "{hdr_wt1}{}{}{}",
        progress_row(
            "T001",
            "in_progress",
            "ISOLATED_WRITES",
            &wt1_s,
            &base_sha,
            "src/f1.txt",
            "none",
            "none",
            "none",
            "pending",
            &fps["T001"],
            "agent-1",
            "1",
            &fps["T001"],
        ),
        pending_row("T002", &r, &base_sha, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &r, &base_sha, "src/f3.txt", &fps["T003"]),
    ));
    let (v1c, v1o, v1e) = hs.verify_task(&wt1, "T001", "echo ok", "src/f1.txt");
    assert_eq!(v1c, 0, "wt1 verify_task failed: {v1o}\n{v1e}");
    let (e1c, e1o, e1e) = hs.dispatch_exit("T001", "agent-1", true, "completed");
    assert_eq!(e1c, 0, "wt1 dispatch_exit failed: {e1o}\n{e1e}");

    // Same agent (`agent-1`) starts retry #2 on hs.repo (same base_sha) WITHOUT declaring src/dep.txt,
    // fast-forwards the integrated commit, reuses #1's receipt (via --reuse-from) and completes.
    assert_eq!(
        hs.dispatch_record(
            "T001",
            "agent-1",
            "1",
            &fps["T001"],
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/f1.txt",
            "",
        )
        .0,
        0
    );
    git_in(&hs.repo, &["merge", "--ff-only", "feat/a1"]);
    let t1_rcpt = hs.receipt_path("T001");
    let t1_rcpt_copy = hs.run_dir.join("evidence/T001_a1.verify");
    fs::copy(&t1_rcpt, &t1_rcpt_copy).unwrap();
    let (v2c, v2o, v2e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--attempt-id",
        "T001#2",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        t1_rcpt_copy.to_str().unwrap(),
    ]);
    assert_eq!(v2c, 0, "attempt #2 reuse failed: {v2o}\n{v2e}");
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "agent-1", "T001#2", true, "completed").0,
        0
    );

    let hdr = hs.progress_header(&base_sha, "1");
    let rows_agent = format!(
        "{}{}{}",
        done_row(
            "T001",
            &r,
            &base_sha,
            "src/f1.txt",
            &impl_sha,
            &t1_rcpt,
            &fps["T001"],
            "agent-1",
        ),
        pending_row("T002", &r, &base_sha, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &r, &base_sha, "src/f3.txt", &fps["T003"]),
    );
    hs.write_progress(&format!("{hdr}{rows_agent}"));
    let (ok_rc, _, ok_raw) = hs.run_check_json(&[]);
    assert_eq!(ok_rc, 0, "same-agent retry baseline must PASS: {ok_raw}");

    // --- P1 #1 / SEC-04: cancelled attempt T003#1 receipt cannot be laundered via an inline progress row ---
    write_lf(&hs.repo.join("src/f3.txt"), "f3 v1\n");
    assert_eq!(
        hs.dispatch_record(
            "T003",
            "agent-3",
            "1",
            &fps["T003"],
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/f3.txt",
            "",
        )
        .0,
        0
    );
    let t3_sha = hs.commit_file("src/f3.txt", "f3 v2\n", "impl T003 cancelled attempt");
    assert_eq!(
        hs.verify_task(&hs.repo, "T003", "echo ok", "src/f3.txt").0,
        0
    );
    assert_eq!(hs.dispatch_exit("T003", "agent-3", true, "cancelled").0, 0);
    let t3_rcpt = hs.receipt_path("T003");
    let rows_inline = format!(
        "{}{}{}",
        done_row(
            "T001",
            &r,
            &base_sha,
            "src/f1.txt",
            &impl_sha,
            &t1_rcpt,
            &fps["T001"],
            "agent-1",
        ),
        pending_row("T002", &r, &base_sha, "src/f2.txt", &fps["T002"]),
        progress_row(
            "T003",
            "completed",
            "SHARED_DISJOINT_WRITES",
            &r,
            &base_sha,
            "src/f3.txt",
            &t3_sha,
            &t3_rcpt,
            "PASS",
            "integrated",
            &fps["T003"],
            "none",
            "none",
            "none",
        ),
    );
    hs.write_progress(&format!("{hdr}{rows_inline}"));
    let (inl_rc, inl_json, inl_raw) = hs.run_check_json(&[]);
    assert_eq!(
        inl_rc, 2,
        "inline progress row must reject cancelled attempt-bound receipt: {inl_raw}"
    );
    assert!(
        json_str_array(&inl_json, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T003:VERIFY_ATTEMPT_MISMATCH")),
        "expected T003:VERIFY_ATTEMPT_MISMATCH for inline row with cancelled attempt receipt: {inl_raw}"
    );
    hs.write_progress(&format!("{hdr}{rows_agent}"));

    // --- P1 #1 / SEC-04: stripping contract_fingerprint from a dispatched AttemptAwareV2 receipt fails ---
    let orig_t1 = fs::read_to_string(&t1_rcpt).unwrap();
    let stripped_cfp: String = orig_t1
        .lines()
        .filter(|l| !l.starts_with("contract_fingerprint="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(&PathBuf::from(&t1_rcpt), &stripped_cfp);
    let (cfp_rc, cfp_json, cfp_raw) = hs.run_check_json(&[]);
    assert_eq!(
        cfp_rc, 2,
        "missing contract_fingerprint on AttemptAwareV2 dispatched receipt must fail: {cfp_raw}"
    );
    assert!(
        json_str_array(&cfp_json, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T001:VERIFY_CONTRACT_MISMATCH")),
        "expected T001:VERIFY_CONTRACT_MISMATCH: {cfp_raw}"
    );
    write_lf(&PathBuf::from(&t1_rcpt), &orig_t1);

    // --- SEC-01: bare CR inside receipt KV value must fail closed as VERIFY_CORRUPT ---
    let injected_cr = orig_t1.replacen("command=echo ok\n", "command=echo ok\rattempt_seq=99\n", 1);
    let cr_rcpt = hs.run_dir.join("evidence/cr_inject.verify");
    fs::write(&cr_rcpt, injected_cr.as_bytes()).unwrap();
    let (cr_c, cr_o, cr_e) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        cr_rcpt.to_str().unwrap(),
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_ne!(
        cr_c, 0,
        "receipt containing bare CR must fail verify-check: {cr_o}\n{cr_e}"
    );
    assert!(
        format!("{cr_o}\n{cr_e}").contains("VERIFY_CORRUPT"),
        "expected VERIFY_CORRUPT for bare CR receipt: {cr_o}\n{cr_e}"
    );
    let _ = fs::remove_file(&cr_rcpt);

    // --- P1 #3 / SEC-06 (verify invalidation): mutating src/dep.txt from #1 MUST invalidate #2 ---
    hs.commit_file("src/dep.txt", "dep v2\n", "mutate prior attempt #1 read");
    let (dep_rc, dep_json, dep_raw) = hs.run_check_json(&[]);
    assert_eq!(
        dep_rc, 2,
        "mutating same-agent prior attempt #1 read on same base_sha must invalidate T001 #2: {dep_raw}"
    );
    assert!(
        json_str_array(&dep_json, "stale_or_unproven_work")
            .iter()
            .any(|s| s.contains("src/dep.txt")),
        "expected src/dep.txt freshness violation on same-agent retry: {dep_raw}"
    );

    // --- SEC-02: Reused linked worktree on a retried task MUST reject worker verify-run
    // when --attempt-id / B3_DISPATCH_ATTEMPT_ID is omitted (prevents stale worker hijack). ---
    let (rw_d, rw_do, rw_de) = hs.dispatch_record(
        "T001",
        "agent-1",
        "1",
        &fps["T001"],
        "ISOLATED_WRITES",
        &wt1,
        "src/f1.txt",
        "",
    );
    assert_eq!(rw_d, 0, "reused wt1 dispatch #4 failed: {rw_do}\n{rw_de}");
    hs.write_progress(&format!(
        "{hdr_wt1}{}{}{}",
        progress_row(
            "T001",
            "in_progress",
            "ISOLATED_WRITES",
            &wt1_s,
            &base_sha,
            "src/f1.txt",
            "none",
            "none",
            "none",
            "pending",
            &fps["T001"],
            "agent-1",
            "1",
            &fps["T001"],
        ),
        pending_row("T002", &r, &base_sha, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &r, &base_sha, "src/f3.txt", &fps["T003"]),
    ));
    let (om_c, om_o, om_e) = hs.verify_task(&wt1, "T001", "echo reused_no_att", "src/f1.txt");
    assert_ne!(
        om_c, 0,
        "reused worktree worker verify-run omitting --attempt-id must fail closed: {om_o}\n{om_e}"
    );
    assert!(
        format!("{om_o}\n{om_e}").contains("STATE_OWNERSHIP"),
        "expected STATE_OWNERSHIP on omitted attempt_id for retried worker: {om_o}\n{om_e}"
    );
    // Cleanly exit attempt #4 with explicit --attempt-id so subsequent create_run succeeds.
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "agent-1", "T001#4", true, "cancelled").0,
        0
    );

    // --- P1 #2: 2-hop reuse from undispatched Run 1 -> dispatched Run 2 -> Run 3 ---
    // Run 1 verifies T002 inline (no attempt_id). Run 2 dispatches T002#1 and reuses Run 1.
    // Run 3 reuses Run 2 -> origin_attempt_id MUST remain absent (not falsely set to T002#1).
    let (r1_id, r1_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "p12-r1");
    let r1_rcpt = r1_dir
        .join("evidence/T002.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let (rv1, rvo1, rve1) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T002",
        "--verify-cmd",
        "echo ok_t2",
        "--receipt-path",
        &r1_rcpt,
        "--relevant-paths",
        "src/f2.txt",
    ]);
    assert_eq!(rv1, 0, "p12 run1 verify failed: {rvo1}\n{rve1}");
    assert!(
        !fs::read_to_string(&r1_rcpt)
            .unwrap()
            .contains("attempt_id="),
        "undispatched run1 receipt must not carry attempt_id"
    );

    let (r2_id, r2_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "p12-r2");
    let r2_plan = r2_dir.join("master-plan.md");
    fs::copy(hs.plan_path(), &r2_plan).unwrap();
    let r2_fp2 = hs.plan_fp_for(&r2_plan, None, "T002");
    let (d2c, d2o, d2e) = hs.b3(&[
        "guard",
        "run-dispatch",
        "--repo-root",
        &r,
        "--namespace",
        "ship",
        "--run-id",
        &r2_id,
        "--action",
        "record",
        "--task-id",
        "T002",
        "--agent-id",
        "w2",
        "--plan-version",
        "1",
        "--fingerprint",
        &r2_fp2,
        "--mode",
        "SHARED_DISJOINT_WRITES",
        "--worker-root",
        &r,
        "--write-paths",
        "src/f2.txt",
    ]);
    assert_eq!(d2c, 0, "p12 run2 dispatch failed: {d2o}\n{d2e}");
    let r2_rcpt = r2_dir
        .join("evidence/T002.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let (rv2, rvo2, rve2) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T002",
        "--attempt-id",
        "T002#1",
        "--verify-cmd",
        "echo ok_t2",
        "--receipt-path",
        &r2_rcpt,
        "--relevant-paths",
        "src/f2.txt",
        "--reuse-from",
        &r1_rcpt,
    ]);
    assert_eq!(rv2, 0, "p12 run2 reuse failed: {rvo2}\n{rve2}");
    let (ex2c, ex2o, ex2e) = hs.b3(&[
        "guard",
        "run-dispatch",
        "--repo-root",
        &r,
        "--namespace",
        "ship",
        "--run-id",
        &r2_id,
        "--action",
        "exit",
        "--task-id",
        "T002",
        "--agent-id",
        "w2",
        "--host-confirmed",
        "--outcome",
        "completed",
    ]);
    assert_eq!(ex2c, 0, "p12 run2 exit failed: {ex2o}\n{ex2e}");

    let (_r3_id, r3_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "p12-r3");
    let r3_rcpt = r3_dir
        .join("evidence/T002.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let (rv3, rvo3, rve3) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T002",
        "--verify-cmd",
        "echo ok_t2",
        "--receipt-path",
        &r3_rcpt,
        "--relevant-paths",
        "src/f2.txt",
        "--reuse-from",
        &r2_rcpt,
    ]);
    assert_eq!(rv3, 0, "p12 run3 2-hop reuse failed: {rvo3}\n{rve3}");
    let r3_raw = fs::read_to_string(&r3_rcpt).unwrap();
    assert!(
        r3_raw.contains(&format!("origin_run_id={r1_id}\n"))
            && r3_raw.contains(&format!("reused_from_run_id={r2_id}\n"))
            && r3_raw.contains("reused_from_attempt_id=T002#1\n")
            && !r3_raw.contains("origin_attempt_id="),
        "2-hop reuse from undispatched Run 1 must preserve origin_run_id={r1_id} and NOT invent origin_attempt_id=T002#1:\n{r3_raw}"
    );

    // --- SEC-03: nested evidence/sub/*.verify blocks .run-schema deletion ---
    let (_sec3_id, sec3_dir) =
        RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "sec03-nest");
    let nested_dir = sec3_dir.join("evidence/nested");
    fs::create_dir_all(&nested_dir).unwrap();
    let nested_rcpt = nested_dir.join("T002.verify");
    fs::copy(&r2_rcpt, &nested_rcpt).unwrap();
    fs::remove_file(sec3_dir.join(".run-schema")).unwrap();
    let (s3c, s3o, s3e) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        nested_rcpt.to_str().unwrap(),
        "--relevant-paths",
        "src/f2.txt",
    ]);
    assert_ne!(
        s3c, 0,
        "deleting .run-schema with nested attempt-aware receipt must fail closed: {s3o}\n{s3e}"
    );
    assert!(
        format!("{s3o}\n{s3e}").contains("RUN_SCHEMA_CORRUPT"),
        "expected RUN_SCHEMA_CORRUPT for nested attempt-aware receipt: {s3o}\n{s3e}"
    );
}
