//! B3 Harness v2.9.3 PR A (`T003`): Independent model-based stateful lifecycle verification
//! comparing an independent reference model against observable native `b3 guard` CLI behavior
//! (`S01`-`S07`, `S09`, `S13`; `F03`, `F05`, `F06`).
//!
//! Single-owner integration binary (`D3`, `F01`): mounted exclusively in
//! `tests/run_intelligence.rs` as `mod v293_sequence_model;`.
//! Zero production behavior or public API changes (`F02`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use super::common::prop::run_seeded_trials;
use super::common::{git_in, run_b3_env_combined, write_lf, TempDirGuard};
use super::{
    active_row, done_row, evidence_index, json_str_array, parse_json, pending_row, progress_row,
    RunHarness,
};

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
                        let outcome =
                            *rng.choose(&["completed", "cancelled", "failed", "rejected"]);
                        let expect_ok = model.expected_exit_ok(&active_t, &active_a, confirmed);
                        let disp_dir = hs.run_dir.join("dispatches");
                        let snap_before: BTreeMap<String, Vec<u8>> = fs::read_dir(&disp_dir)
                            .ok()
                            .into_iter()
                            .flatten()
                            .filter_map(|e| e.ok())
                            .map(|e| {
                                (
                                    e.file_name().to_string_lossy().into_owned(),
                                    fs::read(e.path()).unwrap_or_default(),
                                )
                            })
                            .collect();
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
                            "step={step} Exit({active_t},{active_a},outcome={outcome},confirmed={confirmed}): model={expect_ok}, cli={code}\n{out}\n{err}"
                        );
                        if expect_ok {
                            model.apply_exit(&active_t);
                            // Rejected double-exit must fail closed and leave dispatch bytes unchanged.
                            let after_first: BTreeMap<String, Vec<u8>> = fs::read_dir(&disp_dir)
                                .ok()
                                .into_iter()
                                .flatten()
                                .filter_map(|e| e.ok())
                                .map(|e| {
                                    (
                                        e.file_name().to_string_lossy().into_owned(),
                                        fs::read(e.path()).unwrap_or_default(),
                                    )
                                })
                                .collect();
                            let (rc2, o2, e2) = dispatch_exit_attempt(
                                &hs,
                                &active_t,
                                &active_a,
                                &active_att,
                                true,
                                "completed",
                            );
                            assert_ne!(
                                rc2, 0,
                                "step={step} double-exit must fail closed: {o2}\n{e2}"
                            );
                            let after_second: BTreeMap<String, Vec<u8>> = fs::read_dir(&disp_dir)
                                .ok()
                                .into_iter()
                                .flatten()
                                .filter_map(|e| e.ok())
                                .map(|e| {
                                    (
                                        e.file_name().to_string_lossy().into_owned(),
                                        fs::read(e.path()).unwrap_or_default(),
                                    )
                                })
                                .collect();
                            assert_eq!(
                                after_second, after_first,
                                "step={step} rejected double-exit must not mutate dispatch files"
                            );
                        } else {
                            let after_rej: BTreeMap<String, Vec<u8>> = fs::read_dir(&disp_dir)
                                .ok()
                                .into_iter()
                                .flatten()
                                .filter_map(|e| e.ok())
                                .map(|e| {
                                    (
                                        e.file_name().to_string_lossy().into_owned(),
                                        fs::read(e.path()).unwrap_or_default(),
                                    )
                                })
                                .collect();
                            assert_eq!(
                                after_rej, snap_before,
                                "step={step} rejected exit must not mutate dispatch files"
                            );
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
        "run_id={},task=T001,agent=agent-1,attempt_id=T001#1,version=1,fp={},mode=SHARED_DISJOINT_WRITES,worker_root={r}",
        hs.run_id, fps["T001"]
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

    // --- R3-2: Same-agent retry across different base commits (B0 < B1 < C) reusing #1
    // without redeclaring src/dep.txt must preserve #1's read dependency. ---
    let hs_r32 = RunHarness::new("v293-prb-r3-2-diff-base", "ship");
    write_lf(&hs_r32.repo.join("src/f1.txt"), "v1\n");
    write_lf(&hs_r32.repo.join("src/f2.txt"), "v1\n");
    write_lf(&hs_r32.repo.join("src/dep.txt"), "dep v1\n");
    write_lf(&hs_r32.repo.join("src/unrelated.txt"), "u1\n");
    git_in(&hs_r32.repo, &["add", "."]);
    git_in(&hs_r32.repo, &["commit", "-qm", "seed r3-2 B0"]);
    let b0 = hs_r32.head_sha();
    let fps_r32 = write_three_task_plan(&hs_r32, &b0);
    let r_r32 = hs_r32.repo_str();

    let wt_r32 = hs_r32.tmp.path.join("wt-r32-a1");
    git_in(
        &hs_r32.repo,
        &[
            "worktree",
            "add",
            "-b",
            "feat/r32-a1",
            wt_r32.to_str().unwrap(),
            &b0,
        ],
    );
    assert_eq!(
        hs_r32
            .dispatch_record(
                "T001",
                "agent-1",
                "1",
                &fps_r32["T001"],
                "ISOLATED_WRITES",
                &wt_r32,
                "src/f1.txt",
                "src/dep.txt",
            )
            .0,
        0
    );
    let b1 = hs_r32.commit_file("src/unrelated.txt", "u2\n", "unrelated B1");
    git_in(&wt_r32, &["merge", "--ff-only", &b1]);
    write_lf(&wt_r32.join("src/f1.txt"), "v2\n");
    git_in(&wt_r32, &["add", "src/f1.txt"]);
    git_in(&wt_r32, &["commit", "-qm", "impl T001 C"]);
    let c_sha = git_in(&wt_r32, &["rev-parse", "HEAD"]);
    let wt_r32_canon = fs::canonicalize(&wt_r32).unwrap_or_else(|_| wt_r32.clone());
    let wt_r32_s = wt_r32_canon
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/");
    let hdr_r32_wt = hs_r32.progress_header(&b0, "1");
    hs_r32.write_progress(&format!(
        "{hdr_r32_wt}{}{}{}",
        progress_row(
            "T001",
            "in_progress",
            "ISOLATED_WRITES",
            &wt_r32_s,
            &b0,
            "src/f1.txt",
            "none",
            "none",
            "none",
            "pending",
            &fps_r32["T001"],
            "agent-1",
            "1",
            &fps_r32["T001"],
        ),
        pending_row("T002", &r_r32, &b0, "src/f2.txt", &fps_r32["T002"]),
        pending_row("T003", &r_r32, &b0, "src/f3.txt", &fps_r32["T003"]),
    ));
    let r32_rcpt = hs_r32.receipt_path("T001");
    let (rv1c, rv1o, rv1e) = hs_r32.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wt_r32_s,
        "--task-id",
        "T001",
        "--attempt-id",
        "T001#1",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r32_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(rv1c, 0, "r32 wt1 verify-run failed: {rv1o}\n{rv1e}");
    let r32_a1_copy = hs_r32.run_dir.join("evidence/T001_a1.verify");
    fs::copy(&r32_rcpt, &r32_a1_copy).unwrap();
    assert_eq!(
        dispatch_exit_attempt(&hs_r32, "T001", "agent-1", "T001#1", true, "completed").0,
        0
    );

    // Attempt #2 starts at B1 (unrelated ancestor ahead of B0) WITHOUT redeclaring src/dep.txt.
    assert_eq!(
        hs_r32
            .dispatch_record(
                "T001",
                "agent-1",
                "1",
                &fps_r32["T001"],
                "SHARED_DISJOINT_WRITES",
                &hs_r32.repo,
                "src/f1.txt",
                "",
            )
            .0,
        0
    );
    git_in(&hs_r32.repo, &["merge", "--ff-only", &c_sha]);
    let (rv2c, rv2o, rv2e) = hs_r32.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r_r32,
        "--task-id",
        "T001",
        "--attempt-id",
        "T001#2",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r32_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        r32_a1_copy.to_str().unwrap(),
    ]);
    assert_eq!(rv2c, 0, "r32 #2 verify-run failed: {rv2o}\n{rv2e}");
    assert!(
        rv2o.contains("VERIFY_REUSED"),
        "r32 #2 must actually reuse #1 receipt: {rv2o}\n{rv2e}"
    );
    assert_eq!(
        dispatch_exit_attempt(&hs_r32, "T001", "agent-1", "T001#2", true, "completed").0,
        0
    );
    let hdr_r32 = hs_r32.progress_header(&b0, "1");
    let (pre_t32, _) = hdr_r32.split_once("## Tasks").unwrap();
    let write_r32_prog = |tbase: &str, cmt: &str, att_id: &str| {
        hs_r32.write_progress(&format!(
            "{pre_t32}## Tasks\n\
             | id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint | dispatch_attempt_id |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
             | T001 | completed | SHARED_DISJOINT_WRITES | {r_r32} | {tbase} | src/f1.txt | {cmt} | {r32_rcpt} | PASS | integrated | agent-1 | 1 | {} | {att_id} |\n\
             | T002 | pending | SHARED_DISJOINT_WRITES | {r_r32} | {b0} | src/f2.txt | none | none | pending | pending | none | none | none | |\n\
             | T003 | pending | SHARED_DISJOINT_WRITES | {r_r32} | {b0} | src/f3.txt | none | none | pending | pending | none | none | none | |\n",
            fps_r32["T001"]
        ));
    };
    write_r32_prog(&b1, &c_sha, "T001#2");
    let (r32_ok, r32_ok_j, r32_ok_raw) = hs_r32.run_check_json(&[]);
    assert_eq!(r32_ok, 0, "r32 baseline must PASS: {r32_ok_raw}");
    assert!(
        json_str_array(&r32_ok_j, "valid_completed_work").contains(&"T001".to_string()),
        "r32 baseline must include T001: {r32_ok_raw}"
    );

    // R3-2 review follow-up: prepare undispatched inline task in run-2 reusing dispatched T001#1
    // (which read src/dep.txt at B0) BEFORE src/dep.txt mutates so reuse succeeds cleanly.
    let (r32_r2_id, r32_r2_dir) =
        RunHarness::create_run(&hs_r32.repo, &hs_r32.state_dir, "ship", "r32-inline-r2");
    write_lf(
        &r32_r2_dir.join("master-plan.md"),
        &fs::read_to_string(hs_r32.plan_path()).unwrap(),
    );
    let r32_r2_rcpt = r32_r2_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let (ir_c, ir_o, ir_e) = hs_r32.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r_r32,
        "--task-id",
        "T001",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r32_r2_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        r32_a1_copy.to_str().unwrap(),
    ]);
    assert_eq!(ir_c, 0, "inline cross-run reuse failed: {ir_o}\n{ir_e}");
    assert!(
        ir_o.contains("VERIFY_REUSED"),
        "expected VERIFY_REUSED for inline cross-run reuse before dep mutation: {ir_o}\n{ir_e}"
    );
    let r32_r2_hdr = hs_r32.progress_header(&b1, "1").replace(
        &format!("- run_id: {}", hs_r32.run_id),
        &format!("- run_id: {r32_r2_id}"),
    );
    let (r32_r2_pre, _) = r32_r2_hdr.split_once("## Tasks").unwrap();
    write_lf(
        &r32_r2_dir.join("progress.md"),
        &format!(
            "{r32_r2_pre}## Tasks\n\
             | id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
             | T001 | completed | SHARED_DISJOINT_WRITES | {r_r32} | {b1} | src/f1.txt | {c_sha} | {r32_r2_rcpt} | PASS | integrated | inline | 1 | {} |\n\
             | T002 | pending | SHARED_DISJOINT_WRITES | {r_r32} | {b1} | src/f2.txt | none | none | pending | pending | none | none | none |\n\
             | T003 | pending | SHARED_DISJOINT_WRITES | {r_r32} | {b1} | src/f3.txt | none | none | pending | pending | none | none | none |\n",
            fps_r32["T001"]
        ),
    );
    assert_eq!(
        hs_r32
            .b3(&[
                "guard",
                "resolve-run",
                "--repo-root",
                &r_r32,
                "--namespace",
                "ship",
                "--run-id",
                &hs_r32.run_id,
                "--set-current",
            ])
            .0,
        0
    );

    // Mutate src/dep.txt from #1 -> MUST invalidate reused #2 despite different base B1 != B0!
    let d_sha = hs_r32.commit_file("src/dep.txt", "dep v2\n", "mutate dep D");
    let (r32_bad, r32_bad_j, r32_bad_raw) = hs_r32.run_check_json(&[]);
    assert_eq!(
        r32_bad, 2,
        "R3-2: mutating src/dep.txt from #1 must invalidate reused #2 across B0->B1: {r32_bad_raw}"
    );
    assert!(
        !json_str_array(&r32_bad_j, "valid_completed_work").contains(&"T001".to_string()),
        "R3-2: T001 must be evicted from valid_completed_work: {r32_bad_raw}"
    );
    assert!(
        json_str_array(&r32_bad_j, "stale_or_unproven_work")
            .iter()
            .any(|s| s.contains("src/dep.txt")),
        "R3-2: expected src/dep.txt in stale_or_unproven_work: {r32_bad_raw}"
    );

    // R3-2 inline cross-run reuse receipt issued before dep mutation must now fail run-check.
    let (ir_rc, ir_j, ir_raw) =
        hs_r32.run_check_extra(&hs_r32.repo, &["--run-id", &r32_r2_id, "--format", "json"]);
    let ir_parsed = parse_json(&ir_j).unwrap();
    assert_eq!(
        ir_rc, 2,
        "R3-2 inline cross-run reuse must detect mutated src/dep.txt from run-1 T001#1: {ir_j}\n{ir_raw}"
    );
    assert!(
        json_str_array(&ir_parsed, "stale_or_unproven_work")
            .iter()
            .any(|s| s.contains("src/dep.txt")),
        "R3-2 inline cross-run reuse expected src/dep.txt violation: {ir_j}\n{ir_raw}"
    );

    // PR #115 F02: attempting first-hop reuse of T001#1 AFTER src/dep.txt mutated must decline
    // stale reuse and fall through to fresh execution instead of emitting VERIFY_REUSED.
    assert_eq!(
        hs_r32
            .b3(&[
                "guard",
                "resolve-run",
                "--repo-root",
                &r_r32,
                "--namespace",
                "ship",
                "--run-id",
                &r32_r2_id,
                "--set-current",
            ])
            .0,
        0
    );
    let r32_r2_post_rcpt = r32_r2_dir
        .join("evidence/T001_post.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let (irp_c, irp_o, irp_e) = hs_r32.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r_r32,
        "--task-id",
        "T001",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r32_r2_post_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        r32_a1_copy.to_str().unwrap(),
    ]);
    assert_eq!(
        irp_c, 0,
        "post-mutation verify-run fallback failed: {irp_o}\n{irp_e}"
    );
    assert!(
        !irp_o.contains("VERIFY_REUSED") && irp_o.contains("VERIFY_PASS"),
        "PR #115 F02: post-mutation first-hop reuse must decline stale receipt and run fresh: {irp_o}\n{irp_e}"
    );

    // Restore current pointer to hs_r32 before recording fresh retry #3.
    assert_eq!(
        hs_r32
            .b3(&[
                "guard",
                "resolve-run",
                "--repo-root",
                &r_r32,
                "--namespace",
                "ship",
                "--run-id",
                &hs_r32.run_id,
                "--set-current",
            ])
            .0,
        0
    );

    // Positive control: genuinely fresh independent retry #3 at D without src/dep.txt survives later dep mutation.
    assert_eq!(
        hs_r32
            .dispatch_record(
                "T001",
                "agent-1",
                "1",
                &fps_r32["T001"],
                "SHARED_DISJOINT_WRITES",
                &hs_r32.repo,
                "src/f1.txt",
                "",
            )
            .0,
        0
    );
    let c2_sha = hs_r32.commit_file("src/f1.txt", "v3\n", "fresh retry T001#3");
    let (rv3c, rv3o, rv3e) = hs_r32.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r_r32,
        "--task-id",
        "T001",
        "--attempt-id",
        "T001#3",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r32_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(rv3c, 0, "r32 #3 fresh verify-run failed: {rv3o}\n{rv3e}");
    assert_eq!(
        dispatch_exit_attempt(&hs_r32, "T001", "agent-1", "T001#3", true, "completed").0,
        0
    );
    write_r32_prog(&d_sha, &c2_sha, "T001#3");
    hs_r32.commit_file("src/dep.txt", "dep v3\n", "unrelated dep change after #3");
    let (r32_f_rc, r32_f_j, r32_f_raw) = hs_r32.run_check_json(&[]);
    assert_eq!(
        r32_f_rc, 0,
        "fresh independent retry #3 must remain valid after src/dep.txt changes: {r32_f_raw}"
    );
    assert!(
        json_str_array(&r32_f_j, "valid_completed_work").contains(&"T001".to_string()),
        "fresh #3 must be in valid_completed_work: {r32_f_raw}"
    );
}

