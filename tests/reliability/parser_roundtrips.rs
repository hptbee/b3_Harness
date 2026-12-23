//! B3 Harness v2.9.3 PR A (`T002`): Persisted schema characterization, seeded boundary fuzzing,
//! dynamic-route bracket matrix (`D1`), golden v2.9.2 fixtures, dispatch CSV/JSON round-trips,
//! `test_proof` Node summary consistency & `RequiredTestCase.attempt` separation (`S10`, `S11`,
//! `S12`, `S14`).
//!
//! Single-owner integration binary (`D3`, `F01`): mounted exclusively in
//! `tests/guard_security_and_behavior.rs` as `mod v293_parser_roundtrips;`.
//! Zero production behavior or public API changes (`F02`).

use std::fs;
use std::path::Path;

use b3::guard::plan::{
    compute_graph, compute_invalidation, compute_task_contract_fp, parse_evidence_index,
    parse_plan_markdown, validate_plan, PlanCheckOptions,
};
use b3::guard::test_proof::{
    encode_proven_cases_field, evaluate_required_cases, hash_proven_cases,
    parse_and_verify_proven_cases_field, parse_b3_test_results_v1, parse_node_test_events,
    RequiredCaseProofOutcome, RequiredTestCase,
};

use super::common::prop::{run_seeded_trials, SeededRng};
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

fn make_minimal_plan(scope: &str, task_count: usize, rng: &mut SeededRng) -> String {
    let dag = rng.gen_dag(task_count);
    let mut md = String::from(
        "# Seeded Plan\n- plan_id: seeded-plan\n- version: 1\n- risk: LOW\n- size: S\n\n## Scope\n- `src/**`\n\n## Original requirements\n- REQ1: Deterministic test requirement\n\n## Tasks\n",
    );
    for (i, deps) in dag.iter().enumerate() {
        let tid = format!("T{:03}", i + 1);
        let dep_csv = if deps.is_empty() {
            "[]".to_string()
        } else {
            let items: Vec<String> = deps
                .iter()
                .map(|d| format!("T{:03}@integrated", d + 1))
                .collect();
            format!("[{}]", items.join(", "))
        };
        let task_scope = if i == 0 {
            scope.to_string()
        } else {
            format!("src/task_{}.rs", i + 1)
        };
        md.push_str(&format!(
            "### {tid}\n- depends_on: {dep_csv}\n- reqs: REQ1\n- scope: {task_scope}\n- acceptance_criteria:\n  - AC1: verified for {tid}\n- verification: cargo test {tid}\n\n"
        ));
    }
    md
}

#[test]
fn v293_pra_parser_plan_and_evidence_index_boundary_fuzz() {
    // Classification: CURRENT_BEHAVIOR (zero-panic boundary fuzzing + deterministic DAG validation).

    // 1. >= 250 seeded malformed & boundary plan/evidence-index inputs must never panic.
    let executed = run_seeded_trials("v293_plan_boundary_fuzz", 250, |idx, _seed, rng| {
        let mut plan_md = String::new();
        let lines = rng.gen_inclusive(1, 14);
        for _ in 0..lines {
            let fragment = rng.gen_boundary_input();
            let prefix = *rng.choose(&[
                "# ",
                "## ",
                "### ",
                "- version: ",
                "- plan_id: ",
                "- depends_on: ",
                "- scope: ",
                "- watched_paths: ",
                "- reqs: ",
                "- verification: ",
                "- required_cases: ",
                "  - AC1: ",
                "| ",
                "",
            ]);
            plan_md.push_str(prefix);
            plan_md.push_str(&fragment);
            plan_md.push('\n');
        }
        let ev_md = format!(
            "# Evidence Index\n| source_id | ref | local_path | manifest_ref | freshness |\n| --- | --- | --- | --- | --- |\n| S1 | {} | {} | {} | exact |\n",
            rng.gen_boundary_input(),
            rng.gen_boundary_input(),
            rng.gen_boundary_input(),
        );
        let plan = parse_plan_markdown(&plan_md, Some(&ev_md));
        let _ = parse_evidence_index(&ev_md);
        let _ = validate_plan(&plan, "ship");
        let _ = compute_graph(&plan, "", "", "");

        // 2. Valid seeded DAG plans parse, validate, fingerprint deterministically, and compute invalidation.
        if idx % 5 == 0 {
            let task_count = rng.gen_inclusive(2, 6);
            let valid_md = make_minimal_plan("src/app.txt", task_count, rng);
            let p1 = parse_plan_markdown(&valid_md, None);
            let p2 = parse_plan_markdown(&valid_md, None);
            validate_plan(&p1, "ship").expect("valid seeded DAG must pass validate_plan");
            assert_eq!(p1.plan_fingerprint, p2.plan_fingerprint);
            assert_eq!(p1.tasks.len(), task_count);
            for t in &p1.tasks {
                let fp1 = compute_task_contract_fp(&p1, t).expect("task fp1");
                let fp2 = compute_task_contract_fp(&p2, t).expect("task fp2");
                assert_eq!(fp1, fp2, "task contract fp must be deterministic");
            }
            let graph = compute_graph(&p1, "", "", "").expect("compute_graph");
            assert_eq!(graph.tasks.len(), task_count);
            assert!(
                !graph.eligible_ids.is_empty(),
                "acyclic DAG must have >=1 eligible task"
            );
            assert!(
                !graph.critical_path.is_empty(),
                "acyclic DAG must have non-empty critical path"
            );

            let opts = PlanCheckOptions {
                changed_tasks_csv: &p1.tasks[0].id,
                ..Default::default()
            };
            let inv = compute_invalidation(&p1, &graph, None, &opts).expect("compute_invalidation");
            assert!(
                inv.items.iter().any(|item| item.id == p1.tasks[0].id),
                "changed root task must appear in invalidation set"
            );
        }
    });
    assert!(executed >= 1, "seeded plan fuzz must execute >= 1 trial");

    // 3. Deterministic invalid-plan controls guarantee cyclic & placeholder plans fail closed.
    let cyclic = concat!(
        "# Cyclic\n- version: 1\n## Tasks\n",
        "### T001\n- depends_on: [T002@integrated]\n- scope: src/a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
        "### T002\n- depends_on: [T001@integrated]\n- scope: src/b.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
    );
    let parsed = parse_plan_markdown(cyclic, None);
    assert!(
        validate_plan(&parsed, "ship").is_err(),
        "cyclic plan must fail validation"
    );

    let placeholder = concat!(
        "# Placeholder\n- version: 1\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: src/a.rs\n- acceptance_criteria:\n  - AC1: TBD\n- verification: echo ok\n",
    );
    let parsed_ph = parse_plan_markdown(placeholder, None);
    assert!(
        validate_plan(&parsed_ph, "ship").is_err(),
        "placeholder AC must fail validation"
    );
}

#[test]
fn v293_pra_parser_dispatch_paths_csv_vs_json_roundtrip() {
    // S10 — Classification: CURRENT_BEHAVIOR (CSV vs JSON read_snapshot path round-trip boundaries).
    let tmp = TempDirGuard::new("v293-dispatch-paths");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();

    // Create legitimate files: spaces, dynamic-route brackets, and Unicode.
    write_lf(&repo.join("src/with space/item.txt"), "space v1\n");
    write_lf(&repo.join("src/app/[id]/page.tsx"), "export default 1;\n");
    write_lf(&repo.join("src/unicode_tệp/note.txt"), "xin chao\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "add test files"]);

    let run_dir = ensure_test_run_dir(&repo, Some(&state_dir), "ship");
    let run_id = run_dir.file_name().unwrap().to_string_lossy().into_owned();
    let r = repo.to_string_lossy().into_owned();
    let sd = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", sd.as_str())];

    let plan_md = concat!(
        "# Dispatch Path Roundtrip\n- plan_id: dispatch-paths\n- version: 1\n- risk: LOW\n- size: S\n\n## Tasks\n",
        "### T001\n- depends_on: []\n- scope: src/with space/item.txt, src/unicode_tệp/note.txt\n- acceptance_criteria:\n  - AC1: space and unicode paths roundtrip\n- verification: echo ok\n\n",
        "### T002\n- depends_on: []\n- scope: src/app/[id]/page.tsx\n- acceptance_criteria:\n  - AC1: dynamic route bracket path\n- verification: echo ok\n",
    );
    write_lf(&run_dir.join("master-plan.md"), plan_md);
    let (pc, po, pe) = run_b3_env(
        &[
            "guard",
            "plan-check",
            "--repo-root",
            &r,
            "--plan-path",
            run_dir.join("master-plan.md").to_str().unwrap(),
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

    // 1. Space + Unicode write/read paths round-trip cleanly through dispatch record & list.
    let (dc1, do1, de1) = run_b3_env_combined(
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
            "agent-1",
            "--plan-version",
            "1",
            "--fingerprint",
            &fp1,
            "--mode",
            "SHARED_DISJOINT_WRITES",
            "--worker-root",
            &r,
            "--write-paths",
            "src/with space/item.txt",
            "--read-paths",
            "src/unicode_tệp/note.txt",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(dc1, 0, "record T001 failed: {do1}\n{de1}");
    assert!(do1.contains("DISPATCH_RECORDED:"), "got: {do1}");

    // Read persisted .dispatch file and verify both CSV write/read fields and JSON read_snapshot reload cleanly.
    let dispatch_files: Vec<_> = fs::read_dir(run_dir.join("dispatches"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("dispatch"))
        .collect();
    assert_eq!(dispatch_files.len(), 1);
    let raw_dispatch = fs::read_to_string(&dispatch_files[0]).unwrap();
    assert!(raw_dispatch.contains("schema=b3-dispatch-v1"));
    assert!(raw_dispatch.contains("write_paths=src/with space/item.txt"));
    assert!(raw_dispatch.contains("read_paths=src/unicode_tệp/note.txt"));
    assert!(
        raw_dispatch.contains(r#"read_snapshot=["src/unicode_tệp/note.txt"]"#),
        "expected structured JSON array read_snapshot: {raw_dispatch}"
    );

    let base_sha = git_in(&repo, &["rev-parse", "HEAD"]);
    write_lf(
        &run_dir.join("progress.md"),
        &format!(
            "# Progress\n- run_id: {run_id}\n- plan_id: dispatch-paths\n- plan_version: 1\n- run_base_sha: {base_sha}\n\n| Task | Status | Notes |\n| --- | --- | --- |\n| T001 | in_progress | - |\n| T002 | in_progress | - |\n"
        ),
    );

    let (lc, lo, le) = run_b3_env_combined(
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
    assert!(
        lc == 0 || lc == 2,
        "run-check dispatch reload failed: code={lc}\n{lo}\n{le}"
    );
    assert!(
        !lo.contains("DISPATCH_CORRUPT"),
        "reloading T001 dispatch must not report DISPATCH_CORRUPT: {lo}"
    );
    assert!(lo.contains("T001"), "expected T001 in run-check json: {lo}");

    // 2. Bracketed dynamic-route path `src/app/[id]/page.tsx` in run-dispatch (CURRENT_BEHAVIOR).
    let (dc2, do2, de2) = run_b3_env_combined(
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
            "T002",
            "--agent-id",
            "agent-2",
            "--plan-version",
            "1",
            "--fingerprint",
            &fp2,
            "--mode",
            "SHARED_DISJOINT_WRITES",
            "--worker-root",
            &r,
            "--write-paths",
            "src/app/[id]/page.tsx",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        dc2, 0,
        "run-dispatch accepts src/app/[id]/page.tsx in v2.9.2: {do2}\n{de2}"
    );
    // Reload via run-check must succeed without DISPATCH_CORRUPT.
    let (lc2, lo2, le2) = run_b3_env_combined(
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
    assert!(
        lc2 == 0 || lc2 == 2,
        "run-check reload after bracket path failed: code={lc2}\n{lo2}\n{le2}"
    );
    assert!(
        !lo2.contains("DISPATCH_CORRUPT"),
        "bracketed path must not trigger DISPATCH_CORRUPT: {lo2}"
    );
    assert!(
        lo2.contains("T002"),
        "expected T002 in run-check json: {lo2}"
    );

    // 3. Traversal / absolute paths in --write-paths fail closed before writing a corrupt record.
    let (bad_c, _bad_o, _bad_e) = run_b3_env_combined(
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
            "T003",
            "--agent-id",
            "agent-3",
            "--plan-version",
            "1",
            "--fingerprint",
            &fp2,
            "--mode",
            "SHARED_DISJOINT_WRITES",
            "--worker-root",
            &r,
            "--write-paths",
            "../outside.rs",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(bad_c, 0, "traversal path in --write-paths must be rejected");
}

#[test]
fn v293_pra_parser_dynamic_route_brackets_cross_guard_matrix() {
    // D1 / S11 — Classification: CONFIRMED_DEFECT (owned by PR D).
    // `plan-check` and `verify-run` accept legitimate Next.js/SvelteKit dynamic route path
    // `src/app/[id]/page.tsx`, whereas `context-cache` (`cache.rs:203`) currently rejects `[` `]`.

    let tmp = TempDirGuard::new("v293-dynamic-brackets");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();

    write_lf(
        &repo.join("src/app/[id]/page.tsx"),
        "export const id = 1;\n",
    );
    write_lf(
        &repo.join("src/app/[...slug]/page.tsx"),
        "export const slug = 1;\n",
    );
    write_lf(
        &repo.join("src/app/[[...slug]]/page.tsx"),
        "export const optSlug = 1;\n",
    );
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-qm", "add dynamic route files"]);

    let run_dir = ensure_test_run_dir(&repo, Some(&state_dir), "ship");
    let r = repo.to_string_lossy().into_owned();
    let sd = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", sd.as_str())];

    // 1. plan-check accepts src/app/[id]/page.tsx
    let plan_path = run_dir.join("master-plan.md");
    write_lf(
        &plan_path,
        "# Route Plan\n- version: 1\n## Tasks\n### T001\n- depends_on: []\n- scope: src/app/[id]/page.tsx\n- acceptance_criteria:\n  - AC1: route handled\n- verification: echo ok\n",
    );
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
    assert_eq!(pc, 0, "plan-check must accept [id] route: {po}\n{pe}");

    // 2. verify-run accepts --relevant-paths src/app/[id]/page.tsx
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
            "src/app/[id]/page.tsx",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(vc, 0, "verify-run must accept [id] route: {vo}\n{ve}");

    // 3. Positive control: `context-cache --action record` succeeds on normal path `src/app.txt`.
    let cache_ok_path = run_dir.join("context-cache-ok.ctx");
    let summary_path = run_dir.join("summary.md");
    write_lf(&summary_path, "# Summary\n");
    let (ok_c, ok_o, ok_e) = run_b3_env_combined(
        &[
            "guard",
            "context-cache",
            "--repo-root",
            &r,
            "--action",
            "record",
            "--cache-path",
            cache_ok_path.to_str().unwrap(),
            "--scope-id",
            "ok_scope",
            "--anchor-paths",
            "src/app.txt",
            "--scope-paths",
            "src/app.txt",
            "--summary-ref",
            summary_path.to_str().unwrap(),
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        ok_c, 0,
        "positive control context-cache --action record on src/app.txt must succeed: {ok_o}\n{ok_e}"
    );

    // 4. PR D: `context-cache` and `evidence-check` must accept dynamic-route bracket paths
    //    (`[id]`, `[...slug]`, `[[...slug]]`), detect mutations as STALE, and still reject unsafe paths.
    for (idx, route) in [
        "src/app/[id]/page.tsx",
        "src/app/[...slug]/page.tsx",
        "src/app/[[...slug]]/page.tsx",
    ]
    .iter()
    .enumerate()
    {
        let cache_path = run_dir.join(format!("context-cache-route-{idx}.ctx"));
        let (cc, co, ce) = run_b3_env_combined(
            &[
                "guard",
                "context-cache",
                "--repo-root",
                &r,
                "--action",
                "record",
                "--cache-path",
                cache_path.to_str().unwrap(),
                "--scope-id",
                &format!("route_scope_{idx}"),
                "--anchor-paths",
                route,
                "--scope-paths",
                route,
                "--summary-ref",
                summary_path.to_str().unwrap(),
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(
            cc, 0,
            "context-cache --action record must accept {route}: {co}\n{ce}"
        );
        let (ck_c, ck_o, ck_e) = run_b3_env_combined(
            &[
                "guard",
                "context-cache",
                "--repo-root",
                &r,
                "--action",
                "check",
                "--cache-path",
                cache_path.to_str().unwrap(),
                "--scope-id",
                &format!("route_scope_{idx}"),
                "--anchor-paths",
                route,
                "--scope-paths",
                route,
                "--summary-ref",
                summary_path.to_str().unwrap(),
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(
            ck_c, 0,
            "context-cache --action check must return FRESH for {route}: {ck_o}\n{ck_e}"
        );
        assert!(ck_o.contains("CONTEXT_FRESH:"), "{ck_o}");

        let m_path = run_dir.join(format!("evidence/route-{idx}.manifest"));
        let m_s = m_path.to_string_lossy().into_owned();
        let (ew_c, ew_o, ew_e) = run_b3_env_combined(
            &[
                "guard",
                "evidence-check",
                "--repo-root",
                &r,
                "--source-paths",
                route,
                "--manifest-path",
                &m_s,
                "--write-manifest",
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(
            ew_c, 0,
            "evidence-check --write-manifest must accept {route}: {ew_o}\n{ew_e}"
        );
        let (ec_c, ec_o, ec_e) = run_b3_env_combined(
            &[
                "guard",
                "evidence-check",
                "--repo-root",
                &r,
                "--source-paths",
                route,
                "--manifest-path",
                &m_s,
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(
            ec_c, 0,
            "evidence-check must return FRESH for {route}: {ec_o}\n{ec_e}"
        );
        assert!(ec_o.contains("EVIDENCE_FRESH:"), "{ec_o}");
    }

    // Mutate [id] route -> both context-cache and evidence-check must report STALE.
    write_lf(
        &repo.join("src/app/[id]/page.tsx"),
        "export const id = 2;\n",
    );
    let c0 = run_dir.join("context-cache-route-0.ctx");
    let (cs_c, cs_o, _cs_e) = run_b3_env_combined(
        &[
            "guard",
            "context-cache",
            "--repo-root",
            &r,
            "--action",
            "check",
            "--cache-path",
            c0.to_str().unwrap(),
            "--scope-id",
            "route_scope_0",
            "--anchor-paths",
            "src/app/[id]/page.tsx",
            "--scope-paths",
            "src/app/[id]/page.tsx",
            "--summary-ref",
            summary_path.to_str().unwrap(),
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(cs_c, 0, "mutated [id] route must stale context-cache");
    assert!(cs_o.contains("CONTEXT_STALE"), "{cs_o}");

    // 5. Standalone root-level dynamic-route directories (`[id]`, `[...slug]`, `[[...slug]]`):
    //    - `./`-prefixed form (`./[id]`, `./[...slug]`, `./[[...slug]]`) is unambiguous and yields
    //      identical canonical paths across plan, dispatch/verify (`fs.rs`), and context-cache.
    //    - Trailing-slash form (`[id]/`, ...) also works in plan and dispatch/verify (`context-cache`
    //      intentionally rejects trailing slashes via `test_contained_repo_path`).
    //    - Bare form (`[id]`, `[...slug]`, `[[...slug]]`) is explicitly list-wrapper syntax in
    //      bracket-wrapped CSV/plan grammars (`id`, `...slug`, `[...slug]`), whereas `context-cache`
    //      (`split_strict_paths`) has no list-wrapper stripping and treats them as literal paths.
    for (dir_name, expected_bare_unwrapped) in [
        ("[id]", "id"),
        ("[...slug]", "...slug"),
        ("[[...slug]]", "[...slug]"),
    ] {
        write_lf(
            &repo.join(format!("{dir_name}/page.tsx")),
            "export const rootRoute = 1;\n",
        );
        // Bare list-wrapper parity between plan parser and CSV path parser.
        let bare_plan = b3::guard::plan::parse_plan_markdown(
            &format!(
                "# Bare\n- version: 1\n## Tasks\n### T001\n- depends_on: []\n- scope: {dir_name}\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n"
            ),
            None,
        );
        let bare_csv =
            b3::fs::split_path_csv_checked(dir_name, "TEST", false, None).expect("bare csv");
        assert_eq!(
            bare_plan.tasks[0].scope,
            vec![expected_bare_unwrapped.to_string()],
            "plan parser treats bare {dir_name} as 1-item list wrapper"
        );
        assert_eq!(
            bare_csv,
            vec![expected_bare_unwrapped.to_string()],
            "dispatch/verify CSV parser matches plan parser on bare {dir_name}"
        );

        // Unambiguous `./`-prefixed (and trailing-slash) forms agree across plan and CSV parsers.
        for unambiguous in [format!("./{dir_name}"), format!("{dir_name}/")] {
            let p_plan = b3::guard::plan::parse_plan_markdown(
                &format!(
                    "# Unambig\n- version: 1\n## Tasks\n### T001\n- depends_on: []\n- scope: {unambiguous}\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n"
                ),
                None,
            );
            let p_csv =
                b3::fs::split_path_csv_checked(&unambiguous, "TEST", false, None).expect("csv");
            assert_eq!(
                p_plan.tasks[0].scope,
                vec![dir_name.to_string()],
                "plan parser preserves standalone directory {unambiguous}"
            );
            assert_eq!(
                p_csv,
                vec![dir_name.to_string()],
                "dispatch/verify CSV parser preserves standalone directory {unambiguous}"
            );
        }
    }
    git_in(&repo, &["add", "."]);
    git_in(
        &repo,
        &["commit", "-qm", "add standalone root dynamic routes"],
    );

    for (idx, dir_name) in ["[id]", "[...slug]", "[[...slug]]"].iter().enumerate() {
        let dot_form = format!("./{dir_name}");
        let root_rcpt = run_dir.join(format!("evidence/ROOT{idx}.verify"));
        let (rvc, rvo, rve) = run_b3_env_combined(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &r,
                "--task-id",
                &format!("ROOT{idx}"),
                "--verify-cmd",
                ok_cmd(),
                "--receipt-path",
                root_rcpt.to_str().unwrap(),
                "--relevant-paths",
                &dot_form,
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(
            rvc, 0,
            "verify-run must accept standalone {dot_form}: {rvo}\n{rve}"
        );
        // Round-trip the freshly created receipt through `verify-check` both without and with
        // `--relevant-paths`, plus `--reuse-from` reuse and mutation staleness detection.
        let (vchk_c, vchk_o, vchk_e) = run_b3_env_combined(
            &[
                "guard",
                "verify-check",
                "--repo-root",
                &r,
                "--receipt-path",
                root_rcpt.to_str().unwrap(),
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(
            vchk_c, 0,
            "verify-check (no --relevant-paths) must round-trip standalone {dot_form}: {vchk_o}\n{vchk_e}"
        );
        let (vchk_s_c, vchk_s_o, vchk_s_e) = run_b3_env_combined(
            &[
                "guard",
                "verify-check",
                "--repo-root",
                &r,
                "--receipt-path",
                root_rcpt.to_str().unwrap(),
                "--relevant-paths",
                &dot_form,
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(
            vchk_s_c, 0,
            "verify-check (--relevant-paths {dot_form}) must round-trip standalone {dot_form}: {vchk_s_o}\n{vchk_s_e}"
        );
        let reuse_rcpt = run_dir.join(format!("evidence/ROOT{idx}_REUSE.verify"));
        let (ru_c, ru_o, ru_e) = run_b3_env_combined(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &r,
                "--task-id",
                &format!("ROOT{idx}R"),
                "--verify-cmd",
                ok_cmd(),
                "--receipt-path",
                reuse_rcpt.to_str().unwrap(),
                "--relevant-paths",
                &dot_form,
                "--reuse-from",
                root_rcpt.to_str().unwrap(),
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(
            ru_c, 0,
            "verify-run --reuse-from must succeed for standalone {dot_form}: {ru_o}\n{ru_e}"
        );
        assert!(
            ru_o.contains("VERIFY_REUSED") || ru_o.contains("reused"),
            "verify-run --reuse-from must reuse standalone {dot_form} receipt rather than re-running: {ru_o}"
        );
        let (ru_chk_c, ru_chk_o, ru_chk_e) = run_b3_env_combined(
            &[
                "guard",
                "verify-check",
                "--repo-root",
                &r,
                "--receipt-path",
                reuse_rcpt.to_str().unwrap(),
                "--relevant-paths",
                &dot_form,
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(
            ru_chk_c, 0,
            "verify-check must validate reused standalone {dot_form} receipt: {ru_chk_o}\n{ru_chk_e}"
        );
        // Mutating a file under the standalone dynamic-route directory must turn verify-check stale.
        let route_file = repo.join(format!("{dir_name}/page.tsx"));
        let orig_route = fs::read_to_string(&route_file).unwrap();
        write_lf(&route_file, "export const rootRoute = 2;\n");
        let (st_c, st_o, _st_e) = run_b3_env_combined(
            &[
                "guard",
                "verify-check",
                "--repo-root",
                &r,
                "--receipt-path",
                root_rcpt.to_str().unwrap(),
            ],
            None,
            &envs,
            &[],
        );
        write_lf(&route_file, &orig_route);
        assert_ne!(
            st_c, 0,
            "verify-check must detect mutation under standalone {dot_form}: {st_o}"
        );
        assert!(
            st_o.contains("VERIFY_STALE"),
            "expected VERIFY_STALE after mutating {dir_name}/page.tsx, got: {st_o}"
        );
        for (tag, cache_arg) in [("dot", dot_form.as_str()), ("bare", *dir_name)] {
            let cache_p = run_dir.join(format!("context-cache-standalone-{idx}-{tag}.ctx"));
            let (cc, co, ce) = run_b3_env_combined(
                &[
                    "guard",
                    "context-cache",
                    "--repo-root",
                    &r,
                    "--action",
                    "record",
                    "--cache-path",
                    cache_p.to_str().unwrap(),
                    "--scope-id",
                    &format!("standalone_{idx}_{tag}"),
                    "--anchor-paths",
                    cache_arg,
                    "--scope-paths",
                    cache_arg,
                    "--summary-ref",
                    summary_path.to_str().unwrap(),
                ],
                None,
                &envs,
                &[],
            );
            assert_eq!(
                cc, 0,
                "context-cache must accept standalone {cache_arg} ({tag}): {co}\n{ce}"
            );
            let (kc, ko, ke) = run_b3_env_combined(
                &[
                    "guard",
                    "context-cache",
                    "--repo-root",
                    &r,
                    "--action",
                    "check",
                    "--cache-path",
                    cache_p.to_str().unwrap(),
                    "--scope-id",
                    &format!("standalone_{idx}_{tag}"),
                    "--anchor-paths",
                    cache_arg,
                    "--scope-paths",
                    cache_arg,
                    "--summary-ref",
                    summary_path.to_str().unwrap(),
                ],
                None,
                &envs,
                &[],
            );
            assert_eq!(
                kc, 0,
                "context-cache check must hit on standalone {cache_arg} ({tag}): {ko}\n{ke}"
            );
            assert!(ko.contains("CONTEXT_FRESH:"), "{ko}");
        }
    }

    let m0 = run_dir.join("evidence/route-0.manifest");
    let (es_c, es_o, _es_e) = run_b3_env_combined(
        &[
            "guard",
            "evidence-check",
            "--repo-root",
            &r,
            "--source-paths",
            "src/app/[id]/page.tsx",
            "--manifest-path",
            m0.to_str().unwrap(),
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(es_c, 0, "mutated [id] route must stale evidence-check");
    assert!(es_o.contains("EVIDENCE_STALE"), "{es_o}");

    // Negative controls: traversal, wildcards, backticks, control chars remain rejected.
    let bad_cache = run_dir.join("context-cache-bad.ctx");
    for bad in [
        "../outside.tsx",
        "src/app/*.tsx",
        "src/app/?.tsx",
        "`src/app/page.tsx`",
        "src/app/bad\x07.tsx",
    ] {
        let (bc, _bo, _be) = run_b3_env_combined(
            &[
                "guard",
                "context-cache",
                "--repo-root",
                &r,
                "--action",
                "record",
                "--cache-path",
                bad_cache.to_str().unwrap(),
                "--scope-id",
                "bad_scope",
                "--anchor-paths",
                bad,
                "--scope-paths",
                bad,
                "--summary-ref",
                summary_path.to_str().unwrap(),
            ],
            None,
            &envs,
            &[],
        );
        assert_ne!(
            bc, 0,
            "unsafe path {bad:?} must fail closed in context-cache"
        );
    }
}

#[test]
fn v293_pra_parser_review_ledger_pipes_and_meta_characterization() {
    // S11 — Classification: CONFIRMED_DEFECT (owned by PR D).
    // Verifies how `review-ledger` handles `|` in unit rationale/findings and unknown `meta` keys.
    let tmp = TempDirGuard::new("v293-ledger-roundtrip");
    let repo = tmp.path.join("repo");
    let base_sha = clone_seeded_git_repo(&repo);
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();

    write_lf(&repo.join("src/app.txt"), "v2 change\n");
    git_in(&repo, &["add", "src/app.txt"]);
    git_in(&repo, &["commit", "-qm", "candidate change"]);

    let run_dir = ensure_test_run_dir(&repo, Some(&state_dir), "ship");
    let r = repo.to_string_lossy().into_owned();
    let sd = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", sd.as_str())];

    let ledger_path = run_dir.join("review-loop/ledger.md");
    let ledger_s = ledger_path.to_string_lossy().into_owned();
    let (ic, io, ie) = run_b3_env_combined(
        &[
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
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(ic, 0, "review-ledger init failed: {io}\n{ie}");

    let raw_ledger = fs::read_to_string(&ledger_path).unwrap();
    let unit_id = raw_ledger
        .lines()
        .find_map(|l| {
            let t = l.trim();
            if t.starts_with("| U") {
                t.split('|').nth(1).map(|s| s.trim().to_string())
            } else {
                None
            }
        })
        .expect("at least one unit row in ledger");

    // 1. Unknown metadata key preservation seam (`ledger.rs` fixed KEYS whitelist drops extra keys).
    let with_extra_meta = raw_ledger.replace(
        "schema=b3-review-ledger-v1\n",
        "schema=b3-review-ledger-v1\nfuture_v293_key=keep_me\n",
    );
    write_lf(&ledger_path, &with_extra_meta);

    let rcpt = run_dir.join("evidence/U001.verify");
    let (vc, vo, ve) = run_b3_env_combined(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            &r,
            "--task-id",
            "U001",
            "--verify-cmd",
            ok_cmd(),
            "--receipt-path",
            rcpt.to_str().unwrap(),
            "--relevant-paths",
            "src/app.txt",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(vc, 0, "verify-run failed: {vo}\n{ve}");

    let (uc, uo, ue) = run_b3_env_combined(
        &[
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
            "--rationale",
            "checked a | b invariant",
            "--receipt-path",
            rcpt.to_str().unwrap(),
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(uc, 0, "review-ledger update failed: {uo}\n{ue}");
    let updated = fs::read_to_string(&ledger_path).unwrap();
    // PR D: unknown optional metadata keys MUST survive update and remain stable across reloads.
    assert!(
        updated.contains("future_v293_key=keep_me"),
        "PR D: serialize_review_ledger must preserve unknown optional meta keys: {updated}"
    );
    // PR D: literal `|` in rationale must be losslessly escaped as `\|` and reload cleanly.
    assert!(
        updated.contains(r"| checked a \| b invariant |"),
        "PR D: literal `|` in rationale must escape losslessly as `\\|`: {updated}"
    );
    let (ck_c, ck_o, ck_e) = run_b3_env_combined(
        &[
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
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        ck_c, 0,
        "losslessly escaped ledger must reload cleanly: {ck_o}\n{ck_e}"
    );

    // Literal backslashes + pipes round-trip cleanly across two repeated updates without double-escaping.
    let complex_rat = r"src\foo.rs | bar";
    let mut prev_bytes = Vec::new();
    for cycle in 0..2 {
        let (rc2, o2, e2) = run_b3_env_combined(
            &[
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
                r"none",
                "--rationale",
                complex_rat,
                "--receipt-path",
                rcpt.to_str().unwrap(),
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(rc2, 0, "cycle {cycle} update failed: {o2}\n{e2}");
        let cur = fs::read_to_string(&ledger_path).unwrap();
        assert!(
            cur.contains("future_v293_key=keep_me"),
            "cycle {cycle}: unknown meta key lost: {cur}"
        );
        assert!(
            cur.contains(r"| src\foo.rs \| bar |"),
            "cycle {cycle}: expected backslash-run-before-pipe cell (no double-escaping): {cur}"
        );
        let (cc2, co2, ce2) = run_b3_env_combined(
            &[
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
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(cc2, 0, "cycle {cycle} check failed: {co2}\n{ce2}");
        if cycle == 0 {
            prev_bytes = fs::read(&ledger_path).unwrap();
        } else {
            let cur_bytes = fs::read(&ledger_path).unwrap();
            let norm = |b: &[u8]| -> String {
                String::from_utf8_lossy(b)
                    .lines()
                    .filter(|l| !l.starts_with("passes_used=") && !l.starts_with("pass|"))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            assert_eq!(
                norm(&cur_bytes),
                norm(&prev_bytes),
                "repeated update/reload cycle must remain stable"
            );
        }
    }

    // Multiline and control-char inputs must fail closed WITHOUT mutating persisted ledger.
    let before_bad = fs::read(&ledger_path).unwrap();
    for bad_rat in ["line1\nline2", "line1\rline2", "bad\x07bell"] {
        let (bc, _bo, _be) = run_b3_env_combined(
            &[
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
                "--rationale",
                bad_rat,
            ],
            None,
            &envs,
            &[],
        );
        assert_ne!(
            bc, 0,
            "multiline/control-char rationale {bad_rat:?} must fail closed"
        );
        assert_eq!(
            fs::read(&ledger_path).unwrap(),
            before_bad,
            "rejected update must leave ledger byte-for-byte unchanged"
        );
    }

    // Duplicate metadata key & bare CR in persisted ledger fail closed as LEDGER_CORRUPT.
    let good_text = String::from_utf8(before_bad.clone()).unwrap();
    write_lf(
        &ledger_path,
        &good_text.replace(
            "schema=b3-review-ledger-v1\n",
            "schema=b3-review-ledger-v1\nschema=b3-review-ledger-v1\n",
        ),
    );
    let (dk_c, dk_o, dk_e) = run_b3_env_combined(
        &[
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
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(dk_c, 0, "duplicate metadata key must fail closed");
    assert!(
        format!("{dk_o}\n{dk_e}").contains("LEDGER_CORRUPT"),
        "{dk_o}\n{dk_e}"
    );

    fs::write(
        &ledger_path,
        good_text.replace("future_v293_key=keep_me", "future_v293_key=a\rb"),
    )
    .unwrap();
    let (cr_c, cr_o, cr_e) = run_b3_env_combined(
        &[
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
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(cr_c, 0, "bare CR in persisted ledger must fail closed");
    assert!(
        format!("{cr_o}\n{cr_e}").contains("LEDGER_CORRUPT"),
        "{cr_o}\n{cr_e}"
    );

    // Legacy pre-PR-D serialized ledger fixture with consecutive backslashes (UNC, Windows, regex, trailing).
    // Reload + unrelated update + reload must preserve ALL literal backslashes verbatim without halving.
    let legacy_rat = r"\\server\share C:\\Users\\dev\\file regex \\d+\\s+ trail\\";
    write_lf(
        &ledger_path,
        &good_text.replace(r"| src\foo.rs \| bar |", &format!("| {legacy_rat} |")),
    );
    let (lg_c, lg_o, lg_e) = run_b3_env_combined(
        &[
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
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        lg_c, 0,
        "legacy pre-PR-D backslashes in rationale must reload cleanly: {lg_o}\n{lg_e}"
    );
    let (lgu_c, lgu_o, lgu_e) = run_b3_env_combined(
        &[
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
            "--findings",
            "none",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        lgu_c, 0,
        "unrelated update on legacy ledger failed: {lgu_o}\n{lgu_e}"
    );
    let after_legacy = fs::read_to_string(&ledger_path).unwrap();
    assert!(
        after_legacy.contains(&format!("| {legacy_rat} |")),
        "F04: legacy consecutive backslashes must survive update/reload verbatim:\n{after_legacy}"
    );
    // And a\|b encodes as a\\\|b (2*1+1 backslashes before pipe) and round-trips losslessly.
    let (ap_c, ap_o, ap_e) = run_b3_env_combined(
        &[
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
            "--rationale",
            r"a\|b",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(ap_c, 0, "F04 update a\\|b failed: {ap_o}\n{ap_e}");
    let after_ap = fs::read_to_string(&ledger_path).unwrap();
    assert!(
        after_ap.contains(r"| a\\\|b |"),
        "F04: expected backslash-run-before-pipe encoding a\\\\\\|b:\n{after_ap}"
    );
    let (apc_c, apc_o, apc_e) = run_b3_env_combined(
        &[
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
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        apc_c, 0,
        "F04 check after a\\|b write must succeed: {apc_o}\n{apc_e}"
    );
    let (apu_c, apu_o, apu_e) = run_b3_env_combined(
        &[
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
            "--findings",
            "none",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        apu_c, 0,
        "F04 unrelated update after a\\|b must succeed: {apu_o}\n{apu_e}"
    );
    let after_ap_rt = fs::read_to_string(&ledger_path).unwrap();
    assert!(
        after_ap_rt.contains(r"| a\\\|b |"),
        "F04: a\\|b must survive reload/rewrite losslessly:\n{after_ap_rt}"
    );
    let (apc2_c, apc2_o, apc2_e) = run_b3_env_combined(
        &[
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
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        apc2_c, 0,
        "F04 check after unrelated rewrite must succeed: {apc2_o}\n{apc2_e}"
    );
}

#[test]
fn v293_pra_parser_evidence_manifest_and_verify_receipt_golden_v292() {
    // S11 / F04 — Classification: CURRENT_BEHAVIOR (golden v2.9.2 reload & fail-closed tamper checks).
    let tmp = TempDirGuard::new("v293-golden-v292");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();

    let run_dir = ensure_test_run_dir(&repo, Some(&state_dir), "ship");
    let r = repo.to_string_lossy().into_owned();
    let sd = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", sd.as_str())];

    // 1. Golden v2.9.2 evidence manifest write -> check -> tamper -> unknown-key characterization.
    let manifest_path = run_dir.join("evidence/sources.manifest");
    let m_str = manifest_path.to_string_lossy().into_owned();
    let (wc, wo, we) = run_b3_env_combined(
        &[
            "guard",
            "evidence-check",
            "--repo-root",
            &r,
            "--source-paths",
            "src/app.txt,docs/guide.md",
            "--manifest-path",
            &m_str,
            "--write-manifest",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(wc, 0, "evidence-check --write failed: {wo}\n{we}");
    let golden_manifest = fs::read_to_string(&manifest_path).unwrap();
    assert!(golden_manifest.contains("schema=b3-evidence-v1"));

    let (cc, co, ce) = run_b3_env_combined(
        &[
            "guard",
            "evidence-check",
            "--repo-root",
            &r,
            "--source-paths",
            "src/app.txt,docs/guide.md",
            "--manifest-path",
            &m_str,
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(cc, 0, "golden v2.9.2 manifest check failed: {co}\n{ce}");
    assert!(co.contains("EVIDENCE_FRESH:"), "got: {co}");

    // PR D: compatible additive optional metadata lines are accepted while preserving freshness checks.
    let with_unknown = format!("{golden_manifest}future_key=v293\n");
    write_lf(&manifest_path, &with_unknown);
    let (uk_c, uk_o, uk_e) = run_b3_env_combined(
        &[
            "guard",
            "evidence-check",
            "--repo-root",
            &r,
            "--source-paths",
            "src/app.txt,docs/guide.md",
            "--manifest-path",
            &m_str,
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        uk_c, 0,
        "PR D: b3-evidence-v1 must accept compatible additive optional metadata: {uk_o}\n{uk_e}"
    );
    assert!(uk_o.contains("EVIDENCE_FRESH:"), "{uk_o}");

    // Negative controls: duplicate authoritative/optional keys, UTF-8 byte-64 boundary,
    // trailing/extra leading space on file=, bare CR, and non-UTF-8 manifest bytes fail closed as INVALID.
    let dup_schema = format!("schema=b3-evidence-v1\n{golden_manifest}");
    let dup_opt = format!("{golden_manifest}future_key=a\nfuture_key=b\n");
    let utf8_64 = format!(
        "{golden_manifest}file={}é{} src/app.txt\n",
        "a".repeat(63),
        "b".repeat(10)
    );
    let trailing_sp = golden_manifest
        .lines()
        .map(|l| {
            if l.starts_with("file=") {
                format!("{l}   ")
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let double_sp = golden_manifest.replace(" src/app.txt", "  src/app.txt");
    let bare_cr = format!("{golden_manifest}future_key=a\rb\n");
    for (label, bad_bytes) in [
        ("dup_schema", dup_schema.into_bytes()),
        ("dup_opt", dup_opt.into_bytes()),
        ("utf8_64", utf8_64.into_bytes()),
        ("trailing_sp", trailing_sp.into_bytes()),
        ("double_sp", double_sp.into_bytes()),
        ("bare_cr", bare_cr.into_bytes()),
        ("non_utf8", vec![0xff, 0xfe, b'\n']),
    ] {
        fs::write(&manifest_path, &bad_bytes).unwrap();
        let (bc, bo, be) = run_b3_env_combined(
            &[
                "guard",
                "evidence-check",
                "--repo-root",
                &r,
                "--source-paths",
                "src/app.txt,docs/guide.md",
                "--manifest-path",
                &m_str,
            ],
            None,
            &envs,
            &[],
        );
        let combined = format!("{bo}\n{be}");
        assert_ne!(
            bc, 0,
            "{label}: malformed manifest must fail closed: {combined}"
        );
        assert!(
            !combined.contains("panicked"),
            "{label}: malformed manifest must not panic: {combined}"
        );
        assert!(
            combined.contains("EVIDENCE_MISSING"),
            "{label}: expected EVIDENCE_MISSING error: {combined}"
        );
        if label == "non_utf8" {
            assert!(
                !combined.contains("missing manifest"),
                "non-UTF-8 manifest must report INVALID, not MISSING: {combined}"
            );
        }
    }

    // Restore valid manifest, then verify literal comma path fails before overwriting it.
    write_lf(&manifest_path, &golden_manifest);
    write_lf(&repo.join("src/a,b.txt"), "comma file\n");
    let (cm_c, _cm_o, _cm_e) = run_b3_env_combined(
        &[
            "guard",
            "evidence-check",
            "--repo-root",
            &r,
            "--source-paths",
            "src/a,b.txt",
            "--manifest-path",
            &m_str,
            "--write-manifest",
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(
        cm_c, 0,
        "literal comma path must fail closed before writing manifest"
    );
    assert_eq!(
        fs::read_to_string(&manifest_path).unwrap(),
        golden_manifest,
        "rejected --write-manifest must leave existing manifest unchanged"
    );

    // F05: repository containing `src/a,b`, `src/a`, `b`, and `src/b` must reject absolute
    // `<repo>/src/a,b` and relative `src/a,b` (never silently hashing `src/a` and `b`),
    // while legitimate multi-file CSV `<repo>/src/a,<repo>/src/b` and `src/a,src/b` succeed.
    write_lf(&repo.join("src/a,b"), "combined comma file\n");
    write_lf(&repo.join("src/a"), "fragment a\n");
    write_lf(&repo.join("b"), "fragment b\n");
    write_lf(&repo.join("src/b"), "file b\n");
    let repo_slash = repo.to_string_lossy().replace('\\', "/");
    let abs_comma = format!("{repo_slash}/src/a,b");
    let abs_pair = format!("{repo_slash}/src/a,{repo_slash}/src/b");
    for (label, src_arg, write_flag) in [
        ("abs_comma_write", abs_comma.as_str(), true),
        ("abs_comma_check", abs_comma.as_str(), false),
        ("rel_comma_write", "src/a,b", true),
        ("rel_comma_check", "src/a,b", false),
    ] {
        let mut args = vec![
            "guard",
            "evidence-check",
            "--repo-root",
            &r,
            "--source-paths",
            src_arg,
            "--manifest-path",
            &m_str,
        ];
        if write_flag {
            args.push("--write-manifest");
        }
        let (fc, fo, fe) = run_b3_env_combined(&args, None, &envs, &[]);
        assert_ne!(fc, 0, "F05 {label} must reject comma path: {fo}\n{fe}");
        assert!(
            format!("{fo}\n{fe}").contains("unsupported comma path"),
            "F05 {label} expected unsupported comma path: {fo}\n{fe}"
        );
        assert_eq!(
            fs::read_to_string(&manifest_path).unwrap(),
            golden_manifest,
            "F05 {label} must not mutate manifest"
        );
    }
    let f05_manifest = run_dir.join("evidence/f05-pair.manifest");
    let f05_m_str = f05_manifest.to_string_lossy().into_owned();
    for (label, src_arg) in [("abs_pair", abs_pair.as_str()), ("rel_pair", "src/a,src/b")] {
        let (pc, po, pe) = run_b3_env_combined(
            &[
                "guard",
                "evidence-check",
                "--repo-root",
                &r,
                "--source-paths",
                src_arg,
                "--manifest-path",
                &f05_m_str,
                "--write-manifest",
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(pc, 0, "F05 {label} write must succeed: {po}\n{pe}");
        let (cc, co, ce) = run_b3_env_combined(
            &[
                "guard",
                "evidence-check",
                "--repo-root",
                &r,
                "--source-paths",
                src_arg,
                "--manifest-path",
                &f05_m_str,
            ],
            None,
            &envs,
            &[],
        );
        assert_eq!(cc, 0, "F05 {label} check must succeed: {co}\n{ce}");
        assert!(co.contains("EVIDENCE_FRESH:"), "F05 {label}: {co}");
    }

    // Restore valid manifest, then mutate source bytes -> must report stale.
    write_lf(&manifest_path, &golden_manifest);
    write_lf(&repo.join("src/app.txt"), "mutated content\n");
    let (st_c, st_o, _st_e) = run_b3_env_combined(
        &[
            "guard",
            "evidence-check",
            "--repo-root",
            &r,
            "--source-paths",
            "src/app.txt,docs/guide.md",
            "--manifest-path",
            &m_str,
        ],
        None,
        &envs,
        &[],
    );
    assert_ne!(st_c, 0, "mutated source must fail evidence-check");
    assert!(st_o.contains("EVIDENCE_STALE"), "got: {st_o}");

    // 2. Frozen golden v2.9.2 `b3-verify-v1` literal fixture (no `attempt_seq`, `run_id`, or PR B fields).
    //    Extract ONLY the dynamic per-host/per-repo hashes (`head_sha`, `tree_hash`, `env_hash`,
    //    `command_sha256`) from a throwaway probe, delete the probe, then materialize the frozen v2.9.2
    //    schema independently of future writer changes (F04).
    let probe_rcpt = run_dir.join("evidence/_dyn_probe.verify");
    let probe_s = probe_rcpt.to_string_lossy().into_owned();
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
            &probe_s,
            "--relevant-paths",
            "src/app.txt",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(vc, 0, "dynamic probe verify-run failed: {vo}\n{ve}");
    let probe_text = fs::read_to_string(&probe_rcpt).unwrap();
    let kv_val = |key: &str| -> String {
        let pref = format!("{key}=");
        probe_text
            .lines()
            .find_map(|l| l.strip_prefix(&pref))
            .unwrap_or_else(|| panic!("missing {key} in probe receipt:\n{probe_text}"))
            .to_string()
    };
    let dyn_head_sha = kv_val("head_sha");
    let dyn_tree_hash = kv_val("tree_hash");
    let dyn_cmd_sha = kv_val("command_sha256");
    let dyn_env_hash = kv_val("env_hash");
    assert_eq!(
        dyn_tree_hash.len(),
        40,
        "v2.9.2 tree_hash must be 40-hex SHA-1"
    );
    let _ = fs::remove_file(&probe_rcpt);
    let _ = fs::remove_file(format!("{probe_s}.log"));

    // Materialize frozen v2.9.2 golden receipt + companion log (exact v2.9.2 key set, zero PR B keys).
    // Remove `.run-schema` from `run_dir` to model a genuine pre-v2.9.3 LegacyV1 run (F04),
    // and test AttemptAwareV2 fail-closed behavior in a fresh run below.
    let _ = fs::remove_file(run_dir.join(".run-schema"));
    let golden_log = run_dir.join("evidence/golden-v292.verify.log");
    let golden_log_body = "ok\n";
    write_lf(&golden_log, golden_log_body);
    let golden_log_sha = b3::fs::sha256_bytes_hex(golden_log_body.as_bytes());
    let golden_log_s = golden_log.to_string_lossy().replace('\\', "/");
    let golden_rcpt_path = run_dir.join("evidence/golden-v292.verify");
    let golden_rcpt_s = golden_rcpt_path.to_string_lossy().into_owned();
    let golden_v292_literal = format!(
        "schema=b3-verify-v1\n\
         task_id=T001\n\
         scope=scoped\n\
         head_sha={dyn_head_sha}\n\
         tree_hash={dyn_tree_hash}\n\
         relevant_paths=src/app.txt\n\
         exit_code=0\n\
         status=PASS\n\
         duration_ms=12\n\
         command={cmd}\n\
         command_sha256={dyn_cmd_sha}\n\
         env_hash={dyn_env_hash}\n\
         log_path={golden_log_s}\n\
         log_sha256={golden_log_sha}\n\
         timestamp_utc=2026-12-22T00:00:00Z\n",
        cmd = ok_cmd()
    );
    write_lf(&golden_rcpt_path, &golden_v292_literal);
    assert!(
        !golden_v292_literal.contains("attempt_seq="),
        "frozen v2.9.2 fixture must omit attempt_seq"
    );

    let (vk_c, vk_o, vk_e) = run_b3_env_combined(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            &r,
            "--receipt-path",
            &golden_rcpt_s,
            "--relevant-paths",
            "src/app.txt",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        vk_c, 0,
        "frozen golden v2.9.2 verify-check failed: {vk_o}\n{vk_e}"
    );

    // Tamper tree_hash with a syntactically VALID 40-hex stale hash (NOT 64-hex malformed format!)
    // -> verify-check must fail with exit 2 and VERIFY_STALE (not VERIFY_CORRUPT).
    let mut stale_tree_hash = dyn_tree_hash.clone();
    stale_tree_hash.replace_range(
        0..1,
        if dyn_tree_hash.starts_with('0') {
            "1"
        } else {
            "0"
        },
    );
    assert_eq!(stale_tree_hash.len(), 40);
    assert_ne!(stale_tree_hash, dyn_tree_hash);
    let tampered = golden_v292_literal.replacen(
        &format!("tree_hash={dyn_tree_hash}\n"),
        &format!("tree_hash={stale_tree_hash}\n"),
        1,
    );
    write_lf(&golden_rcpt_path, &tampered);
    let (tc, to, te) = run_b3_env_combined(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            &r,
            "--receipt-path",
            &golden_rcpt_s,
            "--relevant-paths",
            "src/app.txt",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        tc, 2,
        "valid 40-hex stale tree_hash must exit 2 (VERIFY_STALE), got {tc}: {to}\n{te}"
    );
    assert!(
        format!("{to}\n{te}").contains("VERIFY_STALE:"),
        "expected VERIFY_STALE (not VERIFY_CORRUPT) on valid 40-hex stale hash: {to}\n{te}"
    );

    // 3. F04 companion check: in a fresh AttemptAwareV2 run (with .run-schema intact), the exact
    //    same legacy v2.9.2 receipt missing run_id/verifier_kind/fp_version MUST fail closed
    //    (never infer legacy fallback from absent fields).
    let v2_state = tmp.path.join("state-v2");
    fs::create_dir_all(&v2_state).unwrap();
    let v2_run_dir = ensure_test_run_dir(&repo, Some(&v2_state), "ship");
    assert!(
        v2_run_dir.join(".run-schema").is_file(),
        "new AttemptAwareV2 run must contain .run-schema"
    );
    let v2_log = v2_run_dir.join("evidence/legacy-drop.verify.log");
    write_lf(&v2_log, golden_log_body);
    let v2_log_s = v2_log.to_string_lossy().replace('\\', "/");
    let v2_rcpt = v2_run_dir.join("evidence/legacy-drop.verify");
    let v2_rcpt_s = v2_rcpt.to_string_lossy().into_owned();
    let v2_dropped = golden_v292_literal.replace(&golden_log_s, &v2_log_s);
    write_lf(&v2_rcpt, &v2_dropped);
    let v2_sd = v2_state.to_string_lossy().into_owned();
    let v2_envs = [("B3_STATE_DIR", v2_sd.as_str())];
    let (v2_c, v2_o, v2_e) = run_b3_env_combined(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            &r,
            "--receipt-path",
            &v2_rcpt_s,
            "--relevant-paths",
            "src/app.txt",
        ],
        None,
        &v2_envs,
        &[],
    );
    assert_ne!(
        v2_c, 0,
        "F04: legacy receipt missing PR B identity fields must fail closed inside AttemptAwareV2 run: {v2_o}\n{v2_e}"
    );
    assert!(
        format!("{v2_o}\n{v2_e}").contains("VERIFY_ATTEMPT_MISSING")
            || format!("{v2_o}\n{v2_e}").contains("VERIFY_CORRUPT"),
        "expected fail-closed schema/identity rejection on AttemptAwareV2 run: {v2_o}\n{v2_e}"
    );
}

#[test]
fn v293_pra_parser_test_proof_node_summary_and_attempt_separation() {
    // S12 — Classification: CURRENT_BEHAVIOR (Node summary parity + RequiredTestCase.attempt
    // strictly orthogonal to dispatch attempt identity).
    let tmp = TempDirGuard::new("v293-test-proof");
    let root = &tmp.path;

    // 1. RequiredTestCase.attempt (test runner retry) parses, encodes, hashes, and evaluates cleanly.
    let spec_attempt_2 =
        "file=tests/auth.test.mjs|suite=Auth::Token|case=rejects expired|params=v1|shard=1/2|attempt=2";
    let parsed_case = RequiredTestCase::parse(spec_attempt_2).expect("parse required case");
    assert_eq!(parsed_case.attempt, Some(2));
    assert_eq!(parsed_case.file, "tests/auth.test.mjs");
    assert_eq!(parsed_case.suite, vec!["Auth", "Token"]);

    let encoded = encode_proven_cases_field(std::slice::from_ref(&parsed_case));
    let digest = hash_proven_cases(std::slice::from_ref(&parsed_case));
    let decoded = parse_and_verify_proven_cases_field(&encoded, &digest)
        .expect("proven_cases field round-trip");
    assert_eq!(decoded, vec![parsed_case.clone()]);

    // Tampered hash must fail closed.
    let bad_digest = "f".repeat(64);
    assert!(
        parse_and_verify_proven_cases_field(&encoded, &bad_digest).is_err(),
        "tampered proven_cases_sha256 must fail closed"
    );

    // 2. Consistent Node test:summary (entryFile + root) proves RequiredTestCase(attempt=2).
    let valid_ndjson = concat!(
        r#"{"type":"test:start","data":{"name":"Auth","nesting":0,"file":"tests/auth.test.mjs"}}"#,
        "\n",
        r#"{"type":"test:start","data":{"name":"Token","nesting":1,"file":"tests/auth.test.mjs"}}"#,
        "\n",
        r#"{"type":"test:start","data":{"name":"rejects expired","nesting":2,"file":"tests/auth.test.mjs"}}"#,
        "\n",
        r#"{"type":"test:pass","data":{"name":"rejects expired","nesting":2,"file":"tests/auth.test.mjs","params":"v1","shard":"1/2","attempt":2,"details":{"type":"test"}}}"#,
        "\n",
        r#"{"type":"test:pass","data":{"name":"Token","nesting":1,"file":"tests/auth.test.mjs","details":{"type":"suite"}}}"#,
        "\n",
        r#"{"type":"test:pass","data":{"name":"Auth","nesting":0,"file":"tests/auth.test.mjs","details":{"type":"suite"}}}"#,
        "\n",
        r#"{"type":"test:summary","data":{"success":true,"file":"tests/auth.test.mjs","counts":{"tests":1,"passed":1,"failed":0,"cancelled":0,"skipped":0,"todo":0}}}"#,
        "\n",
        r#"{"type":"test:summary","data":{"success":true,"counts":{"tests":1,"passed":1,"failed":0,"cancelled":0,"skipped":0,"todo":0}}}"#,
        "\n",
    );
    let rep = parse_node_test_events(root, valid_ndjson);
    assert!(rep.complete, "valid stream must be complete: {rep:?}");
    assert!(!rep.suite_failed);
    match evaluate_required_cases(std::slice::from_ref(&parsed_case), &rep, 0) {
        RequiredCaseProofOutcome::Proven { proven_cases, .. } => {
            assert_eq!(proven_cases, vec![parsed_case.clone()]);
        }
        other => panic!("expected Proven for attempt=2 case, got: {other:?}"),
    }

    // Wrong runner attempt (attempt=1 instead of attempt=2) must NOT prove attempt=2.
    let wrong_attempt_ndjson = valid_ndjson.replace(r#""attempt":2"#, r#""attempt":1"#);
    let rep_wrong = parse_node_test_events(root, &wrong_attempt_ndjson);
    assert!(
        matches!(
            evaluate_required_cases(std::slice::from_ref(&parsed_case), &rep_wrong, 0),
            RequiredCaseProofOutcome::Unproven { .. }
        ),
        "attempt=1 record must not prove RequiredTestCase(attempt=2)"
    );

    // 3. Contradictory root summary count (`tests: 2` when only 1 leaf passed) fails closed.
    let bad_summary_ndjson = valid_ndjson.replace(
        r#"{"type":"test:summary","data":{"success":true,"counts":{"tests":1,"passed":1,"failed":0,"cancelled":0,"skipped":0,"todo":0}}}"#,
        r#"{"type":"test:summary","data":{"success":true,"counts":{"tests":2,"passed":2,"failed":0,"cancelled":0,"skipped":0,"todo":0}}}"#,
    );
    let rep_bad = parse_node_test_events(root, &bad_summary_ndjson);
    assert!(
        !rep_bad.complete,
        "contradictory root summary counts must mark report incomplete"
    );
    assert!(
        matches!(
            evaluate_required_cases(std::slice::from_ref(&parsed_case), &rep_bad, 0),
            RequiredCaseProofOutcome::Unproven { .. }
        ),
        "incomplete report with contradictory summary counts must evaluate as Unproven"
    );

    // 4. Zero-test summary and skipped/todo required case fail closed.
    let zero_tests = r#"{"type":"test:summary","data":{"success":true,"counts":{"tests":0,"passed":0,"failed":0,"cancelled":0,"skipped":0,"todo":0}}}"#;
    let rep_zero = parse_node_test_events(root, zero_tests);
    assert!(
        !matches!(
            evaluate_required_cases(std::slice::from_ref(&parsed_case), &rep_zero, 0),
            RequiredCaseProofOutcome::Proven { .. }
        ),
        "0-test summary must never prove required cases"
    );

    // 5. >= 250 seeded malformed NDJSON / b3-test-results-v1 payloads never panic and fail closed.
    let fuzz_cases = run_seeded_trials("v293_test_proof_fuzz", 250, |_idx, _seed, rng| {
        let noise = format!(
            "{{\"type\":\"{}\",\"data\":{{\"name\":\"{}\",\"file\":\"{}\"}}}}\n{}",
            rng.gen_ascii_ident(2, 8),
            rng.gen_boundary_input().replace('"', "'"),
            rng.gen_boundary_input().replace('"', "'"),
            rng.gen_boundary_input(),
        );
        let r1 = parse_node_test_events(root, &noise);
        assert!(
            !r1.complete || r1.records.is_empty(),
            "malformed node events must not fabricate proven records"
        );
        let r2 = parse_b3_test_results_v1(root, &noise);
        assert!(
            !r2.complete,
            "malformed b3-test-results-v1 must fail closed"
        );
    });
    assert!(fuzz_cases >= 1);
}

#[test]
fn v293_pra_parser_cross_platform_path_shapes_and_unicode() {
    // S14 — Classification: CURRENT_BEHAVIOR (native host execution) + NOT_VERIFIED (non-host OS
    // native kernel behaviors: e.g. Linux case-sensitivity & macOS /private symlinks on Windows).

    let tmp = TempDirGuard::new("v293-cross-platform-paths");
    let root: &Path = &tmp.path;

    // 1. Unsafe absolute / UNC / drive-relative / traversal / control-char paths rejected in RequiredTestCase::parse.
    for bad in [
        "file=/abs/unix/test.mjs|case=a",
        r"file=\\server\share\test.mjs|case=a",
        r"file=\\?\C:\repo\test.mjs|case=a",
        r"file=C:relative\test.mjs|case=a",
        r"file=C:\abs\test.mjs|case=a",
        "file=../escape/test.mjs|case=a",
        "file=tests/nul\0test.mjs|case=a",
        "file=tests/crlf\r\ntest.mjs|case=a",
    ] {
        assert!(
            RequiredTestCase::parse(bad).is_err(),
            "unsafe cross-platform path spec must fail closed: {bad:?}"
        );
    }

    // 2. Valid Unicode & dynamic-route bracket paths accepted in RequiredTestCase::parse.
    for good in [
        "file=tests/unicode_tệp/模块.test.mjs|case=handles UTF-8",
        "file=src/app/[id]/page.test.tsx|suite=Route|case=renders id",
    ] {
        let parsed = RequiredTestCase::parse(good)
            .unwrap_or_else(|e| panic!("expected valid spec {good:?}, got err: {e}"));
        assert!(!parsed.file.is_empty());
    }

    // 3. file:// remote UNC URL and drive-relative file:///C:rel URL are stripped to `file: None`
    // so they can never prove any required repo-relative test case (`CURRENT_BEHAVIOR`).
    let bad_url_events = concat!(
        r#"{"type":"test:pass","data":{"name":"c1","nesting":0,"file":"file://evil-host/share/t.mjs","details":{"type":"test"}}}"#,
        "\n",
        r#"{"type":"test:pass","data":{"name":"c2","nesting":0,"file":"file:///C:rel/t.mjs","details":{"type":"test"}}}"#,
        "\n",
        r#"{"type":"test:summary","data":{"success":true,"counts":{"tests":2,"passed":2,"failed":0,"cancelled":0,"skipped":0,"todo":0}}}"#,
        "\n",
    );
    let rep = parse_node_test_events(root, bad_url_events);
    assert!(
        rep.records.iter().all(|rec| rec.file.is_none()),
        "remote file:// host and drive-relative file:///C:rel URL must never normalize to a repo file: {rep:?}"
    );
    let req_c1 = RequiredTestCase::parse("file=t.mjs|case=c1").unwrap();
    assert!(
        matches!(
            evaluate_required_cases(&[req_c1], &rep, 0),
            RequiredCaseProofOutcome::Unproven { .. }
        ),
        "unsafe file:// URLs must never prove a required test case"
    );
}

#[test]
fn v293_prd_parser_seeded_roundtrip_and_boundary_properties() {
    use b3::fs::{split_path_csv_checked, test_contained_repo_path};
    use b3::guard::plan::{parse_evidence_index, parse_plan_markdown, validate_plan};
    use std::path::Path;

    let esc_cell = |raw: &str| -> String {
        let mut out = String::with_capacity(raw.len());
        let mut bs = 0usize;
        for ch in raw.chars() {
            match ch {
                '\\' => bs += 1,
                '|' => {
                    for _ in 0..(2 * bs + 1) {
                        out.push('\\');
                    }
                    out.push('|');
                    bs = 0;
                }
                _ => {
                    for _ in 0..bs {
                        out.push('\\');
                    }
                    bs = 0;
                    out.push(ch);
                }
            }
        }
        for _ in 0..bs {
            out.push('\\');
        }
        out
    };

    // 1. 256 deterministic trials: Markdown table cell round-trip via parse_evidence_index
    //    (pipes, backslashes, Unicode, empty optional cells, legacy \x).
    let atoms = [
        "a",
        " | ",
        "|",
        "\\",
        r"\|",
        r"\\",
        "日本語",
        "tệp",
        "ed 2026",
        " ",
    ];
    let n_table = run_seeded_trials("prd-md-table-roundtrip", 256, |_idx, _seed, rng| {
        let parts = 1 + rng.gen_range(5);
        let mut raw = String::new();
        for _ in 0..parts {
            raw.push_str(atoms[rng.gen_range(atoms.len())]);
        }
        let expected = raw.trim().to_string();
        let ref_esc = esc_cell(&raw);
        let md = format!(
            "## Sources\n| source_id | ref_and_edition | local_path | manifest_ref | freshness |\n\
             | --- | --- | --- | --- | --- |\n\
             | S1 | {ref_esc} | docs/s1.md | | ok |\n"
        );
        let (sources, _claims) = parse_evidence_index(&md);
        assert_eq!(
            sources.len(),
            1,
            "escaped row must parse as 1 source: {md:?}"
        );
        assert_eq!(sources[0].ref_and_edition, expected, "raw={raw:?}");
        assert_eq!(sources[0].manifest_ref, "", "empty cell must stay empty");
    });
    assert!(n_table >= 250 || std::env::var_os("B3_TEST_SEED").is_some());

    // 2. 256 deterministic trials: plan control-field duplicates, contradictions, and valid controls.
    let header_keys = ["plan_id", "version", "canonical_checks", "risk", "estimate"];
    let task_keys = ["verification", "duration_ms"];
    let n_plan = run_seeded_trials("prd-plan-duplicates", 256, |idx, _seed, rng| {
        let kind = rng.gen_range(5);
        let md = match kind {
            0 => {
                // Conflicting header field must fail validate_plan.
                let k = header_keys[rng.gen_range(header_keys.len())];
                let (v1, v2) = match k {
                    "version" => ("1", "2"),
                    "risk" => ("LOW", "HIGH"),
                    "estimate" => ("XS", "L"),
                    _ => ("alpha", "beta"),
                };
                format!(
                    "# P\n- plan_id: p\n- version: 1\n- {k}: {v1}\n- {k}: {v2}\n\n\
                     ## Tasks\n### T001\n- depends_on: []\n- scope: src/a.rs\n\
                     - acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n"
                )
            }
            1 => {
                // Conflicting task single-value key must fail validate_plan.
                let k = task_keys[rng.gen_range(task_keys.len())];
                let (v1, v2) = if k == "duration_ms" {
                    ("10", "20")
                } else {
                    ("echo 1", "echo 2")
                };
                format!(
                    "# P\n- plan_id: p\n- version: 1\n\n\
                     ## Tasks\n### T001\n- depends_on: []\n- scope: src/a.rs\n\
                     - acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n- {k}: {v1}\n- {k}: {v2}\n"
                )
            }
            2 => {
                // Contradictory depends_on: none/[]/() plus T001 (in either order) must fail validate_plan.
                let empty = match idx % 3 {
                    0 => "none",
                    1 => "[]",
                    _ => "()",
                };
                let deps = if (idx / 3) % 2 == 0 {
                    format!("- depends_on: {empty}\n- depends_on: T001")
                } else {
                    format!("- depends_on: [T001]\n- depends_on: {empty}")
                };
                format!(
                    "# P\n- plan_id: p\n- version: 1\n\n\
                     ## Tasks\n### T001\n- depends_on: []\n- scope: src/a.rs\n\
                     - acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n\
                     ### T002\n{deps}\n- scope: src/b.rs\n\
                     - acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n"
                )
            }
            3 => {
                // Contradictory interfaces: none plus produces must fail validate_plan.
                "# P\n- plan_id: p\n- version: 1\n\n\
                     ## Tasks\n### T001\n- depends_on: []\n- interfaces: none\n\
                     - interfaces: produces: api\n- scope: src/a.rs\n\
                     - acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n"
                    .to_string()
            }
            _ => {
                // Positive control: identical duplicate header and dynamic-route scope pass.
                let route = match rng.gen_range(3) {
                    0 => "src/app/[id]/page.tsx",
                    1 => "src/app/[...slug]/page.tsx",
                    _ => "src/app/[[...slug]]/page.tsx",
                };
                format!(
                    "# P\n- plan_id: p\n- plan_id: p\n- version: 1\n- version: 1\n\n\
                     ## Tasks\n### T001\n- depends_on: []\n- scope: {route}\n\
                     - acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n"
                )
            }
        };
        let parsed = parse_plan_markdown(&md, None);
        let res = validate_plan(&parsed, "");
        if kind < 4 {
            assert!(
                res.is_err(),
                "kind={kind} must reject malformed plan:\n{md}"
            );
            if kind == 2 {
                let err_msg = res.unwrap_err().message;
                assert!(
                    err_msg.contains("contradictory depends_on"),
                    "kind=2 expected contradictory depends_on, got: {err_msg}\n{md}"
                );
            }
        } else {
            assert!(
                res.is_ok(),
                "positive control must pass:\n{md}\nerr={:?}",
                res.err()
            );
        }
    });
    assert!(n_plan >= 250 || std::env::var_os("B3_TEST_SEED").is_some());

    // 3. 256 deterministic trials: cross-platform path-shape matrix across CSV and containment.
    let tmp = TempDirGuard::new("prd-path-prop");
    let root = Path::new(&tmp.path);
    let safe_segments = [
        "src",
        "app",
        "[id]",
        "[...slug]",
        "[[...slug]]",
        "with space",
        "tệp",
        "模块",
        "a-b_c.d",
    ];
    let bad_paths = [
        "../outside.tsx",
        "src/../../etc/passwd",
        "/abs/unix.tsx",
        r"C:\win\abs.tsx",
        r"\\server\share\x.tsx",
        r"C:rel\x.tsx",
        "src/app/*.tsx",
        "src/app/?.tsx",
        "`src/app/page.tsx`",
        "src/bad\x07.tsx",
        "src/nl\n.tsx",
    ];
    // Leading/trailing ASCII whitespace is trimmed around CSV tokens (`a.rs, b.rs`)
    // but must be rejected as an exact single-path identity in test_contained_repo_path.
    for ws_path in [" src/leading.tsx", "\tsrc/leading.tsx", "src/trailing.tsx "] {
        assert!(
            test_contained_repo_path(root, ws_path).is_none(),
            "whitespace-padded path must be rejected by test_contained_repo_path: {ws_path:?}"
        );
    }
    let n_path = run_seeded_trials("prd-path-shapes", 256, |_idx, _seed, rng| {
        if rng.gen_range(2) == 0 {
            let s1 = safe_segments[rng.gen_range(safe_segments.len())];
            let s2 = safe_segments[rng.gen_range(safe_segments.len())];
            let leaf = if rng.gen_range(2) == 0 {
                "page.tsx"
            } else {
                "route file.ts"
            };
            let rel = format!("{s1}/{s2}/{leaf}");
            assert!(
                test_contained_repo_path(root, &rel).is_some(),
                "safe path rejected by test_contained_repo_path: {rel:?}"
            );
            let csv = split_path_csv_checked(&rel, "ERR", true, None)
                .unwrap_or_else(|e| panic!("safe path rejected by CSV parser: {rel:?}: {e}"));
            assert_eq!(csv, vec![rel]);
        } else {
            let bad = bad_paths[rng.gen_range(bad_paths.len())];
            assert!(
                test_contained_repo_path(root, bad).is_none(),
                "unsafe path accepted by test_contained_repo_path: {bad:?}"
            );
            assert!(
                split_path_csv_checked(bad, "ERR", true, None).is_err(),
                "unsafe path accepted by CSV parser: {bad:?}"
            );
        }
    });
    assert!(n_path >= 250 || std::env::var_os("B3_TEST_SEED").is_some());

    // 4. Evidence manifest boundary matrix via real evidence-check CLI
    //    (additive optional metadata, UTF-8 multi-byte crossing byte 64, duplicate keys, bare CR, trailing space).
    //    256-trial fuzz of inspect_manifest_with_hash_cache lives in src/guard/evidence.rs unit tests.
    let ev_tmp = TempDirGuard::new("prd-ev-prop");
    let repo = ev_tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let state_dir = ev_tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let run_dir = ensure_test_run_dir(&repo, Some(&state_dir), "ship");
    let repo_s = repo.to_string_lossy().into_owned();
    let sd = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", sd.as_str())];
    let src_file = repo.join("src/a.txt");
    write_lf(&src_file, "hello\n");
    let src_sha = b3::fs::sha256_bytes_hex(b"hello\n");
    let m_path = run_dir.join("evidence/test.manifest");
    fs::create_dir_all(m_path.parent().unwrap()).unwrap();
    let m_str = m_path.to_string_lossy().into_owned();
    let cases = [
        (
            "opt-meta",
            format!(
                "schema=b3-evidence-v1\nhead_sha=NO_HEAD\ntimestamp_utc=2026-12-22T00:00:00Z\n\
                 opt_key_1=val-é\nfile={src_sha} src/a.txt\n"
            ),
            true,
        ),
        (
            "dup-schema",
            format!(
                "schema=b3-evidence-v1\nschema=b3-evidence-v1\nhead_sha=NO_HEAD\n\
                 timestamp_utc=2026-12-22T00:00:00Z\nfile={src_sha} src/a.txt\n"
            ),
            false,
        ),
        (
            "dup-opt",
            format!(
                "schema=b3-evidence-v1\nhead_sha=NO_HEAD\ntimestamp_utc=2026-12-22T00:00:00Z\n\
                 opt_a=1\nopt_a=2\nfile={src_sha} src/a.txt\n"
            ),
            false,
        ),
        (
            "utf8-64-boundary",
            format!(
                "schema=b3-evidence-v1\nhead_sha=NO_HEAD\ntimestamp_utc=2026-12-22T00:00:00Z\n\
                 file={}é{} src/a.txt\n",
                "a".repeat(63),
                "b".repeat(10)
            ),
            false,
        ),
        (
            "bare-cr",
            format!(
                "schema=b3-evidence-v1\rhead_sha=NO_HEAD\ntimestamp_utc=2026-12-22T00:00:00Z\n\
                 file={src_sha} src/a.txt\n"
            ),
            false,
        ),
        (
            "trailing-space",
            format!(
                "schema=b3-evidence-v1\nhead_sha=NO_HEAD\ntimestamp_utc=2026-12-22T00:00:00Z\n\
                 file={src_sha} src/a.txt \n"
            ),
            false,
        ),
    ];
    for (label, body, expect_ok) in cases {
        write_lf(&m_path, &body);
        let (code, out, err) = run_b3_env_combined(
            &[
                "guard",
                "evidence-check",
                "--repo-root",
                &repo_s,
                "--source-paths",
                "src/a.txt",
                "--manifest-path",
                &m_str,
            ],
            None,
            &envs,
            &[],
        );
        if expect_ok {
            assert_eq!(code, 0, "{label} must pass: {out}\n{err}");
            assert!(out.contains("EVIDENCE_FRESH"), "{label}: {out}");
        } else {
            let combined = format!("{out}\n{err}");
            assert_ne!(code, 0, "{label} must fail: {combined}");
            assert!(
                !combined.contains("panicked"),
                "{label} must not panic: {combined}"
            );
            assert!(
                combined.contains("EVIDENCE_MISSING: invalid manifest"),
                "{label} must classify invalid (not missing): {combined}"
            );
        }
    }
}

#[test]
fn v293_prd_evidence_subrepo_comma_path_fails_closed() {
    let tmp = TempDirGuard::new("v293-ev-subrepo-comma");
    let repo = tmp.path.join("repo");
    clone_seeded_git_repo(&repo);
    let sub = repo.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let state_dir = tmp.path.join("state");
    fs::create_dir_all(&state_dir).unwrap();

    let run_dir = ensure_test_run_dir(&repo, Some(&state_dir), "ship");
    let sub_s = sub.to_string_lossy().into_owned();
    let sd = state_dir.to_string_lossy().into_owned();
    let envs = [("B3_STATE_DIR", sd.as_str())];

    // Create comma files AND matching split fragments so missing comma detection would succeed silently.
    write_lf(&repo.join("src/a,b.rs"), "comma source\n");
    write_lf(&repo.join("src/a"), "fragment a\n");
    write_lf(&repo.join("b.rs"), "fragment b\n");
    write_lf(&repo.join("src/b.rs"), "valid b\n");
    let state_comma = run_dir.join("notes/a,b.md");
    fs::create_dir_all(state_comma.parent().unwrap()).unwrap();
    write_lf(&state_comma, "state comma file\n");
    write_lf(&run_dir.join("notes/a"), "state frag a\n");
    write_lf(&repo.join("b.md"), "repo frag b\n");

    let manifest_path = run_dir.join("evidence/subrepo.manifest");
    let m_str = manifest_path.to_string_lossy().into_owned();
    let repo_slash = repo.to_string_lossy().replace('\\', "/");
    let abs_repo_comma = format!("{repo_slash}/src/a,b.rs");
    let abs_state_comma = state_comma.to_string_lossy().replace('\\', "/");

    for (label, src_arg) in [
        ("abs_repo_comma", abs_repo_comma.as_str()),
        ("rel_repo_comma", "src/a,b.rs"),
        ("abs_state_comma", abs_state_comma.as_str()),
    ] {
        let (code, out, err) = run_b3_env_combined(
            &[
                "guard",
                "evidence-check",
                "--repo-root",
                &sub_s,
                "--source-paths",
                src_arg,
                "--manifest-path",
                &m_str,
                "--write-manifest",
            ],
            None,
            &envs,
            &[],
        );
        let combined = format!("{out}\n{err}");
        assert_ne!(
            code, 0,
            "R001 {label}: sub-repo comma path must fail closed: {combined}"
        );
        assert!(
            combined.contains("EVIDENCE_MISSING") && combined.contains("unsupported comma path"),
            "R001 {label}: expected EVIDENCE_MISSING + unsupported comma path: {combined}"
        );
        assert!(
            !manifest_path.exists(),
            "R001 {label}: rejected write must not create manifest"
        );
    }

    // Positive control: valid multi-file CSV from --repo-root <repo>/sub succeeds.
    let valid_csv = format!("{repo_slash}/src/a,{repo_slash}/src/b.rs");
    let (ok_c, ok_o, ok_e) = run_b3_env_combined(
        &[
            "guard",
            "evidence-check",
            "--repo-root",
            &sub_s,
            "--source-paths",
            &valid_csv,
            "--manifest-path",
            &m_str,
            "--write-manifest",
        ],
        None,
        &envs,
        &[],
    );
    assert_eq!(
        ok_c, 0,
        "R001 positive control multi-file CSV must succeed: {ok_o}\n{ok_e}"
    );
}