#[test]
fn v293_prb_r2_f01_cancelled_failed_and_invalidated_reuse_rejected() {
    let counter_cmd = |counter: &Path| {
        if cfg!(windows) {
            format!(
                "$c = if (Test-Path '{}') {{ [int](Get-Content '{}' -Raw).Trim() }} else {{ 0 }}; Set-Content -NoNewline -Path '{}' -Value ($c + 1); Write-Output 'ok'",
                counter.display(),
                counter.display(),
                counter.display()
            )
        } else {
            format!(
                "c=0; if [ -f '{0}' ]; then c=$(cat '{0}'); fi; c=$((c+1)); printf '%s' \"$c\" > '{0}'; echo ok",
                counter.display()
            )
        }
    };
    let read_counter = |counter: &Path| -> u64 {
        fs::read_to_string(counter)
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(0)
    };

    let hs = RunHarness::new("v293-prb-r2-f01", "ship");
    write_lf(&hs.repo.join("src/f1.txt"), "f1\n");
    write_lf(&hs.repo.join("src/f2.txt"), "f2\n");
    write_lf(&hs.repo.join("src/f3.txt"), "f3\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed f01"]);
    let base_sha = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base_sha);
    let r = hs.repo_str();
    let ctr1 = hs.tmp.path.join("ctr1.txt");
    let cmd1 = counter_cmd(&ctr1);

    // Positive control: completed T001#1 CAN be reused by T001#2 via --reuse-from self.
    assert_eq!(
        hs.dispatch_record(
            "T001",
            "w1",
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
    let t1_rcpt = hs.receipt_path("T001");
    let (v1, vo1, ve1) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--attempt-id",
        "T001#1",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(v1, 0, "{vo1}\n{ve1}");
    assert_eq!(read_counter(&ctr1), 1);
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w1", "T001#1", true, "completed").0,
        0
    );
    assert_eq!(
        hs.dispatch_record(
            "T001",
            "w2",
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
    let (v2, vo2, ve2) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--attempt-id",
        "T001#2",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        "self",
    ]);
    assert_eq!(v2, 0, "{vo2}\n{ve2}");
    assert!(
        vo2.contains("VERIFY_REUSED"),
        "completed T001#1 must be reusable by T001#2: {vo2}\n{ve2}"
    );
    assert_eq!(read_counter(&ctr1), 1, "valid reuse must not rerun command");
    let raw2 = fs::read_to_string(&t1_rcpt).unwrap();
    assert!(
        raw2.contains("attempt_id=T001#2\n")
            && raw2.contains("reused_from_attempt_id=T001#1\n")
            && raw2.contains("origin_attempt_id=T001#1\n"),
        "expected provenance in reused receipt:\n{raw2}"
    );
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w2", "T001#2", true, "completed").0,
        0
    );

    // Negative A: T001#3 passes verify-run, then exits CANCELLED.
    // T001#4 tries --reuse-from self, auto, explicit copy, and cross-run reuse -> ALL must run fresh!
    let ctr_c = hs.tmp.path.join("ctr_cancel.txt");
    let cmd_c = counter_cmd(&ctr_c);
    assert_eq!(
        hs.dispatch_record(
            "T001",
            "w3",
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
        &cmd_c,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(vc3, 0, "{vo3}\n{ve3}");
    assert_eq!(read_counter(&ctr_c), 1);
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w3", "T001#3", true, "cancelled").0,
        0
    );
    let cancel_copy = hs.run_dir.join("evidence/T001_cancelled.verify");
    fs::copy(&t1_rcpt, &cancel_copy).unwrap();
    let cancel_copy_s = cancel_copy.to_string_lossy().replace('\\', "/");

    assert_eq!(
        hs.dispatch_record(
            "T001",
            "w4",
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
    let mut expected_count = 1u64;
    for mode in ["self", "auto", cancel_copy_s.as_str()] {
        let (rc, out, err) = hs.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "T001",
            "--attempt-id",
            "T001#4",
            "--verify-cmd",
            &cmd_c,
            "--receipt-path",
            &t1_rcpt,
            "--relevant-paths",
            "src/f1.txt",
            "--reuse-from",
            mode,
        ]);
        expected_count += 1;
        assert_eq!(rc, 0, "mode={mode}: {out}\n{err}");
        assert!(
            out.contains("VERIFY_PASS") && !out.contains("VERIFY_REUSED"),
            "cancelled receipt MUST NOT be reused via --reuse-from {mode}: {out}\n{err}"
        );
        assert_eq!(
            read_counter(&ctr_c),
            expected_count,
            "mode={mode} must execute fresh command"
        );
        let raw = fs::read_to_string(&t1_rcpt).unwrap();
        assert!(
            raw.contains("verifier_kind=fresh\n")
                && raw.contains("attempt_id=T001#4\n")
                && !raw.contains("reused_from_"),
            "mode={mode} must write fresh T001#4 receipt without reuse fields:\n{raw}"
        );
        // Restore cancelled copy at T001.verify for next mode iteration.
        fs::copy(&cancel_copy, &t1_rcpt).unwrap();
    }
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w4", "T001#4", true, "completed").0,
        0
    );

    // Cross-run reuse from cancelled source attempt must also reject reuse and run fresh.
    let (_r2_id, r2_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "f01-xrun");
    let r2_rcpt = r2_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let (xr, xro, xre) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd_c,
        "--receipt-path",
        &r2_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        &cancel_copy_s,
    ]);
    assert_eq!(xr, 0, "{xro}\n{xre}");
    assert!(
        xro.contains("VERIFY_PASS") && !xro.contains("VERIFY_REUSED"),
        "cross-run reuse from cancelled attempt must execute fresh: {xro}\n{xre}"
    );
    assert_eq!(read_counter(&ctr_c), expected_count + 1);
    assert_eq!(
        hs.b3(&[
            "guard",
            "resolve-run",
            "--repo-root",
            &r,
            "--namespace",
            "ship",
            "--run-id",
            &hs.run_id,
            "--set-current",
        ])
        .0,
        0
    );

    // Negative B: Failed T002 attempt receipt cannot be reused by retry.
    let ctr_f = hs.tmp.path.join("ctr_fail.txt");
    let cmd_f = counter_cmd(&ctr_f);
    assert_eq!(
        hs.dispatch_record(
            "T002",
            "wf1",
            "1",
            &fps["T002"],
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/f2.txt",
            "",
        )
        .0,
        0
    );
    let t2_rcpt = hs.receipt_path("T002");
    assert_eq!(
        hs.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "T002",
            "--attempt-id",
            "T002#5",
            "--verify-cmd",
            &cmd_f,
            "--receipt-path",
            &t2_rcpt,
            "--relevant-paths",
            "src/f2.txt",
        ])
        .0,
        0
    );
    assert_eq!(
        dispatch_exit_attempt(&hs, "T002", "wf1", "T002#5", true, "failed").0,
        0
    );
    let (fc_rc, fc_out, fc_err) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &t2_rcpt,
        "--relevant-paths",
        "src/f2.txt",
    ]);
    assert_ne!(
        fc_rc, 0,
        "verify-check must reject failed sole attempt T002#5: {fc_out}\n{fc_err}"
    );
    assert!(
        format!("{fc_out}\n{fc_err}").contains("VERIFY_ATTEMPT_MISMATCH"),
        "expected VERIFY_ATTEMPT_MISMATCH for failed sole attempt T002#5: {fc_out}\n{fc_err}"
    );
    assert_eq!(
        hs.dispatch_record(
            "T002",
            "wf2",
            "1",
            &fps["T002"],
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/f2.txt",
            "",
        )
        .0,
        0
    );
    let (rf_rc, rf_out, rf_err) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T002",
        "--attempt-id",
        "T002#6",
        "--verify-cmd",
        &cmd_f,
        "--receipt-path",
        &t2_rcpt,
        "--relevant-paths",
        "src/f2.txt",
        "--reuse-from",
        "self",
    ]);
    assert_eq!(rf_rc, 0, "{rf_out}\n{rf_err}");
    assert!(
        rf_out.contains("VERIFY_PASS") && !rf_out.contains("VERIFY_REUSED"),
        "failed attempt receipt MUST NOT be reused: {rf_out}\n{rf_err}"
    );
    assert_eq!(read_counter(&ctr_f), 2);
    assert_eq!(
        dispatch_exit_attempt(&hs, "T002", "wf2", "T002#6", true, "completed").0,
        0
    );

    // Negative C: Invalidated source contract on completed T003#7 blocks reuse for T003#8 under fp2.
    let ctr_i = hs.tmp.path.join("ctr_inv.txt");
    let cmd_i = counter_cmd(&ctr_i);
    assert_eq!(
        hs.dispatch_record(
            "T003",
            "wi1",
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
    let t3_rcpt = hs.receipt_path("T003");
    assert_eq!(
        hs.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "T003",
            "--attempt-id",
            "T003#7",
            "--verify-cmd",
            &cmd_i,
            "--receipt-path",
            &t3_rcpt,
            "--relevant-paths",
            "src/f3.txt",
        ])
        .0,
        0
    );
    assert_eq!(
        dispatch_exit_attempt(&hs, "T003", "wi1", "T003#7", true, "completed").0,
        0
    );
    let inv_copy = hs.run_dir.join("evidence/T003_fp1.verify");
    fs::copy(&t3_rcpt, &inv_copy).unwrap();
    // Replan T003 acceptance criteria -> new contract fp2.
    let orig_plan = fs::read_to_string(hs.plan_path()).unwrap();
    hs.write_plan(&orig_plan.replace("AC1: f3", "AC1: f3 updated contract"));
    let fp3_new = hs.task_fp("T003");
    assert_ne!(fp3_new, fps["T003"]);
    assert_eq!(
        hs.dispatch_record(
            "T003",
            "wi2",
            "1",
            &fp3_new,
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/f3.txt",
            "",
        )
        .0,
        0
    );
    let (ri_rc, ri_out, ri_err) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T003",
        "--attempt-id",
        "T003#8",
        "--verify-cmd",
        &cmd_i,
        "--receipt-path",
        &t3_rcpt,
        "--relevant-paths",
        "src/f3.txt",
        "--reuse-from",
        inv_copy.to_str().unwrap(),
    ]);
    assert_eq!(ri_rc, 0, "{ri_out}\n{ri_err}");
    assert!(
        ri_out.contains("VERIFY_PASS") && !ri_out.contains("VERIFY_REUSED"),
        "invalidated source contract receipt MUST NOT be reused: {ri_out}\n{ri_err}"
    );
    assert_eq!(read_counter(&ctr_i), 2);
    let raw_i = fs::read_to_string(&t3_rcpt).unwrap();
    assert!(
        raw_i.contains("verifier_kind=fresh\n")
            && raw_i.contains(&format!("contract_fingerprint={fp3_new}\n")),
        "expected fresh receipt with new contract_fingerprint:\n{raw_i}"
    );
    assert_eq!(
        dispatch_exit_attempt(&hs, "T003", "wi2", "T003#8", true, "completed").0,
        0
    );

    // Multi-hop provenance positive control + source pruning:
    // T001#2 (reused from completed T001#1) -> R3 T001 -> R4 T001, then prune R3; R4 stays valid.
    let (r3_id, r3_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "f01-hop3");
    let r3_rcpt = r3_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let (h1_rc, h1_out, h1_err) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &r3_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        &t1_rcpt,
    ]);
    // Note: t1_rcpt currently holds cancel_copy (T001#3 cancelled); confirm reuse is rejected first.
    assert_eq!(h1_rc, 0, "{h1_out}\n{h1_err}");
    assert!(
        h1_out.contains("VERIFY_PASS") && !h1_out.contains("VERIFY_REUSED"),
        "cancelled T001#3 copy must not reuse into hop3: {h1_out}\n{h1_err}"
    );

    // Restore current pointer to hs.run_id before recording w5/T001#9.
    assert_eq!(
        hs.b3(&[
            "guard",
            "resolve-run",
            "--repo-root",
            &r,
            "--namespace",
            "ship",
            "--run-id",
            &hs.run_id,
            "--set-current",
        ])
        .0,
        0
    );
    // Now test genuine completed multi-hop reuse using fresh T001#9 -> hop3 -> hop4, then prune hop3.
    let (d4_rc, d4_o, d4_e) = hs.b3(&[
        "guard",
        "run-dispatch",
        "--repo-root",
        &r,
        "--namespace",
        "ship",
        "--run-id",
        &hs.run_id,
        "--action",
        "record",
        "--task-id",
        "T001",
        "--agent-id",
        "w5",
        "--plan-version",
        "1",
        "--fingerprint",
        &fps["T001"],
        "--mode",
        "SHARED_DISJOINT_WRITES",
        "--worker-root",
        &r,
        "--write-paths",
        "src/f1.txt",
    ]);
    assert_eq!(d4_rc, 0, "{d4_o}\n{d4_e}");
    let (f5_rc, f5_o, f5_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--attempt-id",
        "T001#9",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(f5_rc, 0, "{f5_o}\n{f5_e}");
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w5", "T001#9", true, "completed").0,
        0
    );
    assert_eq!(
        hs.b3(&[
            "guard",
            "resolve-run",
            "--repo-root",
            &r,
            "--namespace",
            "ship",
            "--run-id",
            &r3_id,
            "--set-current",
        ])
        .0,
        0
    );
    let (hop3_rc, hop3_o, hop3_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &r3_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        &t1_rcpt,
    ]);
    assert_eq!(hop3_rc, 0, "{hop3_o}\n{hop3_e}");
    assert!(hop3_o.contains("VERIFY_REUSED"), "{hop3_o}\n{hop3_e}");
    let (_r4_id, r4_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "f01-hop4");
    let r4_rcpt = r4_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let (hop4_rc, hop4_o, hop4_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &r4_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        &r3_rcpt,
    ]);
    assert_eq!(hop4_rc, 0, "{hop4_o}\n{hop4_e}");
    assert!(hop4_o.contains("VERIFY_REUSED"), "{hop4_o}\n{hop4_e}");
    let r4_raw = fs::read_to_string(&r4_rcpt).unwrap();
    assert!(
        r4_raw.contains(&format!("reused_from_run_id={r3_id}\n"))
            && r4_raw.contains("origin_attempt_id=T001#9\n"),
        "expected 2-hop provenance in r4 receipt:\n{r4_raw}"
    );
    // Delete intermediate source run R3 -> pruned R3 must NOT break R4 verify-check.
    fs::remove_dir_all(&r3_dir).unwrap();
    let (pv_rc, pv_o, pv_e) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &r4_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(
        pv_rc, 0,
        "pruned intermediate source run must keep R4 valid: {pv_o}\n{pv_e}"
    );

    // Negative D: Reused receipt whose origin_attempt_id points at still-present cancelled T001#3
    // MUST fail closed in both verify-check and --reuse-from.
    let bad_origin = r4_raw.replace("origin_attempt_id=T001#9", "origin_attempt_id=T001#3");
    let bad_origin_p = r4_dir.join("evidence/T001_bad_origin.verify");
    write_lf(&bad_origin_p, &bad_origin);
    let bad_origin_s = bad_origin_p.to_string_lossy().replace('\\', "/");
    let (bo_vc, bo_vo, bo_ve) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &bad_origin_s,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_ne!(
        bo_vc, 0,
        "verify-check must reject reused receipt with cancelled origin_attempt_id: {bo_vo}\n{bo_ve}"
    );
    assert!(
        format!("{bo_vo}\n{bo_ve}").contains("VERIFY_ATTEMPT_MISMATCH"),
        "expected VERIFY_ATTEMPT_MISMATCH for cancelled origin: {bo_vo}\n{bo_ve}"
    );
    let (_r5_id, r5_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "f01-hop5");
    let r5_rcpt = r5_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let ctr_before = read_counter(&ctr1);
    let (bo_rr, bo_ro, bo_re) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &r5_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        &bad_origin_s,
    ]);
    assert_eq!(bo_rr, 0, "{bo_ro}\n{bo_re}");
    assert!(
        bo_ro.contains("VERIFY_PASS") && !bo_ro.contains("VERIFY_REUSED"),
        "--reuse-from must reject cancelled origin provenance and run fresh: {bo_ro}\n{bo_re}"
    );
    assert_eq!(read_counter(&ctr1), ctr_before + 1);

    // Review finding #2: stripped origin_run_id -> VERIFY_CORRUPT; stripped origin_attempt_id -> VERIFY_ATTEMPT_MISMATCH.
    let no_origin_run: String = r4_raw
        .lines()
        .filter(|l| !l.starts_with("origin_run_id="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let no_or_p = r4_dir.join("evidence/T001_no_origin_run.verify");
    write_lf(&no_or_p, &no_origin_run);
    let (nor_c, nor_o, nor_e) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        no_or_p.to_str().unwrap(),
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_ne!(
        nor_c, 0,
        "missing origin_run_id must fail: {nor_o}\n{nor_e}"
    );
    assert!(
        format!("{nor_o}\n{nor_e}").contains("VERIFY_CORRUPT"),
        "expected VERIFY_CORRUPT for missing origin_run_id: {nor_o}\n{nor_e}"
    );

    let no_origin_att: String = r4_raw
        .lines()
        .filter(|l| !l.starts_with("origin_attempt_id="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let no_oa_p = r4_dir.join("evidence/T001_no_origin_att.verify");
    write_lf(&no_oa_p, &no_origin_att);
    let (noa_c, noa_o, noa_e) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        no_oa_p.to_str().unwrap(),
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_ne!(
        noa_c, 0,
        "missing origin_attempt_id must fail: {noa_o}\n{noa_e}"
    );
    assert!(
        format!("{noa_o}\n{noa_e}").contains("VERIFY_ATTEMPT_MISMATCH"),
        "expected VERIFY_ATTEMPT_MISMATCH for missing origin_attempt_id: {noa_o}\n{noa_e}"
    );

    // Review finding #1: symlinked sibling run dir must fail closed rather than look pruned.
    #[cfg(unix)]
    {
        let sym_id = "f01-symlink-peer";
        let sym_dir = hs.run_dir.parent().unwrap().join(sym_id);
        let _ = fs::remove_file(&sym_dir);
        std::os::unix::fs::symlink(&hs.run_dir, &sym_dir).unwrap();
        let sym_raw = r4_raw.replace(
            &format!("origin_run_id={}", hs.run_id),
            &format!("origin_run_id={sym_id}"),
        );
        let sym_p = r4_dir.join("evidence/T001_sym_origin.verify");
        write_lf(&sym_p, &sym_raw);
        let (sym_c, sym_o, sym_e) = hs.b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            &r,
            "--receipt-path",
            sym_p.to_str().unwrap(),
            "--relevant-paths",
            "src/f1.txt",
        ]);
        let _ = fs::remove_file(&sym_dir);
        assert_ne!(
            sym_c, 0,
            "symlinked sibling run dir must fail closed: {sym_o}\n{sym_e}"
        );
    }

    // Review finding #2: deleted source task in plan blocks reuse of previously completed receipt.
    let saved_plan = fs::read_to_string(hs.plan_path()).unwrap();
    let (_, after_t1) = saved_plan.split_once("### T002").unwrap();
    let (before_t1, _) = saved_plan.split_once("### T001").unwrap();
    hs.write_plan(&format!("{before_t1}### T002{after_t1}"));
    let (_r6_id, r6_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "f01-del-task");
    let r6_rcpt = r6_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let ctr_del = read_counter(&ctr1);
    let (del_rc, del_o, del_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &r6_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        &t1_rcpt,
    ]);
    hs.write_plan(&saved_plan);
    assert_eq!(del_rc, 0, "{del_o}\n{del_e}");
    assert!(
        del_o.contains("VERIFY_PASS") && !del_o.contains("VERIFY_REUSED"),
        "deleted source task must block reuse and run fresh: {del_o}\n{del_e}"
    );
    assert_eq!(read_counter(&ctr1), ctr_del + 1);

    // Review finding #4 (Option A): cancelled retry after completed T001#9 allows omitted
    // --attempt-id verify-run to preserve T001#9 and pass verify-check.
    assert_eq!(
        hs.b3(&[
            "guard",
            "resolve-run",
            "--repo-root",
            &r,
            "--namespace",
            "ship",
            "--run-id",
            &hs.run_id,
            "--set-current",
        ])
        .0,
        0
    );
    let (d10_c, d10_o, d10_e) = hs.dispatch_record(
        "T001",
        "w6",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(d10_c, 0, "{d10_o}\n{d10_e}");
    assert!(d10_o.contains("attempt_id=T001#10"), "{d10_o}");
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w6", "T001#10", true, "cancelled").0,
        0
    );
    let (opt_c, opt_o, opt_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(
        opt_c, 0,
        "omitted --attempt-id after cancelled retry must preserve T001#9: {opt_o}\n{opt_e}"
    );
    let opt_raw = fs::read_to_string(&t1_rcpt).unwrap();
    assert!(
        opt_raw.contains("attempt_id=T001#9\n"),
        "expected preserved attempt_id=T001#9:\n{opt_raw}"
    );
    let (opt_vc, opt_vo, opt_ve) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(
        opt_vc, 0,
        "preserved T001#9 receipt must pass verify-check: {opt_vo}\n{opt_ve}"
    );

    // R3-4: Removing BOTH origin_run_id and origin_attempt_id (while keeping origin_receipt pointing
    // at live dispatched V2 hs.run_dir) MUST fail closed in verify-check and --reuse-from.
    let no_origin_pair: String = r4_raw
        .lines()
        .filter(|l| !l.starts_with("origin_run_id=") && !l.starts_with("origin_attempt_id="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let no_op_p = r4_dir.join("evidence/T001_no_origin_pair.verify");
    write_lf(&no_op_p, &no_origin_pair);
    let (nop_c, nop_o, nop_e) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        no_op_p.to_str().unwrap(),
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_ne!(
        nop_c, 0,
        "R3-4: stripped origin pair pointing at live V2 source must fail: {nop_o}\n{nop_e}"
    );
    assert!(
        format!("{nop_o}\n{nop_e}").contains("VERIFY_CORRUPT"),
        "R3-4: expected VERIFY_CORRUPT for stripped origin pair: {nop_o}\n{nop_e}"
    );
    let (_r_nop, r_nop_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "r34-orig");
    let r_nop_rcpt = r_nop_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let ctr_nop = read_counter(&ctr1);
    let (nop_rr, nop_ro, nop_re) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &r_nop_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        no_op_p.to_str().unwrap(),
    ]);
    assert_eq!(nop_rr, 0, "{nop_ro}\n{nop_re}");
    assert!(
        nop_ro.contains("VERIFY_PASS") && !nop_ro.contains("VERIFY_REUSED"),
        "R3-4: --reuse-from must reject stripped origin pair and run fresh: {nop_ro}\n{nop_re}"
    );
    assert_eq!(read_counter(&ctr1), ctr_nop + 1);

    // R3-4: Same check for reused_from hop (1-hop receipt pointing at live dispatched V2 t1_rcpt).
    let (_r_rf, r_rf_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "r34-rf-src");
    let r_rf_rcpt = r_rf_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let (rf_src_c, rf_src_o, rf_src_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &r_rf_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        &t1_rcpt,
    ]);
    assert_eq!(rf_src_c, 0, "{rf_src_o}\n{rf_src_e}");
    assert!(rf_src_o.contains("VERIFY_REUSED"), "{rf_src_o}\n{rf_src_e}");
    let rf_raw = fs::read_to_string(&r_rf_rcpt).unwrap();
    let no_rf_pair: String = rf_raw
        .lines()
        .filter(|l| {
            !l.starts_with("reused_from_run_id=") && !l.starts_with("reused_from_attempt_id=")
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let no_rf_p = r_rf_dir.join("evidence/T001_no_rf_pair.verify");
    write_lf(&no_rf_p, &no_rf_pair);
    let (nrf_c, nrf_o, nrf_e) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        no_rf_p.to_str().unwrap(),
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_ne!(
        nrf_c, 0,
        "R3-4: stripped reused_from pair pointing at live V2 source must fail: {nrf_o}\n{nrf_e}"
    );
    assert!(
        format!("{nrf_o}\n{nrf_e}").contains("VERIFY_CORRUPT"),
        "R3-4: expected VERIFY_CORRUPT for stripped reused_from pair: {nrf_o}\n{nrf_e}"
    );
    let (_r_nrf, r_nrf_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "r34-rf-dst");
    let r_nrf_rcpt = r_nrf_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let ctr_nrf = read_counter(&ctr1);
    let (nrf_rr, nrf_ro, nrf_re) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &r_nrf_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        no_rf_p.to_str().unwrap(),
    ]);
    assert_eq!(nrf_rr, 0, "{nrf_ro}\n{nrf_re}");
    assert!(
        nrf_ro.contains("VERIFY_PASS") && !nrf_ro.contains("VERIFY_REUSED"),
        "R3-4: --reuse-from must reject stripped reused_from pair and run fresh: {nrf_ro}\n{nrf_re}"
    );
    assert_eq!(read_counter(&ctr1), ctr_nrf + 1);

    // R3-4 positive control 1: unregistered standalone EXT receipt (no plan/dispatch) remains reusable and valid.
    let (_r_st_dst, r_st_dir) =
        RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "r34-standalone");
    let ext_rcpt = r_st_dir.join("evidence/ext_standalone.verify");
    let ext_rcpt_s = ext_rcpt.to_string_lossy().replace('\\', "/");
    let (ext_c, ext_o, ext_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "EXT",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &ext_rcpt_s,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(ext_c, 0, "{ext_o}\n{ext_e}");
    let st_dst = r_st_dir
        .join("evidence/EXT.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let (str_c, str_o, str_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "EXT",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &st_dst,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        &ext_rcpt_s,
    ]);
    assert_eq!(str_c, 0, "{str_o}\n{str_e}");
    assert!(str_o.contains("VERIFY_REUSED"), "{str_o}\n{str_e}");
    let st_raw = fs::read_to_string(&st_dst).unwrap();
    assert!(
        !st_raw.contains("reused_from_attempt_id=") && !st_raw.contains("origin_attempt_id="),
        "standalone EXT reuse should omit attempt_ids:\n{st_raw}"
    );
    let (st_vc, st_vo, st_ve) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &st_dst,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(
        st_vc, 0,
        "standalone reused receipt must pass verify-check: {st_vo}\n{st_ve}"
    );

    // R3-4 positive control 2: genuine LegacyV1 run receipt reused into V2 remains valid even with pair stripped.
    let (_leg_id, leg_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "r34-legacy");
    fs::remove_file(leg_dir.join(".run-schema")).unwrap();
    let leg_rcpt = leg_dir.join("evidence/T001.verify");
    let leg_rcpt_s = leg_rcpt.to_string_lossy().replace('\\', "/");
    let (lg_c, lg_o, lg_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &leg_rcpt_s,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(
        lg_c, 0,
        "genuine LegacyV1 verify-run failed: {lg_o}\n{lg_e}"
    );
    let leg_raw_check = fs::read_to_string(&leg_rcpt).unwrap();
    assert!(
        !leg_raw_check.contains("attempt_id=") && !leg_raw_check.contains("run_id="),
        "expected LegacyV1 receipt without v2 identity:\n{leg_raw_check}"
    );
    let (_leg_dst_id, leg_dst_dir) =
        RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "r34-leg-dst");
    let leg_dst = leg_dst_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let (lr_c, lr_o, lr_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &leg_dst,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        &leg_rcpt_s,
    ]);
    assert_eq!(lr_c, 0, "{lr_o}\n{lr_e}");
    assert!(lr_o.contains("VERIFY_REUSED"), "{lr_o}\n{lr_e}");
    let leg_dst_stripped: String = fs::read_to_string(&leg_dst)
        .unwrap()
        .lines()
        .filter(|l| {
            !l.starts_with("reused_from_run_id=")
                && !l.starts_with("reused_from_attempt_id=")
                && !l.starts_with("origin_run_id=")
                && !l.starts_with("origin_attempt_id=")
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let leg_dst_p = leg_dst_dir.join("evidence/T001_stripped.verify");
    write_lf(&leg_dst_p, &leg_dst_stripped);
    let (lvc, lvo, lve) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        leg_dst_p.to_str().unwrap(),
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(
        lvc, 0,
        "LegacyV1 source reuse with stripped pair must still pass verify-check: {lvo}\n{lve}"
    );

    // R3-3: Active self-reuse into another receipt path OR after an unrelated whole-plan
    // fingerprint change must fall back to fresh verification and pass immediate verify-check
    // BEFORE dispatch exit (while exact idempotent no-op self-reuse stays VERIFY_REUSED).
    assert_eq!(
        hs.b3(&[
            "guard",
            "resolve-run",
            "--repo-root",
            &r,
            "--namespace",
            "ship",
            "--run-id",
            &hs.run_id,
            "--set-current",
        ])
        .0,
        0
    );
    let (d11_c, d11_o, d11_e) = hs.dispatch_record(
        "T001",
        "w7",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(d11_c, 0, "{d11_o}\n{d11_e}");
    assert!(d11_o.contains("attempt_id=T001#11"), "{d11_o}");
    let ctr_a11 = read_counter(&ctr1);
    let (f11_c, f11_o, f11_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--attempt-id",
        "T001#11",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(f11_c, 0, "{f11_o}\n{f11_e}");
    assert_eq!(read_counter(&ctr1), ctr_a11 + 1);
    assert_eq!(
        hs.b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            &r,
            "--receipt-path",
            &t1_rcpt,
            "--relevant-paths",
            "src/f1.txt",
        ])
        .0,
        0
    );

    // Idempotent no-op self-reuse positive control.
    let (noop_c, noop_o, noop_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--attempt-id",
        "T001#11",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        "self",
    ]);
    assert_eq!(noop_c, 0, "{noop_o}\n{noop_e}");
    assert!(
        noop_o.contains("VERIFY_REUSED"),
        "exact idempotent active self-reuse should stay VERIFY_REUSED: {noop_o}\n{noop_e}"
    );
    assert_eq!(read_counter(&ctr1), ctr_a11 + 1);
    assert!(fs::read_to_string(&t1_rcpt)
        .unwrap()
        .contains("verifier_kind=fresh\n"));

    // Active self-reuse into a different receipt path -> must run fresh and verify-check PASS immediately.
    let t1_alt = hs
        .run_dir
        .join("evidence/T001_alt.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let (alt_c, alt_o, alt_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--attempt-id",
        "T001#11",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &t1_alt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        &t1_rcpt,
    ]);
    assert_eq!(alt_c, 0, "{alt_o}\n{alt_e}");
    assert!(
        alt_o.contains("VERIFY_PASS") && !alt_o.contains("VERIFY_REUSED"),
        "R3-3: active self-reuse to different receipt path must fall back to fresh: {alt_o}\n{alt_e}"
    );
    assert_eq!(read_counter(&ctr1), ctr_a11 + 2);
    assert!(fs::read_to_string(&t1_alt)
        .unwrap()
        .contains("verifier_kind=fresh\n"));
    let (alt_vc, alt_vo, alt_ve) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &t1_alt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(
        alt_vc, 0,
        "R3-3: verify-check on alternate active receipt must PASS before exit: {alt_vo}\n{alt_ve}"
    );

    // Unrelated whole-plan fingerprint change (edit T002 AC only) while T001#11 is active -> must run fresh and verify-check PASS.
    let plan_before_r33 = fs::read_to_string(hs.plan_path()).unwrap();
    hs.write_plan(&plan_before_r33.replace("AC1: f2", "AC1: f2 unrelated r33 edit"));
    let (wp_c, wp_o, wp_e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--attempt-id",
        "T001#11",
        "--verify-cmd",
        &cmd1,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        "self",
    ]);
    let (wp_vc, wp_vo, wp_ve) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    hs.write_plan(&plan_before_r33);
    assert_eq!(wp_c, 0, "{wp_o}\n{wp_e}");
    assert!(
        wp_o.contains("VERIFY_PASS") && !wp_o.contains("VERIFY_REUSED"),
        "R3-3: active self-reuse after unrelated plan_fp change must fall back to fresh: {wp_o}\n{wp_e}"
    );
    assert_eq!(read_counter(&ctr1), ctr_a11 + 3);
    assert!(fs::read_to_string(&t1_rcpt)
        .unwrap()
        .contains("verifier_kind=fresh\n"));
    assert_eq!(
        wp_vc, 0,
        "R3-3: verify-check after unrelated plan_fp change must PASS before exit: {wp_vo}\n{wp_ve}"
    );
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w7", "T001#11", true, "completed").0,
        0
    );
}

#[test]
fn v293_prb_r2_f02_stale_progress_cannot_select_superseded_dispatch() {
    // Ship: two completed different-agent attempts, same-agent retry with explicit historical
    // attempt_id, older completed proof while newer retry is active, and independent T003 preserved.
    let hs = RunHarness::new("v293-prb-r2-f02-ship", "ship");
    write_lf(&hs.repo.join("src/f1.txt"), "v1\n");
    write_lf(&hs.repo.join("src/f2.txt"), "v1\n");
    write_lf(&hs.repo.join("src/f3.txt"), "v1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed f02 ship"]);
    let base_sha = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base_sha);
    let r = hs.repo_str();

    // Independent unaffected task T003 completed cleanly.
    let c3 = hs.commit_file("src/f3.txt", "v2\n", "impl T003");
    assert_eq!(
        hs.verify_task(&hs.repo, "T003", "echo ok", "src/f3.txt").0,
        0
    );
    let t3_rcpt = hs.receipt_path("T003");
    let t3_done = done_row(
        "T003",
        &r,
        &base_sha,
        "src/f3.txt",
        &c3,
        &t3_rcpt,
        &fps["T003"],
        "inline",
    );

    // Case 1: Two completed attempts with different agents (w1 = T001#1, w2 = T001#2).
    assert_eq!(
        hs.dispatch_record(
            "T001",
            "w1",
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
    let _c1 = hs.commit_file("src/f1.txt", "attempt 1\n", "impl T001#1");
    let t1_rcpt = hs.receipt_path("T001");
    assert_eq!(
        hs.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "T001",
            "--attempt-id",
            "T001#1",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &t1_rcpt,
            "--relevant-paths",
            "src/f1.txt",
        ])
        .0,
        0
    );
    let t1_a1_rcpt = hs.run_dir.join("evidence/T001_a1.verify");
    fs::copy(&t1_rcpt, &t1_a1_rcpt).unwrap();
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w1", "T001#1", true, "completed").0,
        0
    );

    assert_eq!(
        hs.dispatch_record(
            "T001",
            "w2",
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
    let c2 = hs.commit_file("src/f1.txt", "attempt 2\n", "impl T001#2");
    assert_eq!(
        hs.b3(&[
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
        ])
        .0,
        0
    );
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w2", "T001#2", true, "completed").0,
        0
    );

    let hdr = hs.progress_header(&base_sha, "1");
    // Stale progress selecting w1 MUST fail closed while T003 remains valid.
    hs.write_progress(&format!(
        "{hdr}{}{}{}",
        done_row(
            "T001",
            &r,
            &base_sha,
            "src/f1.txt",
            &c2,
            t1_a1_rcpt.to_str().unwrap(),
            &fps["T001"],
            "w1",
        ),
        pending_row("T002", &r, &base_sha, "src/f2.txt", &fps["T002"]),
        t3_done,
    ));
    let (s1, j1, raw1) = hs.run_check_json(&[]);
    assert_eq!(s1, 2, "stale w1 progress must fail closed: {raw1}");
    assert!(
        json_str_array(&j1, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T001:UNPROVEN_SHIP_DISPATCH")),
        "expected T001:UNPROVEN_SHIP_DISPATCH for superseded w1: {raw1}"
    );
    assert_eq!(
        json_str_array(&j1, "valid_completed_work"),
        vec!["T003"],
        "independent T003 must remain valid: {raw1}"
    );

    // Positive control: authoritative w2 passes.
    hs.write_progress(&format!(
        "{hdr}{}{}{}",
        done_row(
            "T001",
            &r,
            &base_sha,
            "src/f1.txt",
            &c2,
            &t1_rcpt,
            &fps["T001"],
            "w2",
        ),
        pending_row("T002", &r, &base_sha, "src/f2.txt", &fps["T002"]),
        t3_done,
    ));
    let (p1, pj1, praw1) = hs.run_check_json(&[]);
    assert_eq!(p1, 0, "authoritative w2 must PASS: {praw1}");
    assert_eq!(
        json_str_array(&pj1, "valid_completed_work"),
        vec!["T001", "T003"]
    );

    // Case 2: Same-agent retries (agent-a = T002#3, T002#4) with explicit historical dispatch_attempt_id.
    assert_eq!(
        hs.dispatch_record(
            "T002",
            "agent-a",
            "1",
            &fps["T002"],
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/f2.txt",
            "",
        )
        .0,
        0
    );
    let _t2_c1 = hs.commit_file("src/f2.txt", "a1\n", "T002#3");
    let t2_rcpt = hs.receipt_path("T002");
    assert_eq!(
        hs.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "T002",
            "--attempt-id",
            "T002#3",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &t2_rcpt,
            "--relevant-paths",
            "src/f2.txt",
        ])
        .0,
        0
    );
    let t2_a3_rcpt = hs.run_dir.join("evidence/T002_a3.verify");
    fs::copy(&t2_rcpt, &t2_a3_rcpt).unwrap();
    assert_eq!(
        dispatch_exit_attempt(&hs, "T002", "agent-a", "T002#3", true, "completed").0,
        0
    );
    assert_eq!(
        hs.dispatch_record(
            "T002",
            "agent-a",
            "1",
            &fps["T002"],
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/f2.txt",
            "",
        )
        .0,
        0
    );
    let t2_c2 = hs.commit_file("src/f2.txt", "a2\n", "T002#4");
    assert_eq!(
        hs.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "T002",
            "--attempt-id",
            "T002#4",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &t2_rcpt,
            "--relevant-paths",
            "src/f2.txt",
        ])
        .0,
        0
    );
    assert_eq!(
        dispatch_exit_attempt(&hs, "T002", "agent-a", "T002#4", true, "completed").0,
        0
    );

    let (pre_t, _) = hdr.split_once("## Tasks").unwrap();
    let ship_with_attempt = |t2_commit: &str, t2_r: &str, att_id: &str| {
        format!(
            "{pre_t}## Tasks\n\
             | id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint | dispatch_attempt_id |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
             | T001 | completed | SHARED_DISJOINT_WRITES | {r} | {base_sha} | src/f1.txt | {c2} | {t1_rcpt} | PASS | integrated | w2 | 1 | {} | T001#2 |\n\
             | T002 | completed | SHARED_DISJOINT_WRITES | {r} | {base_sha} | src/f2.txt | {t2_commit} | {t2_r} | PASS | integrated | agent-a | 1 | {} | {att_id} |\n\
             | T003 | completed | SHARED_DISJOINT_WRITES | {r} | {base_sha} | src/f3.txt | {c3} | {t3_rcpt} | PASS | integrated | inline | 1 | {} | |\n",
            fps["T001"], fps["T002"], fps["T003"]
        )
    };
    hs.write_progress(&ship_with_attempt(
        &t2_c2,
        t2_a3_rcpt.to_str().unwrap(),
        "T002#3",
    ));
    let (s2, j2, raw2) = hs.run_check_json(&[]);
    assert_eq!(s2, 2, "historical explicit T002#3 must fail closed: {raw2}");
    assert!(
        json_str_array(&j2, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T002:UNPROVEN_SHIP_DISPATCH")),
        "expected T002:UNPROVEN_SHIP_DISPATCH for superseded T002#3: {raw2}"
    );
    hs.write_progress(&ship_with_attempt(&t2_c2, &t2_rcpt, "T002#4"));
    let (p2, _, praw2) = hs.run_check_json(&[]);
    assert_eq!(p2, 0, "authoritative T002#4 must PASS: {praw2}");

    // Case 3: Older completed proof while newer retry (w3 = T001#5) is ACTIVE.
    assert_eq!(
        hs.dispatch_record(
            "T001",
            "w3",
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
    hs.write_progress(&ship_with_attempt(&t2_c2, &t2_rcpt, "T002#4"));
    let (s3, j3, raw3) = hs.run_check_json(&[]);
    assert_eq!(
        s3, 2,
        "completed T001#2 while w3 T001#5 is active must fail closed: {raw3}"
    );
    assert!(
        json_str_array(&j3, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T001:UNPROVEN_SHIP_DISPATCH")),
        "expected T001:UNPROVEN_SHIP_DISPATCH while newer retry active: {raw3}"
    );
    assert!(
        json_str_array(&j3, "valid_completed_work").contains(&"T003".to_string()),
        "independent T003 must remain valid: {raw3}"
    );

    // Research-ship equivalent within the same stage (U001 stage D).
    let hrs = RunHarness::new("v293-prb-r2-f02-rs", "research-ship");
    hrs.commit_file("sources/s1.md", "v1\n", "seed source");
    hrs.commit_file("sources/s2.md", "v1\n", "seed source 2");
    let rb = hrs.head_sha();
    let rr = hrs.repo_str();
    hrs.write_plan(
        "# Research Plan: f02\n- plan_id: test-plan\n- version: 1\n## Units\n\
         ### U001\n- question: Q1?\n- depends_on: []\n- required_sources: S001\n- owned_files: docs/u1.md\n\
         - acceptance_criteria: AC1: q1\n- verification: echo ok\n- implication: internal-only\n\
         ### U002\n- question: Q2?\n- depends_on: []\n- required_sources: S002\n- owned_files: docs/u2.md\n\
         - acceptance_criteria: AC1: q2\n- verification: echo ok\n- implication: internal-only\n",
    );
    hrs.write_manifest("s1", "sources/s1.md");
    hrs.write_manifest("s2", "sources/s2.md");
    hrs.write_evidence_index(&evidence_index(&[
        ("S001", "sources/s1.md", "evidence/s1.manifest"),
        ("S002", "sources/s2.md", "evidence/s2.manifest"),
    ]));
    let ev = hrs.run_dir.join("evidence-index.md");
    let rfp1 = hrs.plan_fp_for(&hrs.plan_path(), Some(&ev), "U001");
    let rfp2 = hrs.plan_fp_for(&hrs.plan_path(), Some(&ev), "U002");

    assert_eq!(
        hrs.dispatch_with_stage("U001", "rw1", "1", &rfp1, "D", "docs/u1.md")
            .0,
        0
    );
    assert_eq!(
        dispatch_exit_attempt(&hrs, "U001", "rw1", "U001#1", true, "completed").0,
        0
    );
    assert_eq!(
        hrs.dispatch_with_stage("U001", "rw2", "1", &rfp1, "D", "docs/u1.md")
            .0,
        0
    );
    assert_eq!(
        dispatch_exit_attempt(&hrs, "U001", "rw2", "U001#2", true, "completed").0,
        0
    );

    let rhdr = hrs.research_progress_header(&rb, "1");
    let (rpre, _) = rhdr.split_once("## Units").unwrap();
    let rpre = rpre.replace("- mode: standard", "- mode: research-only");
    let rs_prog = |agent: &str, att_id: &str| {
        format!(
            "{rpre}## Units\n\
             | id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs | review | impl_agent | dispatch_plan_version | dispatch_fingerprint | dispatch_attempt_id |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
             | U001 | completed | D | SHARED_DISJOINT_WRITES | {rr} | {rb} | docs/u1.md | integrated | ready | {rfp1} | none | evidence/s1.manifest | PASS | {agent} | 1 | {rfp1} | {att_id} |\n\
             | U002 | completed | D | SHARED_DISJOINT_WRITES | {rr} | {rb} | docs/u2.md | integrated | ready | {rfp2} | none | evidence/s2.manifest | PASS | inline | 1 | {rfp2} | |\n"
        )
    };
    hrs.write_progress(&rs_prog("rw1", "U001#1"));
    let (rs1, rj1, rraw1) = hrs.run_check_json(&[]);
    assert_eq!(rs1, 2, "stale rw1 must fail closed: {rraw1}");
    assert!(
        json_str_array(&rj1, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("U001:UNPROVEN_RESEARCH_DISPATCH")),
        "expected U001:UNPROVEN_RESEARCH_DISPATCH for superseded rw1: {rraw1}"
    );
    assert_eq!(
        json_str_array(&rj1, "valid_completed_work"),
        vec!["U002"],
        "independent U002 must stay valid: {rraw1}"
    );
    hrs.write_progress(&rs_prog("rw2", "U001#2"));
    let (rp1, _, rpraw1) = hrs.run_check_json(&[]);
    assert_eq!(rp1, 0, "authoritative rw2 must PASS: {rpraw1}");

    // Active retry rw3 supersedes completed rw2.
    assert_eq!(
        hrs.dispatch_with_stage("U001", "rw3", "1", &rfp1, "D", "docs/u1.md")
            .0,
        0
    );
    let (rs2, rj2, rraw2) = hrs.run_check_json(&[]);
    assert_eq!(
        rs2, 2,
        "completed rw2 while rw3 is active must fail closed: {rraw2}"
    );
    assert!(
        json_str_array(&rj2, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("U001:UNPROVEN_RESEARCH_DISPATCH")),
        "expected U001:UNPROVEN_RESEARCH_DISPATCH while rw3 active: {rraw2}"
    );
    assert!(
        json_str_array(&rj2, "valid_completed_work").contains(&"U002".to_string()),
        "independent U002 must stay valid: {rraw2}"
    );

    // Review finding #3 (Ship): same-agent retry (w2 = T001#6 active) with output_ready omitting
    // dispatch_attempt_id must fail closed.
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w3", "T001#5", true, "cancelled").0,
        0
    );
    assert_eq!(
        hs.dispatch_record(
            "T001",
            "w2",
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
    let ship_same_agent_omitted = format!(
        "{pre_t}## Tasks\n\
         | id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n\
         | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
         | T001 | in_progress | SHARED_DISJOINT_WRITES | {r} | {base_sha} | src/f1.txt | {c2} | {t1_rcpt} | pending | output_ready | w2 | 1 | {} |\n\
         | T002 | completed | SHARED_DISJOINT_WRITES | {r} | {base_sha} | src/f2.txt | {t2_c2} | {t2_rcpt} | PASS | integrated | agent-a | 1 | {} |\n\
         | T003 | completed | SHARED_DISJOINT_WRITES | {r} | {base_sha} | src/f3.txt | {c3} | {t3_rcpt} | PASS | integrated | inline | 1 | {} |\n",
        fps["T001"], fps["T002"], fps["T003"]
    );
    hs.write_progress(&ship_same_agent_omitted);
    let (s4, j4, raw4) = hs.run_check_json(&[]);
    assert_eq!(
        s4, 2,
        "ship active+completed same-agent output_ready omitting dispatch_attempt_id must fail: {raw4}"
    );
    assert!(
        json_str_array(&j4, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T001:UNPROVEN_SHIP_DISPATCH")),
        "expected T001:UNPROVEN_SHIP_DISPATCH for ambiguous same-agent output_ready: {raw4}"
    );

    // Review finding #3 (ResearchShip): stage D same-agent retry (rw2 = U001#4 completed) omitting
    // dispatch_attempt_id must fail closed; explicit U001#4 must pass.
    assert_eq!(
        dispatch_exit_attempt(&hrs, "U001", "rw3", "U001#3", true, "cancelled").0,
        0
    );
    assert_eq!(
        hrs.dispatch_with_stage("U001", "rw2", "1", &rfp1, "D", "docs/u1.md")
            .0,
        0
    );
    assert_eq!(
        dispatch_exit_attempt(&hrs, "U001", "rw2", "U001#4", true, "completed").0,
        0
    );
    hrs.write_progress(&rs_prog("rw2", ""));
    let (rs3, rj3, rraw3) = hrs.run_check_json(&[]);
    assert_eq!(
        rs3, 2,
        "research same-agent retry omitting dispatch_attempt_id must fail: {rraw3}"
    );
    assert!(
        json_str_array(&rj3, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("U001:UNPROVEN_RESEARCH_DISPATCH")),
        "expected U001:UNPROVEN_RESEARCH_DISPATCH for ambiguous same-agent retry: {rraw3}"
    );
    hrs.write_progress(&rs_prog("rw2", "U001#4"));
    let (rp2, _, rpraw2) = hrs.run_check_json(&[]);
    assert_eq!(rp2, 0, "explicit U001#4 must PASS: {rpraw2}");
}

#[test]
fn v293_prb_r2_f03_consistent_attempt_validation_across_consumers() {
    let hs = RunHarness::new("v293-prb-r2-f03", "ship");
    write_lf(&hs.repo.join("src/f1.txt"), "v1\n");
    write_lf(&hs.repo.join("src/f2.txt"), "v1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed f03"]);
    let base_sha = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base_sha);
    let r = hs.repo_str();

    // Commit and verify undispatched inline T002 first so T001's commit is exact HEAD.
    let c2 = hs.commit_file("src/f2.txt", "v2\n", "impl T002 inline");
    assert_eq!(
        hs.verify_task(&hs.repo, "T002", "echo ok", "src/f2.txt").0,
        0
    );
    let t2_rcpt = hs.receipt_path("T002");

    assert_eq!(
        hs.dispatch_record(
            "T001",
            "w1",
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
    // Stage src/f1.txt (uncommitted) to test precommit positive and negative controls cleanly.
    write_lf(&hs.repo.join("src/f1.txt"), "v2\n");
    git_in(&hs.repo, &["add", "src/f1.txt"]);
    let t1_rcpt = hs.receipt_path("T001");
    assert_eq!(
        hs.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "T001",
            "--attempt-id",
            "T001#1",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &t1_rcpt,
            "--relevant-paths",
            "src/f1.txt",
        ])
        .0,
        0
    );
    let staged_valid = fs::read_to_string(&t1_rcpt).unwrap();
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w1", "T001#1", true, "completed").0,
        0
    );
    let (pc_ok, pco_ok, pce_ok) = hs.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &r,
        "--allowed-paths",
        "src/f1.txt",
        "--require-verify-receipt",
        &t1_rcpt,
    ]);
    assert_eq!(
        pc_ok, 0,
        "positive precommit with valid T001 receipt failed: {pco_ok}\n{pce_ok}"
    );
    // R3-1 (precommit): changing ONLY T001 AC before redispatch must fail precommit with VERIFY_CONTRACT_MISMATCH.
    let saved_plan_r31_pre = fs::read_to_string(hs.plan_path()).unwrap();
    hs.write_plan(&saved_plan_r31_pre.replace("AC1: f1", "AC1: f1 r31 contract change"));
    let (pc_c1, pco_c1, pce_c1) = hs.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &r,
        "--allowed-paths",
        "src/f1.txt",
        "--require-verify-receipt",
        &t1_rcpt,
    ]);
    hs.write_plan(&saved_plan_r31_pre);
    assert_ne!(
        pc_c1, 0,
        "R3-1 precommit must reject contract-stale T001 receipt: {pco_c1}\n{pce_c1}"
    );
    assert!(
        format!("{pco_c1}\n{pce_c1}").contains("PRECOMMIT_FAIL")
            && format!("{pco_c1}\n{pce_c1}").contains("VERIFY_CONTRACT_MISMATCH"),
        "R3-1 expected PRECOMMIT_FAIL + VERIFY_CONTRACT_MISMATCH: {pco_c1}\n{pce_c1}"
    );
    let staged_stripped: String = staged_valid
        .lines()
        .filter(|l| !l.starts_with("attempt_seq=") && !l.starts_with("attempt_id="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(&PathBuf::from(&t1_rcpt), &staged_stripped);
    let (pc_a, po_a, pe_a) = hs.b3(&[
        "guard",
        "precommit",
        "--repo-root",
        &r,
        "--allowed-paths",
        "src/f1.txt",
        "--require-verify-receipt",
        &t1_rcpt,
    ]);
    assert_ne!(
        pc_a, 0,
        "F03 precommit must reject missing attempt on dispatched receipt: {po_a}\n{pe_a}"
    );
    assert!(
        format!("{po_a}\n{pe_a}").contains("PRECOMMIT_FAIL")
            && format!("{po_a}\n{pe_a}").contains("VERIFY_ATTEMPT_MISSING"),
        "expected PRECOMMIT_FAIL + VERIFY_ATTEMPT_MISSING: {po_a}\n{pe_a}"
    );

    // Commit staged src/f1.txt (HEAD == c1) and re-verify latest completed T001#1 at HEAD == c1.
    git_in(&hs.repo, &["commit", "-qm", "impl T001"]);
    let c1 = hs.head_sha();
    assert_eq!(
        hs.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "T001",
            "--attempt-id",
            "T001#1",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &t1_rcpt,
            "--relevant-paths",
            "src/f1.txt",
        ])
        .0,
        0
    );
    let valid_raw = fs::read_to_string(&t1_rcpt).unwrap();

    // Create authorized aggregate FULL receipt and unregistered STANDALONE receipt at HEAD == c1.
    let full_rcpt = hs
        .run_dir
        .join("evidence/full.verify")
        .to_string_lossy()
        .replace('\\', "/");
    assert_eq!(
        hs.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "FULL",
            "--scope",
            "full",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &full_rcpt,
        ])
        .0,
        0
    );
    let standalone = hs.run_dir.join("evidence/standalone.verify");
    let standalone_s = standalone.to_string_lossy().replace('\\', "/");
    assert_eq!(
        hs.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "STANDALONE",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &standalone_s,
            "--relevant-paths",
            "src/f1.txt",
        ])
        .0,
        0
    );

    let hdr = hs.progress_header(&base_sha, "1");
    hs.write_progress(&format!(
        "{hdr}{}{}{}",
        done_row(
            "T001",
            &r,
            &base_sha,
            "src/f1.txt",
            &c1,
            &t1_rcpt,
            &fps["T001"],
            "w1",
        ),
        done_row(
            "T002",
            &r,
            &base_sha,
            "src/f2.txt",
            &c2,
            &t2_rcpt,
            &fps["T002"],
            "inline",
        ),
        pending_row("T003", &r, &base_sha, "src/f3.txt", &fps["T003"]),
    ));
    let ledger = hs
        .run_dir
        .join("evidence/review-ledger.md")
        .to_string_lossy()
        .replace('\\', "/");
    let (li, lio, lie) = hs.b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        &r,
        "--action",
        "init",
        "--ledger-path",
        &ledger,
        "--base-sha",
        &base_sha,
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(li, 0, "{lio}\n{lie}");
    let head = hs.head_sha();

    // Positive controls pass across verify-check, run-check, standalone, and aggregate FULL.
    for (label, path, rel) in [
        ("T001 valid", t1_rcpt.as_str(), "src/f1.txt"),
        ("T002 inline", t2_rcpt.as_str(), "src/f2.txt"),
        ("FULL aggregate", full_rcpt.as_str(), "ALL"),
        ("standalone", standalone_s.as_str(), "src/f1.txt"),
    ] {
        let (vc, vo, ve) = hs.b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            &r,
            "--receipt-path",
            path,
            "--relevant-paths",
            rel,
        ]);
        assert_eq!(vc, 0, "positive {label} verify-check: {vo}\n{ve}");
    }
    let (rc_ok, _, raw_ok) = hs.run_check_json(&[]);
    assert_eq!(rc_ok, 0, "positive run-check: {raw_ok}");

    // Explicit --attempt-id enforcement in verify-check (positive control + single-variable negative).
    let (ap_ok, apo_ok, ape_ok) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--attempt-id",
        "T001#1",
    ]);
    assert_eq!(
        ap_ok, 0,
        "verify-check --attempt-id T001#1 must pass: {apo_ok}\n{ape_ok}"
    );
    let (ap_bad, apo_bad, ape_bad) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--attempt-id",
        "T001#2",
    ]);
    assert_ne!(
        ap_bad, 0,
        "verify-check --attempt-id T001#2 must fail: {apo_bad}\n{ape_bad}"
    );
    assert!(
        format!("{apo_bad}\n{ape_bad}")
            .contains("VERIFY_ATTEMPT_MISMATCH: expected=T001#2 got=T001#1"),
        "expected VERIFY_ATTEMPT_MISMATCH: expected=T001#2 got=T001#1: {apo_bad}\n{ape_bad}"
    );

    // R3-1: Live contract validation consistency across ordinary receipt consumers before redispatch.
    let saved_plan_r31 = fs::read_to_string(hs.plan_path()).unwrap();
    // 1. Unrelated-task replan (T003 AC) preserves T001, inline T002, FULL aggregate, and standalone.
    hs.write_plan(&saved_plan_r31.replace("AC1: f3", "AC1: f3 unrelated r31 edit"));
    for (label, path, rel) in [
        ("T001 valid", t1_rcpt.as_str(), "src/f1.txt"),
        ("T002 inline", t2_rcpt.as_str(), "src/f2.txt"),
        ("FULL aggregate", full_rcpt.as_str(), "ALL"),
        ("standalone", standalone_s.as_str(), "src/f1.txt"),
    ] {
        let (vc, vo, ve) = hs.b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            &r,
            "--receipt-path",
            path,
            "--relevant-paths",
            rel,
        ]);
        assert_eq!(
            vc, 0,
            "R3-1 unrelated T003 replan must preserve {label}: {vo}\n{ve}"
        );
    }
    // 2. Dispatched task T001 AC edit (before redispatch): verify-check, review-ledger,
    //    merge-policy-check, and run-check must ALL fail closed; T002, FULL, standalone stay PASS.
    hs.write_plan(&saved_plan_r31.replace("AC1: f1", "AC1: f1 changed contract r31"));
    let (r31_vc, r31_vo, r31_ve) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_ne!(
        r31_vc, 0,
        "R3-1 verify-check must reject contract-stale T001 receipt: {r31_vo}\n{r31_ve}"
    );
    assert!(
        format!("{r31_vo}\n{r31_ve}").contains("VERIFY_CONTRACT_MISMATCH"),
        "R3-1 expected VERIFY_CONTRACT_MISMATCH in verify-check: {r31_vo}\n{r31_ve}"
    );
    let r31_ledger = hs
        .run_dir
        .join("evidence/r31-review-ledger.md")
        .to_string_lossy()
        .replace('\\', "/");
    assert_eq!(
        hs.b3(&[
            "guard",
            "review-ledger",
            "--repo-root",
            &r,
            "--action",
            "init",
            "--ledger-path",
            &r31_ledger,
            "--base-sha",
            &base_sha,
            "--review-independence",
            "INDEPENDENT",
        ])
        .0,
        0
    );
    let (r31_lu, r31_luo, r31_lue) = hs.b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        &r,
        "--action",
        "update",
        "--ledger-path",
        &r31_ledger,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--findings",
        "none",
        "--receipt-path",
        &t1_rcpt,
    ]);
    let (r31_lc, r31_lco, r31_lce) = hs.b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        &r,
        "--action",
        "check",
        "--ledger-path",
        &r31_ledger,
    ]);
    assert!(
        r31_lu != 0 || r31_lc != 0,
        "R3-1 review-ledger must reject contract-stale T001 receipt: update=({r31_lu}:{r31_luo} {r31_lue}) check=({r31_lc}:{r31_lco} {r31_lce})"
    );
    assert!(
        format!("{r31_luo}\n{r31_lue}\n{r31_lco}\n{r31_lce}").contains("VERIFY_CONTRACT_MISMATCH"),
        "R3-1 expected VERIFY_CONTRACT_MISMATCH in review-ledger: {r31_luo}\n{r31_lue}\n{r31_lco}\n{r31_lce}"
    );
    let (r31_mp, r31_mpo, r31_mpe) = hs.b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        &r,
        "--local-only",
        "--base-sha",
        &base_sha,
        "--head-sha",
        &head,
        "--pr-state",
        "OPEN",
        "--review-status",
        "PASS",
        "--ci-status",
        "PASS",
        "--receipt-path",
        &t1_rcpt,
    ]);
    assert_ne!(
        r31_mp, 0,
        "R3-1 merge-policy-check must reject contract-stale T001 receipt: {r31_mpo}\n{r31_mpe}"
    );
    assert!(
        format!("{r31_mpo}\n{r31_mpe}").contains("VERIFY_CONTRACT_MISMATCH"),
        "R3-1 expected VERIFY_CONTRACT_MISMATCH in merge-policy-check: {r31_mpo}\n{r31_mpe}"
    );
    let (r31_rc, _, r31_raw) = hs.run_check_json(&[]);
    assert_eq!(
        r31_rc, 2,
        "R3-1 run-check must reject contract-stale T001: {r31_raw}"
    );
    for (label, path, rel) in [
        ("T002 inline", t2_rcpt.as_str(), "src/f2.txt"),
        ("FULL aggregate", full_rcpt.as_str(), "ALL"),
        ("standalone", standalone_s.as_str(), "src/f1.txt"),
    ] {
        let (vc, vo, ve) = hs.b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            &r,
            "--receipt-path",
            path,
            "--relevant-paths",
            rel,
        ]);
        assert_eq!(
            vc, 0,
            "R3-1 T001 contract change must preserve {label}: {vo}\n{ve}"
        );
    }
    // 3. Inline task T002 AC edit: T002.verify must fail VERIFY_CONTRACT_MISMATCH; T001.verify stays PASS.
    hs.write_plan(&saved_plan_r31.replace("AC1: f2", "AC1: f2 changed contract r31"));
    let (r31_i2, r31_i2o, r31_i2e) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &t2_rcpt,
        "--relevant-paths",
        "src/f2.txt",
    ]);
    assert_ne!(
        r31_i2, 0,
        "R3-1 verify-check must reject contract-stale inline T002 receipt: {r31_i2o}\n{r31_i2e}"
    );
    assert!(
        format!("{r31_i2o}\n{r31_i2e}").contains("VERIFY_CONTRACT_MISMATCH"),
        "R3-1 expected VERIFY_CONTRACT_MISMATCH for inline T002: {r31_i2o}\n{r31_i2e}"
    );
    let (r31_t1ok, r31_t1oko, r31_t1oke) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    hs.write_plan(&saved_plan_r31);
    assert_eq!(
        r31_t1ok, 0,
        "R3-1 inline T002 contract change must preserve T001: {r31_t1oko}\n{r31_t1oke}"
    );

    // Malformed receipt A: attempt_seq + attempt_id stripped on dispatched AttemptAwareV2 task T001.
    // Every remaining consumer MUST fail closed WITHOUT passing --attempt-id.
    let stripped: String = valid_raw
        .lines()
        .filter(|l| !l.starts_with("attempt_seq=") && !l.starts_with("attempt_id="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(&PathBuf::from(&t1_rcpt), &stripped);

    let (vc_a, vo_a, ve_a) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_ne!(
        vc_a, 0,
        "F03 verify-check must reject missing attempt on dispatched receipt: {vo_a}\n{ve_a}"
    );
    assert!(
        format!("{vo_a}\n{ve_a}").contains("VERIFY_ATTEMPT_MISSING"),
        "expected VERIFY_ATTEMPT_MISSING in verify-check: {vo_a}\n{ve_a}"
    );

    let (rc_a, rj_a, rraw_a) = hs.run_check_json(&[]);
    assert_eq!(rc_a, 2, "F03 run-check must reject: {rraw_a}");
    assert!(
        json_str_array(&rj_a, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T001:") && s.contains("VERIFY_ATTEMPT_MISSING")),
        "expected T001 VERIFY_ATTEMPT_MISSING in run-check: {rraw_a}"
    );

    let (lu_a, luo_a, lue_a) = hs.b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        &r,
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
        "--receipt-path",
        &t1_rcpt,
    ]);
    let (lc_a, lco_a, lce_a) = hs.b3(&[
        "guard",
        "review-ledger",
        "--repo-root",
        &r,
        "--action",
        "check",
        "--ledger-path",
        &ledger,
    ]);
    assert!(
        lu_a != 0 || lc_a != 0,
        "F03 review-ledger must reject missing attempt: update=({lu_a}:{luo_a} {lue_a}) check=({lc_a}:{lco_a} {lce_a})"
    );
    assert!(
        format!("{luo_a}\n{lue_a}\n{lco_a}\n{lce_a}").contains("VERIFY_ATTEMPT_MISSING"),
        "expected VERIFY_ATTEMPT_MISSING in review-ledger: {luo_a}\n{lue_a}\n{lco_a}\n{lce_a}"
    );

    let (mp_a, mpo_a, mpe_a) = hs.b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        &r,
        "--local-only",
        "--base-sha",
        &base_sha,
        "--head-sha",
        &head,
        "--pr-state",
        "OPEN",
        "--review-status",
        "PASS",
        "--ci-status",
        "PASS",
        "--receipt-path",
        &t1_rcpt,
    ]);
    assert_ne!(
        mp_a, 0,
        "F03 merge-policy-check must reject missing attempt: {mpo_a}\n{mpe_a}"
    );
    assert!(
        format!("{mpo_a}\n{mpe_a}").contains("VERIFY_ATTEMPT_MISSING"),
        "expected VERIFY_ATTEMPT_MISSING in merge-policy-check: {mpo_a}\n{mpe_a}"
    );

    let (_r2_id, r2_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "f03-reuse");
    let r2_rcpt = r2_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let (rr_a, rro_a, rre_a) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r2_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        &t1_rcpt,
    ]);
    assert_eq!(rr_a, 0, "{rro_a}\n{rre_a}");
    assert!(
        rro_a.contains("VERIFY_PASS") && !rro_a.contains("VERIFY_REUSED"),
        "F03 --reuse-from must reject missing attempt on dispatched receipt: {rro_a}\n{rre_a}"
    );

    // Malformed receipt B: stripped contract_fingerprint fails verify-check directly.
    let no_cfp: String = valid_raw
        .lines()
        .filter(|l| !l.starts_with("contract_fingerprint="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(&PathBuf::from(&t1_rcpt), &no_cfp);
    let (vc_b, vo_b, ve_b) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &t1_rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_ne!(
        vc_b, 0,
        "F03 verify-check must reject missing contract_fingerprint: {vo_b}\n{ve_b}"
    );
    assert!(
        format!("{vo_b}\n{ve_b}").contains("VERIFY_CONTRACT_MISMATCH"),
        "expected VERIFY_CONTRACT_MISMATCH: {vo_b}\n{ve_b}"
    );

    // Review finding #5: case-variant task_id=t001 and spoofed task_id=OTHER in T001.verify
    // must fail closed with VERIFY_TASK_MISMATCH.
    for (bad_tid, bad_aid) in [("t001", "t001#1"), ("OTHER", "OTHER#1")] {
        let spoofed = valid_raw
            .replacen("task_id=T001\n", &format!("task_id={bad_tid}\n"), 1)
            .replacen("attempt_id=T001#1\n", &format!("attempt_id={bad_aid}\n"), 1);
        write_lf(&PathBuf::from(&t1_rcpt), &spoofed);
        let (vc_s, vo_s, ve_s) = hs.b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            &r,
            "--receipt-path",
            &t1_rcpt,
            "--relevant-paths",
            "src/f1.txt",
        ]);
        assert_ne!(
            vc_s, 0,
            "F03 verify-check must reject task_id={bad_tid}: {vo_s}\n{ve_s}"
        );
        let combined = format!("{vo_s}\n{ve_s}");
        assert!(
            combined.contains(&format!("VERIFY_TASK_MISMATCH(got={bad_tid})")),
            "expected VERIFY_TASK_MISMATCH(got={bad_tid}): {combined}"
        );
    }

    // Genuine v2.9.2 LegacyV1 positive control (no .run-schema, no attempt fields).
    let (leg_id, leg_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "f03-legacy");
    fs::remove_file(leg_dir.join(".run-schema")).unwrap();
    let leg_rcpt = leg_dir.join("evidence/T001.verify");
    let leg_rcpt_s = leg_rcpt.to_string_lossy().replace('\\', "/");
    let leg_log = leg_dir.join("logs/T001.log");
    fs::create_dir_all(leg_log.parent().unwrap()).unwrap();
    let leg_log_s = leg_log.to_string_lossy().replace('\\', "/");
    let leg_log_body = "ok\n";
    fs::write(&leg_log, leg_log_body).unwrap();
    let leg_raw: String = valid_raw
        .lines()
        .filter(|l| {
            !l.starts_with("run_id=")
                && !l.starts_with("attempt_seq=")
                && !l.starts_with("attempt_id=")
                && !l.starts_with("fp_version=")
                && !l.starts_with("plan_fingerprint=")
                && !l.starts_with("contract_fingerprint=")
                && !l.starts_with("verifier_kind=")
                && !l.starts_with("log_path=")
                && !l.starts_with("log_sha256=")
        })
        .collect::<Vec<_>>()
        .join("\n")
        + &format!("\nlog_path={leg_log_s}\n");
    write_lf(&leg_rcpt, &leg_raw);
    let (lv_rc, lv_o, lv_e) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &leg_rcpt_s,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(
        lv_rc, 0,
        "genuine LegacyV1 receipt must pass verify-check: {lv_o}\n{lv_e}"
    );
    write_lf(
        &leg_dir.join("master-plan.md"),
        &fs::read_to_string(hs.plan_path()).unwrap(),
    );
    let leg_hdr = hs.progress_header(&base_sha, "1").replace(
        &format!("- run_id: {}", hs.run_id),
        &format!("- run_id: {leg_id}"),
    );
    write_lf(
        &leg_dir.join("progress.md"),
        &format!(
            "{leg_hdr}{}{}{}",
            done_row(
                "T001",
                &r,
                &base_sha,
                "src/f1.txt",
                &c1,
                &leg_rcpt_s,
                &fps["T001"],
                "inline",
            ),
            pending_row("T002", &r, &base_sha, "src/f2.txt", &fps["T002"]),
            pending_row("T003", &r, &base_sha, "src/f3.txt", &fps["T003"]),
        ),
    );
    let (lr_rc, _, lr_raw) =
        hs.run_check_extra(&hs.repo, &["--run-id", &leg_id, "--format", "json"]);
    assert_eq!(
        lr_rc, 0,
        "genuine LegacyV1 run must pass run-check: {lr_raw}"
    );
}

#[test]
fn v293_prb_r2_f04_attempt_identity_propagation_packets_resume_and_workflows() {
    let hs = RunHarness::new("v293-prb-r2-f04", "ship");
    write_lf(&hs.repo.join("src/f1.txt"), "v1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed f04"]);
    let base_sha = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base_sha);
    let r = hs.repo_str();

    // Cancel attempt #1, start retry #2.
    assert_eq!(
        hs.dispatch_record(
            "T001",
            "w1",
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
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w1", "T001#1", true, "cancelled").0,
        0
    );
    let (d2c, d2o, d2e) = hs.dispatch_record(
        "T001",
        "w2",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(d2c, 0, "{d2o}\n{d2e}");
    assert!(
        d2o.contains(&format!("run_id={}", hs.run_id))
            && d2o.contains("attempt_seq=2")
            && d2o.contains("attempt_id=T001#2"),
        "run-dispatch record stdout must expose run_id, attempt_seq, and attempt_id: {d2o}"
    );

    let hdr = hs.progress_header(&base_sha, "1");
    hs.write_progress(&format!(
        "{hdr}{}{}{}",
        active_row("T001", &r, &base_sha, "src/f1.txt", &fps["T001"], "w2"),
        pending_row("T002", &r, &base_sha, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &r, &base_sha, "src/f3.txt", &fps["T003"]),
    ));

    // Compact reservation output exposes attempt_seq and attempt_id.
    let (_cc, co, ce) = hs.run_check_extra(&hs.repo, &["--host-workers", "w2=running"]);
    assert!(
        co.contains("reservation|T001|") && co.contains("|attempt_seq=2|attempt_id=T001#2"),
        "compact reservation missing attempt identity: {co}\n{ce}"
    );

    // Task packet JSON + compact expose attempt_seq and attempt_id.
    let (pj_c, pj_o, pj_e) = hs.run_check_extra(
        &hs.repo,
        &[
            "--packet",
            "T001",
            "--host-workers",
            "w2=running",
            "--format",
            "json",
        ],
    );
    assert_eq!(pj_c, 0, "{pj_o}\n{pj_e}");
    let pj = parse_json(&pj_o).unwrap();
    assert_eq!(
        pj.get("attempt_seq").and_then(|v| v.as_i64()),
        Some(2),
        "task packet JSON missing attempt_seq=2: {pj_o}"
    );
    assert_eq!(
        pj.get("attempt_id").and_then(|v| v.as_str()),
        Some("T001#2"),
        "task packet JSON missing attempt_id=T001#2: {pj_o}"
    );
    assert!(
        pj.get("dispatch")
            .and_then(|v| v.as_str())
            .is_some_and(|d| d.contains("attempt_seq=2|attempt_id=T001#2")),
        "task packet JSON dispatch missing attempt identity: {pj_o}"
    );

    let (pc_c, pc_o, pc_e) = hs.run_check_extra(
        &hs.repo,
        &["--packet", "T001", "--host-workers", "w2=running"],
    );
    assert_eq!(pc_c, 0, "{pc_o}\n{pc_e}");
    assert!(
        pc_o.contains("attempt_seq=2") && pc_o.contains("attempt_id=T001#2"),
        "compact task packet missing attempt identity: {pc_o}"
    );

    // Resume packet JSON + compact expose attempt_seq and attempt_id.
    let (_rj_c, rj_o, rj_e) = hs.run_check_extra(
        &hs.repo,
        &[
            "--resume-packet",
            "--host-workers",
            "w2=running",
            "--format",
            "json",
        ],
    );
    assert!(
        rj_o.contains("\"attempt_seq\":2") && rj_o.contains("\"attempt_id\":\"T001#2\""),
        "resume packet JSON missing attempt identity: {rj_o}\n{rj_e}"
    );
    let (_rc_c, rc_o, rc_e) = hs.run_check_extra(
        &hs.repo,
        &["--resume-packet", "--host-workers", "w2=running"],
    );
    assert!(
        rc_o.contains("active_worker|T001|") && rc_o.contains("|attempt_seq=2|attempt_id=T001#2"),
        "compact resume packet missing attempt identity: {rc_o}\n{rc_e}"
    );

    // Workflow contracts propagate run_id and attempt_id.
    for rel in [
        "workflows/ship.md",
        "workflows/research-ship.md",
        "workflows/references/ship-resume.md",
        "workflows/references/research-ship-resume.md",
    ] {
        let body = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).unwrap();
        assert!(
            body.contains("run_id") && body.contains("attempt_id"),
            "{rel} must document capturing and forwarding run_id and attempt_id"
        );
    }

    // Research-ship parity: --packet U001 (JSON + compact) and --resume-packet compact expose attempt identity.
    let hrs = RunHarness::new("v293-prb-r2-f04-rs", "research-ship");
    hrs.commit_file("sources/s1.md", "v1\n", "seed rs f04");
    let rb = hrs.head_sha();
    let rr = hrs.repo_str();
    hrs.write_plan(
        "# Research Plan: f04\n- plan_id: test-plan\n- version: 1\n## Units\n\
         ### U001\n- question: Q1?\n- depends_on: []\n- required_sources: S001\n- owned_files: docs/u1.md\n\
         - acceptance_criteria: AC1: q1\n- verification: echo ok\n- implication: internal-only\n",
    );
    hrs.write_manifest("s1", "sources/s1.md");
    hrs.write_evidence_index(&evidence_index(&[(
        "S001",
        "sources/s1.md",
        "evidence/s1.manifest",
    )]));
    let ev = hrs.run_dir.join("evidence-index.md");
    let rfp = hrs.plan_fp_for(&hrs.plan_path(), Some(&ev), "U001");
    let (rd_c, rd_o, rd_e) = hrs.dispatch_with_stage("U001", "rw1", "1", &rfp, "D", "docs/u1.md");
    assert_eq!(rd_c, 0, "{rd_o}\n{rd_e}");
    assert!(
        rd_o.contains(&format!("run_id={}", hrs.run_id)) && rd_o.contains("attempt_id=U001#1"),
        "{rd_o}"
    );
    let rhdr = hrs.research_progress_header(&rb, "1");
    let (rpre, _) = rhdr.split_once("## Units").unwrap();
    hrs.write_progress(&format!(
        "{rpre}## Units\n\
         | id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs | review | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n\
         | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
         | U001 | in_progress | D | SHARED_DISJOINT_WRITES | {rr} | {rb} | docs/u1.md | pending | ready | {rfp} | none | evidence/s1.manifest | pending | rw1 | 1 | {rfp} |\n"
    ));
    let (rpj_c, rpj_o, rpj_e) = hrs.run_check_extra(
        &hrs.repo,
        &[
            "--packet",
            "U001",
            "--host-workers",
            "rw1=running",
            "--format",
            "json",
        ],
    );
    assert_eq!(rpj_c, 0, "{rpj_o}\n{rpj_e}");
    assert!(
        rpj_o.contains("\"attempt_seq\":1") && rpj_o.contains("\"attempt_id\":\"U001#1\""),
        "{rpj_o}"
    );
    let (rpc_c, rpc_o, rpc_e) = hrs.run_check_extra(
        &hrs.repo,
        &["--packet", "U001", "--host-workers", "rw1=running"],
    );
    assert_eq!(rpc_c, 0, "{rpc_o}\n{rpc_e}");
    assert!(
        rpc_o.contains("attempt_seq=1") && rpc_o.contains("attempt_id=U001#1"),
        "{rpc_o}"
    );
    let (_rrc_c, rrc_o, rrc_e) = hrs.run_check_extra(
        &hrs.repo,
        &["--resume-packet", "--host-workers", "rw1=running"],
    );
    assert!(
        rrc_o.contains("active_worker|U001|") && rrc_o.contains("|attempt_seq=1|attempt_id=U001#1"),
        "{rrc_o}\n{rrc_e}"
    );
}

#[test]
fn v293_prb_r2_f05_cross_run_attempt_collision_blocked() {
    let hs1 = RunHarness::new("v293-prb-r2-f05-r1", "ship");
    write_lf(&hs1.repo.join("src/f1.txt"), "v1\n");
    git_in(&hs1.repo, &["add", "."]);
    git_in(&hs1.repo, &["commit", "-qm", "seed f05"]);
    let base_sha = hs1.head_sha();
    let fps1 = write_three_task_plan(&hs1, &base_sha);
    let r = hs1.repo_str();
    let r1_id = hs1.run_id.clone();

    // Old run R1 dispatches (T001, agent-1) -> T001#1 and exits completed.
    assert_eq!(
        hs1.dispatch_record(
            "T001",
            "agent-1",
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
    let c1 = hs1.commit_file("src/f1.txt", "r1 output\n", "R1 T001");
    assert_eq!(
        hs1.b3(&[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "T001",
            "--attempt-id",
            "T001#1",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &hs1.receipt_path("T001"),
            "--relevant-paths",
            "src/f1.txt",
        ])
        .0,
        0
    );
    assert_eq!(
        dispatch_exit_attempt(&hs1, "T001", "agent-1", "T001#1", true, "completed").0,
        0
    );
    let hdr1 = hs1
        .progress_header(&base_sha, "1")
        .replace("- run_status: running", "- run_status: PASS");
    hs1.write_progress(&format!(
        "{hdr1}{}",
        done_row(
            "T001",
            &r,
            &base_sha,
            "src/f1.txt",
            &c1,
            &hs1.receipt_path("T001"),
            &fps1["T001"],
            "agent-1",
        )
    ));

    // New run R2 (current) dispatches identical (T001, agent-1) -> T001#1 (active!).
    let (r2_id, r2_dir) = RunHarness::create_run(&hs1.repo, &hs1.state_dir, "ship", "f05-r2");
    assert_eq!(
        hs1.b3(&[
            "guard",
            "resolve-run",
            "--repo-root",
            &r,
            "--namespace",
            "ship",
            "--run-id",
            &r2_id,
            "--set-current",
        ])
        .0,
        0
    );
    write_lf(
        &r2_dir.join("master-plan.md"),
        &fs::read_to_string(hs1.plan_path()).unwrap(),
    );
    let (d2c, d2o, d2e) = hs1.b3(&[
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
        "T001",
        "--agent-id",
        "agent-1",
        "--plan-version",
        "1",
        "--fingerprint",
        &fps1["T001"],
        "--mode",
        "SHARED_DISJOINT_WRITES",
        "--worker-root",
        &r,
        "--write-paths",
        "src/f1.txt",
    ]);
    assert_eq!(d2c, 0, "{d2o}\n{d2e}");
    assert!(d2o.contains("attempt_id=T001#1"), "{d2o}");
    let r2_rcpt = r2_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let r2_hdr = hs1
        .progress_header(&base_sha, "1")
        .replace(&format!("- run_id: {r1_id}"), &format!("- run_id: {r2_id}"));
    write_lf(
        &r2_dir.join("progress.md"),
        &format!(
            "{r2_hdr}{}{}{}",
            active_row(
                "T001",
                &r,
                &base_sha,
                "src/f1.txt",
                &fps1["T001"],
                "agent-1"
            ),
            pending_row("T002", &r, &base_sha, "src/f2.txt", &fps1["T002"]),
            pending_row("T003", &r, &base_sha, "src/f3.txt", &fps1["T003"]),
        ),
    );

    let assert_r2_still_active = |label: &str| {
        let (_, j, raw) = hs1.run_check_extra(&hs1.repo, &["--run-id", &r2_id, "--format", "json"]);
        let _ = j;
        let parsed = parse_json(&j).unwrap();
        assert_eq!(
            actual_active_reservations_with_attempts(&parsed).get("T001"),
            Some(&("agent-1".to_string(), "T001#1".to_string())),
            "{label}: R2 T001#1 must remain active: {j}\n{raw}"
        );
    };

    // 1. Exit with --attempt-id T001#1 and NO --run-id -> MUST fail closed.
    let (e1, e1o, e1e) = hs1.b3(&[
        "guard",
        "run-dispatch",
        "--repo-root",
        &r,
        "--namespace",
        "ship",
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
        "cancelled",
    ]);
    assert_ne!(
        e1, 0,
        "exit --attempt-id without --run-id must fail: {e1o}\n{e1e}"
    );
    assert_r2_still_active("exit no run-id with attempt-id");

    // 2. Exit without --run-id AND without --attempt-id -> MUST fail AMBIGUOUS_RUN_IDENTITY.
    let (e2, e2o, e2e) = hs1.b3(&[
        "guard",
        "run-dispatch",
        "--repo-root",
        &r,
        "--namespace",
        "ship",
        "--action",
        "exit",
        "--task-id",
        "T001",
        "--agent-id",
        "agent-1",
        "--host-confirmed",
        "--outcome",
        "cancelled",
    ]);
    assert_ne!(e2, 0, "ambiguous cross-run exit must fail: {e2o}\n{e2e}");
    assert!(
        format!("{e2o}\n{e2e}").contains("AMBIGUOUS_RUN_IDENTITY"),
        "expected AMBIGUOUS_RUN_IDENTITY: {e2o}\n{e2e}"
    );
    assert_r2_still_active("exit no run-id no attempt-id");

    // 3. Delayed exit pinned to old R1 -> DISPATCH_ALREADY_EXITED, R2 untouched.
    let (e3, e3o, e3e) = hs1.b3(&[
        "guard",
        "run-dispatch",
        "--repo-root",
        &r,
        "--namespace",
        "ship",
        "--run-id",
        &r1_id,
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
        "cancelled",
    ]);
    assert_ne!(e3, 0, "{e3o}\n{e3e}");
    let e3_all = format!("{e3o}\n{e3e}");
    assert!(
        e3_all.contains("DISPATCH_ALREADY_EXITED") || e3_all.contains("STATE_OWNERSHIP"),
        "expected DISPATCH_ALREADY_EXITED or STATE_OWNERSHIP: {e3_all}"
    );
    assert_r2_still_active("exit pinned to R1");

    // 4. Delayed accept-result with run_id=R1 against current R2 -> RUN_ID_MISMATCH.
    let acc_r1 = format!(
        "run_id={r1_id},task=T001,agent=agent-1,attempt_id=T001#1,version=1,fp={},mode=SHARED_DISJOINT_WRITES,worker_root={r}",
        fps1["T001"]
    );
    let (_, a4_o, a4_e) = hs1.run_check_extra(
        &hs1.repo,
        &[
            "--accept-result",
            &acc_r1,
            "--host-workers",
            "agent-1=running",
            "--format",
            "json",
        ],
    );
    assert!(
        a4_o.contains("RESULT_REJECT:RUN_ID_MISMATCH"),
        "expected RUN_ID_MISMATCH: {a4_o}\n{a4_e}"
    );
    assert_r2_still_active("accept-result run_id=R1");

    // 5. Accept-result with attempt_id but omitting both --run-id and run_id= -> RUN_ID_REQUIRED.
    let acc_no_run = format!(
        "task=T001,agent=agent-1,attempt_id=T001#1,version=1,fp={},mode=SHARED_DISJOINT_WRITES,worker_root={r}",
        fps1["T001"]
    );
    let (_, a5_o, a5_e) = hs1.run_check_extra(
        &hs1.repo,
        &[
            "--accept-result",
            &acc_no_run,
            "--host-workers",
            "agent-1=running",
            "--format",
            "json",
        ],
    );
    assert!(
        a5_o.contains("RESULT_REJECT:RUN_ID_REQUIRED"),
        "expected RUN_ID_REQUIRED: {a5_o}\n{a5_e}"
    );
    assert_r2_still_active("accept-result no run_id with attempt_id");

    // 6. Accept-result omitting both run_id and attempt_id across colliding runs -> AMBIGUOUS_RUN_IDENTITY.
    let acc_amb = format!(
        "task=T001,agent=agent-1,version=1,fp={},mode=SHARED_DISJOINT_WRITES,worker_root={r}",
        fps1["T001"]
    );
    let (_, a6_o, a6_e) = hs1.run_check_extra(
        &hs1.repo,
        &[
            "--accept-result",
            &acc_amb,
            "--host-workers",
            "agent-1=running",
            "--format",
            "json",
        ],
    );
    assert!(
        a6_o.contains("RESULT_REJECT:AMBIGUOUS_RUN_IDENTITY"),
        "expected AMBIGUOUS_RUN_IDENTITY: {a6_o}\n{a6_e}"
    );
    assert_r2_still_active("accept-result no run_id no attempt_id");

    // 7. verify-run with B3_RUN_ID=R1 targeting R2's receipt -> STATE_OWNERSHIP.
    let (v7, v7o, v7e) = hs1.b3_with_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "T001",
            "--attempt-id",
            "T001#1",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            &r2_rcpt,
            "--relevant-paths",
            "src/f1.txt",
        ],
        &[("B3_RUN_ID", r1_id.as_str())],
        &[],
    );
    assert_ne!(
        v7, 0,
        "verify-run with mismatched B3_RUN_ID must fail: {v7o}\n{v7e}"
    );
    assert!(
        format!("{v7o}\n{v7e}").contains("STATE_OWNERSHIP"),
        "expected STATE_OWNERSHIP: {v7o}\n{v7e}"
    );
    assert!(
        !Path::new(&r2_rcpt).exists(),
        "R2 receipt must not be created"
    );

    // Positive controls: run_id=R2 accepts and exits cleanly.
    let acc_r2 = format!(
        "run_id={r2_id},task=T001,agent=agent-1,attempt_id=T001#1,version=1,fp={},mode=SHARED_DISJOINT_WRITES,worker_root={r}",
        fps1["T001"]
    );
    let (_, ap_o, ap_e) = hs1.run_check_extra(
        &hs1.repo,
        &[
            "--run-id",
            &r2_id,
            "--accept-result",
            &acc_r2,
            "--host-workers",
            "agent-1=running",
            "--format",
            "json",
        ],
    );
    assert!(
        ap_o.contains("RESULT_ACCEPT"),
        "positive run_id=R2 accept-result failed: {ap_o}\n{ap_e}"
    );
    let (ep, epo, epe) = hs1.b3(&[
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
        "T001",
        "--agent-id",
        "agent-1",
        "--attempt-id",
        "T001#1",
        "--host-confirmed",
        "--outcome",
        "completed",
    ]);
    assert_eq!(ep, 0, "{epo}\n{epe}");
    assert!(
        epo.contains(&format!("run_id={r2_id}")),
        "DISPATCH_EXITED must include run_id: {epo}"
    );
}

struct DiffBaseFixture {
    hs: RunHarness,
    b0: String,
    b1: String,
    c_sha: String,
    fps: BTreeMap<String, String>,
    a1_copy: PathBuf,
    rcpt: String,
}

fn setup_diff_base_reuse(label: &str, a2_reads: &str, record_a2: bool) -> DiffBaseFixture {
    let hs = RunHarness::new(label, "ship");
    for (rel, body) in [
        ("src/f1.txt", "v1\n"),
        ("src/f2.txt", "v1\n"),
        ("src/dep.txt", "dep v1\n"),
        ("src/unrelated.txt", "u1\n"),
    ] {
        write_lf(&hs.repo.join(rel), body);
    }
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed diff-base B0"]);
    let b0 = hs.head_sha();
    let fps = write_three_task_plan(&hs, &b0);
    let r = hs.repo_str();

    let wt = hs.tmp.path.join("wt-a1");
    git_in(
        &hs.repo,
        &[
            "worktree",
            "add",
            "-b",
            "feat/a1",
            wt.to_str().unwrap(),
            &b0,
        ],
    );
    assert_eq!(
        hs.dispatch_record(
            "T001",
            "agent-1",
            "1",
            &fps["T001"],
            "ISOLATED_WRITES",
            &wt,
            "src/f1.txt",
            "src/dep.txt",
        )
        .0,
        0
    );
    let b1 = hs.commit_file("src/unrelated.txt", "u2\n", "unrelated B1");
    git_in(&wt, &["merge", "--ff-only", &b1]);
    write_lf(&wt.join("src/f1.txt"), "v2\n");
    git_in(&wt, &["add", "src/f1.txt"]);
    git_in(&wt, &["commit", "-qm", "impl T001 C"]);
    let c_sha = git_in(&wt, &["rev-parse", "HEAD"]);
    let wt_canon = fs::canonicalize(&wt).unwrap_or_else(|_| wt.clone());
    let wt_s = wt_canon
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/");
    let hdr_wt = hs.progress_header(&b0, "1");
    hs.write_progress(&format!(
        "{hdr_wt}{}{}{}",
        progress_row(
            "T001",
            "in_progress",
            "ISOLATED_WRITES",
            &wt_s,
            &b0,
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
        pending_row("T002", &r, &b0, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &r, &b0, "src/f3.txt", &fps["T003"]),
    ));
    let rcpt = hs.receipt_path("T001");
    let (v1c, v1o, v1e) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wt_s,
        "--task-id",
        "T001",
        "--attempt-id",
        "T001#1",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &rcpt,
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_eq!(v1c, 0, "wt1 verify-run failed: {v1o}\n{v1e}");
    let a1_copy = hs.run_dir.join("evidence/T001_a1.verify");
    fs::copy(&rcpt, &a1_copy).unwrap();
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "agent-1", "T001#1", true, "completed").0,
        0
    );
    if record_a2 {
        assert_eq!(
            hs.dispatch_record(
                "T001",
                "agent-1",
                "1",
                &fps["T001"],
                "SHARED_DISJOINT_WRITES",
                &hs.repo,
                "src/f1.txt",
                a2_reads,
            )
            .0,
            0
        );
        git_in(&hs.repo, &["merge", "--ff-only", &c_sha]);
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
            &rcpt,
            "--relevant-paths",
            "src/f1.txt",
            "--reuse-from",
            a1_copy.to_str().unwrap(),
        ]);
        assert_eq!(v2c, 0, "#2 verify-run failed: {v2o}\n{v2e}");
        assert!(
            v2o.contains("VERIFY_REUSED"),
            "#2 must reuse #1 receipt: {v2o}\n{v2e}"
        );
        assert_eq!(
            dispatch_exit_attempt(&hs, "T001", "agent-1", "T001#2", true, "completed").0,
            0
        );
    }
    DiffBaseFixture {
        hs,
        b0,
        b1,
        c_sha,
        fps,
        a1_copy,
        rcpt,
    }
}

fn write_attempt_progress(
    fx: &DiffBaseFixture,
    status: &str,
    integration: &str,
    agent: &str,
    att_id: &str,
) {
    let r = fx.hs.repo_str();
    let hdr = fx.hs.progress_header(&fx.b0, "1");
    let (pre, _) = hdr.split_once("## Tasks").unwrap();
    let (att_col, att_sep, att_val) = if att_id.is_empty() {
        ("", "", "")
    } else {
        (" dispatch_attempt_id |", " --- |", att_id)
    };
    let tail_cell = if att_id.is_empty() {
        String::new()
    } else {
        format!(" {att_val} |")
    };
    let empty_tail = if att_id.is_empty() { "" } else { " |" };
    fx.hs.write_progress(&format!(
        "{pre}## Tasks\n\
         | id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |{att_col}\n\
         | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |{att_sep}\n\
         | T001 | {status} | SHARED_DISJOINT_WRITES | {r} | {} | src/f1.txt | {} | {} | PASS | {integration} | {agent} | 1 | {} |{tail_cell}\n\
         | T002 | pending | SHARED_DISJOINT_WRITES | {r} | {} | src/f2.txt | none | none | pending | pending | none | none | none |{empty_tail}\n\
         | T003 | pending | SHARED_DISJOINT_WRITES | {r} | {} | src/f3.txt | none | none | pending | pending | none | none | none |{empty_tail}\n",
        fx.b1, fx.c_sha, fx.rcpt, fx.fps["T001"], fx.b0, fx.b0
    ));
}

fn write_attempt_completed_progress(fx: &DiffBaseFixture, agent: &str, att_id: &str) {
    write_attempt_progress(fx, "completed", "integrated", agent, att_id);
}

#[test]
fn v293_prb_r4_01_source_pruning_preserves_reused_reads() {
    let fx = setup_diff_base_reuse("v293-prb-r4-01", "", false);
    let r = fx.hs.repo_str();
    git_in(&fx.hs.repo, &["merge", "--ff-only", &fx.c_sha]);

    let (r2_id, r2_dir) = RunHarness::create_run(&fx.hs.repo, &fx.hs.state_dir, "ship", "r41-r2");
    write_lf(
        &r2_dir.join("master-plan.md"),
        &fs::read_to_string(fx.hs.plan_path()).unwrap(),
    );
    let r2_rcpt = r2_dir
        .join("evidence/T001.verify")
        .to_string_lossy()
        .replace('\\', "/");
    let nested_src = fx.hs.run_dir.join("review-loop/nested/T001.verify");
    fs::create_dir_all(nested_src.parent().unwrap()).unwrap();
    fs::copy(&fx.a1_copy, &nested_src).unwrap();
    let (rv_c, rv_o, rv_e) = fx.hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &r,
        "--task-id",
        "T001",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &r2_rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--reuse-from",
        nested_src.to_str().unwrap(),
    ]);
    assert_eq!(rv_c, 0, "r4-1 reuse verify-run failed: {rv_o}\n{rv_e}");
    assert!(
        rv_o.contains("VERIFY_REUSED"),
        "expected VERIFY_REUSED for nested source receipt: {rv_o}\n{rv_e}"
    );

    let r2_hdr = fx.hs.progress_header(&fx.b1, "1").replace(
        &format!("- run_id: {}", fx.hs.run_id),
        &format!("- run_id: {r2_id}"),
    );
    let (pre, _) = r2_hdr.split_once("## Tasks").unwrap();
    write_lf(
        &r2_dir.join("progress.md"),
        &format!(
            "{pre}## Tasks\n\
             | id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n\
             | T001 | completed | SHARED_DISJOINT_WRITES | {r} | {} | src/f1.txt | {} | {r2_rcpt} | PASS | integrated | inline | 1 | {} |\n\
             | T002 | pending | SHARED_DISJOINT_WRITES | {r} | {} | src/f2.txt | none | none | pending | pending | none | none | none |\n\
             | T003 | pending | SHARED_DISJOINT_WRITES | {r} | {} | src/f3.txt | none | none | pending | pending | none | none | none |\n",
            fx.b1, fx.c_sha, fx.fps["T001"], fx.b1, fx.b1
        ),
    );

    let orig_body = fs::read_to_string(&r2_rcpt).unwrap();
    assert!(
        orig_body.contains("reused_read_paths=src/dep.txt")
            && orig_body.contains(&format!("reused_base_sha={}", fx.b0)),
        "nested source reuse dropped reused_read_paths/reused_base_sha:\n{orig_body}"
    );
    let bad_rcpt = r2_dir.join("evidence/T001.bad.verify");
    let bad_cases = [
        (
            "orphan reused_base_sha",
            orig_body
                .lines()
                .filter(|l| !l.starts_with("reused_read_paths="))
                .collect::<Vec<_>>()
                .join("\n")
                + "\n",
        ),
        (
            "trailing comma",
            orig_body.replace(
                "reused_read_paths=src/dep.txt",
                "reused_read_paths=src/dep.txt,",
            ),
        ),
        (
            "dot-slash prefix",
            orig_body.replace(
                "reused_read_paths=src/dep.txt",
                "reused_read_paths=./src/dep.txt",
            ),
        ),
        (
            "trailing slash",
            orig_body.replace(
                "reused_read_paths=src/dep.txt",
                "reused_read_paths=src/dep.txt/",
            ),
        ),
    ];
    for (label, body) in bad_cases {
        write_lf(&bad_rcpt, &body);
        let (bc, bo, be) = fx.hs.b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            &r,
            "--receipt-path",
            bad_rcpt.to_str().unwrap(),
            "--relevant-paths",
            "src/f1.txt",
        ]);
        assert_ne!(bc, 0, "{label} unexpectedly accepted: {bo}\n{be}");
        assert!(
            format!("{bo}\n{be}").contains("VERIFY_CORRUPT"),
            "{label} expected VERIFY_CORRUPT: {bo}\n{be}"
        );
    }
    let _ = fs::remove_file(&bad_rcpt);

    // Mutate source-only dependency src/dep.txt: must invalidate BOTH before AND after pruning run-1.
    fx.hs
        .commit_file("src/dep.txt", "dep v2\n", "mutate src/dep.txt");
    for phase in ["before prune", "after prune"] {
        if phase == "after prune" {
            fs::remove_dir_all(&fx.hs.run_dir).unwrap();
        }
        let (rc, j_s, raw) = fx
            .hs
            .run_check_extra(&fx.hs.repo, &["--run-id", &r2_id, "--format", "json"]);
        let j = parse_json(&j_s).unwrap();
        assert_eq!(
            rc, 2,
            "R4-1 ({phase}): mutated src/dep.txt must invalidate reused run-2: {j_s}\n{raw}"
        );
        assert!(
            !json_str_array(&j, "valid_completed_work").contains(&"T001".to_string())
                && json_str_array(&j, "stale_or_unproven_work")
                    .iter()
                    .any(|s| s.contains("src/dep.txt")),
            "R4-1 ({phase}): expected src/dep.txt stale violation: {j_s}\n{raw}"
        );
    }
}

#[test]
fn v293_prb_r4_02_verify_run_rejects_stale_bound_dispatch() {
    let hs = RunHarness::new("v293-prb-r4-02", "ship");
    write_lf(&hs.repo.join("src/f1.txt"), "v1\n");
    write_lf(&hs.repo.join("src/f2.txt"), "v1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed r4-2"]);
    let base_sha = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base_sha);
    let r = hs.repo_str();
    let saved_plan = fs::read_to_string(hs.plan_path()).unwrap();

    assert_eq!(
        hs.dispatch_record(
            "T001",
            "w1",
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
    let t1_rcpt = hs.receipt_path("T001");
    assert_eq!(
        hs.verify_task(&hs.repo, "T001", "echo ok", "src/f1.txt").0,
        0
    );
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w1", "T001#1", true, "completed").0,
        0
    );

    // Unrelated replan (T003 AC) preserves parent verify-run on T001.
    hs.write_plan(&saved_plan.replace("AC1: f3", "AC1: f3 unrelated r42"));
    let (ok_c, ok_o, ok_e) = hs.verify_task(&hs.repo, "T001", "echo ok", "src/f1.txt");
    assert_eq!(
        ok_c, 0,
        "unrelated replan must allow T001 verify-run: {ok_o}\n{ok_e}"
    );
    assert_eq!(
        hs.b3(&[
            "guard",
            "verify-check",
            "--repo-root",
            &r,
            "--receipt-path",
            &t1_rcpt,
            "--relevant-paths",
            "src/f1.txt",
        ])
        .0,
        0
    );

    // Changing T001 AC before redispatch: parent verify-run MUST fail instead of writing invalid receipt.
    hs.write_plan(&saved_plan.replace("AC1: f1", "AC1: f1 changed r42"));
    let (st_c, st_o, st_e) = hs.verify_task(&hs.repo, "T001", "echo ok", "src/f1.txt");
    assert_ne!(
        st_c, 0,
        "R4-2: verify-run against contract-stale bound dispatch must fail: {st_o}\n{st_e}"
    );
    assert!(
        format!("{st_o}\n{st_e}").contains("VERIFY_CONTRACT_MISMATCH"),
        "R4-2: expected VERIFY_CONTRACT_MISMATCH: {st_o}\n{st_e}"
    );

    // Legitimate undispatched inline task T002 still succeeds and passes verify-check.
    let (in_c, in_o, in_e) = hs.verify_task(&hs.repo, "T002", "echo ok", "src/f2.txt");
    assert_eq!(
        in_c, 0,
        "inline T002 verify-run must succeed: {in_o}\n{in_e}"
    );
    let t2_rcpt = hs.receipt_path("T002");
    let (ivc, ivo, ive) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &r,
        "--receipt-path",
        &t2_rcpt,
        "--relevant-paths",
        "src/f2.txt",
    ]);
    assert_eq!(ivc, 0, "inline T002 verify-check must pass: {ivo}\n{ive}");
}

#[test]
fn v293_prb_r4_03_split_freshness_anchor_preserves_dest_reads() {
    let fx = setup_diff_base_reuse("v293-prb-r4-03", "src/unrelated.txt", true);
    write_attempt_completed_progress(&fx, "agent-1", "T001#2");

    // Baseline must PASS: src/unrelated.txt changed in B0..B1 (before #2's base B1), not since B1.
    let (ok_rc, ok_j, ok_raw) = fx.hs.run_check_json(&[]);
    assert_eq!(
        ok_rc, 0,
        "R4-3: baseline must PASS when dest-only read changed before #2's base B1: {ok_raw}"
    );
    assert!(
        json_str_array(&ok_j, "valid_completed_work").contains(&"T001".to_string()),
        "R4-3: T001 must be valid at baseline: {ok_raw}"
    );

    // Later change to source-only read src/dep.txt invalidates from B0.
    git_in(&fx.hs.repo, &["checkout", "-qb", "mut-dep", &fx.c_sha]);
    fx.hs
        .commit_file("src/dep.txt", "dep v2\n", "mutate src/dep.txt");
    let (dep_rc, dep_j, dep_raw) = fx.hs.run_check_json(&[]);
    assert_eq!(dep_rc, 2, "R4-3: dep.txt change must invalidate: {dep_raw}");
    assert!(
        json_str_array(&dep_j, "stale_or_unproven_work")
            .iter()
            .any(|s| s.contains("src/dep.txt")),
        "R4-3: expected src/dep.txt stale: {dep_raw}"
    );

    // Later change to dest-only read src/unrelated.txt invalidates from B1.
    git_in(&fx.hs.repo, &["checkout", "-qb", "mut-unrel", &fx.c_sha]);
    fx.hs
        .commit_file("src/unrelated.txt", "u3\n", "mutate src/unrelated.txt");
    let (un_rc, un_j, un_raw) = fx.hs.run_check_json(&[]);
    assert_eq!(
        un_rc, 2,
        "R4-3: unrelated.txt change must invalidate: {un_raw}"
    );
    assert!(
        json_str_array(&un_j, "stale_or_unproven_work")
            .iter()
            .any(|s| s.contains("src/unrelated.txt")),
        "R4-3: expected src/unrelated.txt stale: {un_raw}"
    );

    // R5-1: status=verified, integration=pending must enforce the same split provenance anchors.
    git_in(&fx.hs.repo, &["checkout", "-qb", "vp-base", &fx.c_sha]);
    write_attempt_progress(&fx, "verified", "pending", "agent-1", "T001#2");
    let (_, vp_j, vp_raw) = fx.hs.run_check_json(&[]);
    assert!(
        !json_str_array(&vp_j, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T001:")),
        "R5-1: verified/pending baseline must preserve split B0/B1 anchors: {vp_raw}"
    );
    git_in(&fx.hs.repo, &["checkout", "-q", "mut-dep"]);
    write_attempt_progress(&fx, "verified", "pending", "agent-1", "T001#2");
    let (vdep_rc, vdep_j, vdep_raw) = fx.hs.run_check_json(&[]);
    assert_eq!(
        vdep_rc, 2,
        "R5-1: verified/pending must catch source-only src/dep.txt mutation: {vdep_raw}"
    );
    assert!(
        json_str_array(&vdep_j, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T001:") && s.contains("src/dep.txt")),
        "R5-1: expected T001 stale on src/dep.txt: {vdep_raw}"
    );
    git_in(&fx.hs.repo, &["checkout", "-q", "mut-unrel"]);
    write_attempt_progress(&fx, "verified", "pending", "agent-1", "T001#2");
    let (vun_rc, vun_j, vun_raw) = fx.hs.run_check_json(&[]);
    assert_eq!(
        vun_rc, 2,
        "R5-1: verified/pending must catch dest-only src/unrelated.txt mutation: {vun_raw}"
    );
    assert!(
        json_str_array(&vun_j, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T001:") && s.contains("src/unrelated.txt")),
        "R5-1: expected T001 stale on src/unrelated.txt: {vun_raw}"
    );
}

#[test]
fn v293_prc_failed_and_unknown_task_status_fail_closed_across_consumers() {
    let hs = RunHarness::new("prc-red-task-status", "ship");
    let base = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base);
    let wr = hs.repo_str();
    let hdr = hs.progress_header(&base, "1");

    // 1. status=failed must NOT be eligible in run-check or resume-packet, and must reject --accept-result.
    // Record a real active dispatch for T001 so --accept-result reaches TASK_FAILED (not NO_DISPATCH_RECORD).
    let (dr_rc, dr_out, dr_err) = hs.dispatch_record(
        "T001",
        "w1",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(dr_rc, 0, "{dr_out}\n{dr_err}");
    hs.write_progress(&format!(
        "{hdr}{}{}{}",
        progress_row(
            "T001",
            "failed",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &base,
            "src/f1.txt",
            "none",
            "pending",
            "pending",
            "pending",
            &fps["T001"],
            "w1",
            "1",
            &fps["T001"],
        ),
        pending_row("T002", &wr, &base, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &wr, &base, "src/f3.txt", &fps["T003"]),
    ));
    let (rc_f, j_f, raw_f) = hs.run_check_json(&[]);
    assert_eq!(rc_f, 2, "failed task must not return RUN_OK: {raw_f}");
    assert!(
        !json_str_array(&j_f, "eligible_candidates")
            .iter()
            .any(|s| s == "T001"),
        "failed task T001 must not be eligible: {raw_f}"
    );
    let blocked_has_failed = j_f
        .get("blocked_tasks")
        .and_then(|v| v.as_array())
        .is_some_and(|arr| {
            arr.iter().any(|o| {
                o.get("id").and_then(|v| v.as_str()) == Some("T001")
                    && o.get("reason").and_then(|v| v.as_str()) == Some("CHECKPOINT_FAILED")
            })
        });
    assert!(
        blocked_has_failed,
        "failed task T001 must be reported in blocked_tasks with CHECKPOINT_FAILED: {raw_f}"
    );
    let (pkt_rc, pkt_out, pkt_err) = hs.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
        "--packet",
        "T001",
    ]);
    assert_eq!(
        pkt_rc, 2,
        "packet T001 must report PACKET_BLOCKED: {pkt_out}\n{pkt_err}"
    );
    assert!(
        pkt_out.contains("PACKET_BLOCKED") && pkt_out.contains("blocker=CHECKPOINT_FAILED"),
        "expected PACKET_BLOCKED and blocker=CHECKPOINT_FAILED: {pkt_out}\n{pkt_err}"
    );
    let (res_rc, res_out, res_err) = hs.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
        "--resume-packet",
        "--format",
        "json",
    ]);
    assert_eq!(res_rc, 2, "{res_out}\n{res_err}");
    let res_j = b3::json::parse_json_strict(&res_out).expect("valid resume json");
    assert_eq!(
        res_j.get("status").and_then(|v| v.as_str()),
        Some("RESUME_ATTENTION"),
        "{res_out}"
    );
    let res_elig = json_str_array(&res_j, "eligible");
    assert!(
        !res_elig.iter().any(|t| t == "T001")
            && res_elig.iter().any(|t| t == "T002")
            && res_elig.iter().any(|t| t == "T003"),
        "resume-packet must exclude failed T001 and keep T002/T003 eligible: {res_out}"
    );
    let fail_spec = format!(
        "run_id={},task=T001,agent=w1,attempt_id=T001#1,version=1,fp={},mode=SHARED_DISJOINT_WRITES,worker_root={wr}",
        hs.run_id, fps["T001"]
    );
    let (acc_rc, acc_j, acc_raw) =
        hs.run_check_json(&["--accept-result", &fail_spec, "--host-workers", "w1=exited"]);
    assert_eq!(acc_rc, 2, "{acc_raw}");
    assert_eq!(
        acc_j.get("result_acceptance").and_then(|v| v.as_str()),
        Some("RESULT_REJECT:TASK_FAILED"),
        "failed task must reject --accept-result specifically with TASK_FAILED: {acc_raw}"
    );

    // 2. Cleanly exit active dispatch, then test genuinely unknown status tokens fail closed.
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w1", "T001#1", true, "failed").0,
        0
    );
    for bad_tok in ["typo_done", "paused"] {
        hs.write_progress(&format!(
            "{hdr}{}{}{}",
            progress_row(
                "T001",
                bad_tok,
                "SHARED_DISJOINT_WRITES",
                &wr,
                &base,
                "src/f1.txt",
                "none",
                "pending",
                "pending",
                "pending",
                &fps["T001"],
                "",
                "",
                "",
            ),
            pending_row("T002", &wr, &base, "src/f2.txt", &fps["T002"]),
            pending_row("T003", &wr, &base, "src/f3.txt", &fps["T003"]),
        ));
        let (rc_u, j_u, raw_u) = hs.run_check_json(&[]);
        assert_eq!(
            rc_u, 2,
            "unknown task status '{bad_tok}' must fail closed: {raw_u}"
        );
        assert_eq!(
            j_u.get("status").and_then(|v| v.as_str()).unwrap_or(""),
            "RUN_BLOCKED",
            "unknown task status '{bad_tok}' must produce RUN_BLOCKED: {raw_u}"
        );
        assert!(
            !json_str_array(&j_u, "eligible_candidates")
                .iter()
                .any(|s| s == "T001"),
            "unknown task status T001 ({bad_tok}) must not be eligible: {raw_u}"
        );
        assert!(
            json_str_array(&j_u, "malformed_reasons")
                .iter()
                .any(|s| s.contains(&format!("invalid_task_status(T001:{bad_tok})"))),
            "expected invalid_task_status(T001:{bad_tok}): {raw_u}"
        );
    }

    // 3. Documented checkpoint vocabulary never triggers invalid_task_status.
    for valid_tok in [
        "pending",
        "incomplete",
        "in_progress",
        "verified",
        "completed",
        "blocked",
        "failed",
    ] {
        hs.write_progress(&format!(
            "{hdr}{}{}{}",
            progress_row(
                "T001",
                valid_tok,
                "SHARED_DISJOINT_WRITES",
                &wr,
                &base,
                "src/f1.txt",
                "none",
                "pending",
                "pending",
                "pending",
                &fps["T001"],
                "",
                "",
                "",
            ),
            pending_row("T002", &wr, &base, "src/f2.txt", &fps["T002"]),
            pending_row("T003", &wr, &base, "src/f3.txt", &fps["T003"]),
        ));
        let (_, j_v, raw_v) = hs.run_check_json(&[]);
        assert!(
            !json_str_array(&j_v, "malformed_reasons")
                .iter()
                .any(|s| s.contains("invalid_task_status")),
            "documented status '{valid_tok}' must not emit invalid_task_status: {raw_v}"
        );
    }
}

#[test]
fn v293_prc_prune_tasks_clears_mark_integrated_prereq_on_invalidation() {
    let hs = RunHarness::new("prc-red-mark-integrated", "ship");
    let base = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base);
    let wt_iso = TempDirGuard::new("prc-red-iso");
    let iso_path = wt_iso.path.join("wt");
    let iso_str = iso_path.to_string_lossy().into_owned();
    git_in(
        &hs.repo,
        &["worktree", "add", "-qb", "iso-t1", &iso_str, &base],
    );
    let wr = hs.repo_str();
    let (r0, o0, e0) = hs.b3(&[
        "guard",
        "run-dispatch",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
        "--action",
        "record",
        "--task-id",
        "T001",
        "--agent-id",
        "w-iso",
        "--plan-version",
        "1",
        "--fingerprint",
        &fps["T001"],
        "--mode",
        "ISOLATED_WRITES",
        "--worker-root",
        &iso_str,
        "--write-paths",
        "src/f1.txt",
    ]);
    assert_eq!(r0, 0, "{o0}\n{e0}");
    let out_sha = {
        fs::create_dir_all(iso_path.join("src")).unwrap();
        write_lf(&iso_path.join("src/f1.txt"), "hello\n");
        git_in(&iso_path, &["add", "src/f1.txt"]);
        git_in(&iso_path, &["commit", "-qm", "T001 isolated"]);
        git_in(&iso_path, &["rev-parse", "HEAD"])
    };
    let hdr = hs.progress_header(&base, "1");
    hs.write_progress(&format!(
        "{hdr}{}{}{}",
        progress_row(
            "T001",
            "in_progress",
            "ISOLATED_WRITES",
            &iso_str,
            &base,
            "src/f1.txt",
            "none",
            "pending",
            "pending",
            "pending",
            &fps["T001"],
            "w-iso",
            "1",
            &fps["T001"],
        ),
        pending_row("T002", &wr, &base, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &wr, &base, "src/f3.txt", &fps["T003"]),
    ));
    let iso_arg = iso_path.to_string_lossy().into_owned();
    let rcpt = hs.receipt_path("T001");
    let (vrc, vo, ve) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &iso_arg,
        "--task-id",
        "T001",
        "--verify-cmd",
        "echo ok",
        "--receipt-path",
        &rcpt,
        "--relevant-paths",
        "src/f1.txt",
        "--attempt-id",
        "T001#1",
    ]);
    assert_eq!(vrc, 0, "verify_task failed: {vo}\n{ve}");
    let (ex0, exo0, exe0) =
        dispatch_exit_attempt(&hs, "T001", "w-iso", "T001#1", true, "completed");
    assert_eq!(ex0, 0, "{exo0}\n{exe0}");
    hs.write_progress(&format!(
        "{hdr}{}{}{}",
        progress_row(
            "T001",
            "completed",
            "ISOLATED_WRITES",
            &iso_str,
            &base,
            "src/f1.txt",
            &out_sha,
            &rcpt,
            "pass",
            "output_ready",
            &fps["T001"],
            "w-iso",
            "1",
            &fps["T001"],
        ),
        pending_row("T002", &wr, &base, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &wr, &base, "src/f3.txt", &fps["T003"]),
    ));
    // Fast-forward merge iso-t1 into parent while keeping checkpoint at output_ready so
    // run-check emits mark_integrated:T001 before T001 is re-reserved.
    git_in(&hs.repo, &["merge", "--ff-only", "iso-t1"]);
    let (_, j_pre, raw_pre) = hs.run_check_json(&[]);
    assert!(
        json_str_array(&j_pre, "integration_prereqs")
            .iter()
            .any(|p| p == "mark_integrated:T001"),
        "expected mark_integrated:T001 before re-reserve: {raw_pre}"
    );
    // Re-record an active dispatch for T001 so reconcile_reservations prunes T001.
    let (dr_rc, dr_out, dr_err) = hs.b3(&[
        "guard",
        "run-dispatch",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
        "--action",
        "record",
        "--task-id",
        "T001",
        "--agent-id",
        "w-iso-2",
        "--plan-version",
        "1",
        "--fingerprint",
        &fps["T001"],
        "--mode",
        "ISOLATED_WRITES",
        "--worker-root",
        &iso_str,
        "--write-paths",
        "src/f1.txt",
    ]);
    assert_eq!(dr_rc, 0, "{dr_out}\n{dr_err}");
    let (_, j, raw) = hs.run_check_json(&[]);
    assert!(
        !json_str_array(&j, "integration_prereqs")
            .iter()
            .any(|p| p == "mark_integrated:T001"),
        "pruned task T001 must not leak mark_integrated:T001: {raw}"
    );
    let _ = git_in(&hs.repo, &["worktree", "remove", "--force", &iso_str]);
}

#[test]
fn v293_prc_corrupt_dispatch_state_and_contract_mismatch_stale_invalidation() {
    let hs = RunHarness::new("prc-red-disp-corrupt", "ship");
    let base = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base);
    let wr = hs.repo_str();

    // 1a. Active dispatch carrying exit_outcome=completed must fail closed as DISPATCH_CORRUPT.
    let disp_dir = hs.run_dir.join("dispatches");
    fs::create_dir_all(&disp_dir).unwrap();
    let bad_active = disp_dir.join("T001__w1__0001.dispatch");
    write_lf(
        &bad_active,
        &format!(
            "schema=b3-dispatch-v1\nrun_id={}\nattempt_seq=1\nattempt_id=T001#1\nstate=active\ntask_id=T001\nagent_id=w1\ndispatch_plan_version=1\ndispatch_fingerprint={}\nmode=SHARED_DISJOINT_WRITES\nworker_root={wr}\nbase_sha={base}\nwrite_paths=src/f1.txt\nread_paths=none\nstage=\nrecorded_at_utc=2026-12-22T00:00:00Z\nexit_outcome=completed\n",
            hs.run_id, fps["T001"]
        ),
    );
    let (rc_a, out_a, err_a) = hs.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
    ]);
    assert_ne!(
        rc_a, 0,
        "corrupt active dispatch must fail closed: {out_a}\n{err_a}"
    );
    assert!(
        out_a.contains("DISPATCH_CORRUPT") || err_a.contains("DISPATCH_CORRUPT"),
        "expected DISPATCH_CORRUPT for active+exit_outcome: {out_a}\n{err_a}"
    );

    // 1b. Exited dispatch carrying bogus exit_outcome must fail closed as DISPATCH_CORRUPT.
    write_lf(
        &bad_active,
        &format!(
            "schema=b3-dispatch-v1\nrun_id={}\nattempt_seq=1\nattempt_id=T001#1\nstate=exited\ntask_id=T001\nagent_id=w1\ndispatch_plan_version=1\ndispatch_fingerprint={}\nmode=SHARED_DISJOINT_WRITES\nworker_root={wr}\nbase_sha={base}\nwrite_paths=src/f1.txt\nread_paths=none\nstage=\nrecorded_at_utc=2026-12-22T00:00:00Z\nexit_outcome=bogus\nexited_at_utc=2026-12-22T00:01:00Z\n",
            hs.run_id, fps["T001"]
        ),
    );
    let (rc_b, out_b, err_b) = hs.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
    ]);
    assert_ne!(
        rc_b, 0,
        "corrupt exited dispatch must fail closed: {out_b}\n{err_b}"
    );
    assert!(
        out_b.contains("DISPATCH_CORRUPT") || err_b.contains("DISPATCH_CORRUPT"),
        "expected DISPATCH_CORRUPT for exited+bogus: {out_b}\n{err_b}"
    );
    fs::remove_file(&bad_active).unwrap();

    // 2. VERIFY_CONTRACT_MISMATCH returned directly by verify-check (code=1) must classify into
    //    stale_evidence and transitively block dependent T002 while keeping independent T003 eligible.
    let plan = concat!(
        "# Dep Plan\n- plan_id: test-plan\n- version: 1\n- risk: LOW\n- size: S\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: src/f1.txt\n- acceptance_criteria:\n  - AC1: v1\n- verification: echo ok\n\n",
        "### T002\n- depends_on: [T001]\n- scope: src/f2.txt\n- acceptance_criteria:\n  - AC1: f2\n- verification: echo ok\n\n",
        "### T003\n- depends_on: []\n- scope: src/f3.txt\n- acceptance_criteria:\n  - AC1: f3\n- verification: echo ok\n",
    );
    hs.write_plan(plan);
    let fp1_v1 = hs.task_fp("T001");
    let fp2 = hs.task_fp("T002");
    let fp3 = hs.task_fp("T003");
    let (rec_rc, rec_out, rec_err) = hs.b3(&[
        "guard",
        "run-dispatch",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
        "--action",
        "record",
        "--task-id",
        "T001",
        "--agent-id",
        "w1",
        "--plan-version",
        "1",
        "--fingerprint",
        &fp1_v1,
        "--mode",
        "SHARED_DISJOINT_WRITES",
        "--worker-root",
        &wr,
        "--write-paths",
        "src/f1.txt",
    ]);
    assert_eq!(rec_rc, 0, "{rec_out}\n{rec_err}");
    let c1 = hs.commit_file("src/f1.txt", "f1\n", "T001");
    let (vrc, vo, ve) = hs.b3(&[
        "guard",
        "verify-run",
        "--repo-root",
        &wr,
        "--task-id",
        "T001",
        "--verify-cmd",
        ok_cmd(),
        "--receipt-path",
        &hs.receipt_path("T001"),
        "--relevant-paths",
        "src/f1.txt",
        "--attempt-id",
        "T001#1",
    ]);
    assert_eq!(vrc, 0, "{vo}\n{ve}");
    let (erc, eo, ee) = dispatch_exit_attempt(&hs, "T001", "w1", "T001#1", true, "completed");
    assert_eq!(erc, 0, "{eo}\n{ee}");

    // Change only T001 acceptance criteria (version stays 1) so verify-check returns VERIFY_CONTRACT_MISMATCH (code=1).
    hs.write_plan(&plan.replace("AC1: v1", "AC1: v2"));
    let fp1_v2 = hs.task_fp("T001");
    let hdr = hs.progress_header(&base, "1");
    hs.write_progress(&format!(
        "{hdr}{}{}{}",
        done_row(
            "T001",
            &wr,
            &base,
            "src/f1.txt",
            &c1,
            &hs.receipt_path("T001"),
            &fp1_v2,
            "w1",
        ),
        pending_row("T002", &wr, &base, "src/f2.txt", &fp2),
        pending_row("T003", &wr, &base, "src/f3.txt", &fp3),
    ));
    let (rc_vc, o_vc, e_vc) = hs.b3(&[
        "guard",
        "verify-check",
        "--repo-root",
        &wr,
        "--receipt-path",
        &hs.receipt_path("T001"),
        "--relevant-paths",
        "src/f1.txt",
    ]);
    assert_ne!(
        rc_vc, 0,
        "mutated contract must fail verify-check: {o_vc}\n{e_vc}"
    );
    assert!(
        o_vc.contains("VERIFY_CONTRACT_MISMATCH") || e_vc.contains("VERIFY_CONTRACT_MISMATCH"),
        "expected VERIFY_CONTRACT_MISMATCH from verify-check: {o_vc}\n{e_vc}"
    );
    let (rc_c, j_c, raw_c) = hs.run_check_json(&[]);
    assert_eq!(rc_c, 2, "{raw_c}");
    assert!(
        json_str_array(&j_c, "stale_or_unproven_work")
            .iter()
            .any(|s| s.starts_with("T001:")),
        "T001 must be reported in stale_or_unproven_work: {raw_c}"
    );
    assert!(
        !json_str_array(&j_c, "eligible_candidates")
            .iter()
            .any(|s| s == "T002"),
        "dependent T002 must stay blocked on T001 contract mismatch: {raw_c}"
    );
    assert!(
        json_str_array(&j_c, "eligible_candidates")
            .iter()
            .any(|s| s == "T003"),
        "independent T003 must remain eligible: {raw_c}"
    );
}

#[test]
fn v293_prc_effective_high_risk_review_state_never_emits_ledger_pass() {
    let hs = RunHarness::new("prc-red-high-review", "ship");
    let base = hs.head_sha();
    let plan = concat!(
        "# High Risk Plan\n- plan_id: test-plan\n- version: 1\n\n## Size and split check\n- estimate: S (~1f,~5L,1a)\n- risk: HIGH\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: docs/note.md\n- acceptance_criteria:\n  - AC1: doc\n- verification: echo ok\n",
    );
    hs.write_plan(plan);
    let c1 = hs.commit_file("docs/note.md", "note\n", "T001");
    assert_eq!(
        hs.verify_task(&hs.repo, "T001", "echo ok", "docs/note.md")
            .0,
        0
    );
    let wr = hs.repo_str();
    let fp1 = hs.task_fp("T001");
    let hdr = hs
        .progress_header(&base, "1")
        .replace("- run_status: running", "- run_status: PASS");
    hs.write_progress(&format!(
        "{hdr}{}",
        done_row(
            "T001",
            &wr,
            &base,
            "docs/note.md",
            &c1,
            &hs.receipt_path("T001"),
            &fp1,
            "a1",
        )
    ));
    let led_path = hs.run_dir.join("review-loop/final/ledger.md");
    let led_str = led_path.to_string_lossy().into_owned();
    assert_eq!(
        hs.b3(&[
            "guard",
            "review-ledger",
            "--action",
            "init",
            "--repo-root",
            &wr,
            "--ledger-path",
            &led_str,
            "--base-sha",
            &base,
            "--max-passes",
            "5",
            "--review-independence",
            "INDEPENDENT",
        ])
        .0,
        0
    );
    let (u_rc, u_out, u_err) = hs.b3(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--repo-root",
        &wr,
        "--ledger-path",
        &led_str,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--findings",
        "none",
        "--cross-unit-status",
        "REVIEWED",
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(u_rc, 0, "{u_out}\n{u_err}");
    // Remove final_review_status / behavioral_coverage so base ledger check passes on LOW live diff
    // while effective HIGH declared-risk gate fails.
    let raw_led = fs::read_to_string(&led_path).unwrap();
    let stripped: String = raw_led
        .lines()
        .filter(|l| {
            !l.starts_with("final_review_status=")
                && !l.starts_with("final_review_tree_hash=")
                && !l.starts_with("behavioral_coverage=")
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    write_lf(&led_path, &stripped);
    let (rc, j, raw) = hs.run_check_json(&[]);
    assert_eq!(rc, 2, "effective HIGH gate must block completion: {raw}");
    let gov = j.get("governance").expect("governance object");
    assert_ne!(
        gov.get("engineering")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
        "VERIFIED_AND_REVIEWED",
        "effective HIGH gate failure must block VERIFIED_AND_REVIEWED: {raw}"
    );
    assert_eq!(
        gov.get("release").and_then(|v| v.as_str()).unwrap_or(""),
        "NOT_READY",
        "effective HIGH gate failure must keep release=NOT_READY: {raw}"
    );
    assert_eq!(
        gov.get("editorial_authority")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
        "INCOMPLETE",
        "editorial_authority must report INCOMPLETE when effective HIGH gate fails: {raw}"
    );
    let ev_valid = j
        .get("evidence")
        .and_then(|e| e.get("valid"))
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    assert!(
        !ev_valid.iter().any(|s| s.starts_with("review-ledger:PASS")),
        "evidence.valid must NOT contain unqualified review-ledger:PASS when effective HIGH gate fails: {raw}"
    );
    let (res_rc, res_out, res_err) = hs.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
        "--resume-packet",
        "--format",
        "json",
    ]);
    assert_eq!(res_rc, 2, "{res_out}\n{res_err}");
    let res_j = b3::json::parse_json_strict(&res_out).expect("valid resume-packet json");
    assert!(
        !json_str_array(&res_j, "verified_receipts")
            .iter()
            .any(|s| s.starts_with("review-ledger:PASS")),
        "resume-packet verified_receipts must NOT contain unqualified review-ledger:PASS: {res_out}"
    );
    assert!(
        json_str_array(&res_j, "evidence_attention")
            .iter()
            .any(|s| s.contains("review-ledger:")),
        "resume-packet evidence_attention must report effective review-ledger gate failure: {res_out}"
    );

    // Positive control: valid independent HIGH ledger publishes review-ledger:PASS and CANDIDATE_READY.
    let (ok_u_rc, ok_u_out, ok_u_err) = hs.b3(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--repo-root",
        &wr,
        "--ledger-path",
        &led_str,
        "--cross-unit-status",
        "REVIEWED",
        "--behavioral-coverage",
        "normal_execution=INSPECTED,boundary_inputs=INSPECTED",
        "--final-review-status",
        "REVIEWED",
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(ok_u_rc, 0, "{ok_u_out}\n{ok_u_err}");
    let (ok_rc, ok_j, ok_raw) = hs.run_check_json(&[]);
    assert_eq!(
        ok_rc, 0,
        "valid independent HIGH ledger must pass: {ok_raw}"
    );
    let ok_gov = ok_j.get("governance").expect("governance object");
    assert_eq!(
        ok_gov.get("editorial_authority").and_then(|v| v.as_str()),
        Some("LEDGER_PASS"),
        "{ok_raw}"
    );
    assert_eq!(
        ok_gov.get("engineering").and_then(|v| v.as_str()),
        Some("VERIFIED_AND_REVIEWED"),
        "{ok_raw}"
    );
    assert_eq!(
        ok_gov.get("release").and_then(|v| v.as_str()),
        Some("CANDIDATE_READY"),
        "{ok_raw}"
    );
    let ok_ev_valid = ok_j
        .get("evidence")
        .and_then(|e| e.get("valid"))
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    assert!(
        ok_ev_valid
            .iter()
            .any(|s| s.starts_with("review-ledger:PASS")),
        "positive control must publish review-ledger:PASS in evidence.valid: {ok_raw}"
    );
    let (ok_res_rc, ok_res_out, ok_res_err) = hs.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
        "--resume-packet",
        "--format",
        "json",
    ]);
    assert_eq!(ok_res_rc, 0, "{ok_res_out}\n{ok_res_err}");
    let ok_res_j = b3::json::parse_json_strict(&ok_res_out).expect("valid resume json");
    assert!(
        json_str_array(&ok_res_j, "verified_receipts")
            .iter()
            .any(|s| s.starts_with("review-ledger:PASS")),
        "positive control resume-packet must include review-ledger:PASS: {ok_res_out}"
    );
    assert!(
        json_str_array(&ok_res_j, "evidence_attention").is_empty(),
        "positive control resume-packet must have empty evidence_attention: {ok_res_out}"
    );

    // R2-03 Case A: Missing or invalid run_base_sha prevents effective review-gate evaluation;
    // neither run-check nor resume-packet may publish review-ledger:PASS or LEDGER_PASS.
    let ok_prog = fs::read_to_string(hs.run_dir.join("progress.md")).expect("read ok progress");
    let check_ev_list = |j: &b3::json::JsonValue, key: &str| -> Vec<String> {
        j.get("evidence")
            .and_then(|e| e.get(key))
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    for bad_base in ["", "not-a-sha"] {
        hs.write_progress(&ok_prog.replace(
            &format!("- run_base_sha: {base}"),
            &format!("- run_base_sha: {bad_base}"),
        ));
        let (b_rc, b_j, b_raw) = hs.run_check_json(&[]);
        assert_eq!(b_rc, 2, "bad run_base_sha={bad_base:?}: {b_raw}");
        let b_gov = b_j.get("governance").expect("governance object");
        assert_eq!(
            b_gov.get("editorial_authority").and_then(|v| v.as_str()),
            Some("INCOMPLETE"),
            "bad run_base_sha={bad_base:?} must emit INCOMPLETE, not LEDGER_PASS: {b_raw}"
        );
        assert_eq!(
            b_gov.get("release").and_then(|v| v.as_str()),
            Some("NOT_READY"),
            "bad run_base_sha={bad_base:?}: {b_raw}"
        );
        assert!(
            !check_ev_list(&b_j, "valid")
                .iter()
                .any(|s| s.starts_with("review-ledger:PASS")),
            "bad run_base_sha={bad_base:?} evidence.valid must omit review-ledger:PASS: {b_raw}"
        );
        assert!(
            check_ev_list(&b_j, "unproven")
                .iter()
                .any(|s| s.contains("review-scope:MISSING_RUN_BASE_SHA")),
            "bad run_base_sha={bad_base:?} must report MISSING_RUN_BASE_SHA: {b_raw}"
        );
        let (br_rc, br_out, br_err) = hs.b3(&[
            "guard",
            "run-check",
            "--repo-root",
            &wr,
            "--namespace",
            &hs.namespace,
            "--run-id",
            &hs.run_id,
            "--resume-packet",
            "--format",
            "json",
        ]);
        assert_eq!(br_rc, 2, "{br_out}\n{br_err}");
        let br_j = b3::json::parse_json_strict(&br_out).expect("valid resume json");
        assert!(
            !json_str_array(&br_j, "verified_receipts")
                .iter()
                .any(|s| s.starts_with("review-ledger:PASS")),
            "bad run_base_sha={bad_base:?} resume verified_receipts must omit review-ledger:PASS: {br_out}"
        );
        assert!(
            json_str_array(&br_j, "evidence_attention")
                .iter()
                .any(|s| s.contains("review-scope:MISSING_RUN_BASE_SHA")),
            "bad run_base_sha={bad_base:?} resume evidence_attention must report MISSING_RUN_BASE_SHA: {br_out}"
        );
    }

    // R2-03 Case B: SCOPE_EVAL_FAILED after base ledger check returns Ready must suppress
    // review-ledger:PASS and LEDGER_PASS in both run-check and resume-packet.
    // Gated to Unix because `src/git.rs` intentionally skips `.cmd`/`.bat` git shims on Windows.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        hs.write_progress(&ok_prog);
        let wrap_dir = hs.tmp.path.join("r2_git_fail_scope");
        fs::create_dir_all(&wrap_dir).expect("create git wrapper dir");
        let marker = hs.tmp.path.join("r2_numstat_seen");
        let cur_path = std::env::var_os("PATH").unwrap_or_default();
        let real_git = std::env::split_paths(&cur_path)
            .find_map(|dir| {
                let cand = dir.join("git");
                cand.is_file().then_some(cand)
            })
            .expect("locate real git binary");
        let script = wrap_dir.join("git");
        let body = format!(
            "#!/bin/sh\nMARKER='{}'\nREAL_GIT='{}'\ncase \" $* \" in\n  *\" --numstat \"*)\n    if [ -f \"$MARKER\" ]; then\n      echo \"simulated scope eval failure\" >&2\n      exit 128\n    fi\n    : > \"$MARKER\"\n    ;;\nesac\nexec \"$REAL_GIT\" \"$@\"\n",
            marker.to_string_lossy().replace('\'', "'\\''"),
            real_git.to_string_lossy().replace('\'', "'\\''"),
        );
        write_lf(&script, &body);
        let mut perms = fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&script, perms).unwrap();
        let mut wrapped_paths = vec![wrap_dir.clone()];
        wrapped_paths.extend(std::env::split_paths(&cur_path));
        let wrapped_path_str = std::env::join_paths(wrapped_paths)
            .expect("join wrapped PATH")
            .to_string_lossy()
            .into_owned();
        let bh_str = RunHarness::b3_home_str();
        let _ = fs::remove_file(&marker);
        let (s_rc, s_out, s_err) = hs.b3_with_env(
            &[
                "guard",
                "run-check",
                "--repo-root",
                &wr,
                "--namespace",
                &hs.namespace,
                "--run-id",
                &hs.run_id,
                "--format",
                "json",
            ],
            &[("PATH", &wrapped_path_str), ("B3_HOME", &bh_str)],
            &[],
        );
        assert_eq!(s_rc, 2, "SCOPE_EVAL_FAILED must exit 2: {s_out}\n{s_err}");
        let s_j = b3::json::parse_json_strict(&s_out).expect("valid scope-fail json");
        let s_gov = s_j.get("governance").expect("governance object");
        assert_eq!(
            s_gov.get("editorial_authority").and_then(|v| v.as_str()),
            Some("INCOMPLETE"),
            "SCOPE_EVAL_FAILED must emit INCOMPLETE, not LEDGER_PASS: {s_out}"
        );
        assert_eq!(
            s_gov.get("engineering").and_then(|v| v.as_str()),
            Some("FAILED_OR_BLOCKED"),
            "SCOPE_EVAL_FAILED must emit FAILED_OR_BLOCKED: {s_out}"
        );
        assert_eq!(
            s_gov.get("release").and_then(|v| v.as_str()),
            Some("NOT_READY"),
            "SCOPE_EVAL_FAILED must keep release=NOT_READY: {s_out}"
        );
        assert!(
            !check_ev_list(&s_j, "valid")
                .iter()
                .any(|s| s.starts_with("review-ledger:PASS")),
            "SCOPE_EVAL_FAILED evidence.valid must omit review-ledger:PASS: {s_out}"
        );
        assert!(
            check_ev_list(&s_j, "failed")
                .iter()
                .any(|s| s.contains("review-scope:SCOPE_EVAL_FAILED")),
            "SCOPE_EVAL_FAILED must be recorded in evidence.failed: {s_out}"
        );
        let _ = fs::remove_file(&marker);
        let (sr_rc, sr_out, sr_err) = hs.b3_with_env(
            &[
                "guard",
                "run-check",
                "--repo-root",
                &wr,
                "--namespace",
                &hs.namespace,
                "--run-id",
                &hs.run_id,
                "--resume-packet",
                "--format",
                "json",
            ],
            &[("PATH", &wrapped_path_str), ("B3_HOME", &bh_str)],
            &[],
        );
        assert_eq!(sr_rc, 2, "{sr_out}\n{sr_err}");
        let sr_j = b3::json::parse_json_strict(&sr_out).expect("valid scope-fail resume json");
        assert!(
            !json_str_array(&sr_j, "verified_receipts")
                .iter()
                .any(|s| s.starts_with("review-ledger:PASS")),
            "SCOPE_EVAL_FAILED resume verified_receipts must omit review-ledger:PASS: {sr_out}"
        );
        assert!(
            json_str_array(&sr_j, "evidence_attention")
                .iter()
                .any(|s| s.contains("review-scope:SCOPE_EVAL_FAILED")),
            "SCOPE_EVAL_FAILED resume evidence_attention must report SCOPE_EVAL_FAILED: {sr_out}"
        );
    }

    // Re-verify valid independent HIGH positive control remains unaffected.
    hs.write_progress(&ok_prog);
    let (re_ok_rc, re_ok_j, re_ok_raw) = hs.run_check_json(&[]);
    assert_eq!(re_ok_rc, 0, "{re_ok_raw}");
    assert_eq!(
        re_ok_j
            .get("governance")
            .and_then(|g| g.get("editorial_authority"))
            .and_then(|v| v.as_str()),
        Some("LEDGER_PASS"),
        "{re_ok_raw}"
    );
    assert_eq!(
        re_ok_j
            .get("governance")
            .and_then(|g| g.get("release"))
            .and_then(|v| v.as_str()),
        Some("CANDIDATE_READY"),
        "{re_ok_raw}"
    );
    assert!(
        check_ev_list(&re_ok_j, "valid")
            .iter()
            .any(|s| s.starts_with("review-ledger:PASS")),
        "{re_ok_raw}"
    );

    // R3-02: Non-finalizing run (run_status=running + unfinished T002) with an otherwise valid
    // independent ledger must suppress LEDGER_PASS and review-ledger:PASS when run_base_sha is
    // missing or invalid across both run-check and resume-packet.
    let plan_two = concat!(
        "# High Risk Plan\n- plan_id: test-plan\n- version: 1\n\n## Size and split check\n- estimate: S (~2f,~10L,1a)\n- risk: HIGH\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: docs/note.md\n- acceptance_criteria:\n  - AC1: doc\n- verification: echo ok\n\n",
        "### T002\n- depends_on: []\n- scope: docs/todo.md\n- acceptance_criteria:\n  - AC1: complete second note\n- verification: echo ok\n",
    );
    hs.write_plan(plan_two);
    let fp2 = hs.task_fp("T002");
    let running_prog = format!(
        "{}{}",
        ok_prog.replace("- run_status: PASS", "- run_status: running"),
        pending_row("T002", &wr, &base, "docs/todo.md", &fp2),
    );
    // Non-finalizing positive control with valid run_base_sha preserves valid ledger reporting.
    hs.write_progress(&running_prog);
    let (nf_ok_rc, nf_ok_j, nf_ok_raw) = hs.run_check_json(&[]);
    assert_eq!(
        nf_ok_rc, 0,
        "non-finalizing valid base must pass: {nf_ok_raw}"
    );
    assert!(
        json_str_array(&nf_ok_j, "eligible_candidates")
            .iter()
            .any(|t| t == "T002"),
        "T002 must remain eligible (confirming non-finalizing): {nf_ok_raw}"
    );
    assert_eq!(
        nf_ok_j
            .get("governance")
            .and_then(|g| g.get("editorial_authority"))
            .and_then(|v| v.as_str()),
        Some("LEDGER_PASS"),
        "non-finalizing valid base with valid ledger must preserve LEDGER_PASS: {nf_ok_raw}"
    );
    assert!(
        check_ev_list(&nf_ok_j, "valid")
            .iter()
            .any(|s| s.starts_with("review-ledger:PASS")),
        "non-finalizing valid base must keep review-ledger:PASS: {nf_ok_raw}"
    );

    for bad_base in ["", "not-a-sha"] {
        hs.write_progress(&running_prog.replace(
            &format!("- run_base_sha: {base}"),
            &format!("- run_base_sha: {bad_base}"),
        ));
        let (nb_rc, nb_j, nb_raw) = hs.run_check_json(&[]);
        assert_eq!(
            nb_rc, 2,
            "non-finalizing bad run_base_sha={bad_base:?}: {nb_raw}"
        );
        let nb_gov = nb_j.get("governance").expect("governance object");
        assert_eq!(
            nb_gov.get("editorial_authority").and_then(|v| v.as_str()),
            Some("INCOMPLETE"),
            "non-finalizing bad run_base_sha={bad_base:?} must emit INCOMPLETE, not LEDGER_PASS: {nb_raw}"
        );
        assert_eq!(
            nb_gov.get("release").and_then(|v| v.as_str()),
            Some("NOT_READY"),
            "non-finalizing bad run_base_sha={bad_base:?}: {nb_raw}"
        );
        assert!(
            !check_ev_list(&nb_j, "valid")
                .iter()
                .any(|s| s.starts_with("review-ledger:PASS")),
            "non-finalizing bad run_base_sha={bad_base:?} evidence.valid must omit review-ledger:PASS: {nb_raw}"
        );
        assert!(
            check_ev_list(&nb_j, "unproven")
                .iter()
                .any(|s| s.contains("review-scope:MISSING_RUN_BASE_SHA")),
            "non-finalizing bad run_base_sha={bad_base:?} must report MISSING_RUN_BASE_SHA: {nb_raw}"
        );
        let (nbr_rc, nbr_out, nbr_err) = hs.b3(&[
            "guard",
            "run-check",
            "--repo-root",
            &wr,
            "--namespace",
            &hs.namespace,
            "--run-id",
            &hs.run_id,
            "--resume-packet",
            "--format",
            "json",
        ]);
        assert_eq!(nbr_rc, 2, "{nbr_out}\n{nbr_err}");
        let nbr_j = b3::json::parse_json_strict(&nbr_out).expect("valid resume json");
        assert!(
            !json_str_array(&nbr_j, "verified_receipts")
                .iter()
                .any(|s| s.starts_with("review-ledger:PASS")),
            "non-finalizing bad run_base_sha={bad_base:?} resume verified_receipts must omit review-ledger:PASS: {nbr_out}"
        );
        assert!(
            json_str_array(&nbr_j, "evidence_attention")
                .iter()
                .any(|s| s.contains("review-scope:MISSING_RUN_BASE_SHA")),
            "non-finalizing bad run_base_sha={bad_base:?} resume evidence_attention must report MISSING_RUN_BASE_SHA: {nbr_out}"
        );
    }
}

#[test]
fn v293_prc_cross_consumer_lifecycle_consistency() {
    // 1. A -> B -> C invalidation preserves independent D across run-check, resume-packet, and --accept-result.
    let hs = RunHarness::new("prc-xconsumer-chain", "ship");
    for f in ["src/a.txt", "src/b.txt", "src/c.txt", "src/d.txt"] {
        write_lf(&hs.repo.join(f), "v1\n");
    }
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed abcd"]);
    let base = hs.head_sha();
    let plan = concat!(
        "# Chain Plan\n- plan_id: test-plan\n- version: 1\n- risk: LOW\n- size: S\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: src/a.txt\n- acceptance_criteria:\n  - AC1: a\n- verification: echo ok\n\n",
        "### T002\n- depends_on: [T001]\n- scope: src/b.txt\n- acceptance_criteria:\n  - AC1: b\n- verification: echo ok\n\n",
        "### T003\n- depends_on: [T002]\n- scope: src/c.txt\n- acceptance_criteria:\n  - AC1: c\n- verification: echo ok\n\n",
        "### T004\n- depends_on: []\n- scope: src/d.txt\n- acceptance_criteria:\n  - AC1: d\n- verification: echo ok\n",
    );
    hs.write_plan(plan);
    let wr = hs.repo_str();
    let fp1 = hs.task_fp("T001");
    let fp2 = hs.task_fp("T002");
    let fp3 = hs.task_fp("T003");
    let fp4 = hs.task_fp("T004");
    let c1 = hs.commit_file("src/a.txt", "a2\n", "T001");
    assert_eq!(hs.verify_task(&hs.repo, "T001", ok_cmd(), "src/a.txt").0, 0);
    let c2 = hs.commit_file("src/b.txt", "b2\n", "T002");
    assert_eq!(hs.verify_task(&hs.repo, "T002", ok_cmd(), "src/b.txt").0, 0);
    let c3 = hs.commit_file("src/c.txt", "c2\n", "T003");
    assert_eq!(hs.verify_task(&hs.repo, "T003", ok_cmd(), "src/c.txt").0, 0);
    let hdr = hs.progress_header(&base, "1");
    hs.write_progress(&format!(
        "{hdr}{}{}{}{}",
        done_row(
            "T001",
            &wr,
            &base,
            "src/a.txt",
            &c1,
            &hs.receipt_path("T001"),
            &fp1,
            "w1"
        ),
        done_row(
            "T002",
            &wr,
            &base,
            "src/b.txt",
            &c2,
            &hs.receipt_path("T002"),
            &fp2,
            "w2"
        ),
        done_row(
            "T003",
            &wr,
            &base,
            "src/c.txt",
            &c3,
            &hs.receipt_path("T003"),
            &fp3,
            "w3"
        ),
        pending_row("T004", &wr, &base, "src/d.txt", &fp4),
    ));

    // Mutate T001 contract -> T001 invalidated, T002/T003 transitively blocked, T004 still eligible.
    hs.write_plan(&plan.replace("AC1: a", "AC1: a-v2"));
    let (rc_chk, j_chk, raw_chk) = hs.run_check_json(&[]);
    assert_eq!(rc_chk, 2, "{raw_chk}");
    let elig = json_str_array(&j_chk, "eligible_candidates");
    assert!(
        elig.iter().any(|t| t == "T004"),
        "independent T004 must remain eligible: {raw_chk}"
    );
    assert!(
        !elig.iter().any(|t| t == "T002" || t == "T003"),
        "T002/T003 must not be eligible: {raw_chk}"
    );
    let trans = json_str_array(&j_chk, "affected_transitive_deps");
    assert!(
        trans.iter().any(|t| t.starts_with("T002:"))
            && trans.iter().any(|t| t.starts_with("T003:")),
        "expected T002 & T003 in affected_transitive_deps: {raw_chk}"
    );

    // resume-packet agrees with run-check on eligible T004 (excluding T001/T002/T003) and attention status (F05.3).
    let (rc_res, o_res, e_res) = hs.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
        "--resume-packet",
        "--format",
        "json",
    ]);
    assert_eq!(rc_res, 2, "{o_res}\n{e_res}");
    let j_res = b3::json::parse_json_strict(&o_res).expect("valid resume-packet json");
    let res_elig = json_str_array(&j_res, "eligible");
    assert!(
        res_elig.iter().any(|t| t == "T004")
            && !res_elig
                .iter()
                .any(|t| t == "T001" || t == "T002" || t == "T003"),
        "resume-packet eligible must contain only T004: {o_res}"
    );

    // Valid --accept-result positive control followed by specific TASK_INVALIDATED rejection (F05.1).
    let hs_acc = RunHarness::new("prc-xconsumer-accept", "ship");
    write_lf(&hs_acc.repo.join("src/a.txt"), "v1\n");
    git_in(&hs_acc.repo, &["add", "src/a.txt"]);
    git_in(&hs_acc.repo, &["commit", "-qm", "seed a"]);
    let b_acc = hs_acc.head_sha();
    let plan_acc = concat!(
        "# Accept Plan\n- plan_id: test-plan\n- version: 1\n- risk: LOW\n- size: S\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: src/a.txt\n- acceptance_criteria:\n  - AC1: v1\n- verification: echo ok\n",
    );
    hs_acc.write_plan(plan_acc);
    let wr_acc = hs_acc.repo_str();
    let fp_acc = hs_acc.task_fp("T001");
    let hdr_acc = hs_acc.progress_header(&b_acc, "1");
    hs_acc.write_progress(&format!(
        "{hdr_acc}{}",
        pending_row("T001", &wr_acc, &b_acc, "src/a.txt", &fp_acc)
    ));
    let (da_rc, da_out, da_err) = hs_acc.dispatch_record(
        "T001",
        "w1",
        "1",
        &fp_acc,
        "SHARED_DISJOINT_WRITES",
        &hs_acc.repo,
        "src/a.txt",
        "",
    );
    assert_eq!(da_rc, 0, "{da_out}\n{da_err}");
    hs_acc.write_progress(&format!(
        "{hdr_acc}{}",
        progress_row(
            "T001",
            "in_progress",
            "SHARED_DISJOINT_WRITES",
            &wr_acc,
            &b_acc,
            "src/a.txt",
            "none",
            "pending",
            "pending",
            "pending",
            &fp_acc,
            "w1",
            "1",
            &fp_acc,
        )
    ));
    let acc_spec = format!(
        "run_id={},task=T001,agent=w1,attempt_id=T001#1,version=1,fp={fp_acc},mode=SHARED_DISJOINT_WRITES,worker_root={wr_acc}",
        hs_acc.run_id
    );
    let (ok_acc_rc, ok_acc_j, ok_acc_raw) =
        hs_acc.run_check_json(&["--accept-result", &acc_spec, "--host-workers", "w1=exited"]);
    assert_eq!(
        ok_acc_rc, 0,
        "positive control --accept-result must succeed: {ok_acc_raw}"
    );
    assert_eq!(
        ok_acc_j.get("result_acceptance").and_then(|v| v.as_str()),
        Some("RESULT_ACCEPT"),
        "{ok_acc_raw}"
    );
    // Invalidate T001 contract and verify the exact same --accept-result spec fails specifically with TASK_INVALIDATED.
    let prog_path = hs_acc.run_dir.join("progress.md");
    let prog_before = fs::read(&prog_path).unwrap();
    hs_acc.write_plan(&plan_acc.replace("AC1: v1", "AC1: v2"));
    let (rej_acc_rc, rej_acc_j, rej_acc_raw) =
        hs_acc.run_check_json(&["--accept-result", &acc_spec, "--host-workers", "w1=exited"]);
    assert_eq!(rej_acc_rc, 2, "{rej_acc_raw}");
    assert!(
        rej_acc_j
            .get("result_acceptance")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s.starts_with("RESULT_REJECT:TASK_INVALIDATED")),
        "expected specific RESULT_REJECT:TASK_INVALIDATED: {rej_acc_raw}"
    );
    assert_eq!(
        fs::read(&prog_path).unwrap(),
        prog_before,
        "rejected --accept-result must not mutate progress.md"
    );

    // 2. SINGLE_AGENT_LIMIT blocks HIGH declared risk across run-check, review-ledger, and authorized merge-policy-check (F05.2).
    let hs_hi = RunHarness::new("prc-xconsumer-sal", "ship");
    write_lf(
        &hs_hi.repo.join(".b3/policy.toml"),
        "auto_merge = \"authorized\"\nauto_merge_max_risk = \"HIGH\"\nrequire_ci = false\nrequire_review = true\nallowed_target_branches = [\"main\"]\n",
    );
    git_in(&hs_hi.repo, &["add", ".b3/policy.toml"]);
    git_in(
        &hs_hi.repo,
        &["commit", "-qm", "authorize merge policy on main"],
    );
    let b_hi = hs_hi.head_sha();
    git_in(&hs_hi.repo, &["checkout", "-qb", "feat/sal"]);
    let plan_hi = concat!(
        "# High Risk SAL\n- plan_id: test-plan\n- version: 1\n\n## Size and split check\n- estimate: XS (~1f,~2L,1a)\n- risk: HIGH\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: docs/sal.md\n- acceptance_criteria:\n  - AC1: doc\n- verification: echo ok\n",
    );
    hs_hi.write_plan(plan_hi);
    let c_hi = hs_hi.commit_file("docs/sal.md", "sal\n", "T001");
    assert_eq!(
        hs_hi
            .verify_task(&hs_hi.repo, "T001", ok_cmd(), "docs/sal.md")
            .0,
        0
    );
    let wr_hi = hs_hi.repo_str();
    let fp_hi = hs_hi.task_fp("T001");
    let hdr_hi = hs_hi
        .progress_header(&b_hi, "1")
        .replace("- run_status: running", "- run_status: PASS");
    hs_hi.write_progress(&format!(
        "{hdr_hi}{}",
        done_row(
            "T001",
            &wr_hi,
            &b_hi,
            "docs/sal.md",
            &c_hi,
            &hs_hi.receipt_path("T001"),
            &fp_hi,
            "w1"
        )
    ));
    let led_hi = hs_hi.run_dir.join("review-loop/final/ledger.md");
    let led_hi_str = led_hi.to_string_lossy().into_owned();
    let (li_rc, li_out, li_err) = hs_hi.b3(&[
        "guard",
        "review-ledger",
        "--action",
        "init",
        "--repo-root",
        &wr_hi,
        "--ledger-path",
        &led_hi_str,
        "--base-sha",
        &b_hi,
        "--max-passes",
        "5",
        "--review-independence",
        "SINGLE_AGENT_LIMIT",
    ]);
    assert_eq!(li_rc, 0, "{li_out}\n{li_err}");
    let (lu_rc, lu_out, lu_err) = hs_hi.b3(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--repo-root",
        &wr_hi,
        "--ledger-path",
        &led_hi_str,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--findings",
        "none",
        "--cross-unit-status",
        "REVIEWED",
        "--review-independence",
        "SINGLE_AGENT_LIMIT",
    ]);
    assert_eq!(lu_rc, 0, "{lu_out}\n{lu_err}");
    let (rc_sal, j_sal, raw_sal) = hs_hi.run_check_json(&[]);
    assert_eq!(
        rc_sal, 2,
        "SINGLE_AGENT_LIMIT must block HIGH declared risk: {raw_sal}"
    );
    assert_eq!(
        j_sal
            .get("governance")
            .and_then(|g| g.get("editorial_authority"))
            .and_then(|v| v.as_str()),
        Some("LEDGER_SINGLE_AGENT_LIMIT"),
        "expected LEDGER_SINGLE_AGENT_LIMIT: {raw_sal}"
    );
    let (rc_rl, o_rl, e_rl) = hs_hi.b3(&[
        "guard",
        "review-ledger",
        "--action",
        "check",
        "--repo-root",
        &wr_hi,
        "--ledger-path",
        &led_hi_str,
    ]);
    assert_eq!(
        rc_rl, 0,
        "review-ledger check should report PASS(indep=SINGLE_AGENT_LIMIT): {o_rl}\n{e_rl}"
    );
    assert!(
        o_rl.contains("review_independence=SINGLE_AGENT_LIMIT"),
        "expected review_independence=SINGLE_AGENT_LIMIT from review-ledger check: {o_rl}\n{e_rl}"
    );
    // Negative control: SINGLE_AGENT_LIMIT must be rejected specifically by the merge independence gate.
    let (rc_mp, o_mp, e_mp) = hs_hi.b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        &wr_hi,
        "--ledger-path",
        &led_hi_str,
        "--target-ref",
        "refs/heads/main",
        "--local-only",
    ]);
    assert_eq!(
        rc_mp, 1,
        "merge-policy-check must block SINGLE_AGENT_LIMIT: {o_mp}\n{e_mp}"
    );
    assert!(
        format!("{o_mp}\n{e_mp}").contains("MERGE_BLOCKED: single_agent_limit"),
        "expected MERGE_BLOCKED: single_agent_limit: {o_mp}\n{e_mp}"
    );
    // Positive control: identical authorized merge-policy check on a fresh INDEPENDENT ledger.
    fs::remove_file(&led_hi).unwrap();
    let (li2_rc, li2_out, li2_err) = hs_hi.b3(&[
        "guard",
        "review-ledger",
        "--action",
        "init",
        "--repo-root",
        &wr_hi,
        "--ledger-path",
        &led_hi_str,
        "--base-sha",
        &b_hi,
        "--max-passes",
        "5",
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(li2_rc, 0, "{li2_out}\n{li2_err}");
    let (lu2_rc, lu2_out, lu2_err) = hs_hi.b3(&[
        "guard",
        "review-ledger",
        "--action",
        "update",
        "--repo-root",
        &wr_hi,
        "--ledger-path",
        &led_hi_str,
        "--unit-id",
        "U01",
        "--status",
        "REVIEWED",
        "--findings",
        "none",
        "--cross-unit-status",
        "REVIEWED",
        "--review-independence",
        "INDEPENDENT",
    ]);
    assert_eq!(lu2_rc, 0, "{lu2_out}\n{lu2_err}");
    let (rc_mp_ok, o_mp_ok, e_mp_ok) = hs_hi.b3(&[
        "guard",
        "merge-policy-check",
        "--repo-root",
        &wr_hi,
        "--ledger-path",
        &led_hi_str,
        "--target-ref",
        "refs/heads/main",
        "--local-only",
    ]);
    assert_eq!(
        rc_mp_ok, 2,
        "independent ledger positive control must pass independence gate and emit LOCAL_ELIGIBLE_ONLY: {o_mp_ok}\n{e_mp_ok}"
    );
    assert!(
        o_mp_ok.contains("LOCAL_ELIGIBLE_ONLY: engineering_ready=true auto_merge=authorized"),
        "expected LOCAL_ELIGIBLE_ONLY: engineering_ready=true auto_merge=authorized for INDEPENDENT control: {o_mp_ok}\n{e_mp_ok}"
    );

    // 3. Stale ledger (head_sha != live_head) must report editorial_authority=STALE, never LEDGER_PASS (Finding 1).
    let hs_st = RunHarness::new("prc-xconsumer-stale-led", "ship");
    let b_st = hs_st.head_sha();
    let plan_st = concat!(
        "# Low Risk Stale Ledger\n- plan_id: test-plan\n- version: 1\n\n## Size and split check\n- estimate: XS (~1f,~2L,1a)\n- risk: LOW\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: docs/st.md\n- acceptance_criteria:\n  - AC1: doc\n- verification: echo ok\n",
    );
    hs_st.write_plan(plan_st);
    let c_st = hs_st.commit_file("docs/st.md", "v1\n", "T001");
    assert_eq!(
        hs_st
            .verify_task(&hs_st.repo, "T001", ok_cmd(), "docs/st.md")
            .0,
        0
    );
    let wr_st = hs_st.repo_str();
    let fp_st = hs_st.task_fp("T001");
    let hdr_st = hs_st
        .progress_header(&b_st, "1")
        .replace("- run_status: running", "- run_status: PASS");
    hs_st.write_progress(&format!(
        "{hdr_st}{}",
        done_row(
            "T001",
            &wr_st,
            &b_st,
            "docs/st.md",
            &c_st,
            &hs_st.receipt_path("T001"),
            &fp_st,
            "w1",
        )
    ));
    let led_st = hs_st.run_dir.join("review-loop/final/ledger.md");
    let led_st_str = led_st.to_string_lossy().into_owned();
    assert_eq!(
        hs_st
            .b3(&[
                "guard",
                "review-ledger",
                "--action",
                "init",
                "--repo-root",
                &wr_st,
                "--ledger-path",
                &led_st_str,
                "--base-sha",
                &b_st,
                "--max-passes",
                "5",
                "--review-independence",
                "INDEPENDENT",
            ])
            .0,
        0
    );
    assert_eq!(
        hs_st
            .b3(&[
                "guard",
                "review-ledger",
                "--action",
                "update",
                "--repo-root",
                &wr_st,
                "--ledger-path",
                &led_st_str,
                "--unit-id",
                "U01",
                "--status",
                "REVIEWED",
                "--findings",
                "none",
                "--cross-unit-status",
                "REVIEWED",
                "--review-independence",
                "INDEPENDENT",
            ])
            .0,
        0
    );
    // Advance live HEAD after ledger was recorded so li.head_sha != live_head.
    let _c_st2 = hs_st.commit_file("docs/other.md", "advance\n", "advance head");
    let (rc_st, j_st, raw_st) = hs_st.run_check_json(&[]);
    assert_eq!(rc_st, 2, "stale ledger must block completion: {raw_st}");
    assert_eq!(
        j_st.get("governance")
            .and_then(|g| g.get("editorial_authority"))
            .and_then(|v| v.as_str()),
        Some("STALE"),
        "stale ledger with head_sha != live_head must emit editorial_authority=STALE: {raw_st}"
    );
}

#[test]
fn v293_prc_r1_f01_incomplete_checkpoint_compatibility() {
    let hs = RunHarness::new("prc-r1-f01-inc", "ship");
    let base = hs.head_sha();
    let plan = concat!(
        "# F01 Plan\n- plan_id: test-plan\n- version: 1\n- risk: LOW\n- size: S\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: src/f1.txt\n- acceptance_criteria:\n  - AC1: f1\n- verification: echo ok\n\n",
        "### T002\n- depends_on: [T001]\n- scope: src/f2.txt\n- acceptance_criteria:\n  - AC1: f2\n- verification: echo ok\n\n",
        "### T003\n- depends_on: []\n- scope: src/f3.txt\n- acceptance_criteria:\n  - AC1: f3\n- verification: echo ok\n",
    );
    hs.write_plan(plan);
    let wr = hs.repo_str();
    let fp1 = hs.task_fp("T001");
    let fp2 = hs.task_fp("T002");
    let fp3 = hs.task_fp("T003");
    let hdr = hs.progress_header(&base, "1");

    // 1. status=incomplete, integration=pending must parse cleanly (not malformed),
    //    never count as verified/completed, keep dependent T002 blocked, and allow resume/dispatch/accept.
    let inc_row = progress_row(
        "T001",
        "incomplete",
        "SHARED_DISJOINT_WRITES",
        &wr,
        &base,
        "src/f1.txt",
        "none",
        "pending",
        "pending",
        "pending",
        &fp1,
        "",
        "",
        "",
    );
    hs.write_progress(&format!(
        "{hdr}{inc_row}{}{}",
        pending_row("T002", &wr, &base, "src/f2.txt", &fp2),
        pending_row("T003", &wr, &base, "src/f3.txt", &fp3),
    ));
    let (rc, j, raw) = hs.run_check_json(&[]);
    assert_eq!(rc, 0, "incomplete checkpoint must return RUN_OK: {raw}");
    assert_eq!(j.get("status").and_then(|v| v.as_str()), Some("RUN_OK"));
    assert!(
        json_str_array(&j, "malformed_reasons").is_empty(),
        "incomplete must not be malformed: {raw}"
    );
    assert!(
        !json_str_array(&j, "valid_completed_work")
            .iter()
            .any(|t| t == "T001"),
        "incomplete must never count as completed: {raw}"
    );
    let elig = json_str_array(&j, "eligible_candidates");
    assert!(
        elig.iter().any(|t| t == "T001")
            && elig.iter().any(|t| t == "T003")
            && !elig.iter().any(|t| t == "T002"),
        "incomplete T001 and independent T003 must be eligible while dependent T002 waits: {raw}"
    );

    // --packet T001 and --resume-packet --format json
    let (pkt_rc, pkt_out, pkt_err) = hs.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
        "--packet",
        "T001",
    ]);
    assert_eq!(pkt_rc, 0, "{pkt_out}\n{pkt_err}");
    let (res_rc, res_out, res_err) = hs.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
        "--resume-packet",
        "--format",
        "json",
    ]);
    assert_eq!(res_rc, 0, "{res_out}\n{res_err}");
    let res_j = b3::json::parse_json_strict(&res_out).expect("valid resume json");
    assert!(
        json_str_array(&res_j, "eligible")
            .iter()
            .any(|t| t == "T001"),
        "resume-packet must list incomplete T001 as eligible: {res_out}"
    );

    // dispatch record and --accept-result succeed on incomplete T001
    let (d_rc, d_out, d_err) = hs.dispatch_record(
        "T001",
        "w1",
        "1",
        &fp1,
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(d_rc, 0, "{d_out}\n{d_err}");
    let spec = format!(
        "run_id={},task=T001,agent=w1,attempt_id=T001#1,version=1,fp={fp1},mode=SHARED_DISJOINT_WRITES,worker_root={wr}",
        hs.run_id
    );
    let (a_rc, a_j, a_raw) =
        hs.run_check_json(&["--accept-result", &spec, "--host-workers", "w1=exited"]);
    assert_eq!(a_rc, 0, "{a_raw}");
    assert_eq!(
        a_j.get("result_acceptance").and_then(|v| v.as_str()),
        Some("RESULT_ACCEPT"),
        "{a_raw}"
    );

    // 2. Contradictory negative control: incomplete + integrated must never count as valid/completed.
    let c1 = hs.commit_file("src/f1.txt", "f1\n", "T001");
    assert_eq!(
        hs.verify_task(&hs.repo, "T001", ok_cmd(), "src/f1.txt").0,
        0
    );
    hs.write_progress(&format!(
        "{hdr}{}{}{}",
        progress_row(
            "T001",
            "incomplete",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &base,
            "src/f1.txt",
            &c1,
            &hs.receipt_path("T001"),
            "pass",
            "integrated",
            &fp1,
            "w1",
            "1",
            &fp1,
        ),
        pending_row("T002", &wr, &base, "src/f2.txt", &fp2),
        pending_row("T003", &wr, &base, "src/f3.txt", &fp3),
    ));
    let (bad_rc, bad_j, bad_raw) = hs.run_check_json(&[]);
    assert_eq!(bad_rc, 2, "{bad_raw}");
    assert!(
        !json_str_array(&bad_j, "valid_completed_work")
            .iter()
            .any(|t| t == "T001"),
        "incomplete+integrated must never enter valid_completed_work: {bad_raw}"
    );
    assert!(
        json_str_array(&bad_j, "stale_or_unproven_work")
            .iter()
            .any(|s| s.contains("CONTRADICTORY_INCOMPLETE_WITH_OUTPUT")),
        "expected CONTRADICTORY_INCOMPLETE_WITH_OUTPUT: {bad_raw}"
    );
}

#[test]
fn v293_prc_r1_f02_legacy_completed_omitted_integration_worktree_cleanup() {
    let hs = RunHarness::new("prc-r1-f02-wt", "ship");
    let base = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base);
    let wt_tmp = TempDirGuard::new("prc-r1-f02-iso");
    let iso_path = wt_tmp.path.join("wt");
    let iso_str = iso_path.to_string_lossy().into_owned();
    git_in(
        &hs.repo,
        &["worktree", "add", "-qb", "iso-f02", &iso_str, &base],
    );
    // Create unmerged commit on linked worktree, then reset linked worktree HEAD back to base
    // so checkout is clean and HEAD is an integrated ancestor while task commit is outside parent ancestry.
    fs::create_dir_all(iso_path.join("src")).unwrap();
    write_lf(&iso_path.join("src/f1.txt"), "unmerged isolated\n");
    git_in(&iso_path, &["add", "src/f1.txt"]);
    git_in(&iso_path, &["commit", "-qm", "T001 unmerged"]);
    let unmerged_sha = git_in(&iso_path, &["rev-parse", "HEAD"]);
    git_in(&iso_path, &["reset", "--hard", &base]);

    let wr = hs.repo_str();
    let legacy_hdr = format!(
        "# Progress\n- plan_id: test-plan\n- run_id: {}\n- run_base_sha: {base}\n- plan_version: 1\n- run_status: running\n- product_root: {wr}\n\n## Tasks\n| id | status | mode | worker_root | base_sha | scope | commit_shas | verify_receipt | review_status | spec_fingerprint | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n",
        hs.run_id
    );
    let legacy_row = |commit: &str| {
        format!(
            "| T001 | completed | ISOLATED_WRITES | {iso_str} | {base} | src/f1.txt | {commit} | pending | pass | {} | w-iso | 1 | {} |\n",
            fps["T001"], fps["T001"]
        )
    };
    let find_iso_cleanup = |json: &b3::json::JsonValue, raw: &str| -> bool {
        json.get("worktrees")
            .or_else(|| json.get("entries"))
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter().find(|w| {
                    w.get("root")
                        .and_then(|r| r.as_str())
                        .is_some_and(|r| r.ends_with("/wt") || r == iso_str)
                })
            })
            .and_then(|w| w.get("cleanup_candidate"))
            .and_then(|v| v.as_bool())
            .unwrap_or_else(|| {
                panic!("linked worktree entry with cleanup_candidate missing in: {raw}")
            })
    };

    // 1. Legacy completed checkpoint omitting integration column with unmerged task commit.
    hs.write_progress(&format!("{legacy_hdr}{}", legacy_row(&unmerged_sha)));
    let (_, j_rc, raw_rc) = hs.run_check_json(&[]);
    assert!(
        !find_iso_cleanup(&j_rc, &raw_rc),
        "scoped run-check must NOT mark linked worktree cleanup_candidate=true with unmerged legacy commit: {raw_rc}"
    );
    let (wh_sc_rc, wh_sc_out, wh_sc_err) = hs.b3(&[
        "guard",
        "check-worktree",
        "--health",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
        "--format",
        "json",
    ]);
    assert!(wh_sc_rc == 0 || wh_sc_rc == 2, "{wh_sc_out}\n{wh_sc_err}");
    let wh_sc_j = b3::json::parse_json_strict(&wh_sc_out).expect("scoped worktree json");
    assert!(
        !find_iso_cleanup(&wh_sc_j, &wh_sc_out),
        "scoped worktree --health must keep cleanup_candidate=false: {wh_sc_out}"
    );
    // Repo-wide inspection (no active research-ship run -> resolve_run_target returns None)
    // genuinely exercises collect_repo_wide_active_worktree_hints with is_target=false on the ship run.
    let (wh_rw_rc, wh_rw_out, wh_rw_err) = hs.b3(&[
        "guard",
        "check-worktree",
        "--health",
        "--repo-root",
        &wr,
        "--namespace",
        "research-ship",
        "--format",
        "json",
    ]);
    assert!(wh_rw_rc == 0 || wh_rw_rc == 2, "{wh_rw_out}\n{wh_rw_err}");
    let wh_rw_j = b3::json::parse_json_strict(&wh_rw_out).expect("repo-wide worktree json");
    assert!(
        !find_iso_cleanup(&wh_rw_j, &wh_rw_out),
        "repo-wide worktree --health must keep cleanup_candidate=false: {wh_rw_out}"
    );

    // 2. Also fail closed when isolated legacy completed row omits commit_shas (`none`).
    hs.write_progress(&format!("{legacy_hdr}{}", legacy_row("none")));
    let (wh_no_rc, wh_no_out, wh_no_err) = hs.b3(&[
        "guard",
        "check-worktree",
        "--health",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
        "--format",
        "json",
    ]);
    assert!(wh_no_rc == 0 || wh_no_rc == 2, "{wh_no_out}\n{wh_no_err}");
    let wh_no_j = b3::json::parse_json_strict(&wh_no_out).expect("no-commit worktree json");
    assert!(
        !find_iso_cleanup(&wh_no_j, &wh_no_out),
        "isolated legacy completed row with commit_shas=none must keep cleanup_candidate=false: {wh_no_out}"
    );

    // 3. Repo-wide inspection on a PASS idle run still catches unmerged legacy commit.
    let pass_hdr = legacy_hdr.replace("- run_status: running", "- run_status: PASS");
    hs.write_progress(&format!("{pass_hdr}{}", legacy_row(&unmerged_sha)));
    let (wh_pass_bad_rc, wh_pass_bad_out, wh_pass_bad_err) = hs.b3(&[
        "guard",
        "check-worktree",
        "--health",
        "--repo-root",
        &wr,
        "--namespace",
        "research-ship",
        "--format",
        "json",
    ]);
    assert!(
        wh_pass_bad_rc == 0 || wh_pass_bad_rc == 2,
        "{wh_pass_bad_out}\n{wh_pass_bad_err}"
    );
    let wh_pass_bad_j = b3::json::parse_json_strict(&wh_pass_bad_out).expect("pass bad wt json");
    assert!(
        !find_iso_cleanup(&wh_pass_bad_j, &wh_pass_bad_out),
        "repo-wide worktree --health on PASS idle run must still catch unmerged legacy commit: {wh_pass_bad_out}"
    );

    // 4. Positive control: merge commit into parent HEAD -> cleanup_candidate=true in scoped and repo-wide checks.
    git_in(&hs.repo, &["merge", "--ff-only", &unmerged_sha]);
    let (wh_ok_sc_rc, wh_ok_sc_out, wh_ok_sc_err) = hs.b3(&[
        "guard",
        "check-worktree",
        "--health",
        "--repo-root",
        &wr,
        "--namespace",
        &hs.namespace,
        "--run-id",
        &hs.run_id,
        "--format",
        "json",
    ]);
    assert!(
        wh_ok_sc_rc == 0 || wh_ok_sc_rc == 2,
        "{wh_ok_sc_out}\n{wh_ok_sc_err}"
    );
    let wh_ok_sc_j = b3::json::parse_json_strict(&wh_ok_sc_out).expect("ok scoped wt json");
    assert!(
        find_iso_cleanup(&wh_ok_sc_j, &wh_ok_sc_out),
        "genuinely integrated linked worktree must be cleanup_candidate=true (scoped): {wh_ok_sc_out}"
    );
    let (wh_ok_rw_rc, wh_ok_rw_out, wh_ok_rw_err) = hs.b3(&[
        "guard",
        "check-worktree",
        "--health",
        "--repo-root",
        &wr,
        "--namespace",
        "research-ship",
        "--format",
        "json",
    ]);
    assert!(
        wh_ok_rw_rc == 0 || wh_ok_rw_rc == 2,
        "{wh_ok_rw_out}\n{wh_ok_rw_err}"
    );
    let wh_ok_rw_j = b3::json::parse_json_strict(&wh_ok_rw_out).expect("ok repo-wide wt json");
    assert!(
        find_iso_cleanup(&wh_ok_rw_j, &wh_ok_rw_out),
        "genuinely integrated linked worktree must be cleanup_candidate=true (repo-wide): {wh_ok_rw_out}"
    );
    let _ = git_in(&hs.repo, &["worktree", "remove", "--force", &iso_str]);

    // R3-01: Historical idle PASS run with a detached isolated worker that committed unmerged
    // work, reset HEAD to integrated base, and had its directory removed directly (preserving
    // Git worktree registration) must retain unintegrated protection and cleanup_candidate=false.
    let det_path = wt_tmp.path.join("wt-r3-01-detached");
    let det_str = det_path.to_string_lossy().replace('\\', "/");
    git_in(&hs.repo, &["worktree", "add", "--detach", &det_str, &base]);
    fs::create_dir_all(det_path.join("src")).unwrap();
    write_lf(&det_path.join("src/f2.txt"), "unmerged detached\n");
    git_in(&det_path, &["add", "src/f2.txt"]);
    git_in(&det_path, &["commit", "-qm", "T002 unmerged detached"]);
    let det_unmerged_sha = git_in(&det_path, &["rev-parse", "HEAD"]);
    git_in(&det_path, &["reset", "--hard", &base]);

    let pass_det_hdr = legacy_hdr.replace("- run_status: running", "- run_status: PASS");
    let det_row = format!(
        "| T002 | completed | ISOLATED_WRITES | {det_str} | {base} | src/f2.txt | {det_unmerged_sha} | pending | pass | {} | w-det | 1 | {} |\n",
        fps["T002"], fps["T002"]
    );
    hs.write_progress(&format!("{pass_det_hdr}{det_row}"));
    // Remove directory directly without `git worktree remove`, keeping Git registration intact.
    fs::remove_dir_all(&det_path).expect("remove detached worktree directory directly");

    let (det_rc, det_out, det_err) = hs.b3(&[
        "guard",
        "check-worktree",
        "--health",
        "--repo-root",
        &wr,
        "--namespace",
        "research-ship",
        "--format",
        "json",
    ]);
    assert!(det_rc == 0 || det_rc == 2, "{det_out}\n{det_err}");
    let det_j = b3::json::parse_json_strict(&det_out).expect("r3-01 worktree health json");
    let det_entry = det_j
        .get("entries")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter().find(|e| {
                e.get("root")
                    .and_then(|v| v.as_str())
                    .is_some_and(|r| r.ends_with("wt-r3-01-detached"))
            })
        })
        .unwrap_or_else(|| panic!("expected registered detached entry in report: {det_out}"));
    assert_eq!(
        det_entry.get("class").and_then(|v| v.as_str()),
        Some("orphaned_or_missing"),
        "{det_out}"
    );
    assert_eq!(
        det_entry.get("cleanup_candidate").and_then(|v| v.as_bool()),
        Some(false),
        "missing registered worktree with unmerged commit must keep cleanup_candidate=false: {det_out}"
    );
    let det_reasons = json_str_array(det_entry, "reasons");
    assert!(
        det_reasons.iter().any(|r| r == "unintegrated_tasks")
            && det_reasons.iter().any(|r| r == "unintegrated_task(T002)"),
        "expected unintegrated_tasks + unintegrated_task(T002) reasons: {det_out}"
    );
    let _ = git_in(&hs.repo, &["worktree", "prune"]);
}

#[test]
fn v293_prc_r2_01_historical_terminal_run_squash_merge_no_phantom_orphan() {
    let hs = RunHarness::new("prc-r2-01-squash", "ship");
    let main_br = git_in(&hs.repo, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let base = hs.head_sha();
    let wr = hs.repo_str();

    // Run A executes T001 on a feature branch using a linked isolated worktree.
    git_in(&hs.repo, &["checkout", "-b", "feat-r2-01"]);
    let wt_a = hs.tmp.path.join("wt-r2-01-a");
    let wt_a_str = wt_a.to_string_lossy().replace('\\', "/");
    git_in(&hs.repo, &["worktree", "add", "-b", "wt-a-br", &wt_a_str]);
    fs::create_dir_all(wt_a.join("src")).unwrap();
    write_lf(&wt_a.join("src/a.txt"), "run A output\n");
    git_in(&wt_a, &["add", "src/a.txt"]);
    git_in(&wt_a, &["commit", "-m", "feat: T001 in wt_a"]);
    let c_a = git_in(&wt_a, &["rev-parse", "HEAD"]);

    hs.write_plan(concat!(
        "# Run A Plan\n- plan_id: test-plan-a\n- version: 1\n- risk: LOW\n- size: XS\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: src/a.txt\n- acceptance_criteria:\n  - AC1: a\n- verification: echo ok\n",
    ));
    let fp1 = hs.task_fp("T001");
    git_in(&hs.repo, &["merge", "--ff-only", &c_a]);
    let (vrc, vout, verr) = hs.verify_task(&hs.repo, "T001", ok_cmd(), "src/a.txt");
    assert_eq!(vrc, 0, "Run A verification failed: {vout}\n{verr}");
    let hdr_a = hs
        .progress_header(&base, "1")
        .replace("plan_id: test-plan", "plan_id: test-plan-a")
        .replace("- run_status: running", "- run_status: PASS");
    hs.write_progress(&format!(
        "{hdr_a}{}",
        progress_row(
            "T001",
            "completed",
            "ISOLATED_WRITES",
            &wt_a_str,
            &base,
            "src/a.txt",
            &c_a,
            &hs.receipt_path("T001"),
            "PASS",
            "integrated",
            &fp1,
            "",
            "",
            "",
        )
    ));

    // Cleanly remove the linked worktree, squash-merge onto main, and drop the old branches
    // so c_a is no longer an ancestor of main HEAD.
    git_in(&hs.repo, &["worktree", "remove", "--force", &wt_a_str]);
    git_in(&hs.repo, &["checkout", &main_br]);
    git_in(&hs.repo, &["merge", "--squash", "feat-r2-01"]);
    git_in(&hs.repo, &["commit", "-m", "squash feat-r2-01"]);
    git_in(&hs.repo, &["branch", "-D", "feat-r2-01", "wt-a-br"]);
    let main_head = hs.head_sha();

    // Start unrelated Run B in the same repo and state_dir.
    let (run_b_id, run_b_dir) = RunHarness::create_run(&hs.repo, &hs.state_dir, "ship", "r2b");
    let plan_b = concat!(
        "# Run B Plan\n- plan_id: test-plan-b\n- version: 1\n- risk: LOW\n- size: XS\n\n## Tasks\n",
        "### T002\n- depends_on: []\n- scope: src/b.txt\n- acceptance_criteria:\n  - AC1: b\n- verification: echo ok\n",
    );
    write_lf(&run_b_dir.join("master-plan.md"), plan_b);
    let fp2 = hs.plan_fp_for(&run_b_dir.join("master-plan.md"), None, "T002");
    let hdr_b = crate::progress_header_full(
        &run_b_id,
        &wr,
        &RunHarness::common_dir_for(&hs.repo),
        &RunHarness::b3_home_str(),
        &main_br,
        "test-plan-b",
        &main_head,
        "1",
        false,
    );
    write_lf(
        &run_b_dir.join("progress.md"),
        &format!(
            "{hdr_b}{}",
            pending_row("T002", &wr, &main_head, "src/b.txt", &fp2)
        ),
    );

    let (rb_rc, rb_out, rb_err) = hs.b3(&[
        "guard",
        "run-check",
        "--repo-root",
        &wr,
        "--namespace",
        "ship",
        "--run-id",
        &run_b_id,
        "--format",
        "json",
    ]);
    assert_eq!(
        rb_rc, 0,
        "Run B must not be blocked by historical Run A: {rb_out}\n{rb_err}"
    );
    let rb_j = b3::json::parse_json_strict(&rb_out).expect("Run B json");
    assert_eq!(
        rb_j.get("status").and_then(|v| v.as_str()),
        Some("RUN_OK"),
        "{rb_out}"
    );
    assert!(
        json_str_array(&rb_j, "eligible_candidates")
            .iter()
            .any(|t| t == "T002"),
        "T002 must be eligible in Run B: {rb_out}"
    );
    let wt_entries = rb_j
        .get("worktrees")
        .and_then(|v| v.as_array())
        .unwrap_or(&[]);
    assert!(
        !wt_entries.iter().any(|e| {
            e.get("class").and_then(|v| v.as_str()) == Some("orphaned_or_missing")
                || e.get("root")
                    .and_then(|v| v.as_str())
                    .is_some_and(|r| r.contains("wt-r2-01-a"))
        }),
        "historical Run A must not emit phantom orphan in Run B: {rb_out}"
    );

    let (wh_rc, wh_out, wh_err) = hs.b3(&[
        "guard",
        "check-worktree",
        "--health",
        "--repo-root",
        &wr,
        "--namespace",
        "research-ship",
        "--format",
        "json",
    ]);
    assert_eq!(
        wh_rc, 0,
        "repo-wide worktree health must be OK: {wh_out}\n{wh_err}"
    );
    let wh_j = b3::json::parse_json_strict(&wh_out).expect("worktree health json");
    assert_eq!(
        wh_j.get("status").and_then(|v| v.as_str()),
        Some("WORKTREE_HEALTH_OK"),
        "{wh_out}"
    );
    assert_eq!(
        wh_j.get("orphaned_or_missing_count")
            .and_then(|v| v.as_i64()),
        Some(0),
        "{wh_out}"
    );
    assert_eq!(
        wh_j.get("dirty_or_unintegrated_count")
            .and_then(|v| v.as_i64()),
        Some(0),
        "{wh_out}"
    );
}

#[test]
fn v293_prc_r1_f03_dispatch_admission_blocks_failed_blocked_malformed() {
    let hs = RunHarness::new("prc-r1-f03-admit", "ship");
    let base = hs.head_sha();
    let fps = write_three_task_plan(&hs, &base);
    let wr = hs.repo_str();
    let hdr = hs.progress_header(&base, "1");

    // Seed an existing attempt so .attempt-seq == 1 and dispatches/ is non-empty.
    assert_eq!(
        hs.dispatch_record(
            "T002",
            "w-seed",
            "1",
            &fps["T002"],
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/f2.txt",
            "",
        )
        .0,
        0
    );
    assert_eq!(
        dispatch_exit_attempt(&hs, "T002", "w-seed", "T002#1", true, "completed").0,
        0
    );
    let snap_state = || -> (BTreeMap<String, Vec<u8>>, Vec<u8>) {
        let mut files = BTreeMap::new();
        for ent in fs::read_dir(hs.run_dir.join("dispatches")).unwrap() {
            let e = ent.unwrap();
            files.insert(
                e.file_name().to_string_lossy().into_owned(),
                fs::read(e.path()).unwrap(),
            );
        }
        let seq = fs::read(hs.run_dir.join(".attempt-seq")).unwrap();
        (files, seq)
    };
    let baseline = snap_state();

    for (label, status, integ, expected_tag) in [
        ("failed", "failed", "pending", "DISPATCH_BLOCKED"),
        ("blocked", "blocked", "pending", "DISPATCH_BLOCKED"),
        (
            "contradictory_incomplete_integrated",
            "incomplete",
            "integrated",
            "DISPATCH_BLOCKED",
        ),
        (
            "contradictory_pending_output_ready",
            "pending",
            "output_ready",
            "DISPATCH_BLOCKED",
        ),
        (
            "unknown_status",
            "typo_done",
            "pending",
            "DISPATCH_RECOVERY_REQUIRED",
        ),
        (
            "invalid_integration",
            "pending",
            "bogus_int",
            "DISPATCH_RECOVERY_REQUIRED",
        ),
    ] {
        hs.write_progress(&format!(
            "{hdr}{}{}{}",
            progress_row(
                "T001",
                status,
                "SHARED_DISJOINT_WRITES",
                &wr,
                &base,
                "src/f1.txt",
                "none",
                "pending",
                "pending",
                integ,
                &fps["T001"],
                "",
                "",
                "",
            ),
            pending_row("T002", &wr, &base, "src/f2.txt", &fps["T002"]),
            pending_row("T003", &wr, &base, "src/f3.txt", &fps["T003"]),
        ));
        let (rc, out, err) = hs.dispatch_record(
            "T001",
            "w1",
            "1",
            &fps["T001"],
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/f1.txt",
            "",
        );
        assert_eq!(rc, 2, "{label}: expected exit 2, got {rc}: {out}\n{err}");
        let combined = format!("{out}\n{err}");
        assert!(
            combined.contains(expected_tag),
            "{label}: expected {expected_tag}, got: {combined}"
        );
        if label.starts_with("contradictory_") {
            assert!(
                combined.contains("CONTRADICTORY_CHECKPOINT_INTEGRATION"),
                "{label}: expected CONTRADICTORY_CHECKPOINT_INTEGRATION, got: {combined}"
            );
        }
        assert_eq!(
            snap_state(),
            baseline,
            "{label}: rejected admission must leave dispatches/ and .attempt-seq unchanged"
        );
        if label == "invalid_integration" {
            let (rc_c, _j_c, raw_c) = hs.run_check_json(&[]);
            assert_eq!(rc_c, 2, "run-check must reject pending+bogus_int: {raw_c}");
            assert!(
                raw_c.contains("T001:INVALID_INTEGRATION(bogus_int)"),
                "run-check must report INVALID_INTEGRATION(bogus_int): {raw_c}"
            );
        }
    }

    // Positive control: canonical template row with blank integration cell admits dispatch.
    hs.write_progress(&format!(
        "{hdr}|T001|pending|||||||||||||||\n{}{}",
        pending_row("T002", &wr, &base, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &wr, &base, "src/f3.txt", &fps["T003"]),
    ));
    let (rc_tpl, out_tpl, err_tpl) = hs.dispatch_record(
        "T001",
        "w-tpl",
        "1",
        &fps["T001"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f1.txt",
        "",
    );
    assert_eq!(
        rc_tpl, 0,
        "canonical blank-integration pending row must admit dispatch: {out_tpl}\n{err_tpl}"
    );
    assert!(out_tpl.contains("attempt_id=T001#2"), "{out_tpl}");
    // Contradictory incomplete row against active w-tpl dispatch must fail closed in run-check
    // and dispatch recovery.
    hs.write_progress(&format!(
        "{hdr}{}{}{}",
        progress_row(
            "T001",
            "incomplete",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &base,
            "src/f1.txt",
            "none",
            "pending",
            "pending",
            "",
            &fps["T001"],
            "w-other",
            "1",
            &fps["T001"],
        ),
        pending_row("T002", &wr, &base, "src/f2.txt", &fps["T002"]),
        pending_row("T003", &wr, &base, "src/f3.txt", &fps["T003"]),
    ));
    let (rc_inc_chk, _j_inc_chk, raw_inc_chk) = hs.run_check_json(&[]);
    assert_eq!(
        rc_inc_chk, 2,
        "run-check must reject contradictory incomplete row: {raw_inc_chk}"
    );
    assert!(
        raw_inc_chk.contains("contradictory_progress_dispatch(T001)"),
        "expected contradictory_progress_dispatch(T001): {raw_inc_chk}"
    );
    let (rc_inc_rec, out_inc_rec, err_inc_rec) = hs.dispatch_record(
        "T002",
        "w2-check",
        "1",
        &fps["T002"],
        "SHARED_DISJOINT_WRITES",
        &hs.repo,
        "src/f2.txt",
        "",
    );
    assert_eq!(
        rc_inc_rec, 2,
        "dispatch recovery must reject contradictory incomplete row: {out_inc_rec}\n{err_inc_rec}"
    );
    assert!(
        format!("{out_inc_rec}\n{err_inc_rec}").contains("DISPATCH_RECOVERY_REQUIRED"),
        "{out_inc_rec}\n{err_inc_rec}"
    );
    assert_eq!(
        dispatch_exit_attempt(&hs, "T001", "w-tpl", "T001#2", true, "completed").0,
        0
    );

    // Positive controls: explicit reset to pending and incomplete admit new retries cleanly.
    for (idx, (reset_status, agent, exp_att)) in [
        ("pending", "w-ok-1", "T001#3"),
        ("incomplete", "w-ok-2", "T001#4"),
    ]
    .iter()
    .enumerate()
    {
        hs.write_progress(&format!(
            "{hdr}{}{}{}",
            progress_row(
                "T001",
                reset_status,
                "SHARED_DISJOINT_WRITES",
                &wr,
                &base,
                "src/f1.txt",
                "none",
                "pending",
                "pending",
                "pending",
                &fps["T001"],
                "",
                "",
                "",
            ),
            pending_row("T002", &wr, &base, "src/f2.txt", &fps["T002"]),
            pending_row("T003", &wr, &base, "src/f3.txt", &fps["T003"]),
        ));
        let (rc, out, err) = hs.dispatch_record(
            "T001",
            agent,
            "1",
            &fps["T001"],
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/f1.txt",
            "",
        );
        assert_eq!(rc, 0, "retry {idx} ({reset_status}): {out}\n{err}");
        assert!(out.contains(&format!("attempt_id={exp_att}")), "{out}");
        assert_eq!(
            dispatch_exit_attempt(&hs, "T001", agent, exp_att, true, "completed").0,
            0
        );
    }
}

#[test]
fn v293_prd_canonical_plan_and_progress_contract_consistency() {
    // Scope A: duplicate authoritative plan/task control fields must fail consistently across
    // plan-check, run-check, --packet, --resume-packet, run-dispatch, --accept-result, and verify-run.
    let hs = RunHarness::new("prd-plan-progress", "ship");
    let wr = hs.repo_str();

    let valid_plan = concat!(
        "# Valid Plan\n- plan_id: test-plan\n- version: 1\n- risk: LOW\n- size: XS\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: src/a.txt\n- acceptance_criteria:\n  - AC1: a implemented\n- verification: echo ok\n\n",
        "### T002\n- depends_on: []\n- scope: src/b.txt\n- acceptance_criteria:\n  - AC1: b implemented\n- verification: echo ok\n",
    );
    write_lf(&hs.repo.join("src/a.txt"), "a\n");
    write_lf(&hs.repo.join("src/b.txt"), "b\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed a and b"]);
    let base = hs.head_sha();
    let hdr = hs.progress_header(&base, "1");

    hs.write_plan(valid_plan);
    let fp1 = hs.task_fp("T001");
    let fp2 = hs.task_fp("T002");

    // Seed an existing completed attempt so .attempt-seq == 1 and dispatches/ is non-empty.
    assert_eq!(
        hs.dispatch_record(
            "T002",
            "w-seed",
            "1",
            &fp2,
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/b.txt",
            "",
        )
        .0,
        0
    );
    assert_eq!(
        dispatch_exit_attempt(&hs, "T002", "w-seed", "T002#1", true, "completed").0,
        0
    );
    let snap_dispatches = || -> (BTreeMap<String, Vec<u8>>, Vec<u8>) {
        let mut files = BTreeMap::new();
        for ent in fs::read_dir(hs.run_dir.join("dispatches")).unwrap() {
            let e = ent.unwrap();
            files.insert(
                e.file_name().to_string_lossy().into_owned(),
                fs::read(e.path()).unwrap(),
            );
        }
        let seq = fs::read(hs.run_dir.join(".attempt-seq")).unwrap();
        (files, seq)
    };
    let disp_baseline = snap_dispatches();

    let clean_progress = format!(
        "{hdr}{}{}",
        pending_row("T001", &wr, &base, "src/a.txt", &fp1),
        pending_row("T002", &wr, &base, "src/b.txt", &fp2),
    );
    hs.write_progress(&clean_progress);

    // 1. Duplicate/contradictory plan & task control fields rejected everywhere.
    let bad_plans = [
        (
            "dup_version",
            "# P\n- plan_id: test-plan\n- version: 1\n- version: 2\n## Tasks\n### T001\n- depends_on: []\n- scope: src/a.txt\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
        ),
        (
            "dup_plan_id",
            "# P\n- plan_id: a\n- plan_id: b\n- version: 1\n## Tasks\n### T001\n- depends_on: []\n- scope: src/a.txt\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
        ),
        (
            "conflict_risk",
            "# P\n- plan_id: test-plan\n- version: 1\n- risk: LOW\n## Size and split check\n- risk: HIGH\n## Tasks\n### T001\n- depends_on: []\n- scope: src/a.txt\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
        ),
        (
            "dup_verification",
            "# P\n- plan_id: test-plan\n- version: 1\n## Tasks\n### T001\n- depends_on: []\n- scope: src/a.txt\n- acceptance_criteria:\n  - AC1: ok\n- verification: TBD\n- verification: echo ok\n",
        ),
        (
            "contradictory_depends_none",
            "# P\n- plan_id: test-plan\n- version: 1\n## Tasks\n### T001\n- depends_on: none\n- depends_on: [T002]\n- scope: src/a.txt\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T002\n- depends_on: []\n- scope: src/b.txt\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
        ),
        (
            "contradictory_interfaces_none",
            "# P\n- plan_id: test-plan\n- version: 1\n## Tasks\n### T001\n- depends_on: []\n- scope: src/a.txt\n- interfaces: none\n- interfaces: produces: a\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
        ),
    ];
    for (label, bad_md) in bad_plans {
        hs.write_plan(bad_md);
        let plan_p = hs.plan_path().to_string_lossy().into_owned();
        let (pc, po, pe) = hs.b3(&[
            "guard",
            "plan-check",
            "--repo-root",
            &wr,
            "--plan-path",
            &plan_p,
        ]);
        assert_ne!(pc, 0, "{label}: plan-check must reject: {po}\n{pe}");

        let (rc, _j, raw) = hs.run_check_json(&[]);
        assert_eq!(
            rc, 2,
            "{label}: run-check must return exit 2 RUN_BLOCKED: {raw}"
        );
        assert!(raw.contains("RUN_BLOCKED"), "{label}: {raw}");

        let (pk_rc, pk_out, pk_err) = hs.b3(&[
            "guard",
            "run-check",
            "--repo-root",
            &wr,
            "--namespace",
            &hs.namespace,
            "--run-id",
            &hs.run_id,
            "--packet",
            "T001",
        ]);
        assert_eq!(
            pk_rc, 2,
            "{label}: --packet must return exit 2: {pk_out}\n{pk_err}"
        );

        let (rs_rc, rs_out, rs_err) = hs.b3(&[
            "guard",
            "run-check",
            "--repo-root",
            &wr,
            "--namespace",
            &hs.namespace,
            "--run-id",
            &hs.run_id,
            "--resume-packet",
            "--format",
            "json",
        ]);
        assert_eq!(
            rs_rc, 2,
            "{label}: --resume-packet must return exit 2: {rs_out}\n{rs_err}"
        );

        let (dc, do_, de) = hs.dispatch_record(
            "T001",
            "w-bad",
            "1",
            &fp1,
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/a.txt",
            "",
        );
        assert_ne!(
            dc, 0,
            "{label}: dispatch must reject malformed plan: {do_}\n{de}"
        );
        assert_eq!(
            snap_dispatches(),
            disp_baseline,
            "{label}: rejected dispatch must leave dispatches/ and .attempt-seq unchanged"
        );

        let (vc, vo, ve) = hs.verify_task(&hs.repo, "T001", ok_cmd(), "src/a.txt");
        assert_ne!(
            vc, 0,
            "{label}: verify-run must reject malformed plan: {vo}\n{ve}"
        );
    }

    // 2. Missing dependency target & duplicate task IDs must return exit 2 RUN_BLOCKED (NOT exit 1 DEPENDENCY_CYCLE).
    for (label, bad_md, expected_substr) in [
        (
            "missing_dep",
            "# P\n- plan_id: test-plan\n- version: 1\n## Tasks\n### T001\n- depends_on: [T999]\n- scope: src/a.txt\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "T999",
        ),
        (
            "dup_task_id",
            "# P\n- plan_id: test-plan\n- version: 1\n## Tasks\n### T001\n- depends_on: []\n- scope: src/a.txt\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T001\n- depends_on: []\n- scope: src/b.txt\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "DUPLICATE",
        ),
    ] {
        hs.write_plan(bad_md);
        let (rc, _j, raw) = hs.run_check_json(&[]);
        assert_eq!(rc, 2, "{label}: expected exit 2 RUN_BLOCKED (not exit 1 cycle): {raw}");
        assert!(
            raw.contains("RUN_BLOCKED") && raw.contains(expected_substr),
            "{label}: expected RUN_BLOCKED + {expected_substr}: {raw}"
        );
        let (rs_rc, rs_out, rs_err) = hs.b3(&[
            "guard",
            "run-check",
            "--repo-root",
            &wr,
            "--namespace",
            &hs.namespace,
            "--run-id",
            &hs.run_id,
            "--resume-packet",
            "--format",
            "json",
        ]);
        assert_eq!(rs_rc, 2, "{label}: --resume-packet: {rs_out}\n{rs_err}");
    }

    // 3. Scope A positive controls: replan preserves unaffected T002 fingerprint; table-only stub accepted.
    hs.write_plan(valid_plan);
    let replanned = valid_plan
        .replace("- version: 1", "- version: 2")
        .replace("- AC1: a implemented", "- AC1: a revised");
    hs.write_plan(&replanned);
    let fp2_after = hs.task_fp("T002");
    assert_eq!(
        fp2_after, fp2,
        "unaffected task T002 b3-fp-v1 must stay unchanged across replan"
    );

    hs.write_plan("# Stub Plan\n\n## Tasks\n| id | title |\n|---|---|\n| T001 | pending |\n");
    let (stub_rc, stub_out, stub_err) = hs.verify_task(&hs.repo, "T001", ok_cmd(), "src/a.txt");
    assert_eq!(
        stub_rc, 0,
        "table-only stub plan must stay accepted for verify-run: {stub_out}\n{stub_err}"
    );

    // 4. Scope E: contradictory progress.md header control fields & approach bullets fail closed.
    hs.write_plan(valid_plan);
    for (label, extra_hdr, expected_tag) in [
        (
            "initial_dirty_paths",
            "- initial_dirty_paths: docs/x.md\n- initial_dirty_paths: src/a.txt\n",
            "contradictory_header_initial_dirty_paths",
        ),
        (
            "merge_status",
            "- merge_status: NONE\n- merge_status: MERGED\n",
            "contradictory_header_merge_status",
        ),
        (
            "baseline_status",
            "- baseline_status: PASS\n- baseline_status: FAIL\n",
            "contradictory_header_baseline_status",
        ),
        (
            "invocation_inherit",
            "- invocation_inherit: true\n- invocation_inherit: false\n",
            "contradictory_header_invocation_inherit",
        ),
        (
            "run_status_empty_override",
            "- run_status: \n",
            "contradictory_header_run_status",
        ),
    ] {
        let bad_prog = if label == "run_status_empty_override" {
            clean_progress.replace(
                "- run_status: running\n",
                "- run_status: running\n- run_status: \n",
            )
        } else {
            clean_progress.replace(
                "- run_status: running\n",
                &format!("- run_status: running\n{extra_hdr}"),
            )
        };
        hs.write_progress(&bad_prog);
        let (rc, _j, raw) = hs.run_check_json(&[]);
        assert_eq!(rc, 2, "{label}: expected exit 2: {raw}");
        assert!(
            raw.contains(expected_tag),
            "{label}: expected {expected_tag} in malformed_reasons: {raw}"
        );
    }

    // Conflicting duplicate approach bullets fail closed.
    let bad_approach = format!(
        "{clean_progress}\n## Approach\n### T001\n- readiness: draft\n- readiness: ready\n"
    );
    hs.write_progress(&bad_approach);
    let (ap_rc, _ap_j, ap_raw) = hs.run_check_json(&[]);
    assert_eq!(
        ap_rc, 2,
        "contradictory approach bullet must fail closed: {ap_raw}"
    );
    assert!(
        ap_raw.contains("contradictory_approach_T001_readiness"),
        "expected contradictory_approach_T001_readiness: {ap_raw}"
    );

    // 5. Scope E: progress.md row with escaped pipes `\|`, literal `\\`, and empty cells parses cleanly.
    let esc_row = format!(
        "| T001 | incomplete | | SHARED_DISJOINT_WRITES | {wr} | {base} | src/a.txt | none | pending | pending | pending | {fp1} | ref\\|a\\\\b | | | |\n"
    );
    hs.write_progress(&format!(
        "{hdr}{esc_row}{}",
        pending_row("T002", &wr, &base, "src/b.txt", &fp2),
    ));
    let (es_rc, es_j, es_raw) = hs.run_check_json(&[]);
    assert_eq!(
        es_rc, 0,
        "escaped pipe/backslash progress row must pass RUN_OK: {es_raw}"
    );
    assert!(
        json_str_array(&es_j, "malformed_reasons").is_empty(),
        "escaped pipe row must not be malformed: {es_raw}"
    );

    // 6. Research-ship evidence-index.md canonical schema with escaped pipe/backslash cells.
    let rhs = RunHarness::new("prd-research-ev", "research-ship");
    let rbase = rhs.head_sha();
    let rwr = rhs.repo_str();
    write_lf(&rhs.repo.join("docs/src.md"), "source text\n");
    git_in(&rhs.repo, &["add", "docs/src.md"]);
    git_in(&rhs.repo, &["commit", "-qm", "seed research source"]);
    let rplan = concat!(
        "# Research Plan: PR D\n- plan_id: test-plan\n- version: 1\n## Units\n",
        "### U001\n- depends_on: []\n- claims: [C001]\n- required_sources: [S001]\n- owned_files: docs/out.md\n- implication: research-only\n- acceptance_criteria:\n  - AC1: claim supported\n- verification: echo ok\n",
    );
    let ev_idx = concat!(
        "# Evidence Index\n\n## Sources\n",
        "| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |\n",
        "| --- | --- | --- | --- | --- |\n",
        "| S001 | ref-a\\|b ed.1 | docs/src.md | evidence/s1.manifest | sha256 \\\\ exact |\n\n",
        "## Claims\n",
        "| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |\n",
        "| --- | --- | --- | --- | --- | --- | --- | --- |\n",
        "| C001 | U001 | primary | S001 §1 | [] | a \\| b holds | AGREED | low |\n",
    );
    let (srcs, clms) = b3::guard::plan::parse_evidence_index(ev_idx);
    assert_eq!(srcs.len(), 1);
    assert_eq!(srcs[0].source_id, "S001");
    assert_eq!(srcs[0].ref_and_edition, "ref-a|b ed.1");
    assert_eq!(srcs[0].local_path, "docs/src.md");
    assert_eq!(srcs[0].manifest_ref, "evidence/s1.manifest");
    assert_eq!(srcs[0].freshness_conditions, r"sha256 \\ exact");
    assert_eq!(clms.len(), 1);
    assert_eq!(clms[0].claim_id, "C001");
    assert_eq!(clms[0].unit, "U001");
    assert_eq!(clms[0].class, "primary");
    assert_eq!(clms[0].source_id, "S001");
    assert_eq!(clms[0].source_loc, "S001 §1");
    assert!(clms[0].depends_on_claims.is_empty());
    assert_eq!(clms[0].conditions, vec!["a | b holds"]);
    assert_eq!(clms[0].dispute_status, "AGREED");
    assert_eq!(clms[0].uncertainty, "low");

    write_lf(&rhs.run_dir.join("research-plan.md"), rplan);
    write_lf(&rhs.run_dir.join("evidence-index.md"), ev_idx);
    rhs.write_manifest("s1", "docs/src.md");
    let (rp_rc, rp_out, rp_err) = rhs.b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        &rwr,
        "--plan-path",
        rhs.run_dir.join("research-plan.md").to_str().unwrap(),
        "--evidence-index",
        rhs.run_dir.join("evidence-index.md").to_str().unwrap(),
    ]);
    assert_eq!(
        rp_rc, 0,
        "canonical research evidence-index with escaped cells must pass: {rp_out}\n{rp_err}"
    );
    let rfp = rhs.plan_fp_for(
        &rhs.run_dir.join("research-plan.md"),
        Some(&rhs.run_dir.join("evidence-index.md")),
        "U001",
    );
    let rhdr = rhs.research_progress_header(&rbase, "1");
    rhs.write_progress(&format!(
        "{rhdr}| U001 | pending | C | SHARED_READ_ONLY | {rwr} | {rbase} | docs/out.md | none | none | pending | pending | {rfp} | evidence/s1.manifest | none | none | none |\n"
    ));
    let (rck_rc, rck_j, rck_raw) = rhs.run_check_json(&[]);
    assert_eq!(
        rck_rc, 0,
        "canonical research run-check must pass: {rck_raw}"
    );
    assert_eq!(
        rck_j
            .get("governance")
            .and_then(|g| g.get("research"))
            .and_then(|v| v.as_str()),
        Some("EVIDENCE_VALIDATED"),
        "{rck_raw}"
    );
}

#[test]
fn v293_prd_r1_corrective_regressions() {
    // F01: contradictory watched_paths/read_only_deps (inline and approach/<task>.md)
    // must preserve unioned reads, block completed exit for the affected task only,
    // allow unrelated sibling completed exit and own cancelled exit, and detect later drift.
    let hs = RunHarness::new("prd-r1-f01", "ship");
    write_lf(&hs.repo.join("src/a.txt"), "a\n");
    write_lf(&hs.repo.join("src/b.txt"), "b\n");
    write_lf(&hs.repo.join("src/late.txt"), "late v1\n");
    git_in(&hs.repo, &["add", "."]);
    git_in(&hs.repo, &["commit", "-qm", "seed f01"]);
    let base = hs.head_sha();
    let wr = hs.repo_str();
    let plan = concat!(
        "# F01 Plan\n- plan_id: test-plan\n- version: 1\n- risk: LOW\n- size: XS\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: src/a.txt\n- acceptance_criteria:\n  - AC1: a\n- verification: echo ok\n\n",
        "### T002\n- depends_on: []\n- scope: src/b.txt\n- acceptance_criteria:\n  - AC1: b\n- verification: echo ok\n",
    );
    hs.write_plan(plan);
    let fp1 = hs.task_fp("T001");
    let fp2 = hs.task_fp("T002");
    let hdr = hs.progress_header(&base, "1");
    assert_eq!(
        hs.dispatch_record(
            "T001",
            "w1",
            "1",
            &fp1,
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/a.txt",
            "",
        )
        .0,
        0
    );
    assert_eq!(
        hs.dispatch_record(
            "T002",
            "w2",
            "1",
            &fp2,
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/b.txt",
            "",
        )
        .0,
        0
    );
    let rows = format!(
        "{}{}{}",
        hdr,
        progress_row(
            "T001",
            "in_progress",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &base,
            "src/a.txt",
            "none",
            "pending",
            "pending",
            "pending",
            &fp1,
            "w1",
            "1",
            &fp1,
        ),
        progress_row(
            "T002",
            "in_progress",
            "SHARED_DISJOINT_WRITES",
            &wr,
            &base,
            "src/b.txt",
            "none",
            "pending",
            "pending",
            "pending",
            &fp2,
            "w2",
            "1",
            &fp2,
        ),
    );
    // 1a. Inline conflict in progress.md.
    hs.write_progress(&format!(
        "{rows}## Approach\n### T001\n- watched_paths: src/a.txt\n- watched_paths: src/late.txt\n"
    ));
    let (rc1, j1, raw1) = hs.run_check_json(&[]);
    assert_eq!(rc1, 2, "F01 inline conflict must block: {raw1}");
    assert!(
        raw1.contains("contradictory_approach_T001_watched_paths"),
        "{raw1}"
    );
    let ar1 = j1
        .get("active_reads")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert!(
        ar1.contains("src/late.txt"),
        "F01 inline conflict must not drop src/late.txt from active_reads: {raw1}"
    );
    let disp_dir = hs.run_dir.join("dispatches");
    let t1_file = fs::read_dir(&disp_dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            fs::read_to_string(p)
                .map(|s| s.contains("task_id=T001\n"))
                .unwrap_or(false)
        })
        .unwrap();
    let t1_before = fs::read(&t1_file).unwrap();
    let (ex1_rc, ex1_o, ex1_e) = hs.dispatch_exit("T001", "w1", true, "completed");
    assert_ne!(
        ex1_rc, 0,
        "F01 completed exit must fail closed on conflicting inline reads: {ex1_o}\n{ex1_e}"
    );
    assert_eq!(
        fs::read(&t1_file).unwrap(),
        t1_before,
        "F01 failed completed exit must not mutate T001 dispatch record"
    );

    // 1b. Cross-conflict between inline ## Approach and approach/T001.md.
    hs.write_progress(&format!(
        "{rows}## Approach\n### T001\n- read_only_deps: src/a.txt\n"
    ));
    write_lf(
        &hs.run_dir.join("approach/T001.md"),
        "# T001\n- read_only_deps: src/late.txt\n",
    );
    let (rc1b, j1b, raw1b) = hs.run_check_json(&[]);
    assert_eq!(rc1b, 2, "F01 cross-conflict must block: {raw1b}");
    assert!(
        raw1b.contains("contradictory_approach_T001_read_only_deps"),
        "{raw1b}"
    );
    assert!(
        j1b.get("active_reads")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .contains("src/late.txt"),
        "F01 cross-conflict must preserve src/late.txt: {raw1b}"
    );
    assert_ne!(
        hs.dispatch_exit("T001", "w1", true, "completed").0,
        0,
        "F01 completed exit must fail closed on cross-conflict"
    );
    // Unrelated sibling T002 can complete and T001 can cancel cleanly (no stranded lock).
    assert_eq!(
        hs.dispatch_exit("T002", "w2", true, "completed").0,
        0,
        "F01 sibling T002 completed exit must remain allowed"
    );
    assert_eq!(
        hs.dispatch_exit("T001", "w1", true, "cancelled").0,
        0,
        "F01 T001 cancelled exit must remain allowed"
    );

    // Positive control: resolve conflict to both paths, complete retry, mutate src/late.txt -> stale.
    fs::remove_file(hs.run_dir.join("approach/T001.md")).unwrap();
    hs.write_progress(&format!(
        "{rows}## Approach\n### T001\n- read_only_deps: src/late.txt\n"
    ));
    assert_eq!(
        hs.dispatch_record(
            "T001",
            "w1b",
            "1",
            &fp1,
            "SHARED_DISJOINT_WRITES",
            &hs.repo,
            "src/a.txt",
            "",
        )
        .0,
        0
    );
    assert_eq!(hs.dispatch_exit("T001", "w1b", true, "completed").0, 0);
    let out_c = hs.commit_file("src/a.txt", "a v2\n", "impl a");
    let _late_c = hs.commit_file("src/late.txt", "late v2\n", "drift late");
    assert_eq!(
        hs.verify_task(&hs.repo, "T001", "echo ok", "src/a.txt").0,
        0
    );
    hs.write_progress(&format!(
        "{hdr}{}",
        done_row(
            "T001",
            &wr,
            &base,
            "src/a.txt",
            &out_c,
            &hs.receipt_path("T001"),
            &fp1,
            "w1b",
        )
    ));
    let (d_rc, d_j, d_raw) = hs.run_check_json(&[]);
    assert_eq!(
        d_rc, 2,
        "F01 positive control must block on drifted src/late.txt: {d_raw}"
    );
    assert!(
        d_j.get("stale_or_unproven_work")
            .and_then(|v| v.as_array())
            .is_some_and(|arr| {
                arr.iter()
                    .any(|entry| format!("{entry:?}").contains("src/late.txt"))
            }),
        "F01 positive control must record src/late.txt in stale_or_unproven_work: {d_raw}"
    );

    // R2-02: Missing progress.md must still inspect approach/<task>.md during completed exit:
    // - contradictory approach/<task>.md fails closed before mutating the dispatch record
    // - cancellation, failed exit, and unrelated sibling completed exit remain allowed
    // - valid late-discovered watched_paths/read_only_deps are captured into read_snapshot
    let hs2 = RunHarness::new("prd-r2-02-no-progress", "ship");
    write_lf(&hs2.repo.join("src/a.txt"), "a\n");
    write_lf(&hs2.repo.join("src/b.txt"), "b\n");
    write_lf(&hs2.repo.join("src/late.txt"), "late v1\n");
    git_in(&hs2.repo, &["add", "."]);
    git_in(&hs2.repo, &["commit", "-qm", "seed r2-02"]);
    hs2.write_plan(plan);
    let r2_fp1 = hs2.task_fp("T001");
    let r2_fp2 = hs2.task_fp("T002");
    assert!(
        !hs2.run_dir.join("progress.md").exists(),
        "R2-02 fixture requires progress.md to be absent"
    );
    assert_eq!(
        hs2.dispatch_record(
            "T001",
            "w1",
            "1",
            &r2_fp1,
            "SHARED_DISJOINT_WRITES",
            &hs2.repo,
            "src/a.txt",
            "",
        )
        .0,
        0
    );
    assert_eq!(
        hs2.dispatch_record(
            "T002",
            "w2",
            "1",
            &r2_fp2,
            "SHARED_DISJOINT_WRITES",
            &hs2.repo,
            "src/b.txt",
            "",
        )
        .0,
        0
    );
    // Conflicting approach/T001.md with absent progress.md must block completed exit without mutation.
    write_lf(
        &hs2.run_dir.join("approach/T001.md"),
        "# T001\n- watched_paths: src/a.txt\n- watched_paths: src/late.txt\n",
    );
    let r2_t1_file = fs::read_dir(hs2.run_dir.join("dispatches"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            fs::read_to_string(p)
                .map(|s| s.contains("task_id=T001\n"))
                .unwrap_or(false)
        })
        .unwrap();
    let r2_t1_before = fs::read(&r2_t1_file).unwrap();
    let (r2_bad_rc, r2_bad_o, r2_bad_e) = hs2.dispatch_exit("T001", "w1", true, "completed");
    assert_ne!(
        r2_bad_rc, 0,
        "R2-02 completed exit must fail closed on conflicting approach/T001.md even without progress.md: {r2_bad_o}\n{r2_bad_e}"
    );
    assert_eq!(
        fs::read(&r2_t1_file).unwrap(),
        r2_t1_before,
        "R2-02 failed completed exit must not mutate T001 dispatch record"
    );
    // Corrupt (non-UTF-8) approach/T001.md with absent progress.md must also fail closed without mutation.
    fs::write(hs2.run_dir.join("approach/T001.md"), [0xff]).unwrap();
    let (r2_utf_rc, r2_utf_o, r2_utf_e) = hs2.dispatch_exit("T001", "w1", true, "completed");
    assert_ne!(
        r2_utf_rc, 0,
        "R2-02 completed exit must fail closed on unreadable approach/T001.md without progress.md: {r2_utf_o}\n{r2_utf_e}"
    );
    assert_eq!(
        fs::read(&r2_t1_file).unwrap(),
        r2_t1_before,
        "R2-02 failed completed exit on corrupt approach/T001.md must not mutate T001 dispatch record"
    );
    // Sibling T002 (no approach file, no progress.md) can still complete; T001 can still cancel/fail.
    assert_eq!(
        hs2.dispatch_exit("T002", "w2", true, "completed").0,
        0,
        "R2-02 sibling T002 completed exit without progress.md or approach/T002.md must stay allowed"
    );
    assert_eq!(
        hs2.dispatch_exit("T001", "w1", true, "failed").0,
        0,
        "R2-02 failed exit must remain allowed when approach/T001.md has conflicts"
    );
    // Valid late-discovered read_only_deps in approach/T001.md with absent progress.md must be persisted.
    write_lf(
        &hs2.run_dir.join("approach/T001.md"),
        "# T001\n- read_only_deps: src/late.txt\n",
    );
    assert_eq!(
        hs2.dispatch_record(
            "T001",
            "w1c",
            "1",
            &r2_fp1,
            "SHARED_DISJOINT_WRITES",
            &hs2.repo,
            "src/a.txt",
            "",
        )
        .0,
        0
    );
    assert_eq!(
        hs2.dispatch_exit("T001", "w1c", true, "completed").0,
        0,
        "R2-02 valid approach/T001.md completed exit must succeed without progress.md"
    );
    let r2_t1_done = fs::read_dir(hs2.run_dir.join("dispatches"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find_map(|p| {
            let s = fs::read_to_string(&p).ok()?;
            (s.contains("task_id=T001\n") && s.contains("agent_id=w1c\n")).then_some(s)
        })
        .expect("R2-02 exited dispatch record for w1c");
    assert!(
        r2_t1_done.contains("read_snapshot=") && r2_t1_done.contains("src/late.txt"),
        "R2-02 completed exit without progress.md must preserve late read src/late.txt in read_snapshot:\n{r2_t1_done}"
    );

    // F02 negative controls: bad headers, bad row width, and WITHHELD/BLOCKED claims.
    let rhs = RunHarness::new("prd-r1-f02", "research-ship");
    let rbase = rhs.head_sha();
    let rwr = rhs.repo_str();
    write_lf(&rhs.repo.join("docs/src.md"), "source text\n");
    git_in(&rhs.repo, &["add", "docs/src.md"]);
    git_in(&rhs.repo, &["commit", "-qm", "seed f02"]);
    let rplan = concat!(
        "# Research Plan: F02\n- plan_id: test-plan\n- version: 1\n## Units\n",
        "### U001\n- depends_on: []\n- claims: [C001]\n- required_sources: [S001]\n- owned_files: docs/out.md\n- implication: research-only\n- acceptance_criteria:\n  - AC1: claim\n- verification: echo ok\n",
    );
    write_lf(&rhs.run_dir.join("research-plan.md"), rplan);
    rhs.write_manifest("s1", "docs/src.md");
    let rhdr = rhs.research_progress_header(&rbase, "1");
    for (label, bad_ev) in [
        (
            "wrong_source_header",
            "# Evidence Index\n| source_id | class | ref | local_path | note |\n| --- | --- | --- | --- | --- |\n| S001 | primary | ref | docs/src.md | ok |\n",
        ),
        (
            "wrong_claim_header",
            "# Evidence Index\n| claim_id | unit | class | dispute_status | depends_on | sources | statement |\n| --- | --- | --- | --- | --- | --- | --- |\n| C001 | U001 | primary | AGREED | [] | S001 | ok |\n",
        ),
        (
            "wrong_row_width",
            "# Evidence Index\n| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |\n| --- | --- | --- | --- | --- |\n| S001 | ref | docs/src.md | evidence/s1.manifest |\n",
        ),
        (
            "eof_after_claim_header",
            "# Evidence Index\n| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |\n| --- | --- | --- | --- | --- |\n| S001 | ref | docs/src.md | evidence/s1.manifest | sha256 |\n\n| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |\n",
        ),
        (
            "blank_line_before_sep",
            "# Evidence Index\n| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |\n| --- | --- | --- | --- | --- |\n| S001 | ref | docs/src.md | evidence/s1.manifest | sha256 |\n\n| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |\n\n| --- | --- | --- | --- | --- | --- | --- | --- |\n| C001 | U001 | primary | S001 §1 | [] | fresh | WITHHELD | high |\n",
        ),
        (
            "heading_before_sep",
            "# Evidence Index\n| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |\n| --- | --- | --- | --- | --- |\n| S001 | ref | docs/src.md | evidence/s1.manifest | sha256 |\n\n| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |\n## Notes\nNo claims yet.\n",
        ),
        (
            "prose_before_sep",
            "# Evidence Index\n| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |\n| --- | --- | --- | --- | --- |\n| S001 | ref | docs/src.md | evidence/s1.manifest | sha256 |\n\n| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |\ninterrupted prose line\n",
        ),
    ] {
        write_lf(&rhs.run_dir.join("evidence-index.md"), bad_ev);
        let (pc, po, pe) = rhs.b3(&[
            "guard",
            "plan-check",
            "--repo-root",
            &rwr,
            "--plan-path",
            rhs.run_dir.join("research-plan.md").to_str().unwrap(),
            "--evidence-index",
            rhs.run_dir.join("evidence-index.md").to_str().unwrap(),
        ]);
        assert_ne!(pc, 0, "F02 {label}: plan-check must reject: {po}\n{pe}");
        rhs.write_progress(&format!(
            "{rhdr}| U001 | pending | C | SHARED_READ_ONLY | {rwr} | {rbase} | docs/out.md | none | none | pending | pending | {} | evidence/s1.manifest | none | none | none |\n",
            "0".repeat(64)
        ));
        let (rc, _j, raw) = rhs.run_check_json(&[]);
        assert_eq!(rc, 2, "F02 {label}: run-check must block: {raw}");
    }
    for disp in ["WITHHELD", "BLOCKED"] {
        let ev_disp = format!(
            "# Evidence Index\n\
             | source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |\n\
             | --- | --- | --- | --- | --- |\n\
             | S001 | ref | docs/src.md | evidence/s1.manifest | sha256 |\n\n\
             | claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |\n\
             | --- | --- | --- | --- | --- | --- | --- | --- |\n\
             | C001 | U001 | primary | S001 §1 | [] | fresh | {disp} | high |\n"
        );
        write_lf(&rhs.run_dir.join("evidence-index.md"), &ev_disp);
        let rfp = rhs.plan_fp_for(
            &rhs.run_dir.join("research-plan.md"),
            Some(&rhs.run_dir.join("evidence-index.md")),
            "U001",
        );
        rhs.write_progress(&format!(
            "{rhdr}| U001 | pending | C | SHARED_READ_ONLY | {rwr} | {rbase} | docs/out.md | none | none | pending | pending | {rfp} | evidence/s1.manifest | none | none | none |\n"
        ));
        let (rc, j, raw) = rhs.run_check_json(&[]);
        assert_eq!(rc, 0, "F02 {disp} pending run-check must exit 0: {raw}");
        assert_eq!(
            j.get("governance")
                .and_then(|g| g.get("research"))
                .and_then(|v| v.as_str()),
            Some("DISPUTED_OR_WITHHELD"),
            "F02 {disp}: {raw}"
        );
        assert_eq!(
            j.get("eligible_candidates")
                .and_then(|v| v.as_array())
                .map(|a| a.len()),
            Some(0),
            "F02 {disp} must not be eligible: {raw}"
        );
        assert!(
            j.get("blocked_tasks")
                .and_then(|v| v.as_array())
                .is_some_and(|arr| arr.iter().any(|b| {
                    b.get("id").and_then(|v| v.as_str()) == Some("U001")
                        && b.get("reason").and_then(|v| v.as_str())
                            == Some("CLAIM_DISPUTED_OR_WITHHELD")
                })),
            "F02 {disp} must report CLAIM_DISPUTED_OR_WITHHELD: {raw}"
        );
        assert!(
            j.get("evidence")
                .and_then(|e| e.get("unproven"))
                .and_then(|v| v.as_array())
                .is_some_and(|arr| arr.iter().any(|u| {
                    u.as_str()
                        .is_some_and(|s| s.starts_with(&format!("U001:claim:C001:{disp}:")))
                })),
            "F02 {disp} must record unproven claim evidence: {raw}"
        );

        // R2-01: Removing ONLY the leading pipe from the WITHHELD/BLOCKED claim row must NOT
        // silently drop the claim, clear seen_claims, or make U001 eligible.
        let ev_missing_pipe = ev_disp.replace("| C001 |", "C001 |");
        assert_ne!(ev_missing_pipe, ev_disp);
        write_lf(&rhs.run_dir.join("evidence-index.md"), &ev_missing_pipe);
        let (mp_pc, mp_po, mp_pe) = rhs.b3(&[
            "guard",
            "plan-check",
            "--repo-root",
            &rwr,
            "--plan-path",
            rhs.run_dir.join("research-plan.md").to_str().unwrap(),
            "--evidence-index",
            rhs.run_dir.join("evidence-index.md").to_str().unwrap(),
        ]);
        assert_ne!(
            mp_pc, 0,
            "R2-01 {disp}: plan-check must reject claim row missing leading pipe: {mp_po}\n{mp_pe}"
        );
        let (mp_rc, mp_j, mp_raw) = rhs.run_check_json(&[]);
        assert_eq!(
            mp_rc, 2,
            "R2-01 {disp}: run-check must block on claim row missing leading pipe: {mp_raw}"
        );
        assert_eq!(
            mp_j.get("eligible_candidates")
                .and_then(|v| v.as_array())
                .map(|a| a.len()),
            Some(0),
            "R2-01 {disp}: U001 must NEVER become eligible when claim row lacks leading pipe: {mp_raw}"
        );
        let (mp_dc, mp_do, mp_de) =
            rhs.dispatch_with_stage("U001", "rw-mp", "1", &rfp, "C", "docs/out.md");
        assert_ne!(
            mp_dc, 0,
            "R2-01 {disp}: run-dispatch must reject U001 when claim row lacks leading pipe: {mp_do}\n{mp_de}"
        );
    }

    // F03: research-only mode validation parity across dispatch, verify-run, and run-check.
    let rms = RunHarness::new("prd-r1-f03", "research-ship");
    let rm_base = rms.head_sha();
    let rm_wr = rms.repo_str();
    let rm_plan = concat!(
        "# Research Plan: F03\n- plan_id: test-plan\n- version: 1\n## Units\n",
        "### U001\n- depends_on: []\n- owned_files: docs/u1.md\n- implication: impl\n- acceptance_criteria:\n  - AC1: u1\n- verification: echo ok\n\n",
        "### U002\n- depends_on: [U001@G:integrated]\n- owned_files: docs/u2.md\n- implication: impl\n- acceptance_criteria:\n  - AC1: u2\n- verification: echo ok\n",
    );
    write_lf(&rms.run_dir.join("research-plan.md"), rm_plan);
    let rm_hdr = rms
        .research_progress_header(&rm_base, "1")
        .replace("- mode: standard", "- mode: research-only");
    assert!(rm_hdr.contains("- mode: research-only"), "{rm_hdr}");
    rms.write_progress(&format!(
        "{rm_hdr}| U001 | pending | C | SHARED_DISJOINT_WRITES | {rm_wr} | {rm_base} | docs/u1.md | none | none | pending | pending | {} | none | none | none | none |\n",
        "0".repeat(64)
    ));
    let seq_path = rms.run_dir.join(".attempt-seq");
    let seq_before = fs::read(&seq_path).ok();
    let (d3, d3o, d3e) =
        rms.dispatch_with_stage("U001", "rw1", "1", &"0".repeat(64), "C", "docs/u1.md");
    assert_ne!(
        d3, 0,
        "F03 research-only invalid stage G dep must block dispatch: {d3o}\n{d3e}"
    );
    assert_eq!(
        fs::read(&seq_path).ok(),
        seq_before,
        "F03 rejected dispatch must not bump .attempt-seq"
    );
    let (v3, v3o, v3e) = rms.verify_task(&rms.repo, "U001", ok_cmd(), "docs/u1.md");
    assert_ne!(
        v3, 0,
        "F03 research-only invalid stage G dep must block verify-run: {v3o}\n{v3e}"
    );
    assert!(
        !rms.run_dir.join("evidence/U001.verify").exists(),
        "F03 must not publish receipt"
    );
    let (r3, _j3, raw3) = rms.run_check_json(&[]);
    assert_eq!(r3, 2, "F03 run-check must block: {raw3}");
    assert!(raw3.contains("CONTRADICTORY_DEPENDENCY"), "{raw3}");

    // Positive control: research+implement permits stage G dep; switching back to research-only still lets active attempt cancel.
    let rm_hdr_impl = rm_hdr.replace("- mode: research-only", "- mode: research+implement");
    let rm_fp1 = rms.plan_fp_for(&rms.run_dir.join("research-plan.md"), None, "U001");
    rms.write_progress(&format!(
        "{rm_hdr_impl}| U001 | pending | C | SHARED_DISJOINT_WRITES | {rm_wr} | {rm_base} | docs/u1.md | none | none | pending | pending | {rm_fp1} | none | none | none | none |\n"
    ));
    assert_eq!(
        rms.dispatch_with_stage("U001", "rw1", "1", &rm_fp1, "G", "docs/u1.md")
            .0,
        0
    );
    assert_eq!(
        rms.verify_task(&rms.repo, "U001", ok_cmd(), "docs/u1.md").0,
        0
    );
    rms.write_progress(&format!(
        "{rm_hdr}| U001 | in_progress | G | SHARED_DISJOINT_WRITES | {rm_wr} | {rm_base} | docs/u1.md | none | none | pending | pending | {rm_fp1} | none | rw1 | 1 | {rm_fp1} |\n"
    ));
    assert_eq!(
        rms.dispatch_exit("U001", "rw1", true, "cancelled").0,
        0,
        "F03 exit recovery must stay allowed"
    );

    // F06: duplicate/conflicting --accept-result identities fail closed with exact reason.
    let ha = RunHarness::new("prd-r1-f06", "ship");
    write_lf(&ha.repo.join("src/a.txt"), "a\n");
    git_in(&ha.repo, &["add", "."]);
    git_in(&ha.repo, &["commit", "-qm", "seed f06"]);
    let abase = ha.head_sha();
    let awr = ha.repo_str();
    let aplan = "# F06\n- plan_id: test-plan\n- version: 1\n- risk: LOW\n- size: XS\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/a.txt\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n";
    ha.write_plan(aplan);
    let afp = ha.task_fp("T001");
    let ahdr = ha.progress_header(&abase, "1");
    assert_eq!(
        ha.dispatch_with_stage("T001", "w1", "1", &afp, "execution", "src/a.txt")
            .0,
        0
    );
    ha.write_progress(&format!(
        "{ahdr}{}",
        progress_row(
            "T001",
            "in_progress",
            "SHARED_DISJOINT_WRITES",
            &awr,
            &abase,
            "src/a.txt",
            "none",
            "pending",
            "pending",
            "pending",
            &afp,
            "w1",
            "1",
            &afp
        )
    ));
    let base_spec = format!(
        "run_id={},task=T001,agent=w1,attempt_id=T001#1,version=1,fp={afp},stage=execution,mode=SHARED_DISJOINT_WRITES,worker_root={awr}",
        ha.run_id
    );
    let (ok_rc, ok_j, ok_raw) = ha.run_check_json(&[
        "--accept-result",
        &format!("{base_spec},task_id=T001"),
        "--host-workers",
        "w1=exited",
    ]);
    assert_eq!(
        ok_rc, 0,
        "F06 identical duplicate positive control must pass: {ok_raw}"
    );
    assert_eq!(
        ok_j.get("result_acceptance").and_then(|v| v.as_str()),
        Some("RESULT_ACCEPT")
    );
    let other_fp = "f".repeat(64);
    for (label, extra) in [
        ("run_alias", "run=other-run"),
        ("task_id_alias", "task_id=T002"),
        ("unit_alias", "unit=T002"),
        ("impl_agent_alias", "impl_agent=w2"),
        ("subagent_id_alias", "agent_id=w1,subagent_id=w2"),
        ("attempt_id_alias", "dispatch_attempt_id=T001#2"),
        ("attempt_seq_dup", "attempt_seq=1,attempt_seq=2"),
        ("version_alias", "dispatch_plan_version=2"),
        ("fp_alias", &format!("dispatch_fingerprint={other_fp}")),
        ("fingerprint_dup", &format!("fingerprint={other_fp}")),
        ("stage_alias", "phase=review"),
        ("worker_root_dup", "worker_root=/tmp/other"),
        ("mode_alias", "exec_mode=ISOLATED_WRITES"),
        ("task_empty_override", "task="),
    ] {
        let spec = format!("{base_spec},{extra}");
        let r = ha.repo_str();
        let (rc, o, e) = ha.b3(&[
            "guard",
            "run-check",
            "--repo-root",
            &r,
            "--namespace",
            &ha.namespace,
            "--run-id",
            &ha.run_id,
            "--accept-result",
            &spec,
            "--host-workers",
            "w1=exited",
        ]);
        let raw = format!("{o}\n{e}");
        assert_eq!(rc, 1, "F06 {label} must exit 1: {raw}");
        assert!(
            raw.contains("conflicting duplicate --accept-result field"),
            "F06 {label}: {raw}"
        );
    }

    // F07: mixed-case run_status PASS/pass and pass/PASS agree across run-check and prune; conflicts fail closed.
    let hp = RunHarness::new("prd-r1-f07", "ship");
    write_lf(&hp.repo.join("src/a.txt"), "a\n");
    git_in(&hp.repo, &["add", "."]);
    git_in(&hp.repo, &["commit", "-qm", "seed f07"]);
    let pbase = hp.head_sha();
    let pwr = hp.repo_str();
    hp.write_plan(aplan);
    let pfp = hp.task_fp("T001");
    let pc1 = hp.commit_file("src/a.txt", "done\n", "impl f07");
    assert_eq!(
        hp.verify_task(&hp.repo, "T001", "echo ok", "src/a.txt").0,
        0
    );
    let phdr_base = hp.progress_header(&pbase, "1");
    for (label, status_lines) in [
        ("PASS_then_pass", "- run_status: PASS\n- run_status: pass\n"),
        ("pass_then_PASS", "- run_status: pass\n- run_status: PASS\n"),
    ] {
        let phdr = phdr_base.replace("- run_status: running\n", status_lines);
        hp.write_progress(&format!(
            "{phdr}{}",
            done_row(
                "T001",
                &pwr,
                &pbase,
                "src/a.txt",
                &pc1,
                &hp.receipt_path("T001"),
                &pfp,
                "none",
            )
        ));
        let (rc, j, raw) = hp.run_check_json(&[]);
        assert_eq!(rc, 0, "F07 {label} run-check must pass: {raw}");
        assert_eq!(
            j.get("governance")
                .and_then(|g| g.get("release"))
                .and_then(|v| v.as_str()),
            Some("CANDIDATE_READY"),
            "F07 {label}: {raw}"
        );
    }
    let bad_hdr = phdr_base.replace(
        "- run_status: running\n",
        "- run_status: PASS\n- run_status: running\n",
    );
    hp.write_progress(&format!(
        "{bad_hdr}{}",
        done_row(
            "T001",
            &pwr,
            &pbase,
            "src/a.txt",
            &pc1,
            &hp.receipt_path("T001"),
            &pfp,
            "none",
        )
    ));
    let (bc, _bj, braw) = hp.run_check_json(&[]);
    assert_eq!(bc, 2, "F07 conflicting run_status must exit 2: {braw}");
    assert!(
        braw.contains("contradictory_header_run_status"),
        "F07: {braw}"
    );
    let cur_dir = hp
        .run_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("current");
    if cur_dir.is_dir() {
        for ent in fs::read_dir(&cur_dir).unwrap().flatten() {
            let _ = fs::remove_file(ent.path());
        }
    }
    let (pr_bad, pr_bo, pr_be) = hp.b3(&["guard", "prune", "--repo-root", &pwr, "--keep", "0"]);
    assert_eq!(pr_bad, 0, "{pr_bo}\n{pr_be}");
    assert!(
        hp.run_dir.exists(),
        "F07 conflicting run_status must not be pruned: {pr_bo}"
    );

    let pass_lower = phdr_base.replace(
        "- run_status: running\n",
        "- run_status: pass\n- run_status: PASS\n",
    );
    hp.write_progress(&format!(
        "{pass_lower}{}",
        done_row(
            "T001",
            &pwr,
            &pbase,
            "src/a.txt",
            &pc1,
            &hp.receipt_path("T001"),
            &pfp,
            "none",
        )
    ));
    let (pr_ok, pr_oo, pr_oe) = hp.b3(&["guard", "prune", "--repo-root", &pwr, "--keep", "0"]);
    assert_eq!(pr_ok, 0, "{pr_oo}\n{pr_oe}");
    assert!(
        !hp.run_dir.exists(),
        "F07 mixed-case PASS/pass run must be prunable: {pr_oo}"
    );
}
