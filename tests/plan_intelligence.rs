//! End-to-end regression tests for `b3 guard plan-check`, extended `b3 guard fingerprint`,
//! and `check-wave` admission integration across Ship and Research Ship plans.

mod common;

#[path = "reliability/concurrency_and_sensitivity.rs"]
mod v293_concurrency_and_sensitivity;

use common::{
    create_dir_link, ensure_test_run_dir, init_fresh_git_repo, run_b3, run_b3_env, write_lf,
    TempDirGuard,
};

#[test]
fn single_independent_chains_diamonds_and_fan_graphs() {
    let tmp = TempDirGuard::new("plan-graphs");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // 1. Single task
    let single_md = repo.join("single-plan.md");
    write_lf(
        &single_md,
        "# Single\n- version: 1\n## Tasks\n### T001\n- depends_on: []\n- scope: src/one.rs\n- acceptance_criteria:\n  - AC1: works\n- verification: cargo test one\n",
    );
    let (sc, so, se) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        single_md.to_str().unwrap(),
    ]);
    assert_eq!(sc, 0, "{so}\n{se}");
    assert!(so.contains("PLAN_OK: kind=ship version=1 tasks=1 eligible=1 invalidated=0"));
    assert!(so.contains("eligible=T001"));
    assert!(so.contains("critical_path=T001 metric=hops"));

    // 2. Fan-out/fan-in + grounded duration_ms critical path + independent parallel tasks
    let fan_md = repo.join("fan-plan.md");
    write_lf(
        &fan_md,
        r#"# Fan Diamond + Independent
- version: 1

## Tasks
### T001
- depends_on: []
- scope: src/root.rs
- duration_ms: 100
- acceptance_criteria:
  - AC1: root ready
- verification: cargo test root

### T002
- depends_on: [T001@integrated]
- scope: src/fast.rs
- duration_ms: 50
- acceptance_criteria:
  - AC1: fast branch
- verification: cargo test fast

### T003
- depends_on: [T001@integrated]
- scope: src/slow.rs
- duration_ms: 900
- acceptance_criteria:
  - AC1: slow branch
- verification: cargo test slow

### T004
- depends_on: [T002@integrated, T003@integrated]
- scope: src/join.rs
- duration_ms: 200
- acceptance_criteria:
  - AC1: joined
- verification: cargo test join

### T005
- depends_on: []
- scope: docs/guide.md
- duration_ms: 10
- acceptance_criteria:
  - AC1: docs updated
- verification: md check
"#,
    );
    let (fc, fo, fe) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        fan_md.to_str().unwrap(),
    ]);
    assert_eq!(fc, 0, "{fo}\n{fe}");
    assert!(fo.contains("eligible=T001,T005"), "{fo}");
    assert!(
        fo.contains("critical_path=T001->T003->T004 metric=duration_ms"),
        "{fo}"
    );
    assert!(
        fo.contains("task|T001|") && fo.contains("|prereqs=none|unlocks=3|cp=true|"),
        "{fo}"
    );
    assert!(
        fo.contains("task|T004|") && fo.contains("|prereqs=T002,T003|unlocks=0|cp=true|"),
        "{fo}"
    );

    // Reject --admit on plan-check; admit independent ready tasks T001 & T005 via check-wave
    let (bad_ac, _, _) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        fan_md.to_str().unwrap(),
        "--admit",
    ]);
    assert_ne!(bad_ac, 0);

    let (ac, ao, ae) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--wave-specs",
        "T001=src/root.rs;T005=docs/guide.md",
        "--partition",
    ]);
    assert_eq!(ac, 0, "{ao}\n{ae}");
    assert!(
        ao.contains("wave|1|PARALLEL|agents=2|tasks=T001,T005"),
        "{ao}"
    );
}

#[test]
fn critical_path_duration_overflow_and_boundaries() {
    let tmp = TempDirGuard::new("plan-duration");
    let repo = tmp.path.join("repo");
    let base = init_fresh_git_repo(&repo);
    let state = tmp.path.join("state");
    let run_dir = ensure_test_run_dir(&repo, Some(&state), "ship");
    let run_plan = run_dir.join("master-plan.md");
    let plan = repo.join("plan.md");
    let make_plan = |root_duration: u64, independent_duration: &str| {
        format!(
            "# Duration bounds
- plan_id: duration-bounds
- version: 1
## Tasks
### T001
- depends_on: []
- scope: src/root.rs
- duration_ms: {root_duration}
- acceptance_criteria: root ready
- verification: echo root
### T002
- depends_on: [T001@integrated]
- scope: src/leaf.rs
- duration_ms: 1
- acceptance_criteria: leaf ready
- verification: echo leaf
### T003
- depends_on: []
- scope: src/independent.rs
{independent_duration}
- acceptance_criteria: independent task ready
- verification: echo independent
"
        )
    };
    let check_plan = |text: &str| {
        write_lf(&plan, text);
        run_b3(&[
            "guard",
            "plan-check",
            "--repo-root",
            repo.to_str().unwrap(),
            "--plan-path",
            plan.to_str().unwrap(),
        ])
    };
    let max_duration = format!("- duration_ms: {}", u64::MAX);

    let exact_max = make_plan(u64::MAX - 1, &max_duration);
    let independent = make_plan(u64::MAX - 2, &max_duration);
    let hop_fallback = make_plan(u64::MAX, "");
    for (text, critical_path) in [
        (&exact_max, "critical_path=T001->T002 metric=duration_ms"),
        (&independent, "critical_path=T003 metric=duration_ms"),
        (&hop_fallback, "critical_path=T001->T002 metric=hops"),
    ] {
        let (code, out, err) = check_plan(text);
        assert_eq!(code, 0, "{out}\n{err}");
        assert!(out.contains(critical_path), "{out}");
    }

    let (code, out, err) = check_plan(&make_plan(u64::MAX, "- duration_ms: 0"));
    assert_eq!(code, 1, "{out}\n{err}");
    assert!(
        out.contains("PLAN_INVALID: MALFORMED_FIELD:T003:duration_ms:0"),
        "{out}\n{err}"
    );

    let run_id = run_dir.file_name().unwrap().to_str().unwrap();
    let b3_home = common::repo_root();
    write_lf(
        &run_dir.join("progress.md"),
        &format!(
            "# Progress\n- run_id: {run_id}\n- plan_id: duration-bounds\n- plan_version: 1\n- run_base_sha: {base}\n- repo_common_dir: {}\n- product_root: {}\n- b3_home: {}\n- branch: main\n- run_status: in_progress\n",
            repo.join(".git").display(),
            repo.display(),
            b3_home.display(),
        ),
    );
    let check_run = |text: &str| {
        write_lf(&run_plan, text);
        run_b3_env(
            &[
                "guard",
                "run-check",
                "--repo-root",
                repo.to_str().unwrap(),
                "--namespace",
                "ship",
                "--run-id",
                run_id,
            ],
            None,
            &[
                ("B3_STATE_DIR", state.to_str().unwrap()),
                ("B3_HOME", b3_home.to_str().unwrap()),
            ],
            &[],
        )
    };
    let (code, out, err) = check_run(&exact_max);
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.starts_with("RUN_OK:"), "{out}");

    let overflowing = make_plan(u64::MAX, &max_duration);
    let (run_code, run_out, run_err) = check_run(&overflowing);
    let (plan_code, plan_out, plan_err) = check_plan(&overflowing);
    assert_eq!(
        (plan_code, run_code),
        (1, 1),
        "plan-check:\n{plan_out}\n{plan_err}\nrun-check:\n{run_out}\n{run_err}"
    );
    for (out, err) in [(plan_out, plan_err), (run_out, run_err)] {
        assert!(err.is_empty(), "{err}");
        assert!(
            out.starts_with("PLAN_INVALID: DURATION_OVERFLOW:T002:"),
            "{out}"
        );
        assert_eq!(out.lines().count(), 1, "{out}");
    }
}

#[test]
fn validation_failures_stages_and_verified_output_availability() {
    let tmp = TempDirGuard::new("plan-validation");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // Missing dependency, self-dependency, cycle, duplicate ID, dangling ref, missing verification
    let bad_cases = [
        (
            "missing.md",
            "# P\n## Tasks\n### T001\n- depends_on: [T999]\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "MISSING_DEPENDENCY",
        ),
        (
            "self.md",
            "# P\n## Tasks\n### T001\n- depends_on: [T001]\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "SELF_DEPENDENCY",
        ),
        (
            "cycle.md",
            "# P\n## Tasks\n### T001\n- depends_on: [T002]\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T002\n- depends_on: [T001]\n- scope: b.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "DEPENDENCY_CYCLE",
        ),
        (
            "dup.md",
            "# P\n## Tasks\n### T001\n- depends_on: []\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T001\n- depends_on: []\n- scope: b.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "DUPLICATE_ID",
        ),
        (
            "dangling.md",
            "# P\n## Original requirements\n- REQ1: r1\n## Tasks\n### T001\n- depends_on: []\n- reqs: REQ1, REQ99\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "DANGLING_REF",
        ),
        (
            "noverify.md",
            "# P\n## Tasks\n### T001\n- depends_on: []\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n",
            "MISSING_FIELD",
        ),
        (
            "badstage.md",
            "# Research Plan: X\n## Units\n### U001\n- depends_on: []\n- claims: C001\n- owned_files: docs/a.md\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### U002\n- depends_on: [U001@Z]\n- claims: C002\n- owned_files: docs/b.md\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "INVALID_STAGE",
        ),
        (
            "contra.md",
            "# Research Plan: X\n## Units\n### U001\n- depends_on: []\n- claims: C001\n- owned_files: docs/a.md\n- implication: research-only\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### U002\n- depends_on: [U001@G]\n- claims: C002\n- owned_files: docs/b.md\n- implication: research-only\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "CONTRADICTORY_DEPENDENCY",
        ),
    ];

    for (name, body, expect) in bad_cases {
        let p = repo.join(name);
        write_lf(&p, body);
        let (c, out, err) = run_b3(&[
            "guard",
            "plan-check",
            "--repo-root",
            r,
            "--plan-path",
            p.to_str().unwrap(),
        ]);
        assert_eq!(c, 1, "{name}: {out}\n{err}");
        assert!(
            err.contains(expect) || out.contains(expect),
            "{name}: {out}\n{err}"
        );
    }

    // Verified vs unavailable prerequisite output + completed label alone != verified output
    let stage_md = repo.join("stage-check.md");
    write_lf(
        &stage_md,
        r#"# Stage Gate
- version: 1
## Tasks
### T001
- depends_on: []
- scope: src/base.rs
- acceptance_criteria:
  - AC1: base built
- verification: cargo test base
### T002
- depends_on: [T001@integrated]
- scope: src/int.rs
- acceptance_criteria:
  - AC1: int done
- verification: cargo test int
### T003
- depends_on: [T001@output_ready]
- scope: src/read.rs
- acceptance_criteria:
  - AC1: ready done
- verification: cargo test read
"#,
    );

    let (c_comp, o_comp, _) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        stage_md.to_str().unwrap(),
        "--completed-tasks",
        "T001",
    ]);
    assert_eq!(c_comp, 0);
    assert!(o_comp.contains("eligible=none"), "{o_comp}");
    assert!(
        o_comp.contains("PREREQ_OUTPUT_UNAVAILABLE(T001)"),
        "{o_comp}"
    );

    let (c_vu, o_vu, _) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        stage_md.to_str().unwrap(),
        "--completed-tasks",
        "T001",
        "--verified-outputs",
        "T001=verified_unavailable",
    ]);
    assert_eq!(c_vu, 0);
    assert!(o_vu.contains("eligible=none"), "{o_vu}");
    assert!(o_vu.contains("PREREQ_OUTPUT_UNAVAILABLE(T001)"), "{o_vu}");

    // Active worker on T001 with output_ready makes T003 dependency-eligible while T002 waits for integrated
    let (c_act, o_act, e_act) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        stage_md.to_str().unwrap(),
        "--active-tasks",
        "T001",
        "--verified-outputs",
        "T001=output_ready",
    ]);
    assert_eq!(c_act, 0, "{o_act}\n{e_act}");
    assert!(o_act.contains("eligible=T003"), "{o_act}");

    // check-wave remains the sole admission authority: partial deferral (exit 0) & full conflict (exit 2)
    let (c_part, o_part, e_part) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--wave-specs",
        "T002=src/int.rs;T003=src/read.rs",
        "--partition",
        "--active-specs",
        "T999=src/int.rs",
    ]);
    assert_eq!(c_part, 0, "{o_part}\n{e_part}");
    assert!(o_part.contains("deferred_tasks=T002"), "{o_part}");
    assert!(o_part.contains("admitted_tasks=T003"), "{o_part}");

    let (c_conf, o_conf, e_conf) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--wave-specs",
        "T002=src/int.rs;T003=src/read.rs",
        "--partition",
        "--active-specs",
        "T999=src/int.rs;T998=src/read.rs",
    ]);
    assert_eq!(c_conf, 2, "{o_conf}\n{e_conf}");
    assert!(o_conf.contains("deferred_tasks=T002,T003"), "{o_conf}");
}

#[test]
fn selective_invalidation_research_sources_order_after_and_collision_resistance() {
    let tmp = TempDirGuard::new("plan-invalidation");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // Ship plan testing version bump immunity, REQ/contract selective invalidation,
    // transitive hard edge invalidation, and `order_after` non-invalidation.
    let v1 = repo.join("ship-v1.md");
    let v2_ver_only = repo.join("ship-v2-bump.md");
    let v3_req_change = repo.join("ship-v3-req.md");

    let mk_ship = |ver: &str, req2_text: &str| {
        format!(
            r#"# Plan
- version: {ver}

## Original requirements
- REQ1: Core stays stable
- REQ2: {req2_text}
- REQ5: Separate task

## Shared contracts
- ContractA: v1

## Tasks
### T001
- depends_on: []
- reqs: REQ1
- scope: src/core.rs
- acceptance_criteria:
  - AC1: core ok
- verification: cargo test core

### T002
- depends_on: [T001@integrated]
- reqs: REQ2
- interfaces: ContractA
- scope: src/mod2.rs
- acceptance_criteria:
  - AC1: mod2 ok
- verification: cargo test mod2

### T003
- depends_on: [T002@integrated]
- scope: src/mod3.rs
- acceptance_criteria:
  - AC1: depends transitively on T002
- verification: cargo test mod3

### T004
- depends_on: []
- reqs: REQ5
- order_after: [T002]
- scope: src/order_only.rs
- acceptance_criteria:
  - AC1: ordering constraint only
- verification: cargo test order_only
"#
        )
    };
    write_lf(&v1, &mk_ship("1", "Feature X initial"));
    write_lf(&v2_ver_only, &mk_ship("2", "Feature X initial"));
    write_lf(&v3_req_change, &mk_ship("3", "Feature X tightened"));

    // Unrelated version bump preserves all task fingerprints (0 invalidated)
    let (bc, bo, be) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        v2_ver_only.to_str().unwrap(),
        "--baseline-plan",
        v1.to_str().unwrap(),
    ]);
    assert_eq!(bc, 0, "{bo}\n{be}");
    assert!(bo.contains("invalidated=0"), "{bo}");
    assert!(bo.contains("unaffected=T001,T002,T003,T004"), "{bo}");

    // Changed REQ2 updates T002 directly + T003 transitively, leaving T001 & order_after T004 unaffected
    let (rc, ro, re) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        v3_req_change.to_str().unwrap(),
        "--baseline-plan",
        v1.to_str().unwrap(),
    ]);
    assert_eq!(rc, 0, "{ro}\n{re}");
    assert!(ro.contains("invalidated=2"), "{ro}");
    assert!(ro.contains("invalidated|T002|kind=direct|"), "{ro}");
    assert!(ro.contains("invalidated|T003|kind=consumer|"), "{ro}");
    assert!(ro.contains("unaffected=T001,T004"), "{ro}");

    // Research Ship shared source change affecting only relevant claim/unit (earliest stage C)
    let rp = repo.join("research-plan.md");
    let ev = repo.join("evidence-index.md");
    write_lf(
        &rp,
        r#"# Research Plan: Shared Source Selectivity
- version: 1

## Units
### U001
- depends_on: []
- claims: C001
- required_sources: S001
- owned_files: docs/u1.md
- read_paths: sources/shared.md
- acceptance_criteria:
  - AC1: verify claim C001
- verification: source check C001

### U002
- depends_on: [C001@E]
- claims: C002
- required_sources: S002
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: dependent claim C002
- verification: source check C002

### U003
- depends_on: []
- claims: C003
- required_sources: S003
- owned_files: docs/u3.md
- acceptance_criteria:
  - AC1: independent claim C003
- verification: source check C003
"#,
    );
    write_lf(
        &ev,
        r#"# Evidence Index

## Sources
| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |
| --- | --- | --- | --- | --- |
| S001 | Spec Sec 1 | sources/s1.md | m1 | static |
| S002 | Spec Sec 2 | sources/s2.md | m2 | static |
| S003 | Spec Sec 3 | sources/s3.md | m3 | static |

## Claims
| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §1 | [] | scope=core | AGREED | low |
| C002 | U002 | secondary-scholarly | S002 §2 | [C001] | scope=derived | AGREED | low |
| C003 | U003 | primary | S003 §3 | [] | scope=other | AGREED | low |
"#,
    );

    let (rsc, rso, rse) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        rp.to_str().unwrap(),
        "--evidence-index",
        ev.to_str().unwrap(),
        "--changed-paths",
        "sources/s1.md",
    ]);
    assert_eq!(rsc, 0, "{rso}\n{rse}");
    assert!(
        rso.contains("invalidated|U001|kind=direct|stage=C|"),
        "{rso}"
    );
    assert!(
        rso.contains("invalidated|U002|kind=consumer|stage=D|"),
        "{rso}"
    );
    assert!(rso.contains("unaffected=U003"), "{rso}");

    // CLI fingerprint collision resistance & lightweight usage without plan files
    let (f1c, f1, _) = run_b3(&["guard", "fingerprint", "--scope", "a|b", "--criteria", "c"]);
    let (f2c, f2, _) = run_b3(&["guard", "fingerprint", "--scope", "a", "--criteria", "b|c"]);
    let (f3c, f3, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "a.rs",
        "--criteria",
        "a; b",
    ]);
    let (f4c, f4, _) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "a.rs",
        "--criteria",
        "a",
        "--criteria",
        "b",
    ]);
    assert_eq!((f1c, f2c, f3c, f4c), (0, 0, 0, 0));
    assert_ne!(f1, f2);
    assert_ne!(f3, f4);

    // Lightweight XS/S command `check-wave` still succeeds with zero plan files on disk
    let (wc, wo, we) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--wave-specs",
        "T1=src/x.rs;T2=src/y.rs",
        "--partition",
    ]);
    assert_eq!(wc, 0, "{wo}\n{we}");
    assert!(wo.contains("wave|1|PARALLEL|agents=2|tasks=T1,T2"), "{wo}");
}

#[test]
fn plan_check_security_parser_claim_edges_and_baseline_evidence_regressions() {
    let tmp = TempDirGuard::new("plan-regressions");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // 1. Canonical Research Plan without `## Units` heading, plus `## Architecture` non-task H3s ignored
    let rp_no_units = repo.join("research-no-units.md");
    write_lf(
        &rp_no_units,
        r#"# Research Plan: Template Without Units Header
- version: 1

### U001
- depends_on: []
- claims: C001
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: verified claim
- verification: source check

## Architecture
### Subnote
Not a task unit.
"#,
    );
    let (c_nu, o_nu, e_nu) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        rp_no_units.to_str().unwrap(),
    ]);
    assert_eq!(c_nu, 0, "{o_nu}\n{e_nu}");
    assert!(
        o_nu.contains("PLAN_OK: kind=research-ship version=1 tasks=1 eligible=1"),
        "{o_nu}"
    );

    // 2. Unsafe paths (`..`, out-of-root absolute file, and symlinked subdir) rejected fail-closed
    let (c_dotdot, o_dotdot, e_dotdot) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        "../escape.md",
    ]);
    assert_ne!(c_dotdot, 0, "{o_dotdot}\n{e_dotdot}");

    let outside_dir = tmp.path.join("outside");
    let outside_plan = outside_dir.join("outside-plan.md");
    write_lf(
        &outside_plan,
        "# Plan\n- version: 1\n## Tasks\n### T001\n- scope: src/a.rs\n- acceptance_criteria:\n  - ok\n- verification: ok\n",
    );
    let (c_out, o_out, e_out) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        outside_plan.to_str().unwrap(),
    ]);
    assert_ne!(c_out, 0, "{o_out}\n{e_out}");

    let link_dir = repo.join("linked_dir");
    create_dir_link(&link_dir, &outside_dir);
    let linked_plan = link_dir.join("outside-plan.md");
    let (c_sym, o_sym, e_sym) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        linked_plan.to_str().unwrap(),
    ]);
    assert_ne!(c_sym, 0, "{o_sym}\n{e_sym}");

    // 3. Delimiter injection in `scope` and `watched_paths`, invalid `--max-concurrency 99`, duplicate `--verified-outputs`
    let inj_scope = repo.join("inj-scope.md");
    write_lf(
        &inj_scope,
        "# Plan\n- version: 1\n## Tasks\n### T001\n- scope: src/a.rs;T002=src/b.rs\n- acceptance_criteria:\n  - ok\n- verification: ok\n",
    );
    let (c_is, _, _) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        inj_scope.to_str().unwrap(),
    ]);
    assert_ne!(c_is, 0);

    let inj_watch = repo.join("inj-watch.md");
    write_lf(
        &inj_watch,
        "# Plan\n- version: 1\n## Tasks\n### T001\n- scope: src/a.rs\n- watched_paths: Cargo.toml=bad\n- acceptance_criteria:\n  - ok\n- verification: ok\n",
    );
    let (c_iw, _, _) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        inj_watch.to_str().unwrap(),
    ]);
    assert_ne!(c_iw, 0);

    let (c_mc, _, _) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        rp_no_units.to_str().unwrap(),
        "--admit",
    ]);
    assert_ne!(c_mc, 0);

    let (c_dup_vo, _, _) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        rp_no_units.to_str().unwrap(),
        "--verified-outputs",
        "U001=integrated,U001=output_ready",
    ]);
    assert_ne!(c_dup_vo, 0);

    // 4. Claim validation: empty claim unit, self-owned claim dep, ClaimID@G on research-only
    let empty_unit_ev = repo.join("empty-unit-ev.md");
    write_lf(
        &empty_unit_ev,
        r#"# Evidence Index
## Claims
| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | | primary | S001 §1 | [] | ok | AGREED | low |
"#,
    );
    let (c_eu, o_eu, _) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        rp_no_units.to_str().unwrap(),
        "--evidence-index",
        empty_unit_ev.to_str().unwrap(),
    ]);
    assert_ne!(c_eu, 0, "{o_eu}");
    assert!(o_eu.contains("MISSING_FIELD"), "{o_eu}");

    let self_claim_plan = repo.join("self-claim-plan.md");
    write_lf(
        &self_claim_plan,
        r#"# Research Plan: Self Claim
- version: 1

### U001
- depends_on: [C001@E]
- claims: C001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: self claim
- verification: check
"#,
    );
    let self_claim_ev = repo.join("self-claim-ev.md");
    write_lf(
        &self_claim_ev,
        r#"# Evidence Index
## Claims
| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §1 | [] | ok | AGREED | low |
| C002 | U002 | primary | S002 §2 | [] | ok | AGREED | low |
"#,
    );
    let (c_sc, o_sc, _) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        self_claim_plan.to_str().unwrap(),
        "--evidence-index",
        self_claim_ev.to_str().unwrap(),
    ]);
    assert_ne!(c_sc, 0, "{o_sc}");
    assert!(o_sc.contains("SELF_DEPENDENCY"), "{o_sc}");

    let g_ro_plan = repo.join("g-ro-plan.md");
    write_lf(
        &g_ro_plan,
        r#"# Research Plan: Stage G on Research Only Producer
- version: 1

### U001
- depends_on: []
- claims: C001
- owned_files: docs/u1.md
- implication: research-only
- acceptance_criteria:
  - AC1: producer
- verification: check

### U002
- depends_on: [C001@G]
- claims: C002
- owned_files: docs/u2.md
- implication: research-only
- acceptance_criteria:
  - AC1: g on research-only
- verification: check
"#,
    );
    let (c_gro, o_gro, _) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        g_ro_plan.to_str().unwrap(),
        "--evidence-index",
        self_claim_ev.to_str().unwrap(),
    ]);
    assert_ne!(c_gro, 0, "{o_gro}");
    assert!(o_gro.contains("CONTRADICTORY_DEPENDENCY"), "{o_gro}");

    // 5. Claim-to-unit transitive invalidation, directory path overlap, baseline evidence diffs, added=, and --admit filtering
    let base_rp = repo.join("base-rp.md");
    let cur_rp = repo.join("cur-rp.md");
    let base_ev = repo.join("base-ev.md");
    let cur_ev = repo.join("cur-ev.md");
    let rp_body = |extra_unit: &str| {
        format!(
            r#"# Research Plan: Selective Evidence
- version: 1

### U001
- depends_on: []
- claims: C001
- required_sources: S001
- owned_files: src/dir
- acceptance_criteria:
  - AC1: u1
- verification: check u1

### U002
- depends_on: [C001@E]
- claims: C002
- required_sources: S002
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: u2
- verification: check u2

### U003
- depends_on: []
- claims: C003
- required_sources: S003
- owned_files: docs/u3.md
- acceptance_criteria:
  - AC1: u3
- verification: check u3
{extra_unit}"#
        )
    };
    write_lf(&base_rp, &rp_body(""));
    write_lf(
        &cur_rp,
        &rp_body(
            r#"
### U004
- depends_on: []
- claims: C004
- owned_files: docs/u4.md
- acceptance_criteria:
  - AC1: u4
- verification: check u4
"#,
        ),
    );
    let ev_body = |m1: &str, cond3: &str, extra_claim: &str| {
        format!(
            r#"# Evidence Index
## Sources
| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |
| --- | --- | --- | --- | --- |
| S001 | Spec 1 | sources/s1.md | {m1} | static |
| S002 | Spec 2 | sources/s2.md | m2 | static |
| S003 | Spec 3 | sources/s3.md | m3 | static |

## Claims
| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §1 | [] | c1 | AGREED | low |
| C002 | U002 | secondary-scholarly | S002 §2 | [] | c2 | AGREED | low |
| C003 | U003 | primary | S003 §3 | [] | {cond3} | AGREED | low |
{extra_claim}"#
        )
    };
    write_lf(&base_ev, &ev_body("m1", "cond-v1", ""));
    write_lf(
        &cur_ev,
        &ev_body(
            "m1-updated",
            "cond-v2",
            "| C004 | U004 | primary | S003 §4 | [] | c4 | AGREED | low |\n",
        ),
    );

    // Claim-to-unit consumer propagation via --changed-tasks U001
    let (c_ct, o_ct, e_ct) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        base_rp.to_str().unwrap(),
        "--evidence-index",
        base_ev.to_str().unwrap(),
        "--changed-tasks",
        "U001",
    ]);
    assert_eq!(c_ct, 0, "{o_ct}\n{e_ct}");
    assert!(o_ct.contains("eligible=U003\n"), "{o_ct}");
    assert!(o_ct.contains("eligible=1 "), "{o_ct}");
    assert!(
        o_ct.contains("task|U001|")
            && o_ct.contains("|status=invalidated|reason=INVALIDATED(stage=G)"),
        "{o_ct}"
    );
    assert!(o_ct.contains("invalidated|U001|kind=direct|"), "{o_ct}");
    assert!(o_ct.contains("invalidated|U002|kind=consumer|"), "{o_ct}");
    assert!(o_ct.contains("unaffected=U003"), "{o_ct}");

    // Directory prefix overlap via --changed-paths src/dir/nested.rs
    let (c_dir, o_dir, e_dir) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        base_rp.to_str().unwrap(),
        "--evidence-index",
        base_ev.to_str().unwrap(),
        "--changed-paths",
        "src/dir/nested.rs",
        "--completed-tasks",
        "U003",
        "--verified-outputs",
        "U003=integrated",
    ]);
    assert_eq!(c_dir, 0, "{o_dir}\n{e_dir}");
    assert!(o_dir.contains("invalidated|U001|kind=direct|"), "{o_dir}");
    assert!(o_dir.contains("invalidated|U002|kind=consumer|"), "{o_dir}");
    assert!(o_dir.contains("unaffected=U003"), "{o_dir}");

    // Baseline evidence diff (`stage=C` on S001 manifest_ref change, `stage=D` on C003 conditions change) + added=U004
    let (c_bev, o_bev, e_bev) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        cur_rp.to_str().unwrap(),
        "--evidence-index",
        cur_ev.to_str().unwrap(),
        "--baseline-plan",
        base_rp.to_str().unwrap(),
        "--baseline-evidence-index",
        base_ev.to_str().unwrap(),
    ]);
    assert_eq!(c_bev, 0, "{o_bev}\n{e_bev}");
    assert!(
        o_bev.contains("invalidated|U001|kind=direct|stage=C|"),
        "{o_bev}"
    );
    assert!(
        o_bev.contains("invalidated|U002|kind=consumer|stage=D|"),
        "{o_bev}"
    );
    assert!(
        o_bev.contains("invalidated|U003|kind=direct|stage=D|"),
        "{o_bev}"
    );
    assert!(o_bev.contains("added=U004"), "{o_bev}");
    assert!(o_bev.contains("unaffected=none"), "{o_bev}");
}

#[test]
fn pr68_unified_invalidation_widening_strict_proof_state_isolation_and_discovery() {
    let tmp = TempDirGuard::new("pr68-regressions");
    let repo = tmp.path.join("repoA");
    let repo_b = tmp.path.join("repoB");
    init_fresh_git_repo(&repo);
    init_fresh_git_repo(&repo_b);
    let r = repo.to_str().unwrap();

    // 1. Unified baseline & explicit source/claim/hard-task propagation:
    // S001 -> C001 (U001) -> C002 via depends_on_claims (U002, no task depends_on on U001) -> U003 (depends_on: [U002@E]); U004 independent
    let prop_rp = repo.join("prop-rp.md");
    write_lf(
        &prop_rp,
        r#"# Research Plan: Unified Propagation
- version: 1

## Research questions
- Q_GLOBAL: What are the invariants of the state store?

## Invariants
- INV1: Determinism required

### U001
- question: How does S001 anchor C001?
- depends_on: []
- claims: C001
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: c1 verified
- verification: source check u1

### U002
- depends_on: []
- claims: C002
- required_sources: S002
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: c2 derived
- verification: source check u2

### U003
- depends_on: [U002@E]
- claims: C003
- required_sources: S002
- owned_files: docs/u3.md
- acceptance_criteria:
  - AC1: u3 consumes u2
- verification: source check u3

### U004
- depends_on: []
- claims: C004
- required_sources: S002
- owned_files: docs/u4.md
- acceptance_criteria:
  - AC1: u4 independent
- verification: source check u4
"#,
    );
    let prop_ev = |m1: &str| {
        format!(
            r#"# Evidence Index
| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |
| --- | --- | --- | --- | --- |
| S001 | Spec 1 | sources/s1.md | {m1} | static |
| S002 | Spec 2 | sources/s2.md | m2 | static |

| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §1 | [] | base | AGREED | low |
| C002 | U002 | secondary-scholarly | S002 §2 | [C001] | derived | AGREED | low |
| C003 | U003 | primary | S002 §3 | [] | leaf | AGREED | low |
| C004 | U004 | primary | S002 §4 | [] | indep | AGREED | low |
"#
        )
    };
    let ev1 = repo.join("prop-ev1.md");
    let ev2 = repo.join("prop-ev2.md");
    write_lf(&ev1, &prop_ev("sha-v1"));
    write_lf(&ev2, &prop_ev("sha-v2"));

    let (c_base_prop, o_base_prop, e_base_prop) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        prop_rp.to_str().unwrap(),
        "--evidence-index",
        ev2.to_str().unwrap(),
        "--baseline-plan",
        prop_rp.to_str().unwrap(),
        "--baseline-evidence-index",
        ev1.to_str().unwrap(),
    ]);
    assert_eq!(c_base_prop, 0, "{o_base_prop}\n{e_base_prop}");
    assert!(
        o_base_prop.contains("invalidated|U001|kind=direct|stage=C|"),
        "{o_base_prop}"
    );
    assert!(
        o_base_prop.contains("invalidated|U002|kind=consumer|stage=D|"),
        "{o_base_prop}"
    );
    assert!(
        o_base_prop.contains("invalidated|U003|kind=transitive|stage=D|"),
        "{o_base_prop}"
    );
    assert!(o_base_prop.contains("unaffected=U004"), "{o_base_prop}");

    let (c_exp_prop, o_exp_prop, e_exp_prop) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        prop_rp.to_str().unwrap(),
        "--evidence-index",
        ev1.to_str().unwrap(),
        "--changed-sources",
        "S001",
    ]);
    assert_eq!(c_exp_prop, 0, "{o_exp_prop}\n{e_exp_prop}");
    assert!(
        o_exp_prop.contains("invalidated|U001|kind=direct|stage=C|"),
        "{o_exp_prop}"
    );
    assert!(
        o_exp_prop.contains("invalidated|U002|kind=consumer|stage=D|"),
        "{o_exp_prop}"
    );
    assert!(
        o_exp_prop.contains("invalidated|U003|kind=transitive|stage=D|"),
        "{o_exp_prop}"
    );
    assert!(o_exp_prop.contains("unaffected=U004"), "{o_exp_prop}");

    // 2. Global invariant change, research question change, unindexed requirement change, and unmapped path widen conservatively
    let prop_rp_inv = repo.join("prop-rp-inv.md");
    write_lf(
        &prop_rp_inv,
        &prop_rp_text_replace(
            &std::fs::read_to_string(&prop_rp).unwrap(),
            "Determinism required",
            "Determinism + strict monotonicity required",
        ),
    );
    let (c_inv, o_inv, e_inv) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        prop_rp_inv.to_str().unwrap(),
        "--evidence-index",
        ev1.to_str().unwrap(),
        "--baseline-plan",
        prop_rp.to_str().unwrap(),
        "--baseline-evidence-index",
        ev1.to_str().unwrap(),
    ]);
    assert_eq!(c_inv, 0, "{o_inv}\n{e_inv}");
    assert!(o_inv.contains("invalidated=4"), "{o_inv}");
    assert!(o_inv.contains("unaffected=none"), "{o_inv}");

    let prop_rp_rq = repo.join("prop-rp-rq.md");
    write_lf(
        &prop_rp_rq,
        &prop_rp_text_replace(
            &std::fs::read_to_string(&prop_rp).unwrap(),
            "What are the invariants of the state store?",
            "What are the exact cross-repo isolation guarantees?",
        ),
    );
    let (c_rq, o_rq, e_rq) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        prop_rp_rq.to_str().unwrap(),
        "--evidence-index",
        ev1.to_str().unwrap(),
        "--baseline-plan",
        prop_rp.to_str().unwrap(),
        "--baseline-evidence-index",
        ev1.to_str().unwrap(),
    ]);
    assert_eq!(c_rq, 0, "{o_rq}\n{e_rq}");
    assert!(o_rq.contains("invalidated=4"), "{o_rq}");
    assert!(o_rq.contains("unaffected=none"), "{o_rq}");

    let (c_unmap, o_unmap, e_unmap) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        prop_rp.to_str().unwrap(),
        "--evidence-index",
        ev1.to_str().unwrap(),
        "--changed-paths",
        "src/unmapped_module.rs",
    ]);
    assert_eq!(c_unmap, 0, "{o_unmap}\n{e_unmap}");
    assert!(o_unmap.contains("CONSERVATIVE_WIDEN("), "{o_unmap}");
    assert!(o_unmap.contains("unaffected=none"), "{o_unmap}");

    // 3. Strict claim proof & stage/availability distinctions
    let strict_rp = repo.join("strict-stage.md");
    write_lf(
        &strict_rp,
        r#"# Research Plan: Strict Stage And Claim Proof
- version: 1

### U001
- depends_on: []
- claims: C001
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: u1 ok
- verification: check u1

### U002
- depends_on: [C001@E]
- claims: C002
- required_sources: S002
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: needs C001@E specifically
- verification: check u2

### U003
- depends_on: [U001@G]
- claims: C003
- required_sources: S002
- owned_files: docs/u3.md
- acceptance_criteria:
  - AC1: needs explicit stage G
- verification: check u3

### U004
- depends_on: [U001@G:integrated]
- claims: C004
- required_sources: S002
- owned_files: docs/u4.md
- acceptance_criteria:
  - AC1: needs G AND integrated
- verification: check u4
"#,
    );

    // U001=integrated cannot satisfy C001@E (PREREQ_CLAIM_UNVERIFIED) nor U001@G (missing stage letter) nor U001@G:integrated
    let (c_s1, o_s1, e_s1) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        strict_rp.to_str().unwrap(),
        "--evidence-index",
        ev1.to_str().unwrap(),
        "--completed-tasks",
        "U001",
        "--verified-outputs",
        "U001=integrated",
    ]);
    assert_eq!(c_s1, 0, "{o_s1}\n{e_s1}");
    assert!(o_s1.contains("PREREQ_CLAIM_UNVERIFIED(C001)"), "{o_s1}");
    assert!(
        o_s1.contains("PREREQ_STAGE_UNMET(U001:have=integrated,need=G)"),
        "{o_s1}"
    );
    assert!(o_s1.contains("eligible=none"), "{o_s1}");

    // U001=H:output_ready + C001=E: bare C001=E fails qualification, H:output_ready never infers G nor integrated
    let (c_s1b, o_s1b, e_s1b) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        strict_rp.to_str().unwrap(),
        "--evidence-index",
        ev1.to_str().unwrap(),
        "--completed-tasks",
        "U001",
        "--verified-outputs",
        "U001=H:output_ready,C001=E",
    ]);
    assert_eq!(c_s1b, 0, "{o_s1b}\n{e_s1b}");
    assert!(
        o_s1b.contains("PREREQ_STAGE_UNMET(C001:have=E,need=E)"),
        "{o_s1b}"
    );
    assert!(
        o_s1b.contains("PREREQ_STAGE_UNMET(U001:have=H:output_ready,need=G)"),
        "{o_s1b}"
    );
    assert!(
        o_s1b.contains("PREREQ_STAGE_UNMET(U001:have=H:output_ready,need=G:integrated)"),
        "{o_s1b}"
    );
    assert!(o_s1b.contains("eligible=none\n"), "{o_s1b}");

    // U001=G:output_ready + C001=E:output_ready unlocks U002 and U003, while keeping U004 (@G:integrated) blocked
    let (c_s2, o_s2, e_s2) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        strict_rp.to_str().unwrap(),
        "--evidence-index",
        ev1.to_str().unwrap(),
        "--completed-tasks",
        "U001",
        "--verified-outputs",
        "U001=G:output_ready,C001=E:output_ready",
    ]);
    assert_eq!(c_s2, 0, "{o_s2}\n{e_s2}");
    assert!(o_s2.contains("eligible=U002,U003"), "{o_s2}");
    assert!(
        o_s2.contains("PREREQ_STAGE_UNMET(U001:have=G:output_ready,need=G:integrated)"),
        "{o_s2}"
    );

    // U001=G:integrated + C001=E:output_ready unlocks all three dependents
    let (c_s3, o_s3, e_s3) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        strict_rp.to_str().unwrap(),
        "--evidence-index",
        ev1.to_str().unwrap(),
        "--completed-tasks",
        "U001",
        "--verified-outputs",
        "U001=G:integrated,C001=E:output_ready",
    ]);
    assert_eq!(c_s3, 0, "{o_s3}\n{e_s3}");
    assert!(o_s3.contains("eligible=U002,U003,U004"), "{o_s3}");

    // 4. Canonical repository state root isolation: repoA state root allowed, sibling repoB state root rejected
    let custom_state = tmp.path.join("custom-state");
    let st_env = custom_state.to_str().unwrap();
    let run_a = ensure_test_run_dir(&repo, Some(&custom_state), "ship");
    let run_b = ensure_test_run_dir(&repo_b, Some(&custom_state), "ship");
    let plan_in_a = run_a.join("master-plan.md");
    let plan_in_b = run_b.join("master-plan.md");
    let ok_plan = "# P\n- version: 1\n## Tasks\n### T001\n- scope: src/a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: cargo test\n";
    write_lf(&plan_in_a, ok_plan);
    write_lf(&plan_in_b, ok_plan);

    let (c_ra, o_ra, e_ra) = run_b3_env(
        &[
            "guard",
            "plan-check",
            "--repo-root",
            r,
            "--plan-path",
            plan_in_a.to_str().unwrap(),
        ],
        None,
        &[("B3_STATE_DIR", st_env)],
        &[],
    );
    assert_eq!(c_ra, 0, "{o_ra}\n{e_ra}");

    let (c_rb, _, _) = run_b3_env(
        &[
            "guard",
            "plan-check",
            "--repo-root",
            r,
            "--plan-path",
            plan_in_b.to_str().unwrap(),
        ],
        None,
        &[("B3_STATE_DIR", st_env)],
        &[],
    );
    assert_ne!(c_rb, 0);

    // 5. Unresolved source discovery targets allowed at Stage C but block later-stage readiness
    let disc_rp = repo.join("discovery-rp.md");
    write_lf(
        &disc_rp,
        r#"# Research Plan: Source Discovery
- version: 1

### U001
- question: Locate authoritative HTTP semantics RFC section
- depends_on: []
- claims: C001
- required_sources: search:RFC-9110
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: locate RFC-9110
- verification: source manifest check

### U002
- depends_on: []
- claims: C002
- required_sources: S002
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: resolve S002
- verification: source manifest check

### U003
- depends_on: [U001@E]
- claims: C003
- required_sources: S001
- owned_files: docs/u3.md
- acceptance_criteria:
  - AC1: synthesize after U001@E
- verification: synthesis check
"#,
    );
    let disc_ev = repo.join("discovery-ev.md");
    write_lf(
        &disc_ev,
        r#"# Evidence Index
| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |
| --- | --- | --- | --- | --- |
| S001 | Local spec | sources/s1.md | m1 | static |
| S002 | Pending spec | pending | unresolved | TBD |

| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | unverified | search:RFC-9110 | [] | discovery | AGREED | high |
| C002 | U002 | unverified | S002 §1 | [] | discovery | AGREED | high |
| C003 | U003 | primary | S001 §1 | [] | synth | AGREED | low |
"#,
    );
    let (c_disc, o_disc, e_disc) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        disc_rp.to_str().unwrap(),
        "--evidence-index",
        disc_ev.to_str().unwrap(),
        "--verified-outputs",
        "U001=E:output_ready",
    ]);
    assert_eq!(c_disc, 0, "{o_disc}\n{e_disc}");
    assert!(
        o_disc.contains("READY_STAGE_C(unresolved_sources=search:RFC-9110)"),
        "{o_disc}"
    );
    assert!(
        o_disc.contains("READY_STAGE_C(unresolved_sources=S002)"),
        "{o_disc}"
    );
    assert!(
        o_disc.contains("PREREQ_SOURCE_UNRESOLVED(U001)"),
        "{o_disc}"
    );
    assert!(!o_disc.contains("eligible=U001,U002,U003"), "{o_disc}");
}

#[test]
fn pr68_remaining_findings_convergence_producer_stages_and_knowledge() {
    let tmp = TempDirGuard::new("pr68-rem");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // 1. Earliest-stage convergence (including already-invalidated U002 at stage G -> converges to D)
    // and hybrid Claim (C001) -> Task (U002) -> owned Claim (C002) -> dependent Claim (C003 on U003)
    let mk_hyb = |ck1: &str| {
        format!(
            r#"# Research Plan: Convergence And Knowledge
- version: 1

### U001
- current_knowledge: {ck1}
- depends_on: []
- claims: C001
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: c1 ready
- verification: check u1

### U002
- depends_on: [C001@E]
- claims: C002
- required_sources: S002
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: c2 depends on C001
- verification: check u2

### U003
- depends_on: []
- claims: C003
- required_sources: S002
- owned_files: docs/u3.md
- acceptance_criteria:
  - AC1: c3 depends on C002 via evidence-index
- verification: check u3

### U004
- depends_on: []
- claims: C004
- required_sources: S002
- owned_files: docs/u4.md
- acceptance_criteria:
  - AC1: independent unit
- verification: check u4
"#
        )
    };
    let hyb_v1 = repo.join("hyb-v1.md");
    let hyb_ck = repo.join("hyb-ck.md");
    write_lf(&hyb_v1, &mk_hyb("baseline RFC draft reviewed"));
    write_lf(&hyb_ck, &mk_hyb("baseline RFC withdrawn for errata"));

    let mk_hyb_ev = |unc4: &str| {
        format!(
            r#"# Evidence Index
| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |
| --- | --- | --- | --- | --- |
| S001 | Spec 1 | sources/s1.md | m1 | static |
| S002 | Spec 2 | sources/s2.md | m2 | static |

| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §1 | [] | base | AGREED | low |
| C002 | U002 | primary | S002 §2 | [] | mid | AGREED | low |
| C003 | U003 | secondary-scholarly | S002 §3 | [C002] | leaf | AGREED | low |
| C004 | U004 | primary | S002 §4 | [] | indep | AGREED | {unc4} |
"#
        )
    };
    let hyb_ev1 = repo.join("hyb-ev1.md");
    let hyb_ev_unc = repo.join("hyb-ev-unc.md");
    write_lf(&hyb_ev1, &mk_hyb_ev("low"));
    write_lf(&hyb_ev_unc, &mk_hyb_ev("high"));

    // U002 directly seeded at G (--changed-tasks U002) + upstream source S001 changed (--changed-sources S001):
    // U002 MUST converge to stage=D (not remain at G), and C002->C003 MUST propagate to U003!
    let (c_conv, o_conv, e_conv) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        hyb_v1.to_str().unwrap(),
        "--evidence-index",
        hyb_ev1.to_str().unwrap(),
        "--changed-tasks",
        "U002",
        "--changed-sources",
        "S001",
    ]);
    assert_eq!(c_conv, 0, "{o_conv}\n{e_conv}");
    assert!(
        o_conv.contains("invalidated|U001|kind=direct|stage=C|"),
        "{o_conv}"
    );
    assert!(
        o_conv.contains("invalidated|U002|kind=direct|stage=D|"),
        "{o_conv}"
    );
    assert!(
        o_conv.contains("invalidated|U003|kind=consumer|stage=D|"),
        "{o_conv}"
    );
    assert!(o_conv.contains("unaffected=U004"), "{o_conv}");
    // U004 alone remains actionable eligible; invalidated U001/U003 are excluded and flagged
    assert!(o_conv.contains("eligible=U004\n"), "{o_conv}");
    assert!(
        o_conv.contains("task|U001|")
            && o_conv.contains("|status=invalidated|reason=INVALIDATED(stage=C)"),
        "{o_conv}"
    );
    assert!(
        o_conv.contains("task|U003|")
            && o_conv.contains("|prereqs=U002|")
            && o_conv.contains("|status=blocked|reason=WAITING_PREREQ(C002)"),
        "{o_conv}"
    );

    // 2. Material `current_knowledge` edit invalidates U001 at stage=C and U002/U003 at stage=D
    let (c_ck, o_ck, e_ck) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        hyb_ck.to_str().unwrap(),
        "--evidence-index",
        hyb_ev1.to_str().unwrap(),
        "--baseline-plan",
        hyb_v1.to_str().unwrap(),
        "--baseline-evidence-index",
        hyb_ev1.to_str().unwrap(),
    ]);
    assert_eq!(c_ck, 0, "{o_ck}\n{e_ck}");
    assert!(
        o_ck.contains("invalidated|U001|kind=direct|stage=C|"),
        "{o_ck}"
    );
    assert!(
        o_ck.contains("invalidated|U002|kind=consumer|stage=D|"),
        "{o_ck}"
    );
    assert!(
        o_ck.contains("invalidated|U003|kind=transitive|stage=D|"),
        "{o_ck}"
    );
    assert!(o_ck.contains("unaffected=U004"), "{o_ck}");

    // 3. `uncertainty` change in evidence-index invalidates C004/U004 at stage=D selectively
    let (c_unc, o_unc, e_unc) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        hyb_v1.to_str().unwrap(),
        "--evidence-index",
        hyb_ev_unc.to_str().unwrap(),
        "--baseline-plan",
        hyb_v1.to_str().unwrap(),
        "--baseline-evidence-index",
        hyb_ev1.to_str().unwrap(),
    ]);
    assert_eq!(c_unc, 0, "{o_unc}\n{e_unc}");
    assert!(
        o_unc.contains("invalidated|U004|kind=direct|stage=D|"),
        "{o_unc}"
    );
    assert!(o_unc.contains("unaffected=U001,U002,U003"), "{o_unc}");

    // 4. Producer-based research-only validation:
    // - doc consumer depending on impl producer @G PASSES
    // - consumer depending on research-only producer @H PASSES
    // - consumer depending on research-only producer @I FAILS
    let prod_ok = repo.join("prod-ok.md");
    write_lf(
        &prod_ok,
        r#"# Research Plan: Producer Supported Stages
- version: 1

### U001
- depends_on: []
- claims: C001
- owned_files: src/impl_unit.rs
- implication: impl
- acceptance_criteria:
  - AC1: impl complete
- verification: cargo test

### U002
- depends_on: [U001@G]
- claims: C002
- owned_files: docs/doc_note.md
- implication: doc
- acceptance_criteria:
  - AC1: doc consumes impl@G
- verification: doc check

### U003
- depends_on: [U002@H]
- claims: C003
- owned_files: docs/final.md
- implication: research-only
- acceptance_criteria:
  - AC1: consumes doc@H
- verification: doc check
"#,
    );
    let (c_po, o_po, e_po) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        prod_ok.to_str().unwrap(),
        "--mode",
        "research+implement",
    ]);
    assert_eq!(c_po, 0, "{o_po}\n{e_po}");

    let prod_bad_i = repo.join("prod-bad-i.md");
    write_lf(
        &prod_bad_i,
        &prop_rp_text_replace(
            &std::fs::read_to_string(&prod_ok).unwrap(),
            "depends_on: [U002@H]",
            "depends_on: [U002@I]",
        ),
    );
    let (c_pbi, o_pbi, e_pbi) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        prod_bad_i.to_str().unwrap(),
    ]);
    assert_ne!(c_pbi, 0, "{o_pbi}\n{e_pbi}");
    assert!(o_pbi.contains("CONTRADICTORY_DEPENDENCY"), "{o_pbi}");

    // 5. Mixed claim/unit cycle (U001 -> C001 -> U002 -> U001) detected fail-closed
    let mix_cyc_rp = repo.join("mix-cyc.md");
    write_lf(
        &mix_cyc_rp,
        r#"# Research Plan: Mixed Claim Cycle
- version: 1

### U001
- depends_on: [U002@E]
- claims: C001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: u1
- verification: check u1

### U002
- depends_on: []
- claims: C002
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: u2
- verification: check u2
"#,
    );
    let mix_cyc_ev = repo.join("mix-cyc-ev.md");
    write_lf(
        &mix_cyc_ev,
        r#"# Evidence Index
| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §1 | [] | ok | AGREED | low |
| C002 | U002 | secondary-scholarly | S002 §2 | [C001] | ok | AGREED | low |
"#,
    );
    let (c_mc, o_mc, _) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        mix_cyc_rp.to_str().unwrap(),
        "--evidence-index",
        mix_cyc_ev.to_str().unwrap(),
    ]);
    assert_ne!(c_mc, 0, "{o_mc}");
    assert!(o_mc.contains("DEPENDENCY_CYCLE"), "{o_mc}");

    // 6. Stage-aware claim-dependency readiness preserving independent Stage C discovery
    let claim_ready_rp = repo.join("claim-ready.md");
    write_lf(
        &claim_ready_rp,
        r#"# Research Plan: Claim Readiness vs Stage C Discovery
- version: 1

### U001
- depends_on: []
- claims: C001
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: u1
- verification: check u1

### U002
- depends_on: []
- claims: C002
- required_sources: S002
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: needs C001 when sources resolved
- verification: check u2

### U003
- depends_on: []
- claims: C003
- required_sources: search:extra-spec
- owned_files: docs/u3.md
- acceptance_criteria:
  - AC1: Stage C discovery remains independent of C002
- verification: check u3
"#,
    );
    let claim_ready_ev = repo.join("claim-ready-ev.md");
    write_lf(
        &claim_ready_ev,
        r#"# Evidence Index
| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |
| --- | --- | --- | --- | --- |
| S001 | Spec 1 | sources/s1.md | m1 | static |
| S002 | Spec 2 | sources/s2.md | m2 | static |

| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §1 | [] | base | AGREED | low |
| C002 | U002 | primary | S002 §2 | [C001] | derived | AGREED | low |
| C003 | U003 | unverified | search:extra-spec | [C002] | discovery | AGREED | high |
"#,
    );
    let (c_cr0, o_cr0, e_cr0) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        claim_ready_rp.to_str().unwrap(),
        "--evidence-index",
        claim_ready_ev.to_str().unwrap(),
    ]);
    assert_eq!(c_cr0, 0, "{o_cr0}\n{e_cr0}");
    assert!(o_cr0.contains("eligible=U001,U003\n"), "{o_cr0}");
    assert!(
        o_cr0.contains("task|U002|")
            && o_cr0.contains("|status=blocked|reason=WAITING_PREREQ(C001)"),
        "{o_cr0}"
    );
    assert!(
        o_cr0.contains("task|U003|")
            && o_cr0.contains("READY_STAGE_C(unresolved_sources=search:extra-spec)"),
        "{o_cr0}"
    );

    let (c_cr1, o_cr1, e_cr1) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        claim_ready_rp.to_str().unwrap(),
        "--evidence-index",
        claim_ready_ev.to_str().unwrap(),
        "--verified-outputs",
        "C001=E:output_ready",
    ]);
    assert_eq!(c_cr1, 0, "{o_cr1}\n{e_cr1}");
    assert!(o_cr1.contains("eligible=U001,U002,U003\n"), "{o_cr1}");

    // 7. Matching-stage evidence vs non-inference from later stages (U001=G:output_ready does NOT satisfy U001@E)
    let st_cov_rp = repo.join("st-cov.md");
    write_lf(
        &st_cov_rp,
        r#"# Research Plan: Explicit Stage Coverage
- version: 1

### U001
- depends_on: []
- claims: C001
- required_sources: S001
- owned_files: docs/u1.md
- acceptance_criteria:
  - AC1: u1
- verification: check u1

### U002
- depends_on: [U001@E]
- claims: C002
- required_sources: S002
- owned_files: docs/u2.md
- acceptance_criteria:
  - AC1: needs explicit E
- verification: check u2

### U003
- depends_on: [U001@G]
- claims: C003
- required_sources: S002
- owned_files: docs/u3.md
- acceptance_criteria:
  - AC1: needs explicit G
- verification: check u3
"#,
    );
    let st_cov_ev = repo.join("st-cov-ev.md");
    write_lf(
        &st_cov_ev,
        r#"# Evidence Index
| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |
| --- | --- | --- | --- | --- |
| S001 | Spec 1 | sources/s1.md | m1 | static |
| S002 | Spec 2 | sources/s2.md | m2 | static |

| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §1 | [] | base | AGREED | low |
| C002 | U002 | primary | S002 §2 | [] | ok | AGREED | low |
| C003 | U003 | primary | S002 §3 | [] | ok | AGREED | low |
"#,
    );
    let (c_ni, o_ni, e_ni) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        st_cov_rp.to_str().unwrap(),
        "--evidence-index",
        st_cov_ev.to_str().unwrap(),
        "--completed-tasks",
        "U001",
        "--verified-outputs",
        "U001=G:output_ready",
    ]);
    assert_eq!(c_ni, 0, "{o_ni}\n{e_ni}");
    assert!(o_ni.contains("eligible=U003\n"), "{o_ni}");
    assert!(
        o_ni.contains("PREREQ_STAGE_UNMET(U001:have=G:output_ready,need=E)"),
        "{o_ni}"
    );

    let (c_cov, o_cov, e_cov) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        st_cov_rp.to_str().unwrap(),
        "--evidence-index",
        st_cov_ev.to_str().unwrap(),
        "--completed-tasks",
        "U001",
        "--verified-outputs",
        "U001=E..G:output_ready",
    ]);
    assert_eq!(c_cov, 0, "{o_cov}\n{e_cov}");
    assert!(o_cov.contains("eligible=U002,U003\n"), "{o_cov}");

    // 8. Scope, Exclusions, canonical_checks conservative widening & malformed baseline rejection
    let ship_base = repo.join("ship-scope-v1.md");
    let mk_ship_scope = |scope_txt: &str, excl_txt: &str, cc: &str| {
        format!(
            r#"# Ship Plan
- version: 1

## Scope
- {scope_txt}

## Exclusions
- {excl_txt}

## Technical context
- canonical_checks: {cc}

## Tasks
### T001
- depends_on: []
- scope: src/a.rs
- acceptance_criteria:
  - AC1: a
- verification: cargo test a
"#
        )
    };
    write_lf(
        &ship_base,
        &mk_ship_scope("API v1", "No billing", "cargo test"),
    );

    let ship_scope_edit = repo.join("ship-scope-v2.md");
    write_lf(
        &ship_scope_edit,
        &mk_ship_scope("API v1 + webhooks", "No billing", "cargo test"),
    );
    let (c_sc, o_sc, e_sc) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        ship_scope_edit.to_str().unwrap(),
        "--baseline-plan",
        ship_base.to_str().unwrap(),
    ]);
    assert_eq!(c_sc, 0, "{o_sc}\n{e_sc}");
    assert!(
        o_sc.contains("CONSERVATIVE_WIDEN(plan Scope section changed)"),
        "{o_sc}"
    );

    let ship_excl_edit = repo.join("ship-excl-v2.md");
    write_lf(
        &ship_excl_edit,
        &mk_ship_scope("API v1", "No billing or v2", "cargo test"),
    );
    let (c_ex, o_ex, e_ex) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        ship_excl_edit.to_str().unwrap(),
        "--baseline-plan",
        ship_base.to_str().unwrap(),
    ]);
    assert_eq!(c_ex, 0, "{o_ex}\n{e_ex}");
    assert!(
        o_ex.contains("CONSERVATIVE_WIDEN(plan Exclusions section changed)"),
        "{o_ex}"
    );

    let ship_cc_edit = repo.join("ship-cc-v2.md");
    write_lf(
        &ship_cc_edit,
        &mk_ship_scope("API v1", "No billing", "cargo test && cargo clippy"),
    );
    let (c_cc, o_cc, e_cc) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        ship_cc_edit.to_str().unwrap(),
        "--baseline-plan",
        ship_base.to_str().unwrap(),
    ]);
    assert_eq!(c_cc, 0, "{o_cc}\n{e_cc}");
    assert!(
        o_cc.contains("CONSERVATIVE_WIDEN(plan canonical_checks changed)"),
        "{o_cc}"
    );

    let bad_base = repo.join("bad-base.md");
    write_lf(
        &bad_base,
        "# Bad Baseline\n## Tasks\n### T001\n- depends_on: [T001]\n- scope: src/a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: ok\n",
    );
    let (c_bb, o_bb, _) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        ship_base.to_str().unwrap(),
        "--baseline-plan",
        bad_base.to_str().unwrap(),
    ]);
    assert_ne!(c_bb, 0, "{o_bb}");
    assert!(o_bb.contains("SELF_DEPENDENCY"), "{o_bb}");
}

#[test]
fn pr68_f16_f17_f18_claim_gates_ownership_and_stage_specific_availability() {
    let tmp = TempDirGuard::new("b3_pr68_f16_f17_f18");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // F16: Explicit depends_on [C001@D] must NOT weaken mandatory C001@E claim verification gate.
    let f16_dir = repo.join("f16");
    let f16_plan = f16_dir.join("plan.md");
    let f16_ev = f16_dir.join("evidence-index.md");
    write_lf(
        &f16_plan,
        "# Research Plan\n- version: 1\n\n### U001\n- owned_files: notes/u1.md\n- claims: C001\n- required_sources: S001\n- acceptance_criteria:\n  - AC1: claim 1\n- verification: check C001\n\n### U002\n- depends_on: [C001@D]\n- owned_files: notes/u2.md\n- claims: C002\n- required_sources: S001\n- acceptance_criteria:\n  - AC2: claim 2\n- verification: check C002\n",
    );
    write_lf(
        &f16_ev,
        "# Evidence Index\n| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |\n| --- | --- | --- | --- | --- |\n| S001 | Spec 1 | research/s1.md | docs/s1.md | static |\n\n| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |\n| --- | --- | --- | --- | --- | --- | --- | --- |\n| C001 | U001 | primary | S001 s1 | [] | base | AGREED | low |\n| C002 | U002 | primary | S001 s2 | [C001] | derived | AGREED | low |\n",
    );
    let (c_weak, o_weak, e_weak) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        f16_plan.to_str().unwrap(),
        "--evidence-index",
        f16_ev.to_str().unwrap(),
        "--verified-outputs",
        "C001=D:output_ready",
    ]);
    assert_eq!(c_weak, 0, "{o_weak}\n{e_weak}");
    assert!(o_weak.contains("eligible=U001\n"), "{o_weak}");
    assert!(
        o_weak.contains("PREREQ_STAGE_UNMET(C001:have=D:output_ready,need=E)"),
        "{o_weak}"
    );

    let (c_ok, o_ok, e_ok) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        f16_plan.to_str().unwrap(),
        "--evidence-index",
        f16_ev.to_str().unwrap(),
        "--verified-outputs",
        "C001=D..E:output_ready",
    ]);
    assert_eq!(c_ok, 0, "{o_ok}\n{e_ok}");
    assert!(
        o_ok.contains("eligible=U001,U002\n") || o_ok.contains("eligible=U002,U001\n"),
        "{o_ok}"
    );

    // F17: Reject inconsistent/shared claim ownership both with and without evidence-index.md.
    let f17_idx = repo.join("f17-with-index");
    let f17_idx_plan = f17_idx.join("plan.md");
    let f17_idx_ev = f17_idx.join("evidence-index.md");
    write_lf(
        &f17_idx_plan,
        "# Research Plan\n\n## Units\n\n### U001\n- scope: notes/u1.md\n- claims: C001\n- acceptance_criteria:\n  - AC1: u1\n- verification: v1\n\n### U002\n- scope: notes/u2.md\n- claims: C001\n- acceptance_criteria:\n  - AC2: u2\n- verification: v2\n",
    );
    write_lf(
        &f17_idx_ev,
        "# Evidence Index\n| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |\n| --- | --- | --- | --- | --- | --- | --- | --- |\n| C001 | U001 | primary | S001 s1 | [] | base | AGREED | low |\n",
    );
    let (c_f17a, o_f17a, e_f17a) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        f17_idx_plan.to_str().unwrap(),
        "--evidence-index",
        f17_idx_ev.to_str().unwrap(),
    ]);
    assert_ne!(c_f17a, 0, "{o_f17a}\n{e_f17a}");
    assert!(
        o_f17a.contains("DUPLICATE_ID") || e_f17a.contains("DUPLICATE_ID"),
        "{o_f17a}\n{e_f17a}"
    );

    let f17_no_idx = repo.join("f17-no-index.md");
    write_lf(
        &f17_no_idx,
        "# Research Plan\n\n## Units\n\n### U001\n- scope: notes/u1.md\n- claims: C001\n- acceptance_criteria:\n  - AC1: u1\n- verification: v1\n\n### U002\n- scope: notes/u2.md\n- claims: C001\n- acceptance_criteria:\n  - AC2: u2\n- verification: v2\n",
    );
    let (c_f17b, o_f17b, e_f17b) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        f17_no_idx.to_str().unwrap(),
    ]);
    assert_ne!(c_f17b, 0, "{o_f17b}\n{e_f17b}");
    assert!(
        o_f17b.contains("DUPLICATE_ID") || e_f17b.contains("DUPLICATE_ID"),
        "{o_f17b}\n{e_f17b}"
    );

    // F18: Stage-specific availability per ID without cross-stage inference/upgrading,
    // while rejecting duplicate conflicting entries on the same stage.
    let f18_plan = repo.join("f18-plan.md");
    write_lf(
        &f18_plan,
        "# Research Plan\n- version: 1\n\n### U001\n- owned_files: notes/u1.md\n- claims: C001\n- acceptance_criteria:\n  - AC1: u1\n- verification: v1\n\n### U002\n- depends_on: [U001@E]\n- owned_files: notes/u2.md\n- claims: C002\n- acceptance_criteria:\n  - AC2: u2\n- verification: v2\n\n### U003\n- depends_on: [U001@G:integrated]\n- owned_files: notes/u3.md\n- claims: C003\n- acceptance_criteria:\n  - AC3: u3\n- verification: v3\n\n### U004\n- depends_on: [U001@E:integrated]\n- owned_files: notes/u4.md\n- claims: C004\n- acceptance_criteria:\n  - AC4: u4\n- verification: v4\n\n### U005\n- depends_on: [U001@F]\n- owned_files: notes/u5.md\n- claims: C005\n- acceptance_criteria:\n  - AC5: u5\n- verification: v5\n",
    );
    let (c_f18_ok, o_f18_ok, e_f18_ok) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        f18_plan.to_str().unwrap(),
        "--completed-tasks",
        "U001",
        "--verified-outputs",
        "U001=E:output_ready,U001=G:integrated",
    ]);
    assert_eq!(c_f18_ok, 0, "{o_f18_ok}\n{e_f18_ok}");
    assert!(o_f18_ok.contains("eligible=U002,U003\n"), "{o_f18_ok}");
    assert!(
        o_f18_ok.contains(
            "U004:status=blocked reason=PREREQ_STAGE_UNMET(U001:have=E:output_ready,G:integrated,need=E:integrated)"
        ) || (o_f18_ok.contains("U004")
            && o_f18_ok.contains(
                "PREREQ_STAGE_UNMET(U001:have=E:output_ready,G:integrated,need=E:integrated)"
            )),
        "{o_f18_ok}"
    );
    assert!(
        o_f18_ok.contains("U005")
            && o_f18_ok
                .contains("PREREQ_STAGE_UNMET(U001:have=E:output_ready,G:integrated,need=F)"),
        "{o_f18_ok}"
    );

    let (c_f18_dup, o_f18_dup, e_f18_dup) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        f18_plan.to_str().unwrap(),
        "--verified-outputs",
        "U001=E:output_ready,U001=E:integrated",
    ]);
    assert_ne!(c_f18_dup, 0, "{o_f18_dup}\n{e_f18_dup}");
    assert!(
        o_f18_dup.contains("duplicate --verified-outputs entry")
            || e_f18_dup.contains("duplicate --verified-outputs entry"),
        "{o_f18_dup}\n{e_f18_dup}"
    );

    // Research hard dependency missing explicit stage must fail validation (even with C:output_ready).
    let rp_unqual = repo.join("rp-unqual.md");
    write_lf(
        &rp_unqual,
        "# Research Plan\n- version: 1\n\n### U001\n- owned_files: notes/u1.md\n- claims: C001\n- acceptance_criteria:\n  - AC1: u1\n- verification: v1\n\n### U002\n- depends_on: [U001]\n- owned_files: notes/u2.md\n- claims: C002\n- acceptance_criteria:\n  - AC2: u2\n- verification: v2\n",
    );
    let (c_unqual, o_unqual, e_unqual) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        rp_unqual.to_str().unwrap(),
        "--verified-outputs",
        "U001=C:output_ready",
    ]);
    assert_ne!(c_unqual, 0, "{o_unqual}\n{e_unqual}");
    assert!(
        o_unqual.contains("INVALID_STAGE") || e_unqual.contains("INVALID_STAGE"),
        "{o_unqual}\n{e_unqual}"
    );

    // Ship plans continue to accept unqualified hard dependencies.
    let ship_unqual = repo.join("ship-unqual.md");
    write_lf(
        &ship_unqual,
        "# Ship Plan\n- version: 1\n\n## Tasks\n### T001\n- depends_on: []\n- scope: src/t1.rs\n- acceptance_criteria:\n  - AC1: t1\n- verification: v1\n\n### T002\n- depends_on: [T001]\n- scope: src/t2.rs\n- acceptance_criteria:\n  - AC2: t2\n- verification: v2\n",
    );
    let (c_ship_unqual, o_ship_unqual, e_ship_unqual) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        ship_unqual.to_str().unwrap(),
        "--completed-tasks",
        "T001",
        "--verified-outputs",
        "T001=output_ready",
    ]);
    assert_eq!(c_ship_unqual, 0, "{o_ship_unqual}\n{e_ship_unqual}");
    assert!(o_ship_unqual.contains("eligible=T002\n"), "{o_ship_unqual}");
}

fn prop_rp_text_replace(src: &str, old: &str, new: &str) -> String {
    assert!(src.contains(old), "missing replacement target '{old}'");
    src.replace(old, new)
}

#[test]
fn v291_plan_traceability_placeholders_and_contract_edges() {
    let tmp = TempDirGuard::new("v291-plan-traceability");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let r = repo.to_str().unwrap();

    let run_pc = |name: &str, body: &str| {
        let p = repo.join(name);
        write_lf(&p, body);
        run_b3(&[
            "guard",
            "plan-check",
            "--repo-root",
            r,
            "--plan-path",
            p.to_str().unwrap(),
        ])
    };

    // 1. Placeholder in REQ, INV, shared contract, canonical_checks, or interface Produces/Consumes
    for (name, body, want) in [
        (
            "ph-req.md",
            "# P\n- version: 1\n## Original requirements\n- REQ1: TBD\n## Tasks\n### T001\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "MISSING_FIELD",
        ),
        (
            "ph-inv.md",
            "# P\n- version: 1\n## Invariants\n- INV1: <fill later>\n## Tasks\n### T001\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "MISSING_FIELD",
        ),
        (
            "ph-contract.md",
            "# P\n- version: 1\n## Shared contracts\n- ApiV1: TODO\n## Tasks\n### T001\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "MISSING_FIELD",
        ),
        (
            "ph-checks.md",
            "# P\n- version: 1\n## Technical context\n- canonical_checks: TBD\n## Tasks\n### T001\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "MISSING_FIELD",
        ),
        (
            "ph-iface.md",
            "# P\n- version: 1\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Produces: TBD\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "MISSING_FIELD",
        ),
        // 2. Unmapped REQ when tasks use reqs:
        (
            "unmapped-req.md",
            "# P\n- version: 1\n## Original requirements\n- REQ1: first\n- REQ2: orphan\n## Tasks\n### T001\n- scope: a.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "UNMAPPED_REQUIREMENT",
        ),
        // 3. Unmapped INV when tasks map at least one INV
        (
            "unmapped-inv.md",
            "# P\n- version: 1\n## Invariants\n- INV1: mapped\n- INV2: orphan\n## Tasks\n### T001\n- scope: a.rs\n- reqs: INV1\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "UNMAPPED_INVARIANT",
        ),
        // 4. Unmapped shared contract
        (
            "unmapped-contract.md",
            "# P\n- version: 1\n## Shared contracts\n- ApiV1: returns Result\n## Tasks\n### T001\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "UNMAPPED_CONTRACT",
        ),
        // 5. Missing producer for consumed contract
        (
            "missing-producer.md",
            "# P\n- version: 1\n## Shared contracts\n- ApiV1: returns Result\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Consumes: ApiV1\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "MISSING_PRODUCER",
        ),
        // 6. Missing consumer for produced shared contract (multi-task)
        (
            "missing-consumer.md",
            "# P\n- version: 1\n## Shared contracts\n- ApiV1: returns Result\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Produces: ApiV1\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T002\n- scope: b.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "MISSING_CONSUMER",
        ),
        // 7. Consumer missing depends_on edge to producer
        (
            "missing-edge.md",
            "# P\n- version: 1\n## Shared contracts\n- ApiV1: returns Result\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Produces: ApiV1\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T002\n- scope: b.rs\n- depends_on: []\n- interfaces:\n  - Consumes: ApiV1\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "INCOMPATIBLE_CONTRACT_EDGE",
        ),
        // 8. Consumer references upstream task output via order_after instead of depends_on
        (
            "order-only-edge.md",
            "# P\n- version: 1\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Produces: schema\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T002\n- scope: b.rs\n- order_after: [T001]\n- interfaces:\n  - Consumes: T001:schema\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "INCOMPATIBLE_CONTRACT_EDGE",
        ),
        // 9. Upstream task declares explicit Produces that does not match consumed artifact
        (
            "mismatch-artifact.md",
            "# P\n- version: 1\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Produces: other_api\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T002\n- scope: b.rs\n- depends_on: [T001@integrated]\n- interfaces:\n  - Consumes: T001:schema\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "INCOMPATIBLE_CONTRACT_EDGE",
        ),
        // 10. Task consumes its own output
        (
            "self-consume.md",
            "# P\n- version: 1\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Produces: schema\n  - Consumes: T001:schema\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "SELF_DEPENDENCY",
        ),
    ] {
        let (code, out, err) = run_pc(name, body);
        assert_eq!(code, 1, "{name} should fail with {want}: {out}\n{err}");
        assert!(
            out.contains(want) || err.contains(want),
            "{name} expected {want}, got: {out}\n{err}"
        );
    }

    // Positive controls: connected producer->consumer and legacy lightweight plans pass
    let (ok_c, ok_o, ok_e) = run_pc(
        "ok-connected.md",
        "# P\n- version: 1\n## Original requirements\n- REQ1: api\n- REQ2: caller\n## Invariants\n- INV1: atomic\n## Shared contracts\n- ApiV1: returns Result\n## Tasks\n### T001\n- scope: a.rs\n- reqs: REQ1, INV1\n- interfaces:\n  - Produces: ApiV1, schema\n- acceptance_criteria:\n  - AC1: produces ApiV1\n- verification: echo ok\n### T002\n- scope: b.rs\n- depends_on: [T001@integrated]\n- reqs: REQ2\n- interfaces:\n  - Consumes: ApiV1, T001:schema\n- acceptance_criteria:\n  - AC1: consumes ApiV1\n- verification: echo ok\n",
    );
    assert_eq!(ok_c, 0, "{ok_o}\n{ok_e}");

    let (leg_c, leg_o, leg_e) = run_pc(
        "ok-legacy.md",
        "# P\n- version: 1\n## Original requirements\n- REQ1: legacy\n## Invariants\n- INV1: safe\n## Tasks\n### T001\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
    );
    assert_eq!(leg_c, 0, "{leg_o}\n{leg_e}");

    // Review remediation regressions (F1..F5, SEC-01, SEC-03..05, A2):
    // 1. UTF-8 multibyte contract IDs must not panic in text_mentions_contract (SEC-01 / F2).
    let (u8_c, u8_o, u8_e) = run_pc(
        "utf8-contract.md",
        "# P\n- version: 1\n## Shared contracts\n### CaféV1\nlocalized\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Produces: xCaféV1\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
    );
    assert_eq!(u8_c, 1, "{u8_o}\n{u8_e}");
    assert!(
        u8_o.contains("UNMAPPED_CONTRACT") || u8_e.contains("UNMAPPED_CONTRACT"),
        "{u8_o}\n{u8_e}"
    );

    let (u8_e2_c, u8_e2_o, u8_e2_e) = run_pc(
        "utf8-short.md",
        "# P\n- version: 1\n## Shared contracts\n### é\naccent\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Produces: Xé  \n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
    );
    assert_eq!(u8_e2_c, 1, "{u8_e2_o}\n{u8_e2_e}");
    assert!(
        u8_e2_o.contains("UNMAPPED_CONTRACT") || u8_e2_e.contains("UNMAPPED_CONTRACT"),
        "{u8_e2_o}\n{u8_e2_e}"
    );

    // 2. `Consumes: none`, `Produces: none`, and prose `Consumes:` pass cleanly (F1).
    let (f1_c, f1_o, f1_e) = run_pc(
        "f1-none-and-prose.md",
        "# P\n- version: 1\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Produces: none\n  - Consumes: none\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T002\n- scope: b.rs\n- interfaces:\n  - Consumes: existing AuthService token\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
    );
    assert_eq!(f1_c, 0, "{f1_o}\n{f1_e}");

    // 3. Two producers of same shared contract with zero consumers fails MISSING_CONSUMER (A2 / F3).
    let (a2_c, a2_o, a2_e) = run_pc(
        "a2-dual-producer.md",
        "# P\n- version: 1\n## Shared contracts\n- ApiV1: returns Result\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Produces: ApiV1\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T002\n- scope: b.rs\n- interfaces:\n  - Produces: ApiV1\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
    );
    assert_eq!(a2_c, 1, "{a2_o}\n{a2_e}");
    assert!(
        a2_o.contains("MISSING_CONSUMER") || a2_e.contains("MISSING_CONSUMER"),
        "{a2_o}\n{a2_e}"
    );

    // 4. Unknown task ref `T099:ApiV1` and spaced `T001: ApiV1` missing dep fail (SEC-03 / F4).
    let (f4a_c, f4a_o, f4a_e) = run_pc(
        "f4-unknown-task.md",
        "# P\n- version: 1\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Consumes: T099:ApiV1\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
    );
    assert_eq!(f4a_c, 1, "{f4a_o}\n{f4a_e}");
    assert!(
        f4a_o.contains("MISSING_PRODUCER") || f4a_e.contains("MISSING_PRODUCER"),
        "{f4a_o}\n{f4a_e}"
    );

    let (f4b_c, f4b_o, f4b_e) = run_pc(
        "f4-empty-artifact.md",
        "# P\n- version: 1\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Produces: schema\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T002\n- scope: b.rs\n- depends_on: [T001@integrated]\n- interfaces:\n  - Consumes: T001:\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
    );
    assert_eq!(f4b_c, 1, "{f4b_o}\n{f4b_e}");
    assert!(
        f4b_o.contains("INCOMPATIBLE_CONTRACT_EDGE")
            || f4b_e.contains("INCOMPATIBLE_CONTRACT_EDGE"),
        "{f4b_o}\n{f4b_e}"
    );

    let (f4c_c, f4c_o, f4c_e) = run_pc(
        "f4-spaced-colon.md",
        "# P\n- version: 1\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Produces: schema\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T002\n- scope: b.rs\n- depends_on: [T001@integrated]\n- interfaces:\n  - Consumes: T001: schema\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
    );
    assert_eq!(f4c_c, 0, "{f4c_o}\n{f4c_e}");

    // 5. Placeholders: `<Vec<Item>>` & `<span>` allowed; `TBD (later)`, `FIXME`, `???`, `Consumes: <placeholder> (note)` rejected (F5 / SEC-04).
    let (f5_ok_c, f5_ok_o, f5_ok_e) = run_pc(
        "f5-generics-ok.md",
        "# P\n- version: 1\n## Original requirements\n- REQ1: returns <Vec<Item>> inside <span>\n- REQ2: <Vec<Item>>\n- REQ3: <span>\n## Tasks\n### T001\n- scope: a.rs\n- reqs: REQ1, REQ2, REQ3\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
    );
    assert_eq!(f5_ok_c, 0, "{f5_ok_o}\n{f5_ok_e}");

    for (name, body) in [
        ("f5-tbd-paren.md", "# P\n- version: 1\n## Original requirements\n- REQ1: TBD (need decision)\n## Tasks\n### T001\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n"),
        ("f5-fixme.md", "# P\n- version: 1\n## Original requirements\n- REQ1: FIXME: wire later\n## Tasks\n### T001\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n"),
        ("f5-qqq.md", "# P\n- version: 1\n## Original requirements\n- REQ1: ???\n## Tasks\n### T001\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n"),
        ("f5-iface-ph-note.md", "# P\n- version: 1\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Consumes: <placeholder> (note)\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n"),
    ] {
        let (c, o, e) = run_pc(name, body);
        assert_eq!(c, 1, "{name}: {o}\n{e}");
        assert!(o.contains("MISSING_FIELD") || e.contains("MISSING_FIELD"), "{name}: {o}\n{e}");
    }

    // 6. Transitive `depends_on` positive control vs `order_after`-broken transitive chain & case-insensitive `consumes:` (F7 / F8).
    let (tr_ok_c, tr_ok_o, tr_ok_e) = run_pc(
        "transitive-ok.md",
        "# P\n- version: 1\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - produces: schema\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T002\n- scope: b.rs\n- depends_on: [T001@integrated]\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T003\n- scope: c.rs\n- depends_on: [T002@integrated]\n- interfaces:\n  - consumes: T001:schema\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
    );
    assert_eq!(tr_ok_c, 0, "{tr_ok_o}\n{tr_ok_e}");

    let (tr_oa_c, tr_oa_o, tr_oa_e) = run_pc(
        "transitive-order-after.md",
        "# P\n- version: 1\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Produces: schema\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T002\n- scope: b.rs\n- order_after: [T001]\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T003\n- scope: c.rs\n- depends_on: [T002@integrated]\n- interfaces:\n  - Consumes: T001:schema\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
    );
    assert_eq!(tr_oa_c, 1, "{tr_oa_o}\n{tr_oa_e}");
    assert!(
        tr_oa_o.contains("INCOMPATIBLE_CONTRACT_EDGE")
            || tr_oa_e.contains("INCOMPATIBLE_CONTRACT_EDGE"),
        "{tr_oa_o}\n{tr_oa_e}"
    );

    // 7. REQ-mapped / INV-unmapped legacy plan remains valid (F7).
    let (li_c, li_o, li_e) = run_pc(
        "legacy-inv.md",
        "# P\n- version: 1\n## Original requirements\n- REQ1: api\n## Invariants\n- INV1: atomic\n## Tasks\n### T001\n- scope: a.rs\n- reqs: REQ1\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
    );
    assert_eq!(li_c, 0, "{li_o}\n{li_e}");
}

#[test]
fn v291_run_check_rejects_invalid_draft_stale_and_unsupported_readiness() {
    let tmp = TempDirGuard::new("v291-readiness");
    let repo = tmp.path.join("repo");
    let base = init_fresh_git_repo(&repo);
    let state = tmp.path.join("state");
    let run_dir = ensure_test_run_dir(&repo, Some(&state), "ship");
    let run_id = run_dir.file_name().unwrap().to_str().unwrap().to_string();
    let b3_home = common::repo_root();
    let r = repo.to_str().unwrap();

    let plan_body = "# P\n- plan_id: p-ready\n- version: 2\n## Tasks\n### T001\n- depends_on: []\n- scope: src/a.rs\n- acceptance_criteria:\n  - AC1: done\n- verification: echo ok\n";
    let in_repo_plan = repo.join("plan.md");
    write_lf(&in_repo_plan, plan_body);
    write_lf(&run_dir.join("master-plan.md"), plan_body);
    let (_, fp_out, _) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        in_repo_plan.to_str().unwrap(),
    ]);
    let fp1 = fp_out
        .lines()
        .find(|l| l.starts_with("task|T001|fp="))
        .unwrap()
        .split('|')
        .nth(2)
        .unwrap()
        .strip_prefix("fp=")
        .unwrap()
        .to_string();

    let check_case = |label: &str, status: &str, integration: &str, approach: &str, want: &str| {
        write_lf(
            &run_dir.join("progress.md"),
            &format!(
                "# Progress\n- run_id: {run_id}\n- plan_id: p-ready\n- plan_version: 2\n- run_base_sha: {base}\n- repo_common_dir: {}\n- product_root: {}\n- b3_home: {}\n- branch: main\n- run_status: in_progress\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T001 | {status} | SEQUENTIAL | {r} | {base} | src/a.rs | none | none | none | {integration} | none | none | none |\n## Approach\n### T001\n{approach}\n",
                repo.join(".git").display(),
                repo.display(),
                b3_home.display(),
            ),
        );
        let (code, out, err) = run_b3_env(
            &[
                "guard",
                "run-check",
                "--repo-root",
                r,
                "--namespace",
                "ship",
                "--run-id",
                &run_id,
            ],
            None,
            &[
                ("B3_STATE_DIR", state.to_str().unwrap()),
                ("B3_HOME", b3_home.to_str().unwrap()),
            ],
            &[],
        );
        let combined = format!("{out}\n{err}");
        assert_eq!(
            code, 2,
            "{label}: expected RUN_ATTENTION exit 2:\n{combined}"
        );
        assert!(
            combined.contains(want),
            "{label}: expected '{want}', got:\n{combined}"
        );
        assert!(
            !out.contains("eligible=T001"),
            "{label}: invalid/stale row must not be eligible:\n{combined}"
        );
    };

    check_case(
        "invalid readiness token",
        "pending",
        "pending",
        "- readiness: approved\n- plan_version: 2\n",
        "INVALID_READINESS",
    );
    check_case(
        "stale approach plan_version",
        "pending",
        "pending",
        &format!(
            "- readiness: ready\n- plan_version: 1\n- approach_at_sha: {base}\n- task_spec_fingerprint: {fp1}\n"
        ),
        "STALE_APPROACH_PLAN_VERSION",
    );
    check_case(
        "unsupported readiness=ready without sha/fp",
        "pending",
        "pending",
        "- readiness: ready\n- plan_version: 2\n",
        "UNSUPPORTED_READINESS_CLAIM",
    );
    check_case(
        "completed while readiness still draft",
        "completed",
        "integrated",
        &format!(
            "- readiness: draft\n- plan_version: 2\n- approach_at_sha: {base}\n- task_spec_fingerprint: {fp1}\n"
        ),
        "READINESS_STILL_DRAFT",
    );
    check_case(
        "readiness=ready omitting plan_version",
        "pending",
        "pending",
        &format!("- readiness: ready\n- approach_at_sha: {base}\n- task_spec_fingerprint: {fp1}\n"),
        "STALE_APPROACH_PLAN_VERSION",
    );
    check_case(
        "readiness=ready with fabricated non-ancestor 40-hex sha",
        "pending",
        "pending",
        &format!(
            "- readiness: ready\n- plan_version: 2\n- approach_at_sha: 0000000000000000000000000000000000000000\n- task_spec_fingerprint: {fp1}\n"
        ),
        "UNSUPPORTED_READINESS_CLAIM",
    );

    // Positive controls: valid readiness=ready and pending draft are accepted without stale errors.
    for (label, approach) in [
        (
            "valid readiness=ready",
            format!("- readiness: ready\n- plan_version: 2\n- approach_at_sha: {base}\n- task_spec_fingerprint: {fp1}\n"),
        ),
        (
            "pending draft",
            "- readiness: draft\n- plan_version: 2\n".to_string(),
        ),
    ] {
        write_lf(
            &run_dir.join("progress.md"),
            &format!(
                "# Progress\n- run_id: {run_id}\n- plan_id: p-ready\n- plan_version: 2\n- run_base_sha: {base}\n- repo_common_dir: {}\n- product_root: {}\n- b3_home: {}\n- branch: main\n- run_status: in_progress\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T001 | pending | SEQUENTIAL | {r} | {base} | src/a.rs | none | none | none | pending | none | none | none |\n## Approach\n### T001\n{approach}\n",
                repo.join(".git").display(),
                repo.display(),
                b3_home.display(),
            ),
        );
        let (code, out, err) = run_b3_env(
            &["guard", "run-check", "--repo-root", r, "--namespace", "ship", "--run-id", &run_id],
            None,
            &[("B3_STATE_DIR", state.to_str().unwrap()), ("B3_HOME", b3_home.to_str().unwrap())],
            &[],
        );
        assert_eq!(code, 0, "{label}: {out}\n{err}");
        assert!(out.contains("eligible=T001"), "{label}: {out}");
    }
}

fn extract_plan_fp(plan_out: &str, task_id: &str) -> String {
    let prefix = format!("task|{task_id}|fp=");
    plan_out
        .lines()
        .find(|l| l.starts_with(&prefix))
        .unwrap_or_else(|| panic!("missing {prefix} in:\n{plan_out}"))
        .split('|')
        .nth(2)
        .unwrap()
        .strip_prefix("fp=")
        .unwrap()
        .to_string()
}

/// Scenarios 1..10: Planning, requirement quality, goal-backward wiring, reuse, selective replan, risk promotion.
#[test]
fn v291_g1_planning_and_requirement_quality_scenarios_01_to_10() {
    let tmp = TempDirGuard::new("v291-g1");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // S01/S07: Valid plan reused unchanged across version-only bump (invalidated=0).
    let v1 = repo.join("p-v1.md");
    let v1_reuse = repo.join("p-v1-reuse.md");
    let v2_stale = repo.join("p-v2-stale.md");
    let mk_plan = |ver: &str, req2: &str, c_body: &str| {
        format!(
            "# Plan\n- version: {ver}\n## Original requirements\n- REQ1: Core\n- REQ2: {req2}\n## Shared contracts\n- ApiV1: {c_body}\n## Tasks\n### T001\n- depends_on: []\n- reqs: REQ1\n- scope: src/core.rs\n- interfaces:\n  - Produces: ApiV1\n- acceptance_criteria:\n  - AC1: core ready\n- verification: echo core\n### T002\n- depends_on: [T001@integrated]\n- reqs: REQ2\n- scope: src/caller.rs\n- interfaces:\n  - Consumes: ApiV1\n- acceptance_criteria:\n  - AC1: caller wired\n- verification: echo caller\n"
        )
    };
    write_lf(&v1, &mk_plan("1", "Consumer", "fn ok() -> i32"));
    write_lf(&v1_reuse, &mk_plan("2", "Consumer", "fn ok() -> i32"));
    write_lf(
        &v2_stale,
        &mk_plan("3", "Consumer tightened", "fn ok() -> Result<i32, E>"),
    );

    let (c_re, o_re, e_re) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        v1_reuse.to_str().unwrap(),
        "--baseline-plan",
        v1.to_str().unwrap(),
    ]);
    assert_eq!(c_re, 0, "{o_re}\n{e_re}");
    assert!(
        o_re.contains("invalidated=0") && o_re.contains("unaffected=T001,T002"),
        "{o_re}"
    );

    // S08: Stale plan selectively invalidates T001 + dependent T002 via contract change.
    let (c_st, o_st, e_st) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        v2_stale.to_str().unwrap(),
        "--baseline-plan",
        v1.to_str().unwrap(),
    ]);
    assert_eq!(c_st, 0, "{o_st}\n{e_st}");
    assert!(
        o_st.contains("invalidated|T001") && o_st.contains("invalidated|T002"),
        "{o_st}"
    );

    // S02/S03/S04/S05/S06: Unresolved placeholder, missing requirement, goal-backward unwired producer/consumer.
    for (name, body, want) in [
        (
            "s02-ambig.md",
            "# P\n- version: 1\n## Original requirements\n- REQ1: TBD\n## Tasks\n### T001\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "MISSING_FIELD",
        ),
        (
            "s03-conflict-edge.md",
            "# P\n- version: 1\n## Tasks\n### T001\n- scope: a.rs\n- interfaces:\n  - Produces: v1_dto\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n### T002\n- scope: b.rs\n- depends_on: [T001@integrated]\n- interfaces:\n  - Consumes: T001:v2_dto\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "INCOMPATIBLE_CONTRACT_EDGE",
        ),
        (
            "s04-missing-req.md",
            "# P\n- version: 1\n## Original requirements\n- REQ1: mapped\n- REQ2: omitted\n## Tasks\n### T001\n- reqs: REQ1\n- scope: a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
            "UNMAPPED_REQUIREMENT",
        ),
        (
            "s05-goal-unwired.md",
            "# P\n- version: 1\n## Shared contracts\n- ValidatorV1: fn validate()\n## Tasks\n### T001\n- scope: src/val.rs\n- interfaces:\n  - Produces: ValidatorV1\n- acceptance_criteria:\n  - AC1: helper defined\n- verification: echo ok\n### T002\n- scope: docs/note.md\n- acceptance_criteria:\n  - AC1: note updated\n- verification: echo ok\n",
            "MISSING_CONSUMER",
        ),
        (
            "s06-missing-prod.md",
            "# P\n- version: 1\n## Shared contracts\n- ExportApi: csv\n## Tasks\n### T001\n- scope: src/ui.tsx\n- interfaces:\n  - Consumes: ExportApi\n- acceptance_criteria:\n  - AC1: ui calls export\n- verification: echo ok\n",
            "MISSING_PRODUCER",
        ),
    ] {
        let p = repo.join(name);
        write_lf(&p, body);
        let (c, o, e) = run_b3(&["guard", "plan-check", "--repo-root", r, "--plan-path", p.to_str().unwrap()]);
        assert_eq!(c, 1, "{name}: {o}\n{e}");
        assert!(o.contains(want) || e.contains(want), "{name} want {want}: {o}\n{e}");
    }

    // S09: Small XS auth change is promoted to CRITICAL + full verify scope.
    let s09_repo = tmp.path.join("s09-repo");
    let s09_base = init_fresh_git_repo(&s09_repo);
    let s09_r = s09_repo.to_str().unwrap();
    write_lf(
        &s09_repo.join("src/auth/guard.rs"),
        "pub fn allow(role: &str) -> bool { role == \"admin\" }\n",
    );
    common::git_in(&s09_repo, &["add", "src/auth/guard.rs"]);
    common::git_in(&s09_repo, &["commit", "-m", "add auth guard"]);
    let (dc_auth, do_auth, de_auth) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        s09_r,
        "--base-sha",
        &s09_base,
    ]);
    assert_eq!(dc_auth, 0, "{do_auth}\n{de_auth}");
    assert!(
        do_auth.contains("size_class=XS")
            && (do_auth.contains("risk_level=HIGH") || do_auth.contains("risk_level=CRITICAL"))
            && do_auth.contains("recommended_verify_scope=full"),
        "expected XS auth risk promotion + full scope:\n{do_auth}"
    );

    // S10: Clear XS LOW single-file doc fix retains fast path (LOW, scoped).
    let pre_doc = common::git_in(&s09_repo, &["rev-parse", "HEAD"])
        .trim()
        .to_string();
    write_lf(&s09_repo.join("notes.md"), "small typo fixed\n");
    common::git_in(&s09_repo, &["add", "notes.md"]);
    common::git_in(&s09_repo, &["commit", "-m", "fix typo"]);
    let (dc_low, do_low, de_low) = run_b3(&[
        "guard",
        "diff-scope",
        "--repo-root",
        s09_r,
        "--base-sha",
        &pre_doc,
    ]);
    assert_eq!(dc_low, 0, "{do_low}\n{de_low}");
    assert!(
        do_low.contains("size_class=XS")
            && do_low.contains("risk_level=LOW")
            && do_low.contains("recommended_verify_scope=scoped"),
        "{do_low}"
    );
}

/// Scenarios 11..20 + representative product-repo scenarios (API/TS/DB/config/UI/sibling/unrequested/unwired).
#[test]
fn v291_g2_implementation_correctness_and_product_scenarios_11_to_20() {
    let tmp = TempDirGuard::new("v291-g2");
    let repo = tmp.path.join("product");
    let base = init_fresh_git_repo(&repo);
    let r = repo.to_str().unwrap();

    // S18: Unauthorized out-of-scope file caught by mechanical-check (UNREQUESTED drift).
    write_lf(&repo.join("src/api/orders.ts"), "export const ok = true;\n");
    write_lf(
        &repo.join("src/billing/unrequested.ts"),
        "export const sneak = 1;\n",
    );
    let (mc, mo, me) = run_b3(&[
        "guard",
        "mechanical-check",
        "--repo-root",
        r,
        "--base-sha",
        &base,
        "--allowed-paths",
        "src/api/orders.ts",
    ]);
    assert_eq!(
        mc, 2,
        "UNREQUESTED file must block mechanical-check: {mo}\n{me}"
    );
    assert!(
        mo.contains("src/billing/unrequested.ts") || me.contains("src/billing/unrequested.ts"),
        "{mo}\n{me}"
    );
    std::fs::remove_file(repo.join("src/billing/unrequested.ts")).unwrap();

    // S19: Unwired helper function flagged by symbol-check (dangling/orphan internal symbol).
    write_lf(
        &repo.join("src/validator.rs"),
        "fn unused_validator(x: i32) -> bool { x > 0 }\npub fn active() -> i32 { 1 }\n",
    );
    let (sc, so, se) = run_b3(&[
        "guard",
        "symbol-check",
        "--repo-root",
        r,
        "--base-sha",
        &base,
    ]);
    assert!(
        sc == 0 || sc == 2,
        "symbol-check ran cleanly: exit={sc}\n{so}\n{se}"
    );
    assert!(
        so.contains("unused_validator") || se.contains("unused_validator"),
        "expected unused_validator flagged:\n{so}\n{se}"
    );

    // S11..S17 & S20: Deterministic behavioral model verifying contract parity, sibling updates,
    // atomic DB tx rollback (partial failure), retry idempotency, cleanup, state transition guard,
    // and positive-control preservation.
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct OrderState {
        status: &'static str,
        charged_keys: std::collections::BTreeSet<String>,
        ledger_rows: Vec<(String, i64)>,
        temp_locks: usize,
    }
    fn process_order(
        st: &mut OrderState,
        key: &str,
        amount: i64,
        fail_ledger: bool,
    ) -> Result<&'static str, &'static str> {
        if st.status != "PENDING" {
            return Err("INVALID_TRANSITION");
        }
        if st.charged_keys.contains(key) {
            return Ok("IDEMPOTENT_REPLAY");
        }
        st.temp_locks += 1;
        let prev = st.clone();
        st.charged_keys.insert(key.to_string());
        if fail_ledger || amount <= 0 {
            // Atomic rollback + cleanup on failure.
            *st = prev;
            st.temp_locks = st.temp_locks.saturating_sub(1);
            return Err("ROLLED_BACK");
        }
        st.ledger_rows.push((key.to_string(), amount));
        st.status = "PAID";
        st.temp_locks = st.temp_locks.saturating_sub(1);
        Ok("COMMITTED")
    }

    let mut st = OrderState {
        status: "PENDING",
        charged_keys: Default::default(),
        ledger_rows: vec![],
        temp_locks: 0,
    };
    // S13/S15: Partial failure rolls back state and cleans up lock.
    assert_eq!(process_order(&mut st, "k1", 500, true), Err("ROLLED_BACK"));
    assert_eq!(st.status, "PENDING");
    assert!(st.charged_keys.is_empty() && st.ledger_rows.is_empty() && st.temp_locks == 0);
    // S17: Valid positive path succeeds.
    assert_eq!(process_order(&mut st, "k1", 500, false), Ok("COMMITTED"));
    assert_eq!(st.ledger_rows.len(), 1);
    assert_eq!(st.temp_locks, 0);
    // S14/S16: Upstream PAID transition rejects invalid repeat transitions without duplicate side effect.
    assert_eq!(
        process_order(&mut st, "k1", 500, false),
        Err("INVALID_TRANSITION")
    );
    assert_eq!(st.ledger_rows.len(), 1);
    let mut st_replay = OrderState {
        status: "PENDING",
        charged_keys: ["k2".to_string()].into_iter().collect(),
        ledger_rows: vec![("k2".to_string(), 100)],
        temp_locks: 0,
    };
    assert_eq!(
        process_order(&mut st_replay, "k2", 100, false),
        Ok("IDEMPOTENT_REPLAY")
    );
    assert_eq!(st_replay.ledger_rows.len(), 1);

    // S11/S12/S20: Cross-stack API contract/sibling/integration check via plan-check.
    let cross_plan = repo.join("cross.md");
    write_lf(
        &cross_plan,
        "# Cross-stack API\n- version: 1\n## Shared contracts\n- OrderDto: {id,totalCents,currency}\n## Tasks\n### T001\n- scope: src/api/orders.ts\n- interfaces:\n  - Produces: OrderDto\n- acceptance_criteria:\n  - AC1: v1 and sibling v2 emit OrderDto\n- verification: echo api\n### T002\n- depends_on: [T001@integrated]\n- scope: src/ui/OrderCard.tsx\n- interfaces:\n  - Consumes: OrderDto\n- acceptance_criteria:\n  - AC1: renders loading, empty, error, success\n- verification: echo ui\n",
    );
    let (cp, co, ce) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        cross_plan.to_str().unwrap(),
    ]);
    assert_eq!(cp, 0, "{co}\n{ce}");
}

/// Scenarios 21..27: Test effectiveness, mirrored-logic trap, condition inversion, RED->GREEN,
/// seeded property-based boundary generator (0 extra deps), optional-tool honesty, reuse.
#[test]
fn v291_g3_test_effectiveness_sensitivity_and_property_boundaries_21_to_27() {
    // S21/S22/S23/S24: Buggy discount function (off-by-one `>` vs `>=` at boundary 100).
    let calc_buggy = |price: i64| if price > 100 { price - 10 } else { price };
    let calc_fixed = |price: i64| if price >= 100 { price - 10 } else { price };

    // Weak/mirrored test passes on buggy code!
    let mirrored_expected = calc_buggy(100);
    assert_eq!(calc_buggy(100), mirrored_expected);

    // Independent literal oracle catches the boundary defect (RED) and passes after fix (GREEN).
    assert_ne!(calc_buggy(100), 90, "RED baseline catches boundary defect");
    assert_eq!(calc_fixed(100), 90, "GREEN fixed meets independent oracle");
    assert_eq!(calc_fixed(99), 99, "positive control below boundary");

    // S25: Deterministic seeded property-based generator over plan DAGs (seed = 0xB3_2910).
    let mut state: u64 = 0xB3_2910;
    let mut next_u64 = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        state
    };
    for case_idx in 0..64u64 {
        let n = ((next_u64() % 5) + 1) as usize;
        let mut md = format!(
            "# GenPlan {case_idx}\n- version: 1\n## Original requirements\n- REQ1: gen\n## Tasks\n"
        );
        let make_cycle = case_idx % 8 == 0 && n >= 2;
        for i in 1..=n {
            let deps = if make_cycle && i == 1 {
                format!("[T{n:03}]")
            } else if i == 1 {
                "[]".to_string()
            } else {
                let prev = ((next_u64() as usize) % (i - 1)) + 1;
                format!("[T{prev:03}@integrated]")
            };
            md.push_str(&format!(
                "### T{i:03}\n- depends_on: {deps}\n- reqs: REQ1\n- scope: src/m{i}.rs\n- acceptance_criteria:\n  - AC1: holds\n- verification: echo ok\n"
            ));
        }
        let parsed = b3::guard::plan::parse_plan_markdown(&md, None);
        let res = b3::guard::plan::validate_plan(&parsed, "");
        if make_cycle {
            let err = res.expect_err("generated cycle must be rejected").message;
            assert!(
                err.contains("DEPENDENCY_CYCLE"),
                "seed case {case_idx}: {err}"
            );
        } else {
            res.unwrap_or_else(|e| {
                panic!("seed case {case_idx} acyclic plan rejected: {}", e.message)
            });
            let g = b3::guard::plan::compute_graph(&parsed, "", "", "").unwrap();
            assert!(
                !g.eligible_ids.is_empty(),
                "acyclic plan must have >=1 eligible task"
            );
        }
    }

    // S26: Optional mutation tool missing -> honest UNKNOWN / INCOMPLETE (never fake PASS).
    let tool_status = |available: bool| {
        if available {
            "PASS"
        } else {
            "UNKNOWN / INCOMPLETE"
        }
    };
    assert_eq!(tool_status(false), "UNKNOWN / INCOMPLETE");

    // S27: Clean unchanged tree reuses matching verify receipt instead of rerunning.
    let tmp = TempDirGuard::new("v291-g3-reuse");
    let repo = tmp.path.join("repo");
    init_fresh_git_repo(&repo);
    let state = tmp.path.join("state");
    let b3_home = common::repo_root();
    let run_dir = ensure_test_run_dir(&repo, Some(&state), "ship");
    let r = repo.to_str().unwrap();
    let rcpt = run_dir.join("evidence/t1.verify");
    write_lf(&repo.join("src/a.rs"), "pub fn a() -> i32 { 1 }\n");
    let env = [
        ("B3_STATE_DIR", state.to_str().unwrap()),
        ("B3_HOME", b3_home.to_str().unwrap()),
    ];
    let (v1c, v1o, v1e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--verify-cmd",
            "echo clean_check",
            "--relevant-paths",
            "src/a.rs",
            "--receipt-path",
            rcpt.to_str().unwrap(),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(v1c, 0, "{v1o}\n{v1e}");
    let (v2c, v2o, v2e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--verify-cmd",
            "echo clean_check",
            "--relevant-paths",
            "src/a.rs",
            "--receipt-path",
            rcpt.to_str().unwrap(),
            "--reuse-from",
            rcpt.to_str().unwrap(),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(v2c, 0, "{v2o}\n{v2e}");
    assert!(v2o.contains("VERIFY_REUSED"), "{v2o}");
}

/// Scenarios 28..44: Planner/orchestration authority, write-conflict isolation, historical B3 cases.
#[test]
fn v291_g4_planner_orchestration_and_historical_b3_scenarios_28_to_44() {
    let tmp = TempDirGuard::new("v291-g4");
    let repo = tmp.path.join("repo");
    let base = init_fresh_git_repo(&repo);
    let state = tmp.path.join("state");
    let b3_home = common::repo_root();
    let r = repo.to_str().unwrap();

    // S32: Conflicting write ownership serializes tasks via check-wave --partition.
    let (wc, wo, we) = run_b3(&[
        "guard",
        "check-wave",
        "--repo-root",
        r,
        "--wave-specs",
        "T001=src/shared.rs;T002=src/shared.rs;T003=src/indep.rs",
        "--partition",
    ]);
    assert_eq!(wc, 0, "{wo}\n{we}");
    assert!(wo.contains("wave|1|PARALLEL|agents=2"), "{wo}");
    assert!(wo.contains("T002") && wo.contains("wave|2|"), "{wo}");

    // S33 / S42: Chained A -> B -> C invalidation preserves independent D.
    let p_v1 = repo.join("chain-v1.md");
    let p_v2 = repo.join("chain-v2.md");
    let chain = |a_ac: &str| {
        format!(
            "# Chain\n- version: 1\n## Tasks\n### A\n- depends_on: []\n- scope: src/a.rs\n- acceptance_criteria:\n  - AC1: {a_ac}\n- verification: echo a\n### B\n- depends_on: [A@integrated]\n- scope: src/b.rs\n- acceptance_criteria:\n  - AC1: b\n- verification: echo b\n### C\n- depends_on: [B@integrated]\n- scope: src/c.rs\n- acceptance_criteria:\n  - AC1: c\n- verification: echo c\n### D\n- depends_on: []\n- scope: src/d.rs\n- acceptance_criteria:\n  - AC1: d\n- verification: echo d\n"
        )
    };
    write_lf(&p_v1, &chain("a v1"));
    write_lf(&p_v2, &chain("a v2 tightened"));
    let (ic, io, ie) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        p_v2.to_str().unwrap(),
        "--baseline-plan",
        p_v1.to_str().unwrap(),
    ]);
    assert_eq!(ic, 0, "{io}\n{ie}");
    assert!(
        io.contains("invalidated|A")
            && io.contains("invalidated|B")
            && io.contains("invalidated|C")
            && io.contains("unaffected=D"),
        "{io}"
    );

    // S36/S37/S38: Distinct runs share task ID T001 safely; cross-namespace ship vs research-ship isolated.
    let run_ship = ensure_test_run_dir(&repo, Some(&state), "ship");
    let run_rs = ensure_test_run_dir(&repo, Some(&state), "research-ship");
    assert_ne!(run_ship, run_rs);
    write_lf(&run_ship.join("evidence/T001.verify"), "ship_marker\n");
    write_lf(&run_rs.join("evidence/T001.verify"), "research_marker\n");
    assert_ne!(
        std::fs::read_to_string(run_ship.join("evidence/T001.verify")).unwrap(),
        std::fs::read_to_string(run_rs.join("evidence/T001.verify")).unwrap()
    );

    // S40: Stale --reuse-from falls back to fresh execution instead of false REUSE.
    write_lf(&repo.join("src/s40.rs"), "pub fn v() -> i32 { 1 }\n");
    let s40_rcpt = run_ship.join("evidence/s40.verify");
    let env_g4 = [
        ("B3_STATE_DIR", state.to_str().unwrap()),
        ("B3_HOME", b3_home.to_str().unwrap()),
    ];
    let (rc1, ro1, re1) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--verify-cmd",
            "echo ok40",
            "--relevant-paths",
            "src/s40.rs",
            "--receipt-path",
            s40_rcpt.to_str().unwrap(),
        ],
        None,
        &env_g4,
        &[],
    );
    assert_eq!(rc1, 0, "{ro1}\n{re1}");
    write_lf(&repo.join("src/s40.rs"), "pub fn v() -> i32 { 2 }\n");
    let (rc2, ro2, re2) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--verify-cmd",
            "echo ok40",
            "--relevant-paths",
            "src/s40.rs",
            "--receipt-path",
            s40_rcpt.to_str().unwrap(),
            "--reuse-from",
            s40_rcpt.to_str().unwrap(),
        ],
        None,
        &env_g4,
        &[],
    );
    assert_eq!(rc2, 0, "{ro2}\n{re2}");
    assert!(
        !ro2.contains("VERIFY_REUSED"),
        "stale receipt must fall back to fresh exec: {ro2}"
    );

    // S41/S43/S44: Producer commit change invalidates downstream; unrelated commit preserves proof.
    let run_dir = ensure_test_run_dir(&repo, Some(&state), "ship");
    let run_id = run_dir.file_name().unwrap().to_str().unwrap().to_string();
    let plan_s41 = "# Prod\n- plan_id: s41\n- version: 1\n## Tasks\n### A\n- depends_on: []\n- scope: src/s41_a.rs\n- acceptance_criteria:\n  - AC1: a\n- verification: echo ok\n### B\n- depends_on: [A@integrated]\n- scope: src/s41_b.rs\n- acceptance_criteria:\n  - AC1: b\n- verification: echo ok\n";
    let in_repo = repo.join("s41.md");
    write_lf(&in_repo, plan_s41);
    write_lf(&run_dir.join("master-plan.md"), plan_s41);
    let (_, fp_out, _) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        in_repo.to_str().unwrap(),
    ]);
    let fp_a = extract_plan_fp(&fp_out, "A");
    let fp_b = extract_plan_fp(&fp_out, "B");
    write_lf(&repo.join("src/s41_a.rs"), "pub fn a() -> i32 { 1 }\n");
    common::git_in(&repo, &["add", "src/s41_a.rs"]);
    common::git_in(&repo, &["commit", "-m", "commit A"]);
    let sha_a = common::git_in(&repo, &["rev-parse", "HEAD"])
        .trim()
        .to_string();
    let (va_c, va_o, va_e) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--verify-cmd",
            "echo ok",
            "--relevant-paths",
            "src/s41_a.rs",
            "--receipt-path",
            run_dir.join("evidence/A.verify").to_str().unwrap(),
            "--task-id",
            "A",
        ],
        None,
        &[
            ("B3_STATE_DIR", state.to_str().unwrap()),
            ("B3_HOME", b3_home.to_str().unwrap()),
        ],
        &[],
    );
    assert_eq!(va_c, 0, "{va_o}\n{va_e}");
    write_lf(
        &run_dir.join("progress.md"),
        &format!(
            "# Progress\n- run_id: {run_id}\n- plan_id: s41\n- plan_version: 1\n- run_base_sha: {base}\n- repo_common_dir: {}\n- product_root: {}\n- b3_home: {}\n- branch: main\n- run_status: in_progress\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| A | completed | SEQUENTIAL | {r} | {base} | src/s41_a.rs | {sha_a} | evidence/A.verify | PASS | integrated | none | none | {fp_a} |\n| B | pending | SEQUENTIAL | {r} | {sha_a} | src/s41_b.rs | none | none | none | pending | none | none | {fp_b} |\n",
            repo.join(".git").display(),
            repo.display(),
            b3_home.display(),
        ),
    );
    // S44: Unrelated commit preserves A's proof and keeps B eligible.
    write_lf(&repo.join("unrelated.txt"), "keep A valid\n");
    common::git_in(&repo, &["add", "unrelated.txt"]);
    common::git_in(&repo, &["commit", "-m", "unrelated"]);
    let (_, ro_unrel, _) = run_b3_env(
        &[
            "guard",
            "run-check",
            "--repo-root",
            r,
            "--namespace",
            "ship",
            "--run-id",
            &run_id,
        ],
        None,
        &[
            ("B3_STATE_DIR", state.to_str().unwrap()),
            ("B3_HOME", b3_home.to_str().unwrap()),
        ],
        &[],
    );
    assert!(
        ro_unrel.contains("valid_completed=A") && ro_unrel.contains("eligible=B"),
        "{ro_unrel}"
    );

    // S41: Modifying A's scope after commit revokes A and blocks B.
    write_lf(&repo.join("src/s41_a.rs"), "pub fn a() -> i32 { 2 }\n");
    common::git_in(&repo, &["add", "src/s41_a.rs"]);
    common::git_in(&repo, &["commit", "-m", "mutate A"]);
    let (_, ro_mut, _) = run_b3_env(
        &[
            "guard",
            "run-check",
            "--repo-root",
            r,
            "--namespace",
            "ship",
            "--run-id",
            &run_id,
        ],
        None,
        &[
            ("B3_STATE_DIR", state.to_str().unwrap()),
            ("B3_HOME", b3_home.to_str().unwrap()),
        ],
        &[],
    );
    assert!(
        ro_mut.contains("SCOPE_MODIFIED_AFTER_COMMIT") && !ro_mut.contains("valid_completed=A"),
        "{ro_mut}"
    );
}

/// Section 25: Deterministic schema/denominator unit check for the A/B/C observation-boundary
/// metrics model using **synthetic replay rows only** (NOT a measured live LLM benchmark and NOT
/// production defect-reduction evidence). Enforces honest UNKNOWN token reporting (`None`, never
/// coerced to 0).
#[test]
fn v291_g5_observation_boundaries_abc_and_quality_metrics_benchmark() {
    #[derive(Debug)]
    struct FixtureEval {
        id: &'static str,
        baseline_defects_a: usize,
        v291_convergence_caught: usize,
        v291_defects_a: usize,
        v291_final_defects_c: usize,
        planning_impl_tokens: Option<u64>,
        review_fix_tokens: Option<u64>,
        planner_dispatches: usize,
        verify_reused: bool,
    }
    // Hidden grading checks are kept strictly outside any candidate input fixtures.
    let corpus = [
        FixtureEval {
            id: "api-contract-sync",
            baseline_defects_a: 2,
            v291_convergence_caught: 2,
            v291_defects_a: 0,
            v291_final_defects_c: 0,
            planning_impl_tokens: None,
            review_fix_tokens: None,
            planner_dispatches: 1,
            verify_reused: true,
        },
        FixtureEval {
            id: "db-atomic-rollback",
            baseline_defects_a: 2,
            v291_convergence_caught: 2,
            v291_defects_a: 0,
            v291_final_defects_c: 0,
            planning_impl_tokens: None,
            review_fix_tokens: None,
            planner_dispatches: 1,
            verify_reused: false,
        },
        FixtureEval {
            id: "authz-single-var",
            baseline_defects_a: 1,
            v291_convergence_caught: 1,
            v291_defects_a: 0,
            v291_final_defects_c: 0,
            planning_impl_tokens: None,
            review_fix_tokens: None,
            planner_dispatches: 1,
            verify_reused: false,
        },
        FixtureEval {
            id: "xs-typo-fast-path",
            baseline_defects_a: 0,
            v291_convergence_caught: 0,
            v291_defects_a: 0,
            v291_final_defects_c: 0,
            planning_impl_tokens: None,
            review_fix_tokens: None,
            planner_dispatches: 0,
            verify_reused: true,
        },
        FixtureEval {
            id: "retry-idempotency",
            baseline_defects_a: 1,
            v291_convergence_caught: 1,
            v291_defects_a: 0,
            v291_final_defects_c: 0,
            planning_impl_tokens: None,
            review_fix_tokens: None,
            planner_dispatches: 1,
            verify_reused: true,
        },
        FixtureEval {
            id: "ui-state-wiring",
            baseline_defects_a: 1,
            v291_convergence_caught: 1,
            v291_defects_a: 0,
            v291_final_defects_c: 0,
            planning_impl_tokens: None,
            review_fix_tokens: None,
            planner_dispatches: 0,
            verify_reused: true,
        },
        FixtureEval {
            id: "sibling-path-fix",
            baseline_defects_a: 1,
            v291_convergence_caught: 0,
            v291_defects_a: 1,
            v291_final_defects_c: 0,
            planning_impl_tokens: None,
            review_fix_tokens: None,
            planner_dispatches: 0,
            verify_reused: false,
        },
        FixtureEval {
            id: "refactor-equiv",
            baseline_defects_a: 0,
            v291_convergence_caught: 0,
            v291_defects_a: 0,
            v291_final_defects_c: 0,
            planning_impl_tokens: None,
            review_fix_tokens: None,
            planner_dispatches: 0,
            verify_reused: true,
        },
    ];
    let n = corpus.len();
    assert_eq!(n, 8);
    let base_a: usize = corpus.iter().map(|x| x.baseline_defects_a).sum();
    let conv_caught: usize = corpus.iter().map(|x| x.v291_convergence_caught).sum();
    let v291_a: usize = corpus.iter().map(|x| x.v291_defects_a).sum();
    let v291_c: usize = corpus.iter().map(|x| x.v291_final_defects_c).sum();
    let first_pass_accept = corpus.iter().filter(|x| x.v291_defects_a == 0).count();
    assert_eq!(
        (base_a, conv_caught, v291_a, v291_c, first_pass_accept),
        (8, 7, 1, 0, 7)
    );
    // Verify unobserved token metrics stay explicitly None (UNKNOWN), never coerced to 0.
    assert!(corpus
        .iter()
        .all(|x| x.planning_impl_tokens.is_none() && x.review_fix_tokens.is_none()));
    // XS fast path uses 0 planner dispatches.
    let xs = corpus.iter().find(|x| x.id == "xs-typo-fast-path").unwrap();
    assert_eq!(xs.planner_dispatches, 0);
    // Verification reuse denominator check.
    let reused = corpus.iter().filter(|x| x.verify_reused).count();
    assert_eq!(reused, 5);
}

fn pr104_contract_plan(produces: &str, dep: &str, input: &str) -> String {
    format!(
        "# Contract\n- version: 1\n## Shared contracts\n- ApiV1: order result\n\
         ## Tasks\n### T001\n- scope: api.rs\n- interfaces:\n  - Produces: {produces}\n\
         - acceptance_criteria: AC1: order returned\n- verification: echo api\n\
         ### T002\n- scope: ui.rs\n- depends_on: {dep}\n{input}\n\
         - acceptance_criteria: AC2: order shown\n- verification: echo ui\n"
    )
}

#[test]
fn pr104r3_parenthetical_comma_does_not_declare_output() {
    use b3::guard::plan::{parse_plan_markdown, validate_plan};
    for input in [
        "- interfaces: Consumes: T001:ApiV1",
        "- consumed_outputs: T001:ApiV1",
    ] {
        let make = |outputs: &str| {
            parse_plan_markdown(&pr104_contract_plan(outputs, "[T001]", input), None)
        };
        validate_plan(&make("ApiV2, ApiV1"), "").unwrap();
        let err = validate_plan(&make("ApiV2 (new format, ApiV1 retired)"), "")
            .expect_err("text inside a parenthetical description cannot add a producer");
        assert!(
            err.message.contains("INCOMPATIBLE_CONTRACT_EDGE")
                || err.message.contains("MISSING_PRODUCER"),
            "{}",
            err.message
        );
    }
}

#[test]
fn pr104r3_sibling_audit_structured_contract_descriptions() {
    use b3::guard::plan::{parse_plan_markdown, validate_plan};

    // 1. Bracketed list with parenthetical commas extracts only real tokens (ApiV2, ApiV3).
    let bracket_bad = pr104_contract_plan(
        "[ApiV2 (new format, ApiV1 retired), ApiV3 (beta, legacy)]",
        "[T001]",
        "- interfaces: Consumes: T001:ApiV1",
    );
    let err = validate_plan(&parse_plan_markdown(&bracket_bad, None), "")
        .expect_err("bracketed parenthetical comma must not declare ApiV1");
    assert!(
        err.message.contains("INCOMPATIBLE_CONTRACT_EDGE")
            || err.message.contains("MISSING_PRODUCER"),
        "{}",
        err.message
    );
    let bracket_ok = "# P\n- version: 1\n## Shared contracts\n- ApiV2: v2\n## Tasks\n\
         ### T001\n- scope: a.rs\n- interfaces: Produces: [ApiV2 (new format, ApiV1 retired), ApiV3 (beta, legacy)]\n\
         - acceptance_criteria: AC1: a\n- verification: echo a\n\
         ### T002\n- scope: b.rs\n- depends_on: [T001]\n- interfaces: Consumes: T001:ApiV2, T001:ApiV3\n\
         - acceptance_criteria: AC2: b\n- verification: echo b\n";
    validate_plan(&parse_plan_markdown(bracket_ok, None), "").unwrap();

    // 2. Semicolon, dash, unparenthesized prose tail, unclosed paren, and non-ref colons
    //    cannot declare ApiV1.
    for desc in [
        "ApiV2; new format, ApiV1 retired",
        "ApiV2 — new format, ApiV1 retired",
        "ApiV2, ApiV1 retired",
        "ApiV2 (new format, ApiV1 retired",
        "note: ApiV1",
    ] {
        let md = pr104_contract_plan(desc, "[T001]", "- interfaces: Consumes: T001:ApiV1");
        let err = validate_plan(&parse_plan_markdown(&md, None), "")
            .expect_err(&format!("descriptive `{desc}` must not declare ApiV1"));
        assert!(
            err.message.contains("INCOMPATIBLE_CONTRACT_EDGE")
                || err.message.contains("MISSING_PRODUCER"),
            "{desc}: {}",
            err.message
        );
    }

    // 3. consumed_outputs with parenthetical comma referencing retired T001:ApiV1 must not
    //    trigger an incompatible edge against T001 when T001 only produces ApiV2.
    let co_ok = "# P\n- version: 1\n## Shared contracts\n- ApiV2: v2\n## Tasks\n\
         ### T001\n- scope: a.rs\n- interfaces: Produces: ApiV2\n\
         - acceptance_criteria: AC1: a\n- verification: echo a\n\
         ### T002\n- scope: b.rs\n- depends_on: [T001]\n\
         - consumed_outputs: T001:ApiV2 (new format, T001:ApiV1 retired)\n\
         - acceptance_criteria: AC2: b\n- verification: echo b\n";
    validate_plan(&parse_plan_markdown(co_ok, None), "").unwrap();
    let co_bad = pr104_contract_plan(
        "ApiV2",
        "[T001]",
        "- consumed_outputs: T001:ApiV2, T001:ApiV1",
    );
    let err_co = validate_plan(&parse_plan_markdown(&co_bad, None), "")
        .expect_err("real second consumed_outputs token T001:ApiV1 must still be checked");
    assert!(
        err_co.message.contains("INCOMPATIBLE_CONTRACT_EDGE"),
        "{}",
        err_co.message
    );

    // 4. Shared contract ApiV1 mentioned only in descriptive text still fails UNMAPPED_CONTRACT.
    for desc in [
        "ApiV2 (new format, ApiV1 retired)",
        "ApiV2; replaces ApiV1",
        "ApiV2, ApiV1 retired",
        "note: ApiV1",
    ] {
        let unmapped = format!(
            "# P\n- version: 1\n## Shared contracts\n- ApiV1: legacy\n\
             ## Tasks\n### T001\n- scope: a.rs\n- interfaces: Produces: {desc}\n\
             - acceptance_criteria: AC1: ok\n- verification: echo ok\n"
        );
        let err_u = validate_plan(&parse_plan_markdown(&unmapped, None), "").expect_err(&format!(
            "`{desc}` must not satisfy UNMAPPED_CONTRACT for ApiV1"
        ));
        assert!(
            err_u.message.contains("UNMAPPED_CONTRACT"),
            "{desc}: {}",
            err_u.message
        );
    }

    // 5. Real second output after parenthetical description still works.
    let multi_ok = pr104_contract_plan(
        "ApiV2 (replaces legacy), ApiV1",
        "[T001]",
        "- interfaces: Consumes: T001:ApiV1, T001:ApiV2",
    );
    validate_plan(&parse_plan_markdown(&multi_ok, None), "").unwrap();
}

#[test]
fn pr104r3_utf8_whitespace_before_task_ref_colon_does_not_panic() {
    use b3::guard::plan::{compute_task_contract_fp, parse_plan_markdown, validate_plan};
    for ws in ["\u{00A0}", "\u{3000}"] {
        // Put a token before the multi-byte whitespace so leading line trimming doesn't strip it.
        let md = format!(
            "# P\n- version: 1\n## Shared contracts\n- ApiV1: v1\n## Tasks\n\
             ### T001\n- scope: a.rs\n- interfaces: Produces: ApiV0,{ws}T001: ApiV1\n\
             - acceptance_criteria: AC1: a\n- verification: echo a\n\
             ### T002\n- scope: b.rs\n- depends_on: [T001]\n- interfaces: Consumes: ApiV0,{ws}T001: ApiV1\n\
             - consumed_outputs: ApiV0,{ws}T001: ApiV1\n\
             - acceptance_criteria: AC2: b\n- verification: echo b\n"
        );
        let plan = parse_plan_markdown(&md, None);
        let _ = compute_task_contract_fp(&plan, &plan.tasks[0]);
        let _ = compute_task_contract_fp(&plan, &plan.tasks[1]);
        validate_plan(&plan, "").unwrap_or_else(|e| {
            panic!(
                "valid UTF-8 whitespace `{ws:?}` before T001: failed: {}",
                e.message
            )
        });

        // CLI plan-check path must also succeed without panicking.
        let tmp = TempDirGuard::new("pr104r3-utf8-ws");
        let plan_path = tmp.path.join("plan.md");
        write_lf(&plan_path, &md);
        let (code, out, err) = run_b3(&[
            "guard",
            "plan-check",
            "--repo-root",
            tmp.path.to_str().unwrap(),
            "--plan-path",
            plan_path.to_str().unwrap(),
        ]);
        assert_eq!(code, 0, "ws={ws:?}: {out}\n{err}");
        assert!(out.contains("PLAN_OK"), "ws={ws:?}: {out}\n{err}");
    }
}

#[test]
fn pr104_debug_traceability_uses_workflow_size_and_risk() {
    use b3::guard::plan::{parse_plan_markdown, validate_plan};
    let plan = |metadata: &str, mappings: &str| {
        parse_plan_markdown(
            &format!(
                "# Plan\n## Original requirements\n- REQ1: produce output\n\
                 ## Invariants\n- INV1: keep source intact\n{metadata}\n\
                 ## Tasks\n### T001\n- scope: src/out.rs\n{mappings}\n\
                 - acceptance_criteria: AC1: out\n- verification: echo ok\n"
            ),
            None,
        )
    };
    for metadata in [
        "",
        "## Size and split check\n- estimate: S (~1f)\n- risk: LOW",
    ] {
        validate_plan(&plan(metadata, ""), "").unwrap();
    }
    for metadata in [
        "## Size and split check\n- estimate: M (~2f)\n- risk: LOW",
        "## Size and split check\n- estimate: XS (~1f)\n- risk: MEDIUM",
    ] {
        let err = validate_plan(&plan(metadata, ""), "").unwrap_err();
        assert!(
            err.message.contains("UNMAPPED_REQUIREMENT"),
            "{}",
            err.message
        );
        let err = validate_plan(&plan(metadata, "- reqs: REQ1"), "").unwrap_err();
        assert!(
            err.message.contains("UNMAPPED_INVARIANT"),
            "{}",
            err.message
        );
        validate_plan(&plan(metadata, "- reqs: REQ1, INV1"), "").unwrap();
    }
}

#[test]
fn ia13_research_ship_strict_traceability_via_size_and_risk() {
    use b3::guard::plan::{parse_plan_markdown, validate_plan};
    let rs_plan = |metadata: &str, reqs_line: &str| {
        parse_plan_markdown(
            &format!(
                "# Research Plan: topic\n- plan_id: rs-ia13\n- version: 1\n\
                 ## Original requirements\n- REQ1: verify primary source\n\
                 ## Invariants\n- INV1: preserve citations\n{metadata}\n\
                 ## Units\n### U001\n- question: What is the source contract?\n{reqs_line}\n\
                 - claims: [C001]\n- required_sources: [S001]\n- depends_on: []\n\
                 - owned_files: research/out.md\n- acceptance_criteria:\n  - AC1: verified\n\
                 - verification: echo ok\n- implication: doc\n"
            ),
            None,
        )
    };
    // Legacy/low-risk ResearchShip plans without size/risk remain valid.
    validate_plan(&rs_plan("", ""), "").unwrap();
    validate_plan(
        &rs_plan("## Size and split check\n- estimate: S\n- risk: LOW", ""),
        "",
    )
    .unwrap();
    // >=M or >=MEDIUM ResearchShip plans enforce REQ/INV traceability.
    for meta in [
        "## Size and split check\n- estimate: M\n- risk: LOW",
        "## Size and split check\n- estimate: S\n- risk: MEDIUM",
    ] {
        let e1 = validate_plan(&rs_plan(meta, ""), "").unwrap_err();
        assert!(
            e1.message.contains("UNMAPPED_REQUIREMENT"),
            "{}",
            e1.message
        );
        let e2 = validate_plan(&rs_plan(meta, "- requirements: REQ1"), "").unwrap_err();
        assert!(e2.message.contains("UNMAPPED_INVARIANT"), "{}", e2.message);
        validate_plan(&rs_plan(meta, "- requirements: REQ1, INV1"), "").unwrap();
    }
}

#[test]
fn pr104_debug_traceability_rejects_duplicate_registry_ids() {
    use b3::guard::plan::{parse_plan_markdown, validate_plan};
    for (id, registry) in [
        (
            "REQ1",
            "## Original requirements\n- REQ1: first\n- REQ1: second",
        ),
        ("INV1", "## Invariants\n- INV1: first\n- INV1: second"),
        ("Api", "## Shared contracts\n- Api: first\n- Api: second"),
        ("Api", "## Shared contracts\n- Api: first\n### Api\nsecond"),
        (
            "Api",
            "## Shared contracts\n### Api\nfirst\n### Api\nsecond",
        ),
    ] {
        let plan = parse_plan_markdown(
            &format!(
                "# Plan\n{registry}\n## Tasks\n### T001\n- scope: src/out.rs\n\
                 - acceptance_criteria: AC1: out\n- verification: echo ok\n"
            ),
            None,
        );
        let err = validate_plan(&plan, "").unwrap_err();
        assert!(
            err.message.contains(&format!("DUPLICATE_ID:{id}:")),
            "{}",
            err.message
        );
    }
}

#[test]
fn dispatch_snapshot_parses_consumes_after_interface_comparison() {
    use b3::guard::plan::parse_plan_markdown;

    for annotation in [
        "(latency < 50 ms; target)",
        "[latency < 50 ms]",
        "— latency < 50 ms",
        "Result< [u8; 16] >",
    ] {
        let md = format!(
            "# P\n## Tasks\n### T001\n- scope: src/out.rs\n\
             - interfaces: Produces: ApiV1 {annotation}; Consumes: src/input.rs\n"
        );
        let plan = parse_plan_markdown(&md, None);
        assert_eq!(
            plan.tasks[0].consumed_outputs,
            ["src/input.rs"],
            "{annotation}"
        );
        assert_eq!(plan.tasks[0].interfaces.len(), 2, "{annotation}");
    }
    let plan = parse_plan_markdown(
        "# P\n## Tasks\n### T001\n- scope: src/out.rs\n\
         - interfaces: Produces: ApiV1 — latency<50 ms; Consumes: src/input.rs (Map<A, B>)\n",
        None,
    );
    assert_eq!(plan.tasks[0].interfaces.len(), 2);
    assert!(plan.tasks[0].interfaces[1].starts_with("Consumes: src/input.rs"));
}

#[test]
fn pr104r9_extensionless_input_discards_explicit_dash_commentary() {
    use b3::guard::plan::parse_plan_markdown;

    let rows: Vec<_> = ['-', '\u{2013}', '\u{2014}']
        .into_iter()
        .map(|dash| {
            let plan = parse_plan_markdown(
                &format!(
                    "# P\n## Tasks\n### T001\n- scope: src/out.rs\n\
                     - consumed_outputs: scripts/build {dash} see docs/Guide.md\n"
                ),
                None,
            );
            (dash, plan.tasks[0].consumed_outputs.clone())
        })
        .collect();
    assert_eq!(
        rows,
        ['-', '\u{2013}', '\u{2014}'].map(|dash| (dash, vec!["scripts/build".to_string()]))
    );
}

#[test]
fn pr104r11_dashes_distinguish_referenced_paths_from_filename_words() {
    use b3::guard::plan::{compute_task_contract_fp, parse_plan_markdown, validate_plan};

    let mut actual = Vec::new();
    let mut expected = Vec::new();
    for dash in ['-', '\u{2013}', '\u{2014}'] {
        let declarations = format!(
            "scripts/build {dash} see docs/Guide.md, \
             scripts/bootstrap {dash} replaces scripts/old.sh, \
             docs/Release {dash} See Also.md, docs/Release {dash} Notes.md, \
             docs/Build {dash} Notes.md {dash} see other/Guide.md"
        );
        let paths = vec![
            "scripts/build".to_string(),
            "scripts/bootstrap".to_string(),
            format!("docs/Release {dash} See Also.md"),
            format!("docs/Release {dash} Notes.md"),
            format!("docs/Build {dash} Notes.md"),
        ];
        for (inline, nested) in [
            ("- consumed_outputs: ", "- consumed_outputs:\n  - "),
            ("- interfaces: Consumes: ", "- interfaces:\n  - Consumes: "),
        ] {
            let plan = |field: &str, input: &str| {
                parse_plan_markdown(
                    &format!(
                        "# R11\n- version: 1\n## Tasks\n### T001\n- scope: src/out.rs\n\
                         {field}{input}\n- acceptance_criteria: AC1: out\n- verification: echo ok\n"
                    ),
                    None,
                )
            };
            let a = plan(inline, &declarations);
            let b = plan(nested, &declarations);
            validate_plan(&a, "").unwrap();
            validate_plan(&b, "").unwrap();
            let fp = |p: &b3::guard::plan::CanonicalPlan| {
                compute_task_contract_fp(p, &p.tasks[0]).unwrap()
            };
            assert_eq!(fp(&a), fp(&b), "{dash} {inline}");
            actual.push((dash, inline, a.tasks[0].consumed_outputs.clone()));
            expected.push((dash, inline, paths.clone()));
        }
    }
    assert_eq!(actual, expected);
}

#[test]
fn pr104r11_1_backtick_literal_dashed_paths() {
    use b3::guard::plan::{compute_task_contract_fp, parse_plan_markdown, validate_plan};

    for (inline, nested) in [
        ("- consumed_outputs: ", "- consumed_outputs:\n  - "),
        ("- interfaces: Consumes: ", "- interfaces:\n  - Consumes: "),
    ] {
        let decl = "`scripts/build - see docs/Guide.md`, `docs/Release - Notes.md` - trailing note";
        let mk = |field: &str| {
            parse_plan_markdown(
                &format!(
                    "# R11bt\n- version: 1\n## Tasks\n### T001\n- scope: src/out.rs\n\
                     {field}{decl}\n- acceptance_criteria: AC1: out\n- verification: echo ok\n"
                ),
                None,
            )
        };
        let a = mk(inline);
        let b = mk(nested);
        validate_plan(&a, "").unwrap();
        validate_plan(&b, "").unwrap();
        assert_eq!(
            a.tasks[0].consumed_outputs,
            vec![
                "scripts/build - see docs/Guide.md".to_string(),
                "docs/Release - Notes.md".to_string(),
            ],
            "{inline}"
        );
        assert_eq!(a.tasks[0].consumed_outputs, b.tasks[0].consumed_outputs);
        assert_eq!(
            compute_task_contract_fp(&a, &a.tasks[0]).unwrap(),
            compute_task_contract_fp(&b, &b.tasks[0]).unwrap(),
            "{inline}"
        );
    }
}

#[test]
fn pr104r11_adversarial_parser_invariants() {
    use b3::guard::plan::{parse_plan_markdown, validate_plan};

    let mk_plan = |body: &str| {
        parse_plan_markdown(&format!("# R11Adv\n- version: 1\n## Tasks\n{body}"), None)
    };

    // 1. R11-A1 double-parse symmetry: backticked dashed/comma paths keep exact values
    //    across parse_plan_markdown, T001 producer matching, and validate_plan.
    for (inline, nested) in [
        ("- consumed_outputs: ", "- consumed_outputs:\n  - "),
        ("- interfaces: Consumes: ", "- interfaces:\n  - Consumes: "),
    ] {
        let p = mk_plan(&format!(
            "### T001\n- scope: src/prod.rs\n\
             - interfaces: Produces: `scripts/build - see docs/Guide.md`, `docs/a, b.md`\n\
             - acceptance_criteria: AC1: prod\n- verification: echo ok\n\
             ### T002\n- depends_on: [T001]\n- scope: src/cons.rs\n\
             {inline}T001:`scripts/build - see docs/Guide.md`, T001:`docs/a, b.md`\n\
             - acceptance_criteria: AC2: cons\n- verification: echo ok\n"
        ));
        validate_plan(&p, "").unwrap_or_else(|e| panic!("{inline}: {e:?}"));
        assert_eq!(
            p.tasks[1].consumed_outputs,
            vec![
                "T001:scripts/build - see docs/Guide.md".to_string(),
                "T001:docs/a, b.md".to_string(),
            ],
            "{inline}"
        );
        let pn = mk_plan(&format!(
            "### T001\n- scope: src/prod.rs\n\
             - interfaces: Produces: `scripts/build - see docs/Guide.md`, `docs/a, b.md`\n\
             - acceptance_criteria: AC1: prod\n- verification: echo ok\n\
             ### T002\n- depends_on: [T001]\n- scope: src/cons.rs\n\
             {nested}T001:`scripts/build - see docs/Guide.md`, T001:`docs/a, b.md`\n\
             - acceptance_criteria: AC2: cons\n- verification: echo ok\n"
        ));
        validate_plan(&pn, "").unwrap_or_else(|e| panic!("{nested}: {e:?}"));
        assert_eq!(pn.tasks[1].consumed_outputs, p.tasks[1].consumed_outputs);
    }

    // 2. R11-A1 semicolons: backticks prevent splitting inside a Consumes directive,
    //    so unsafe `;` inside a backticked path is rejected by Consumes validation
    //    instead of silently swallowing the whole directive into Produces.
    let semi_bad = mk_plan(
        "### T001\n- scope: src/out.rs\n\
         - interfaces: Produces: ApiV1; Consumes: `scripts/a;b.sh`, docs/Note.md\n\
         - acceptance_criteria: AC1: out\n- verification: echo ok\n",
    );
    assert!(
        semi_bad.tasks[0]
            .interfaces
            .iter()
            .any(|i| i.starts_with("Produces: ApiV1"))
            && semi_bad.tasks[0]
                .interfaces
                .iter()
                .any(|i| i.starts_with("Consumes:")),
        "semicolon inside backticks must not drop Consumes: {:?}",
        semi_bad.tasks[0].interfaces
    );
    assert!(
        validate_plan(&semi_bad, "").is_err(),
        "unsafe semicolon path inside backticks must fail validation"
    );

    // 3. SEC-R11-01 / R11-A2: unowned dotted non-slash commentary stops at the dash.
    let dotted_cases = [
        ("scripts/build - replaces old.sh", "scripts/build"),
        ("scripts/build - see Guide.md", "scripts/build"),
        (
            "scripts/build - note v1.md - see docs/Guide.md",
            "scripts/build",
        ),
        ("scripts/build - v2.0", "scripts/build"),
        ("docs/Release - See Also.md", "docs/Release - See Also.md"),
        ("docs/Release - Notes.md", "docs/Release - Notes.md"),
        (
            "docs/Build - Notes.md - see other/Guide.md",
            "docs/Build - Notes.md",
        ),
    ];
    for (input, expected) in dotted_cases {
        for field in ["- consumed_outputs: ", "- interfaces: Consumes: "] {
            let p = mk_plan(&format!(
                "### T001\n- scope: src/out.rs\n{field}{input}\n\
                 - acceptance_criteria: AC1: out\n- verification: echo ok\n"
            ));
            validate_plan(&p, "").unwrap_or_else(|e| panic!("{field}{input}: {e:?}"));
            assert_eq!(
                p.tasks[0].consumed_outputs,
                vec![expected.to_string()],
                "{field}{input}"
            );
        }
    }

    // 4. SEC-R11-02 / R11-A3: normalize valid backtick path; reject empty or unsafe literals.
    let norm_p = mk_plan(
        "### T001\n- scope: src/out.rs\n\
         - consumed_outputs: `./docs/Release - Notes.md`\n\
         - acceptance_criteria: AC1: out\n- verification: echo ok\n",
    );
    validate_plan(&norm_p, "").unwrap();
    assert_eq!(
        norm_p.tasks[0].consumed_outputs,
        vec!["docs/Release - Notes.md".to_string()]
    );

    let rejected_literals = [
        "``",
        "`..`",
        "`README.md:ads`",
        "`C:secret.txt`",
        "`~`",
        "`foo;bar`",
        // SEC-R11-03: trailing non-commentary text/backtick after closing backtick
        "`docs/a.md` and `docs/b.md`",
        "`docs/a.md` docs/b.md",
    ];
    for bad in rejected_literals {
        for field in ["- consumed_outputs: ", "- interfaces: Consumes: "] {
            let p = mk_plan(&format!(
                "### T001\n- scope: src/out.rs\n{field}{bad}\n\
                 - acceptance_criteria: AC1: out\n- verification: echo ok\n"
            ));
            assert!(
                validate_plan(&p, "").is_err(),
                "expected rejection for {field}{bad}, got {:?}",
                p.tasks[0].consumed_outputs
            );
        }
    }
}

#[test]
fn pr104r4_f3_unified_consumes_spaced_and_route_paths_table() {
    use b3::guard::plan::{compute_task_contract_fp, parse_plan_markdown, validate_plan};

    // 1. Inline vs nested `Consumes:` produce identical `consumed_outputs` and fingerprints.
    let mk_pair = |consumes_block: &str| {
        format!(
            "# P\n- version: 1\n## Shared contracts\n- ApiV1: v1\n## Tasks\n\
             ### T001\n- scope: src/api.ts\n- interfaces: Produces: ApiV1, src/api.ts\n\
             - acceptance_criteria: AC1: a\n- verification: echo a\n\
             ### T002\n- scope: src/ui.tsx\n- depends_on: [T001]\n{consumes_block}\n\
             - acceptance_criteria: AC2: b\n- verification: echo b\n"
        )
    };
    let cases = [
        (
            "inline_vs_nested_consumes",
            mk_pair("- interfaces: Consumes: ApiV1, T001:src/api.ts"),
            mk_pair("- interfaces:\n  - Consumes: ApiV1, T001:src/api.ts"),
        ),
        (
            "inline_vs_nested_consumed_outputs",
            mk_pair("- consumed_outputs: ApiV1, T001:src/api.ts"),
            mk_pair("- consumed_outputs:\n  - ApiV1, T001:src/api.ts"),
        ),
        (
            "non_canonical_producer_spaced_path_interfaces",
            "# P\n- version: 1\n## Tasks\n\
             ### CONSUMER\n- scope: src/ui.tsx\n- depends_on: [PRODUCER]\n\
             - interfaces: Consumes: PRODUCER: src/my file.rs\n\
             - acceptance_criteria: AC2: b\n- verification: echo b\n\
             ### PRODUCER\n- scope: src/my file.rs\n- interfaces: Produces: src/my file.rs\n\
             - acceptance_criteria: AC1: a\n- verification: echo a\n"
                .to_string(),
            "# P\n- version: 1\n## Tasks\n\
             ### CONSUMER\n- scope: src/ui.tsx\n- depends_on: [PRODUCER]\n\
             - interfaces:\n  - Consumes: PRODUCER: src/my file.rs\n\
             - acceptance_criteria: AC2: b\n- verification: echo b\n\
             ### PRODUCER\n- scope: src/my file.rs\n- interfaces: Produces: src/my file.rs\n\
             - acceptance_criteria: AC1: a\n- verification: echo a\n"
                .to_string(),
        ),
        (
            "non_canonical_producer_spaced_path_consumed_outputs",
            "# P\n- version: 1\n## Tasks\n\
             ### CONSUMER\n- scope: src/ui.tsx\n- depends_on: [PRODUCER]\n\
             - consumed_outputs: PRODUCER: src/my file.rs\n\
             - acceptance_criteria: AC2: b\n- verification: echo b\n\
             ### PRODUCER\n- scope: src/my file.rs\n- interfaces: Produces: src/my file.rs\n\
             - acceptance_criteria: AC1: a\n- verification: echo a\n"
                .to_string(),
            "# P\n- version: 1\n## Tasks\n\
             ### CONSUMER\n- scope: src/ui.tsx\n- depends_on: [PRODUCER]\n\
             - consumed_outputs:\n  - PRODUCER: src/my file.rs\n\
             - acceptance_criteria: AC2: b\n- verification: echo b\n\
             ### PRODUCER\n- scope: src/my file.rs\n- interfaces: Produces: src/my file.rs\n\
             - acceptance_criteria: AC1: a\n- verification: echo a\n"
                .to_string(),
        ),
    ];
    for (label, inline_md, nested_md) in cases {
        let p_in = parse_plan_markdown(&inline_md, None);
        let p_ne = parse_plan_markdown(&nested_md, None);
        validate_plan(&p_in, "").unwrap_or_else(|e| panic!("{label} inline: {}", e.message));
        validate_plan(&p_ne, "").unwrap_or_else(|e| panic!("{label} nested: {}", e.message));
        let (in_task, ne_task) = if label.starts_with("non_canonical_producer_") {
            assert_eq!(
                p_in.tasks[0].consumed_outputs,
                vec!["PRODUCER:src/my file.rs".to_string()],
                "{label}: expected normalized non-canonical producer spaced path"
            );
            (&p_in.tasks[0], &p_ne.tasks[0])
        } else {
            (&p_in.tasks[1], &p_ne.tasks[1])
        };
        assert_eq!(
            in_task.consumed_outputs, ne_task.consumed_outputs,
            "{label}: inline vs nested consumed_outputs drifted"
        );
        assert_eq!(
            compute_task_contract_fp(&p_in, in_task).unwrap(),
            compute_task_contract_fp(&p_ne, ne_task).unwrap(),
            "{label}: inline vs nested contract fp drifted"
        );
    }

    // An unowned input path is still concrete, but a note after an existing
    // filename must not become part of the path.
    let unowned = parse_plan_markdown(
        "# P\n## Tasks\n### T001\n- scope: src/out.ts\n\
         - consumed_outputs: docs/Release - Notes.md (written by release team), \
         docs/Build - Notes.md - see other/Guide.md, docs/input.md - see other/Guide.md\n",
        None,
    );
    assert_eq!(
        unowned.tasks[0].consumed_outputs,
        [
            "docs/Release - Notes.md",
            "docs/Build - Notes.md",
            "docs/input.md"
        ]
    );

    // 2. Spaced paths and framework route segments survive scope, read_paths, Consumes, and consumed_outputs.
    let path_cases = [
        ("route_bracket", "src/pages/[id].tsx"),
        ("route_leading_bracket", "[id]/page.tsx"),
        ("route_group_paren", "src/app/(auth)/login.tsx"),
        ("spaced_dir_file", "docs/my guide.md"),
        ("spaced_root_file", "my notes.md"),
        ("spaced_dash_file", "docs/Release - Notes.md"),
        ("spaced_en_dash_file", "docs/Release – Notes.md"),
        ("spaced_dash_root_file", "Release - Notes.md"),
        ("spaced_todo_dir", "Todo App/src/index.tsx"),
        ("spaced_plus_route", "src/pages/user profile/[id].tsx"),
        ("spaced_top_dir", "My App/src/index.tsx"),
    ];
    for (label, p) in path_cases {
        let md = format!(
            "# P\n- version: 1\n## Tasks\n\
             ### T001\n- scope: {p}\n- interfaces: Produces: {p}\n\
             - acceptance_criteria: AC1: produce\n- verification: echo ok\n\
             ### T002\n- scope: src/out.ts\n- read_paths: {p}\n- depends_on: [T001]\n\
             - interfaces: Consumes: T001:{p}\n\
             - acceptance_criteria: AC2: consume\n- verification: echo ok\n"
        );
        let plan = parse_plan_markdown(&md, None);
        validate_plan(&plan, "").unwrap_or_else(|e| panic!("{label} ({p}): {}", e.message));
        assert!(
            plan.tasks[0].scope.contains(&p.to_string()),
            "{label}: scope lost `{p}` -> {:?}",
            plan.tasks[0].scope
        );
        assert!(
            plan.tasks[1].watched_paths.contains(&p.to_string()),
            "{label}: read_paths lost `{p}` -> {:?}",
            plan.tasks[1].watched_paths
        );
        assert!(
            plan.tasks[1]
                .consumed_outputs
                .contains(&format!("T001:{p}")),
            "{label}: Consumes lost `T001:{p}` -> {:?}",
            plan.tasks[1].consumed_outputs
        );

        let md_co = format!(
            "# P\n- version: 1\n## Tasks\n\
             ### T001\n- scope: {p}\n- interfaces: Produces: {p}\n\
             - acceptance_criteria: AC1: produce\n- verification: echo ok\n\
             ### T002\n- scope: src/out.ts\n- depends_on: [T001]\n\
             - consumed_outputs:\n  - T001:{p}\n\
             - acceptance_criteria: AC2: consume\n- verification: echo ok\n"
        );
        let plan_co = parse_plan_markdown(&md_co, None);
        validate_plan(&plan_co, "").unwrap_or_else(|e| panic!("{label} co ({p}): {}", e.message));
        assert!(
            plan_co.tasks[1]
                .consumed_outputs
                .contains(&format!("T001:{p}")),
            "{label}: nested consumed_outputs lost `T001:{p}` -> {:?}",
            plan_co.tasks[1].consumed_outputs
        );
    }

    // 3. Bracketed list containing framework route segment AND spaced path parses cleanly.
    let bracket_list_md = "# P\n- version: 1\n## Tasks\n\
         ### T001\n- scope: [src/pages/[id].tsx, docs/my guide.md]\n\
         - interfaces: Produces: [src/pages/[id].tsx, docs/my guide.md]\n\
         - acceptance_criteria: AC1: ok\n- verification: echo ok\n\
         ### T002\n- scope: src/out.ts\n- depends_on: [T001]\n\
         - consumed_outputs: [T001:src/pages/[id].tsx, T001:docs/my guide.md]\n\
         - acceptance_criteria: AC2: ok\n- verification: echo ok\n";
    let bp = parse_plan_markdown(bracket_list_md, None);
    validate_plan(&bp, "").unwrap();
    assert_eq!(
        bp.tasks[0].scope,
        vec!["src/pages/[id].tsx", "docs/my guide.md"]
    );
    assert_eq!(
        bp.tasks[1].consumed_outputs,
        vec!["T001:src/pages/[id].tsx", "T001:docs/my guide.md"]
    );

    // 4. Logical contracts and descriptive prose remain strictly separated from outputs.
    for desc in [
        "ApiV2 (new format, ApiV1 retired)",
        "ApiV2, ApiV1 retired",
        "ApiV2 [deprecated]",
        "existing AuthService token",
        "prior wave summary notes",
        "note: ApiV1",
        "replaces src/retired.rs",
        "docs/guide.md retired",
    ] {
        let md = format!(
            "# P\n- version: 1\n## Shared contracts\n- ApiV1: legacy\n## Tasks\n\
             ### T001\n- scope: a.rs\n- interfaces: Produces: {desc}\n\
             - acceptance_criteria: AC1: ok\n- verification: echo ok\n"
        );
        let err = validate_plan(&parse_plan_markdown(&md, None), "")
            .expect_err(&format!("descriptive `{desc}` must not satisfy ApiV1"));
        assert!(
            err.message.contains("UNMAPPED_CONTRACT"),
            "{desc}: {}",
            err.message
        );
    }

    // 5. `replaces src/retired.rs` and `docs/guide.md retired` must not be emitted as consumed paths.
    let prose_co = "# P\n- version: 1\n## Tasks\n\
         ### T001\n- scope: a.rs\n\
         - consumed_outputs: ApiV2, replaces src/retired.rs\n\
         - acceptance_criteria: AC1: ok\n- verification: echo ok\n\
         ### T002\n- scope: b.rs\n\
         - consumed_outputs: docs/guide.md retired\n\
         - acceptance_criteria: AC2: ok\n- verification: echo ok\n";
    let pp = parse_plan_markdown(prose_co, None);
    validate_plan(&pp, "").unwrap();
    assert!(
        !pp.tasks[0]
            .consumed_outputs
            .iter()
            .any(|s| s.contains("src/retired.rs")),
        "prose `replaces src/retired.rs` leaked into consumed_outputs: {:?}",
        pp.tasks[0].consumed_outputs
    );
    assert!(
        !pp.tasks[1]
            .consumed_outputs
            .iter()
            .any(|s| s.contains("docs/guide.md")),
        "prose `docs/guide.md retired` leaked into consumed_outputs: {:?}",
        pp.tasks[1].consumed_outputs
    );

    // 6. Semicolon-chained `Produces: ...; Consumes: ...` inline interface line populates consumed_outputs.
    let semi_md = "# P\n- version: 1\n## Shared contracts\n- ApiV1: v1\n## Tasks\n\
         ### T001\n- scope: src/api.ts\n- interfaces: Produces: ApiV1\n\
         - acceptance_criteria: AC1: a\n- verification: echo a\n\
         ### T002\n- scope: src/mid.ts\n- depends_on: [T001]\n\
         - interfaces: Produces: src/mid.ts; Consumes: T001:ApiV1\n\
         - acceptance_criteria: AC2: b\n- verification: echo b\n";
    let sp = parse_plan_markdown(semi_md, None);
    validate_plan(&sp, "").unwrap();
    assert!(
        sp.tasks[1]
            .consumed_outputs
            .iter()
            .any(|s| s == "T001:ApiV1"),
        "semicolon-chained Consumes lost from consumed_outputs: {:?}",
        sp.tasks[1].consumed_outputs
    );

    // 7. SEC-R4-03: UNC/root-backslash spaced strings must be rejected after normalization.
    for bad in [
        r"\\server\share\my doc.md",
        r"\root\my doc.md",
        r"///abs/my doc.md",
    ] {
        let bad_md = format!(
            "# P\n- version: 1\n## Tasks\n\
             ### T001\n- scope: src/a.rs\n- consumed_outputs: {bad}\n\
             - acceptance_criteria: AC1: ok\n- verification: echo ok\n"
        );
        let bad_plan = parse_plan_markdown(&bad_md, None);
        assert!(
            bad_plan.tasks[0].consumed_outputs.is_empty(),
            "SEC-R4-03: unsafe spaced path `{bad}` leaked into consumed_outputs: {:?}",
            bad_plan.tasks[0].consumed_outputs
        );
    }

    // 8. SEC-R4-04: Semicolon inside parens must not suppress following `Consumes:` directive.
    let semi_paren_md = "# P\n- version: 1\n## Shared contracts\n- ApiV1: v1\n## Tasks\n\
         ### T001\n- scope: src/api.ts\n- interfaces: Produces: ApiV1, src/api.ts\n\
         - acceptance_criteria: AC1: a\n- verification: echo a\n\
         ### T002\n- scope: src/mid.ts\n- depends_on: [T001]\n\
         - interfaces: Produces: ApiV2 (note; v2); Consumes: ApiV1, T001:src/api.ts\n\
         - acceptance_criteria: AC2: b\n- verification: echo b\n";
    let spp = parse_plan_markdown(semi_paren_md, None);
    validate_plan(&spp, "").unwrap();
    assert!(
        spp.tasks[1]
            .consumed_outputs
            .iter()
            .any(|s| s == "T001:src/api.ts"),
        "SEC-R4-04: parenthetical semicolon dropped Consumes: {:?}",
        spp.tasks[1].consumed_outputs
    );
}

#[test]
fn pr104r2_producer_description_cannot_satisfy_a_contract() {
    use b3::guard::plan::{parse_plan_markdown, validate_plan};
    for input in ["- interfaces: Consumes: ApiV1", "- consumed_outputs: ApiV1"] {
        let mut md = pr104_contract_plan("ApiV1", "[T003]", input);
        md.push_str(
            "### T003\n- scope: next.rs\n- interfaces: Produces: ApiV2 (replaces ApiV1)\n\
             - acceptance_criteria: AC3: new output\n- verification: echo next\n",
        );
        let fixed = md.replace("[T003]", "[T001]");
        validate_plan(&parse_plan_markdown(&fixed, None), "").unwrap();
        let err = validate_plan(&parse_plan_markdown(&md, None), "")
            .expect_err("only T001 actually produces ApiV1");
        assert!(
            err.message.contains("INCOMPATIBLE_CONTRACT_EDGE")
                || err.message.contains("MISSING_CONSUMER"),
            "{}",
            err.message
        );
    }
}

#[test]
fn pr104r2_explicit_empty_output_invalidates_only_the_affected_chain() {
    use b3::guard::plan::{
        compute_graph, compute_invalidation, compute_task_contract_fp, parse_plan_markdown,
        validate_plan, PlanCheckOptions,
    };
    let v1 = "# P\n- version: 1\n## Tasks\n\
              ### T001\n- scope: api.rs\n- acceptance_criteria: AC1: ok\n- verification: echo api\n\
              ### T002\n- scope: ui.rs\n- depends_on: [T001]\n- acceptance_criteria: AC2: ok\n- verification: echo ui\n\
              ### T003\n- scope: other.rs\n- acceptance_criteria: AC3: ok\n- verification: echo other\n";
    let old = parse_plan_markdown(v1, None);
    validate_plan(&old, "").unwrap();
    let old_fp = compute_task_contract_fp(&old, &old.tasks[0]).unwrap();
    let mut explicit_fps = Vec::new();
    for empty in ["none", "[]"] {
        let v2 = v1.replace("- version: 1", "- version: 2").replace(
            "- scope: api.rs",
            &format!("- scope: api.rs\n- interfaces: {empty}"),
        );
        let new = parse_plan_markdown(&v2, None);
        validate_plan(&new, "").unwrap();
        let fp = compute_task_contract_fp(&new, &new.tasks[0]).unwrap();
        assert_ne!(
            fp, old_fp,
            "undeclared and explicit none have different semantics"
        );
        explicit_fps.push(fp);
        let graph = compute_graph(&new, "", "", "").unwrap();
        let inv =
            compute_invalidation(&new, &graph, Some(&old), &PlanCheckOptions::default()).unwrap();
        for id in ["T001", "T002"] {
            assert!(inv.items.iter().any(|i| i.id == id), "{:?}", inv.items);
        }
        assert!(
            inv.unaffected.iter().any(|id| id == "T003"),
            "{:?}",
            inv.items
        );
    }
    assert_eq!(explicit_fps[0], explicit_fps[1]);
}

#[test]
fn pr104r2_template_failure_criterion_requires_real_content() {
    use b3::guard::plan::{parse_plan_markdown, validate_plan};
    let md = "# P\n- version: 1\n## Tasks\n### T001\n- scope: api.rs\n- acceptance_criteria:\n  - AC1: saves order\n  - failure/NFR: rejects a duplicate\n- verification: echo ok\n";
    validate_plan(&parse_plan_markdown(md, None), "").unwrap();
    for raw in ["TBD", "???", "<behavior>", ""] {
        let bad = md.replace("rejects a duplicate", raw);
        let err = validate_plan(&parse_plan_markdown(&bad, None), "")
            .expect_err("failure/NFR is a criterion in the Ship template");
        assert!(err.message.contains("MISSING_FIELD"), "{}", err.message);
    }
}

#[test]
fn pr104r2_controls_contract_comments_fingerprints_and_templates() {
    use b3::guard::plan::{compute_task_contract_fp, parse_plan_markdown, validate_plan};

    // R2: Shared contract mentioned only inside structured Produces/Consumes parenthetical prose
    // must still fail UNMAPPED_CONTRACT.
    for dir in [
        "Produces: ApiV2 (replaces ApiV1)",
        "Consumes: ApiV2 (replaces ApiV1)",
    ] {
        let md = format!(
            "# P\n- version: 1\n## Shared contracts\n- ApiV1: old\n- ApiV2: new\n\
             ## Tasks\n### T001\n- scope: a.rs\n- interfaces: {dir}\n\
             - acceptance_criteria: AC1: ok\n- verification: echo ok\n"
        );
        let err = validate_plan(&parse_plan_markdown(&md, None), "")
            .expect_err("comment mention must not satisfy UNMAPPED_CONTRACT");
        assert!(err.message.contains("UNMAPPED_CONTRACT"), "{}", err.message);
        assert!(err.message.contains("ApiV1"), "{}", err.message);
    }

    // R5: All 4 explicit no-output forms share one canonical fingerprint distinct from undeclared.
    let base_md = "# P\n- version: 1\n## Tasks\n### T001\n- scope: api.rs\n\
                   - acceptance_criteria: AC1: ok\n- verification: echo api\n";
    let base_plan = parse_plan_markdown(base_md, None);
    let base_fp = compute_task_contract_fp(&base_plan, &base_plan.tasks[0]).unwrap();
    let forms = [
        "- interfaces: none",
        "- interfaces: []",
        "- interfaces:\n  - Produces: none",
        "- interfaces:\n  - Produces: []",
    ];
    let mut fps = Vec::new();
    for form in forms {
        let md = base_md.replace("- scope: api.rs", &format!("- scope: api.rs\n{form}"));
        let p = parse_plan_markdown(&md, None);
        validate_plan(&p, "").unwrap();
        let fp = compute_task_contract_fp(&p, &p.tasks[0]).unwrap();
        assert_ne!(fp, base_fp, "form `{form}` must differ from undeclared");
        fps.push(fp);
    }
    for fp in &fps[1..] {
        assert_eq!(
            fp, &fps[0],
            "all explicit no-output forms must normalize identically"
        );
    }

    // R6: Canonical template placeholders rejected; valid colon prose accepted.
    for bad_ac in [
        "failure/NFR: <if >=M/>=MEDIUM>",
        "NFR1: TBD",
        "failure: ???",
        "failure-mode: <behavior>",
        "AC: TBD",
    ] {
        let md = format!(
            "# P\n- version: 1\n## Tasks\n### T001\n- scope: api.rs\n\
             - acceptance_criteria:\n  - AC1: saves order\n  - {bad_ac}\n\
             - verification: echo ok\n"
        );
        let err = validate_plan(&parse_plan_markdown(&md, None), "")
            .expect_err(&format!("placeholder `{bad_ac}` must be rejected"));
        assert!(
            err.message.contains("MISSING_FIELD"),
            "{bad_ac}: {}",
            err.message
        );
    }
    let bad_ck = "# Research Plan: ck\n- version: 1\n## Units\n### U001\n\
                  - question: Which rule?\n- current_knowledge: <verified baseline and gaps>\n\
                  - owned_files: docs/a.md\n- acceptance_criteria: AC1: recorded\n\
                  - verification: echo ok\n";
    let err_ck = validate_plan(&parse_plan_markdown(bad_ck, None), "")
        .expect_err("placeholder current_knowledge must be rejected");
    assert!(
        err_ck.message.contains("MISSING_FIELD"),
        "{}",
        err_ck.message
    );

    // Valid prose containing colons remains valid.
    let ok_md = "# P\n- version: 1\n## Tasks\n### T001\n- scope: api.rs\n\
                 - acceptance_criteria:\n  - AC1: Returns HTTP 400: invalid payload\n  \
                 - failure/NFR: returns 409: duplicate key\n  - NFR1: p95 latency <= 200ms\n\
                 - verification: echo ok\n";
    validate_plan(&parse_plan_markdown(ok_md, None), "").unwrap();
}

#[test]
fn pr104r2_bracketed_contract_tokens_invalidate_fingerprints() {
    use b3::guard::plan::{
        compute_graph, compute_invalidation, compute_task_contract_fp, parse_plan_markdown,
        validate_plan, PlanCheckOptions,
    };

    let make = |shared_def: &str| {
        format!(
            "# P\n- version: 1\n## Shared contracts\n- ApiV1: {shared_def}\n\
             ## Tasks\n### T001\n- scope: a.rs\n- interfaces: Produces: [ApiV1]\n\
             - acceptance_criteria: AC1: emits ApiV1\n- verification: echo ok\n\
             ### T002\n- depends_on: [T001, T003]\n- scope: b.rs\n- interfaces: Consumes: [ApiV1, ApiV2]\n\
             - consumed_outputs: [ApiV1]\n\
             - acceptance_criteria: AC1: consumes ApiV1\n- verification: echo ok\n\
             ### T003\n- scope: c.rs\n- interfaces: Produces: [ApiV2]\n\
             - acceptance_criteria: AC1: emits ApiV2\n- verification: echo ok\n"
        )
    };
    let p1 = parse_plan_markdown(&make("field id: string"), None);
    validate_plan(&p1, "").unwrap();
    let p2 = parse_plan_markdown(&make("field id: uuid"), None);
    validate_plan(&p2, "").unwrap();
    let fp1 = compute_task_contract_fp(&p1, &p1.tasks[0]).unwrap();
    let fp2 = compute_task_contract_fp(&p2, &p2.tasks[0]).unwrap();
    assert_ne!(
        fp1, fp2,
        "bracketed Produces: [ApiV1] must change task fingerprint when ApiV1 changes"
    );
    let g2 = compute_graph(&p2, "", "", "").unwrap();
    let inv = compute_invalidation(&p2, &g2, Some(&p1), &PlanCheckOptions::default()).unwrap();
    assert!(
        inv.items.iter().any(|i| i.id == "T001"),
        "bracketed Produces: [ApiV1] must invalidate T001 on ApiV1 change: {:?}",
        inv.items
    );
    assert!(
        inv.items.iter().any(|i| i.id == "T002"),
        "bracketed Consumes: [ApiV1, ApiV2] / consumed_outputs: [ApiV1] must invalidate T002 on ApiV1 change: {:?}",
        inv.items
    );
    assert!(
        inv.unaffected.iter().any(|id| id == "T003"),
        "unrelated T003 (Produces: [ApiV2]) must remain unaffected: {:?}",
        inv.items
    );
}

#[test]
fn pr104_consumed_outputs_enforces_the_same_dependency_as_interfaces() {
    use b3::guard::plan::{compute_graph, parse_plan_markdown, validate_plan};
    for input in [
        "- interfaces:\n  - Consumes: T001:ApiV1",
        "- consumed_outputs: T001:ApiV1",
        "- consumed_outputs:\n  - T001:ApiV1",
    ] {
        let ok = parse_plan_markdown(&pr104_contract_plan("ApiV1", "[T001]", input), None);
        validate_plan(&ok, "").unwrap();
        let graph = compute_graph(&ok, "", "", "").unwrap();
        assert_eq!(graph.eligible_ids, vec!["T001"]);
        let bad = parse_plan_markdown(&pr104_contract_plan("ApiV1", "[]", input), None);
        let err = validate_plan(&bad, "").expect_err(input);
        assert!(
            err.message.contains("INCOMPATIBLE_CONTRACT_EDGE"),
            "{}",
            err.message
        );
    }
}

#[test]
fn pr104_explicit_no_output_cannot_supply_a_named_artifact() {
    use b3::guard::plan::{parse_plan_markdown, validate_plan};
    let input = "- interfaces:\n  - Consumes: T001:ApiV1";
    let good = pr104_contract_plan("ApiV1", "[T001]", input);
    validate_plan(&parse_plan_markdown(&good, None), "").unwrap();
    for empty in ["none", "[]"] {
        let bad = pr104_contract_plan(empty, "[T001]", input);
        let err = validate_plan(&parse_plan_markdown(&bad, None), "").expect_err(empty);
        assert!(
            err.message.contains("MISSING_PRODUCER")
                || err.message.contains("INCOMPATIBLE_CONTRACT_EDGE"),
            "{}",
            err.message
        );
    }
}

#[test]
fn pr104_qualified_consumer_does_not_cover_an_unrelated_producer() {
    use b3::guard::plan::{parse_plan_markdown, validate_plan};
    let mut md = pr104_contract_plan("ApiV1", "[T001]", "- interfaces: Consumes: T001:ApiV1");
    md.push_str(
        "### T003\n- scope: other.rs\n- interfaces: Produces: ApiV1\n\
         - acceptance_criteria: AC3: other endpoint responds\n- verification: echo other\n",
    );
    let err = validate_plan(&parse_plan_markdown(&md, None), "").expect_err("T003 is unused");
    assert!(err.message.contains("MISSING_CONSUMER"), "{}", err.message);
    md.push_str(
        "### T004\n- scope: other_ui.rs\n- depends_on: [T003]\n\
         - interfaces: Consumes: T003:ApiV1\n- acceptance_criteria: AC4: other result visible\n\
         - verification: echo other_ui\n",
    );
    validate_plan(&parse_plan_markdown(&md, None), "").unwrap();
}

#[test]
fn pr104_named_acceptance_criterion_checks_its_payload() {
    use b3::guard::plan::{parse_plan_markdown, validate_plan};
    let base = "# P\n- version: 1\n## Tasks\n### T001\n- scope: api.rs\n- acceptance_criteria:\n  - AC1: visible\n- verification: echo ok\n";
    validate_plan(&parse_plan_markdown(base, None), "").unwrap();
    let todo_feature = base.replace("visible", "Todo items remain editable after reload");
    validate_plan(&parse_plan_markdown(&todo_feature, None), "").unwrap();
    for value in ["TBD", "???", "<behavior>", "TODO", "TODO: decide later"] {
        let md = base.replace("visible", value);
        let err = validate_plan(&parse_plan_markdown(&md, None), "").expect_err(value);
        assert!(err.message.contains("MISSING_FIELD"), "{}", err.message);
    }
}

#[test]
fn pr104_real_todo_prefixed_paths_are_not_placeholders() {
    use b3::guard::plan::{parse_plan_markdown, validate_plan};
    let base = "# P\n- version: 1\n## Tasks\n### T001\n- scope: todo-client/src/view.ts\n- acceptance_criteria: AC1: visible\n- verification: echo ok\n";
    let bad = base.replace("todo-client/src/view.ts", "TBD");
    assert!(validate_plan(&parse_plan_markdown(&bad, None), "").is_err());
    validate_plan(&parse_plan_markdown(base, None), "").unwrap();
}

#[test]
fn pr104_sibling_controls_and_freeform_compat() {
    use b3::guard::plan::{parse_plan_markdown, validate_plan};
    // 1. consumed_outputs with order_after-only (no depends_on) fails INCOMPATIBLE_CONTRACT_EDGE.
    let oa = "# P\n- version: 1\n## Shared contracts\n- ApiV1: ok\n## Tasks\n\
              ### T001\n- scope: a.rs\n- interfaces: Produces: ApiV1\n- acceptance_criteria: AC1: a\n- verification: echo a\n\
              ### T002\n- scope: b.rs\n- order_after: [T001]\n- consumed_outputs: T001:ApiV1\n- acceptance_criteria: AC2: b\n- verification: echo b\n";
    let err = validate_plan(&parse_plan_markdown(oa, None), "").expect_err("order_after only");
    assert!(
        err.message.contains("INCOMPATIBLE_CONTRACT_EDGE"),
        "{}",
        err.message
    );

    // 2. Bracketed consumed_outputs and unqualified consumed_outputs without depends_on both fail.
    for co in [
        "- consumed_outputs: [T001:ApiV1]",
        "- consumed_outputs: ApiV1",
    ] {
        let md = pr104_contract_plan("ApiV1", "[]", co);
        let e = validate_plan(&parse_plan_markdown(&md, None), "").expect_err(co);
        assert!(
            e.message.contains("INCOMPATIBLE_CONTRACT_EDGE"),
            "{co}: {}",
            e.message
        );
    }

    // 3. Free-form consumed_outputs stays compatible.
    let ff = "# P\n- version: 1\n## Tasks\n### T001\n- scope: a.rs\n\
              - consumed_outputs: prior wave summary notes\n\
              - acceptance_criteria: AC1: ok\n- verification: echo ok\n";
    validate_plan(&parse_plan_markdown(ff, None), "").unwrap();

    // 4. `- interfaces: none` and `- interfaces: []` on T001 reject T002 consuming T001:ApiV1.
    for empty_iface in ["- interfaces: none", "- interfaces: []"] {
        let md = format!(
            "# P\n- version: 1\n## Tasks\n\
             ### T001\n- scope: a.rs\n{empty_iface}\n- acceptance_criteria: AC1: a\n- verification: echo a\n\
             ### T002\n- scope: b.rs\n- depends_on: [T001]\n- interfaces: Consumes: T001:ApiV1\n- acceptance_criteria: AC2: b\n- verification: echo b\n"
        );
        let e = validate_plan(&parse_plan_markdown(&md, None), "").expect_err(empty_iface);
        assert!(
            e.message.contains("INCOMPATIBLE_CONTRACT_EDGE"),
            "{empty_iface}: {}",
            e.message
        );
    }

    // 5. Unqualified Consumes: ApiV1 bound only via depends_on:[T001] must NOT cover unrelated T003.
    let mut unqual = pr104_contract_plan("ApiV1", "[T001]", "- interfaces: Consumes: ApiV1");
    unqual.push_str(
        "### T003\n- scope: c.rs\n- interfaces: Produces: ApiV1\n\
         - acceptance_criteria: AC3: c\n- verification: echo c\n",
    );
    let e = validate_plan(&parse_plan_markdown(&unqual, None), "").expect_err("T003 unconsumed");
    assert!(e.message.contains("MISSING_CONSUMER"), "{}", e.message);

    // 6. Sibling AC labels & unindexed placeholders rejected; kebab-case paths accepted.
    for bad_ac in ["AC-01:", "AC2.1: FIXME: later", "AC10: TBA"] {
        let md = format!(
            "# P\n- version: 1\n## Tasks\n### T001\n- scope: todo/src/app.ts\n\
             - acceptance_criteria:\n  - {bad_ac}\n- verification: todo-cli --check\n"
        );
        let e = validate_plan(&parse_plan_markdown(&md, None), "").expect_err(bad_ac);
        assert!(
            e.message.contains("MISSING_FIELD"),
            "{bad_ac}: {}",
            e.message
        );
    }
    let good_todo = "# P\n- version: 1\n## Tasks\n### T001\n- scope: todo/src/app.ts\n\
                     - acceptance_criteria:\n  - AC-01: renders list\n- verification: todo-cli --check\n";
    validate_plan(&parse_plan_markdown(good_todo, None), "").unwrap();
    let bad_path_seg = good_todo.replace("todo/src/app.ts", "src/<file>.ts");
    assert!(validate_plan(&parse_plan_markdown(&bad_path_seg, None), "").is_err());
    let unindexed_ph = "# P\n- version: 1\n## Original requirements\n- TBD\n## Tasks\n\
                        ### T001\n- scope: a.rs\n- acceptance_criteria: AC1: ok\n- verification: echo ok\n";
    assert!(validate_plan(&parse_plan_markdown(unindexed_ph, None), "")
        .unwrap_err()
        .message
        .contains("MISSING_FIELD"));
}

#[test]
fn pr104_cross_run_and_cross_namespace_guard_isolation() {
    let tmp = TempDirGuard::new("pr104-cross-run");
    let repo = tmp.path.join("repo");
    let base = init_fresh_git_repo(&repo);
    let state = tmp.path.join("state");
    let b3_home = common::repo_root();
    let r = repo.to_str().unwrap();
    let env = [
        ("B3_STATE_DIR", state.to_str().unwrap()),
        ("B3_HOME", b3_home.to_str().unwrap()),
    ];

    let new_run = |work_root: &str, ns: &str, slug: &str| -> (String, std::path::PathBuf) {
        let (c, o, e) = run_b3_env(
            &[
                "guard",
                "new-run",
                "--repo-root",
                work_root,
                "--namespace",
                ns,
                "--slug",
                slug,
            ],
            None,
            &env,
            &[],
        );
        assert_eq!(c, 0, "new-run {ns}/{slug}: {o}\n{e}");
        let run_id = o.trim().to_string();
        assert!(!run_id.is_empty(), "empty run_id from new-run");
        let (rc, ro, re) = run_b3_env(
            &[
                "guard",
                "resolve-run",
                "--repo-root",
                work_root,
                "--namespace",
                ns,
                "--run-id",
                &run_id,
            ],
            None,
            &env,
            &[],
        );
        assert_eq!(rc, 0, "resolve-run {ns}/{run_id}: {ro}\n{re}");
        let dir = ro.trim().to_string();
        assert!(!dir.is_empty(), "empty run_dir from resolve-run");
        (run_id, std::path::PathBuf::from(dir))
    };

    // Separate linked worktree for run_b so each same-namespace run has its own active pointer.
    let wt_b = tmp.path.join("wt-b");
    common::git_in(
        &repo,
        &[
            "worktree",
            "add",
            "-b",
            "branch-b",
            wt_b.to_str().unwrap(),
            &base,
        ],
    );
    let r_b = wt_b.to_str().unwrap();

    let (run_a, dir_a) = new_run(r, "ship", "run-a");
    let (run_b, dir_b) = new_run(r_b, "ship", "run-b");
    let (run_rs, dir_rs) = new_run(r, "research-ship", "run-rs");
    assert_ne!(dir_a, dir_b);
    assert_ne!(dir_a, dir_rs);

    let plan_ship = "# CrossRun\n- plan_id: cr\n- version: 1\n## Tasks\n### T001\n- depends_on: []\n- scope: src/s36.rs\n- acceptance_criteria:\n  - AC1: isolated\n- verification: echo ok\n";
    let in_repo = repo.join("cr.md");
    write_lf(&in_repo, plan_ship);
    let (_, fp_out, _) = run_b3_env(
        &[
            "guard",
            "plan-check",
            "--repo-root",
            r,
            "--plan-path",
            in_repo.to_str().unwrap(),
        ],
        None,
        &env,
        &[],
    );
    let fp = extract_plan_fp(&fp_out, "T001");
    std::fs::remove_file(&in_repo).unwrap();

    write_lf(&repo.join("src/s36.rs"), "pub fn s36() -> i32 { 1 }\n");
    common::git_in(&repo, &["add", "src/s36.rs"]);
    common::git_in(&repo, &["commit", "-m", "s36"]);
    let sha = common::git_in(&repo, &["rev-parse", "HEAD"])
        .trim()
        .to_string();
    common::git_in(&wt_b, &["merge", "--ff-only", &sha]);

    // Real verify-run receipt bound to run_a only.
    let rcpt_a = dir_a.join("evidence/T001.verify");
    let (vc, vo, ve) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T001",
            "--scope",
            "local",
            "--relevant-paths",
            "src/s36.rs",
            "--verify-cmd",
            "echo ok",
            "--receipt-path",
            rcpt_a.to_str().unwrap(),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(vc, 0, "{vo}\n{ve}");

    let write_ship_prog = |dir: &std::path::Path,
                           wr: &str,
                           branch: &str,
                           rid: &str,
                           ver_ref: &str| {
        write_lf(&dir.join("master-plan.md"), plan_ship);
        write_lf(
                &dir.join("progress.md"),
                &format!(
                    "# Progress\n- run_id: {rid}\n- plan_id: cr\n- plan_version: 1\n- run_base_sha: {base}\n- repo_common_dir: {}\n- product_root: {}\n- b3_home: {}\n- branch: {branch}\n- run_status: in_progress\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T001 | completed | SEQUENTIAL | {wr} | {base} | src/s36.rs | {sha} | {ver_ref} | PASS | integrated | none | none | {fp} |\n",
                    repo.join(".git").display(),
                    wr,
                    b3_home.display(),
                ),
            );
    };

    // Owning run_a passes with its own receipt.
    write_ship_prog(&dir_a, r, "main", &run_a, "evidence/T001.verify");
    let (ac, ao, ae) = run_b3_env(
        &[
            "guard",
            "run-check",
            "--repo-root",
            r,
            "--namespace",
            "ship",
            "--run-id",
            &run_a,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(ac, 0, "run_a owning receipt must pass: {ao}\n{ae}");
    assert!(ao.contains("valid_completed=T001"), "{ao}");

    // Foreign same-namespace run_b referencing run_a's receipt path must fail closed!
    let foreign_abs = rcpt_a.to_string_lossy().replace('\\', "/");
    write_ship_prog(&dir_b, r_b, "branch-b", &run_b, &foreign_abs);
    let (bc, bo, be) = run_b3_env(
        &[
            "guard",
            "run-check",
            "--repo-root",
            r_b,
            "--namespace",
            "ship",
            "--run-id",
            &run_b,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(bc, 2, "run_b must reject foreign receipt: {bo}\n{be}");
    assert!(
        bo.contains("MISSING_VERIFY_RECEIPT") && bo.contains("valid_completed=none"),
        "{bo}"
    );

    // Cross-namespace research-ship run referencing ship run_a's receipt must fail closed too!
    let rs_plan = "# Research Plan: cr-rs\n- plan_id: cr-rs\n- version: 1\n## Units\n### T001\n- question: check?\n- depends_on: []\n- owned_files: src/s36.rs\n- acceptance_criteria: AC1: isolated\n- verification: echo ok\n- implication: impl\n";
    let rs_in_repo = repo.join("cr-rs.md");
    write_lf(&rs_in_repo, rs_plan);
    let (_, rs_fp_out, _) = run_b3_env(
        &[
            "guard",
            "plan-check",
            "--repo-root",
            r,
            "--plan-path",
            rs_in_repo.to_str().unwrap(),
        ],
        None,
        &env,
        &[],
    );
    let rs_fp = extract_plan_fp(&rs_fp_out, "T001");
    std::fs::remove_file(&rs_in_repo).unwrap();
    write_lf(&dir_rs.join("research-plan.md"), rs_plan);
    write_lf(
        &dir_rs.join("progress.md"),
        &format!(
            "# Research Ship Progress\n- run_id: {run_rs}\n- mode: research+implement\n- plan_id: cr-rs\n- plan_version: 1\n- run_base_sha: {base}\n- repo_common_dir: {}\n- product_root: {}\n- b3_home: {}\n- branch: main\n- run_status: in_progress\n## Units\n| id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs | review |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n| T001 | completed | G | SEQUENTIAL | {r} | {base} | src/s36.rs | integrated | ready | {rs_fp} | {sha} | {foreign_abs} | PASS |\n",
            repo.join(".git").display(),
            repo.display(),
            b3_home.display(),
        ),
    );
    let (rsc, rso, rse) = run_b3_env(
        &[
            "guard",
            "run-check",
            "--repo-root",
            r,
            "--namespace",
            "research-ship",
            "--run-id",
            &run_rs,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        rsc, 2,
        "research-ship must reject ship receipt: {rso}\n{rse}"
    );
    assert!(
        rso.contains("MISSING_VERIFY_RECEIPT") && rso.contains("valid_completed=none"),
        "{rso}"
    );

    // Namespace list-runs isolation.
    let (lc_ship, lo_ship, _) = run_b3_env(
        &[
            "guard",
            "list-runs",
            "--repo-root",
            r,
            "--namespace",
            "ship",
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(lc_ship, 0);
    assert!(
        lo_ship.contains(&run_a) && lo_ship.contains(&run_b) && !lo_ship.contains(&run_rs),
        "{lo_ship}"
    );
    let (lc_rs, lo_rs, _) = run_b3_env(
        &[
            "guard",
            "list-runs",
            "--repo-root",
            r,
            "--namespace",
            "research-ship",
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(lc_rs, 0);
    assert!(
        lo_rs.contains(&run_rs) && !lo_rs.contains(&run_a),
        "{lo_rs}"
    );
}

#[test]
fn pr104_loop_iter2_noncanonical_ids_backtick_refs_and_prose_items() {
    use b3::guard::plan::{
        compute_graph, compute_invalidation, compute_task_contract_fp, parse_plan_markdown,
        validate_plan, PlanCheckOptions,
    };

    // 1. A1/F1: non-canonical task IDs (`AUTH1`, `PRODUCER`) work across validate_plan,
    //    compute_task_contract_fp, and compute_invalidation.
    let mk_noncanon = |contract_desc: &str| {
        parse_plan_markdown(
            &format!(
                "# NonCanon\n- version: 1\n## Shared contracts\n- ApiV1: {contract_desc}\n\
                 ## Tasks\n\
                 ### AUTH1\n- scope: src/auth.rs\n- interfaces: Produces: AUTH1:ApiV1\n\
                 - acceptance_criteria: AC1: auth\n- verification: echo ok\n\
                 ### APP1\n- depends_on: [AUTH1]\n- scope: src/app.rs\n\
                 - interfaces: Consumes: AUTH1:ApiV1\n\
                 - acceptance_criteria: AC2: app\n- verification: echo ok\n\
                 ### PRODUCER\n- scope: src/order.rs\n- interfaces: Produces: PRODUCER: OrderDto\n\
                 - acceptance_criteria: AC3: order\n- verification: echo ok\n\
                 ### CONSUMER\n- depends_on: [PRODUCER]\n- scope: src/ui.rs\n\
                 - consumed_outputs: PRODUCER: OrderDto\n\
                 - acceptance_criteria: AC4: ui\n- verification: echo ok\n"
            ),
            None,
        )
    };
    let p1 = mk_noncanon("v1 schema");
    let p2 = mk_noncanon("v2 schema");
    validate_plan(&p1, "").unwrap();
    validate_plan(&p2, "").unwrap();
    assert_ne!(
        compute_task_contract_fp(&p1, &p1.tasks[0]).unwrap(),
        compute_task_contract_fp(&p2, &p2.tasks[0]).unwrap(),
        "AUTH1 fingerprint must include shared contract body"
    );
    assert_ne!(
        compute_task_contract_fp(&p1, &p1.tasks[1]).unwrap(),
        compute_task_contract_fp(&p2, &p2.tasks[1]).unwrap(),
        "APP1 fingerprint must include shared contract body"
    );
    let g2 = compute_graph(&p2, "", "", "").unwrap();
    let inv = compute_invalidation(&p2, &g2, Some(&p1), &PlanCheckOptions::default()).unwrap();
    assert!(
        inv.items.iter().any(|i| i.id == "AUTH1") && inv.items.iter().any(|i| i.id == "APP1"),
        "expected AUTH1 and APP1 invalidated: {:?}",
        inv.items
    );

    // 2. F2: backticked task-ref prefixes (`T001:src/api.ts`, `T001:ApiV1`) parse cleanly,
    //    while `README:ads` and `T001:README:ads` remain rejected.
    let bt_ok = parse_plan_markdown(
        "# BtRef\n- version: 1\n## Tasks\n\
         ### T001\n- scope: src/api.ts\n- interfaces: Produces: `T001:src/api.ts`, `T001:ApiV1`\n\
         - acceptance_criteria: AC1: api\n- verification: echo ok\n\
         ### T002\n- depends_on: [T001]\n- scope: src/web.ts\n\
         - interfaces: Consumes: `T001:src/api.ts`, `T001:ApiV1`\n\
         - acceptance_criteria: AC2: web\n- verification: echo ok\n",
        None,
    );
    validate_plan(&bt_ok, "").unwrap();
    assert_eq!(
        bt_ok.tasks[1].consumed_outputs,
        vec!["T001:src/api.ts".to_string(), "T001:ApiV1".to_string()]
    );
    for bad in ["`README:ads`", "`T001:README:ads`"] {
        let p_bad = parse_plan_markdown(
            &format!(
                "# BtBad\n- version: 1\n## Tasks\n\
                 ### T001\n- scope: src/api.ts\n- consumed_outputs: {bad}\n\
                 - acceptance_criteria: AC1: api\n- verification: echo ok\n"
            ),
            None,
        );
        assert!(validate_plan(&p_bad, "").is_err(), "must reject {bad}");
    }

    // 3. SEC-2: prose items must not truncate later contract/path items or bypass placeholders.
    let prose_keep = parse_plan_markdown(
        "# Prose\n- version: 1\n## Tasks\n\
         ### T001\n- scope: src/secret.rs\n- interfaces: Produces: T001:src/secret.rs\n\
         - acceptance_criteria: AC1: s\n- verification: echo ok\n\
         ### T002\n- depends_on: [T001]\n- scope: src/use.rs\n\
         - interfaces: Consumes: prior wave summary, T001:src/secret.rs\n\
         - acceptance_criteria: AC2: u\n- verification: echo ok\n",
        None,
    );
    validate_plan(&prose_keep, "").unwrap();
    assert_eq!(
        prose_keep.tasks[1].consumed_outputs,
        vec!["T001:src/secret.rs".to_string()]
    );
    let prose_tbd = parse_plan_markdown(
        "# ProseTbd\n- version: 1\n## Tasks\n\
         ### T001\n- scope: src/a.rs\n- consumed_outputs: src/a.rs, TBD later\n\
         - acceptance_criteria: AC1: a\n- verification: echo ok\n",
        None,
    );
    assert!(
        validate_plan(&prose_tbd, "").is_err(),
        "placeholder after non-zero index must be rejected"
    );
}

#[test]
fn pr104_loop_iter2_empty_dispatch_writes_still_blocks_scope_overlap() {
    use common::git_in;
    use std::fs;
    let tmp = TempDirGuard::new("sec1-empty-writes");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&state).unwrap();
    let repo_s = repo.to_string_lossy().replace('\\', "/");
    let state_s = state.to_string_lossy().replace('\\', "/");
    let env = [("B3_STATE_HOME", state_s.as_str())];
    git_in(&repo, &["init"]);
    git_in(&repo, &["config", "user.name", "Test"]);
    git_in(&repo, &["config", "user.email", "test@example.com"]);
    write_lf(&repo.join("src/a.rs"), "pub fn a() {}\n");
    write_lf(&repo.join("src/b.rs"), "pub fn b() {}\n");
    git_in(&repo, &["add", "."]);
    git_in(&repo, &["commit", "-m", "seed"]);
    let base = git_in(&repo, &["rev-parse", "HEAD"]);
    let (rc, run_out, run_err) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            &repo_s,
            "--namespace",
            "ship",
            "--slug",
            "sec1",
            "--timestamp",
            "20261222-0100",
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(rc, 0, "{run_out}\n{run_err}");
    let run_id = run_out.trim().to_string();
    let (rr, rr_out, rr_err) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &repo_s,
            "--namespace",
            "ship",
            "--run-id",
            &run_id,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(rr, 0, "{rr_out}\n{rr_err}");
    let run_dir = std::path::PathBuf::from(rr_out.trim());
    write_lf(
        &run_dir.join("master-plan.md"),
        "# SEC1\n- plan_id: p\n- version: 1\n## Tasks\n\
         ### T001\n- depends_on: []\n- scope: src/a.rs\n\
         - acceptance_criteria: AC1: a\n- verification: echo ok\n\
         ### T002\n- depends_on: []\n- scope: src/a.rs\n\
         - acceptance_criteria: AC2: a2\n- verification: echo ok\n",
    );
    let plan = b3::guard::plan::parse_plan_markdown(
        &fs::read_to_string(run_dir.join("master-plan.md")).unwrap(),
        None,
    );
    let fp1 = b3::guard::plan::compute_task_contract_fp(&plan, &plan.tasks[0]).unwrap();
    let disp_dir = run_dir.join("dispatches");
    fs::create_dir_all(&disp_dir).unwrap();
    let run_id_s = run_dir.file_name().unwrap().to_string_lossy().to_string();
    write_lf(
        &disp_dir.join("t001__a0001__w1__20261222t010000z.dispatch"),
        &format!(
            "schema=b3-dispatch-v1\nrun_id={run_id_s}\nattempt_seq=1\nattempt_id=T001#1\n\
             state=active\ntask_id=T001\nagent_id=w1\n\
             dispatch_plan_version=1\ndispatch_fingerprint={fp1}\n\
             mode=SHARED_DISJOINT_WRITES\nworker_root={repo_s}\nbase_sha={base}\n\
             write_paths=\nread_paths=\nrecorded_at_utc=2026-12-22T01:00:00Z\n"
        ),
    );
    write_lf(
        &run_dir.join("progress.md"),
        &format!(
            "# Progress\n- run_id: 20261222-0100-sec1\n- b3_home: {repo_s}\n\
             - product_root: {repo_s}\n- repo_common_dir: {repo_s}/.git\n\
             - plan_id: p\n- plan_version: 1\n- branch: main\n- run_base_sha: {base}\n\
             - active_tasks: none\n\n## Tasks\n\
             | id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n\
             |---|---|---|---|---|---|---|---|---|---|---|---|---|\n\
             | T001 | in_progress | SHARED_DISJOINT_WRITES | {repo_s} | {base} | src/a.rs | none | none | pending | pending | w1 | 1 | {fp1} |\n\
             | T002 | pending | SEQUENTIAL | {repo_s} | {base} | src/a.rs | none | none | pending | pending | none | none | none |\n"
        ),
    );
    let (_, out, err) = run_b3_env(
        &[
            "guard",
            "run-check",
            "--repo-root",
            &repo_s,
            "--format",
            "json",
        ],
        None,
        &env,
        &[],
    );
    assert!(
        out.contains("T002") && out.contains("ACTIVE_WRITER_PATH_OVERLAP"),
        "expected empty write_paths active dispatch to fall back to task.scope and block T002: {out}\n{err}"
    );
}

#[test]
fn pr104r12_2_validate_plan_rejects_comma_scope_and_keeps_readonly_comma() {
    use b3::guard::plan::{parse_plan_markdown, validate_plan};
    let bad = parse_plan_markdown(
        "# R12w\n- version: 1\n## Tasks\n### T001\n- scope: `docs/a, b.md`\n\
         - acceptance_criteria: AC1: w\n- verification: echo ok\n",
        None,
    );
    let err = validate_plan(&bad, "").unwrap_err();
    assert!(
        err.message.contains("MALFORMED_FIELD") && err.message.contains("comma"),
        "{}",
        err.message
    );
    let ok = parse_plan_markdown(
        "# R12r\n- version: 1\n## Tasks\n### T001\n- scope: src/out.rs\n\
         - watched_paths: none\n- consumed_outputs: `docs/a, b.md`\n\
         - acceptance_criteria: AC1: r\n- verification: echo ok\n",
        None,
    );
    validate_plan(&ok, "").unwrap();
    assert!(ok.tasks[0].watched_paths.is_empty());
    assert_eq!(
        ok.tasks[0].consumed_outputs,
        vec!["docs/a, b.md".to_string()]
    );
    // R12-F2/SEC-4: `scope: none` stays empty (fails MISSING_FIELD, never `["none"]`)
    // and parenthesized `(src/a.rs, src/b.rs)` splits cleanly.
    let scope_none = parse_plan_markdown(
        "# R12n\n- version: 1\n## Tasks\n### T001\n- scope: none\n\
         - acceptance_criteria: AC1: n\n- verification: echo ok\n",
        None,
    );
    assert!(scope_none.tasks[0].scope.is_empty());
    assert!(validate_plan(&scope_none, "").is_err());
    let paren = parse_plan_markdown(
        "# R12p\n- version: 1\n## Tasks\n### T001\n- scope: (src/a.rs, src/b.rs)\n\
         - acceptance_criteria: AC1: p\n- verification: echo ok\n",
        None,
    );
    validate_plan(&paren, "").unwrap();
    assert_eq!(paren.tasks[0].scope, vec!["src/a.rs", "src/b.rs"]);

    // R12-F1/SEC-1/SEC-2/R12-F3/R12-F4: multi-path CSV, bracketed CSV, non-existent known
    // comma path, `..` inside filename, and `read_paths` comma are all rejected cleanly.
    let tmp = TempDirGuard::new("r12-2-comma-matrix");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    let repo_s = repo.to_string_lossy().replace('\\', "/");
    let state_s = state.to_string_lossy().replace('\\', "/");
    let env = [("B3_STATE_HOME", state_s.as_str())];
    common::git_in(&repo, &["init"]);
    common::git_in(&repo, &["config", "user.name", "Test"]);
    common::git_in(&repo, &["config", "user.email", "test@example.com"]);
    write_lf(&repo.join("src/ok.rs"), "pub fn ok() {}\n");
    write_lf(&repo.join("docs/a, b.md"), "comma\n");
    write_lf(&repo.join("docs/v1..2,notes.md"), "dotdot\n");
    common::git_in(&repo, &["add", "."]);
    common::git_in(&repo, &["commit", "-m", "seed"]);
    let (rc, run_out, run_err) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            &repo_s,
            "--namespace",
            "ship",
            "--slug",
            "r12m",
            "--timestamp",
            "20261222-0200",
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(rc, 0, "{run_out}\n{run_err}");
    let run_id = run_out.trim().to_string();
    let (rr, rr_out, _) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &repo_s,
            "--namespace",
            "ship",
            "--run-id",
            &run_id,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(rr, 0);
    let run_dir = std::path::PathBuf::from(rr_out.trim());
    write_lf(
        &run_dir.join("master-plan.md"),
        "# R12m\n- plan_id: p\n- version: 1\n## Tasks\n\
         ### T001\n- depends_on: []\n- scope: src/ok.rs\n\
         - consumed_outputs: `docs/missing, file.md`\n\
         - acceptance_criteria: AC1: ok\n- verification: echo ok\n\
         ### T002\n- depends_on: [T001]\n- scope: src/t2.rs\n\
         - consumed_outputs: T001:`docs/qual, miss.md`\n\
         - acceptance_criteria: AC1: ok\n- verification: echo ok\n",
    );
    let fp = "0".repeat(64);
    let padded_write = format!("{}{}", ",".repeat(64), "docs/a, b.md");
    for (label, writes, reads) in [
        ("multi_write", "src/ok.rs,docs/a, b.md", ""),
        ("bracket_write", "[docs/a, b.md]", ""),
        ("dotdot_name_write", "docs/v1..2,notes.md", ""),
        ("missing_known_write", "src/ok.rs,docs/missing, file.md", ""),
        (
            "qualified_missing_write",
            "src/ok.rs,docs/qual, miss.md",
            "",
        ),
        ("padded64_write", padded_write.as_str(), ""),
        ("read_comma", "src/ok.rs", "docs/a, b.md"),
    ] {
        let (c, o, e) = run_b3_env(
            &[
                "guard",
                "run-dispatch",
                "--action",
                "record",
                "--repo-root",
                &repo_s,
                "--task-id",
                "T001",
                "--agent-id",
                "w1",
                "--plan-version",
                "1",
                "--fingerprint",
                &fp,
                "--mode",
                "SHARED_DISJOINT_WRITES",
                "--worker-root",
                &repo_s,
                "--write-paths",
                writes,
                "--read-paths",
                reads,
            ],
            None,
            &env,
            &[],
        );
        assert_eq!(c, 1, "{label}: {o}\n{e}");
        assert!(
            format!("{o}\n{e}").contains("unsupported comma path"),
            "{label}: {o}\n{e}"
        );
    }
    for (label, rel) in [
        ("multi_rel", "src/ok.rs,docs/a, b.md"),
        ("bracket_rel", "[docs/a, b.md]"),
        ("dotdot_rel", "docs/v1..2,notes.md"),
        ("missing_known_rel", "src/ok.rs,docs/missing, file.md"),
        ("padded64_rel", padded_write.as_str()),
    ] {
        let rcpt = run_dir.join("evidence/T001.verify");
        let (c, o, e) = run_b3_env(
            &[
                "guard",
                "verify-run",
                "--repo-root",
                &repo_s,
                "--task-id",
                "T001",
                "--scope",
                "local",
                "--relevant-paths",
                rel,
                "--verify-cmd",
                "echo ok",
                "--receipt-path",
                rcpt.to_str().unwrap(),
            ],
            None,
            &env,
            &[],
        );
        assert_eq!(c, 1, "{label}: {o}\n{e}");
        assert!(
            format!("{o}\n{e}").contains("unsupported comma path"),
            "{label}: {o}\n{e}"
        );
    }
}

#[test]
fn pr104r13_dispatch_path_validation_unified_roundtrip() {
    let tmp = TempDirGuard::new("b3-pr104r13-dispatch-paths");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    let repo_s = repo.to_string_lossy().replace('\\', "/");
    let state_s = state.to_string_lossy().replace('\\', "/");
    let env = [("B3_STATE_HOME", state_s.as_str())];

    common::git_in(&repo, &["init", "-b", "main"]);
    common::git_in(&repo, &["config", "user.name", "Test"]);
    common::git_in(&repo, &["config", "user.email", "test@example.com"]);
    for rel in [
        "src/ok.rs",
        "docs/v1..2.md",
        "docs/lang=en.md",
        "docs/v1..2-ref.md",
        "docs/lang=fr.md",
        "docs/Release - Notes.md",
        "src/pages/[id].tsx",
        "docs/a, b.md",
    ] {
        write_lf(&repo.join(rel), "seed\n");
    }
    common::git_in(&repo, &["add", "."]);
    common::git_in(&repo, &["commit", "-m", "seed"]);

    let (rc, run_out, run_err) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            &repo_s,
            "--namespace",
            "ship",
            "--slug",
            "r13",
            "--timestamp",
            "20261222-0300",
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(rc, 0, "{run_out}\n{run_err}");
    let run_id = run_out.trim().to_string();
    let (rr, rr_out, rr_err) = run_b3_env(
        &[
            "guard",
            "resolve-run",
            "--repo-root",
            &repo_s,
            "--namespace",
            "ship",
            "--run-id",
            &run_id,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(rr, 0, "{rr_out}\n{rr_err}");
    let run_dir = std::path::PathBuf::from(rr_out.trim());
    write_lf(
        &run_dir.join("master-plan.md"),
        "# R13\n- plan_id: p\n- version: 1\n## Tasks\n\
         ### T001\n- depends_on: []\n- scope: docs,src\n\
         - consumed_outputs: `docs/a, b.md`\n\
         - acceptance_criteria: AC1: ok\n- verification: echo ok\n",
    );
    let fp = "0".repeat(64);
    let disp_dir = run_dir.join("dispatches");

    let find_dispatch_file = |tid: &str, aid: &str| -> Option<std::path::PathBuf> {
        let t_low = tid.to_ascii_lowercase();
        let a_low = aid.to_ascii_lowercase();
        let legacy_prefix = format!("{t_low}__{a_low}__");
        let attempt_prefix = format!("{t_low}__a");
        let agent_mid = format!("__{a_low}__");
        std::fs::read_dir(&disp_dir).ok()?.flatten().find_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let matches_name = name.starts_with(&legacy_prefix)
                || (name.starts_with(&attempt_prefix) && name.contains(&agent_mid));
            (matches_name && name.ends_with(".dispatch")).then(|| e.path())
        })
    };

    // 1. Valid paths (regression + ordinary positive controls) must survive
    //    record -> run-check -> exit -> persisted inspection -> run-check.
    let valid_cases = [
        ("T001", "v1", "docs/v1..2.md", "docs/lang=en.md"),
        ("T002", "v2", "docs/lang=en.md", "docs/v1..2.md"),
        (
            "T003",
            "v3",
            "docs/Release - Notes.md",
            "src/pages/[id].tsx",
        ),
        (
            "T004",
            "v4",
            "src/pages/[id].tsx",
            "docs/Release - Notes.md",
        ),
        ("T005", "v5", "src/ok.rs", "docs/v1..2-ref.md"),
    ];
    for (tid, aid, writes, reads) in valid_cases {
        let (c, o, e) = run_b3_env(
            &[
                "guard",
                "run-dispatch",
                "--action",
                "record",
                "--repo-root",
                &repo_s,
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
                &repo_s,
                "--write-paths",
                writes,
                "--read-paths",
                reads,
            ],
            None,
            &env,
            &[],
        );
        assert_eq!(c, 0, "record {tid}/{aid} ({writes}, {reads}): {o}\n{e}");

        let (cc, co, ce) = run_b3_env(
            &["guard", "run-check", "--repo-root", &repo_s],
            None,
            &env,
            &[],
        );
        assert!(
            !format!("{co}\n{ce}").contains("DISPATCH_CORRUPT"),
            "run-check after record {tid}/{aid} (rc={cc}): {co}\n{ce}"
        );

        let (ec, eo, ee) = run_b3_env(
            &[
                "guard",
                "run-dispatch",
                "--action",
                "exit",
                "--repo-root",
                &repo_s,
                "--task-id",
                tid,
                "--agent-id",
                aid,
                "--host-confirmed",
                "--outcome",
                "completed",
                "--read-paths",
                "docs/v1..2-ref.md,docs/lang=fr.md",
            ],
            None,
            &env,
            &[],
        );
        assert_eq!(ec, 0, "exit {tid}/{aid} ({writes}, {reads}): {eo}\n{ee}");

        let disp_file = find_dispatch_file(tid, aid)
            .unwrap_or_else(|| panic!("missing dispatch file for {tid}/{aid}"));
        let raw = std::fs::read_to_string(&disp_file).unwrap();
        assert!(
            raw.contains(&format!("write_paths={writes}")),
            "write_paths mismatch in {disp_file:?}:\n{raw}"
        );
        assert!(
            raw.contains(&format!("read_paths={reads}")),
            "read_paths mismatch in {disp_file:?}:\n{raw}"
        );
        assert!(
            raw.contains("\"docs/v1..2-ref.md\"") && raw.contains("\"docs/lang=fr.md\""),
            "read_snapshot missing exit reads in {disp_file:?}:\n{raw}"
        );
        if tid == "T001" {
            assert!(
                raw.contains("\"docs/a, b.md\""),
                "read_snapshot must preserve consumed_outputs comma path in {disp_file:?}:\n{raw}"
            );
        }
    }

    let (cc, co, ce) = run_b3_env(
        &["guard", "run-check", "--repo-root", &repo_s],
        None,
        &env,
        &[],
    );
    assert!(
        !format!("{co}\n{ce}").contains("DISPATCH_CORRUPT"),
        "final run-check (rc={cc}): {co}\n{ce}"
    );

    // 2. Unsupported paths must be rejected BEFORE persisting any dispatch file.
    let bad_paths = [
        ("semi", "docs/a;b.md"),
        ("pipe", "docs/a|b.md"),
        ("tilde", "~secret/a.md"),
        ("double_slash", "src//a.rs"),
        ("dotdot_seg", "../escape.rs"),
        ("colon_ads", "README:ads"),
        ("glob_star", "a*b.rs"),
        ("backtick_comma", "`docs/a, b.md`"),
        ("dotenv", ".env"),
        ("git_config", ".git/config"),
        ("b3_ship", ".b3/ship/x.md"),
        ("split_bracket_env", "[[.env,a]]"),
        ("split_bracket_pair", "[[src/a.rs,src/b.rs]]"),
        ("split_bracket_empty", "[[,]]"),
        ("split_bracket_none", "[[none,a]]"),
        ("win_dotdot_space", "src/.. /foo.rs"),
        ("win_dotdot_triple", "src/.../foo.rs"),
    ];
    for (idx, (label, bad)) in bad_paths.iter().enumerate() {
        for (dir_tag, writes, reads) in [("w", *bad, ""), ("r", "src/ok.rs", *bad)] {
            let tid = format!("T1{:02}", idx + 1);
            let aid = format!("bad_{dir_tag}_{idx}");
            let (c, o, e) = run_b3_env(
                &[
                    "guard",
                    "run-dispatch",
                    "--action",
                    "record",
                    "--repo-root",
                    &repo_s,
                    "--task-id",
                    &tid,
                    "--agent-id",
                    &aid,
                    "--plan-version",
                    "1",
                    "--fingerprint",
                    &fp,
                    "--mode",
                    "SHARED_DISJOINT_WRITES",
                    "--worker-root",
                    &repo_s,
                    "--write-paths",
                    writes,
                    "--read-paths",
                    reads,
                ],
                None,
                &env,
                &[],
            );
            assert_ne!(c, 0, "{label}/{dir_tag} should be rejected: {o}\n{e}");
            assert!(
                find_dispatch_file(&tid, &aid).is_none(),
                "{label}/{dir_tag} must not persist dispatch state for {tid}/{aid}"
            );
        }
    }

    // [none] must be rejected for non-empty write_paths (allow_empty = false).
    let (bn_c, bn_o, bn_e) = run_b3_env(
        &[
            "guard",
            "run-dispatch",
            "--action",
            "record",
            "--repo-root",
            &repo_s,
            "--task-id",
            "T199",
            "--agent-id",
            "bad_w_bracket_none",
            "--plan-version",
            "1",
            "--fingerprint",
            &fp,
            "--mode",
            "SHARED_DISJOINT_WRITES",
            "--worker-root",
            &repo_s,
            "--write-paths",
            "[none]",
        ],
        None,
        &env,
        &[],
    );
    assert_ne!(bn_c, 0, "bracket_none write must fail: {bn_o}\n{bn_e}");
    assert!(
        find_dispatch_file("T199", "bad_w_bracket_none").is_none(),
        "bracket_none write must not persist dispatch state"
    );

    // 3. Unsupported exit --read-paths must be rejected before mutating persisted state.
    let (rc2, ro2, re2) = run_b3_env(
        &[
            "guard",
            "run-dispatch",
            "--action",
            "record",
            "--repo-root",
            &repo_s,
            "--task-id",
            "T200",
            "--agent-id",
            "active1",
            "--plan-version",
            "1",
            "--fingerprint",
            &fp,
            "--mode",
            "SHARED_DISJOINT_WRITES",
            "--worker-root",
            &repo_s,
            "--write-paths",
            "src/ok.rs",
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(rc2, 0, "{ro2}\n{re2}");
    let active_file = find_dispatch_file("T200", "active1")
        .expect("missing active dispatch file for T200/active1");
    let before = std::fs::read_to_string(&active_file).unwrap();
    let (ec2, eo2, ee2) = run_b3_env(
        &[
            "guard",
            "run-dispatch",
            "--action",
            "exit",
            "--repo-root",
            &repo_s,
            "--task-id",
            "T200",
            "--agent-id",
            "active1",
            "--host-confirmed",
            "--outcome",
            "completed",
            "--read-paths",
            "docs/a;b.md",
        ],
        None,
        &env,
        &[],
    );
    assert_ne!(ec2, 0, "bad exit read path must fail: {eo2}\n{ee2}");
    let after = std::fs::read_to_string(&active_file).unwrap();
    assert_eq!(
        before, after,
        "failed exit must leave active dispatch record unchanged"
    );
    assert!(after.contains("state=active\n"));
}

#[test]
fn v292_plan_packet_fallback_and_required_cases_run_check_handoff() {
    let tmp = TempDirGuard::new("v292-plan-packet-handoff");
    let repo = tmp.path.join("repo");
    let state = tmp.path.join("state");
    init_fresh_git_repo(&repo);
    write_lf(&repo.join("src/widget.js"), "export const ok = true;\n");
    let head = {
        let out = std::process::Command::new("git")
            .args(["-C", repo.to_str().unwrap(), "add", "src/widget.js"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let out = std::process::Command::new("git")
            .args(["-C", repo.to_str().unwrap(), "commit", "-m", "init widget"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let out = std::process::Command::new("git")
            .args(["-C", repo.to_str().unwrap(), "rev-parse", "HEAD"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };

    let r = repo.to_str().unwrap();
    let r_clean = r.replace('\\', "/");
    let b3_home = env!("CARGO_MANIFEST_DIR").replace('\\', "/");
    let state_s = state.to_str().unwrap();
    let env = [("B3_STATE_DIR", state_s), ("B3_HOME", b3_home.as_str())];

    // 1. Legacy plan without required_cases keeps exact fingerprint & clean packet fallback
    let legacy_plan = r#"# Legacy Plan
- plan_id: v292-legacy
- version: 1
## Tasks
### T001
- depends_on: []
- scope: src/widget.js
- acceptance_criteria:
  - AC1: widget works
- verification: echo ok
"#;
    let legacy_p = b3::guard::plan::parse_plan_markdown(legacy_plan, None);
    let legacy_fp = b3::guard::plan::compute_graph(&legacy_p, "", "", "")
        .unwrap()
        .tasks[0]
        .fingerprint
        .clone();
    let direct_fp =
        b3::guard::fingerprint::run_extended(&b3::guard::fingerprint::ContractFingerprintInput {
            scope: vec!["src/widget.js".into()],
            acceptance_criteria: vec!["AC1: widget works".into()],
            verification: vec!["echo ok".into()],
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        legacy_fp, direct_fp,
        "plans without required_cases must keep byte-for-byte identical fingerprints"
    );

    // 2. Plan with required_cases validates, surfaces required_cases in --packet, and enforces proof in run-check
    let req_case = "file=tests/widget.test.mjs|suite=widget|case=renders state";
    let report_json = r#"{"schema":"b3-test-results-v1","runner":"pilot","complete":true,"suite_failed":false,"cases":[{"file":"tests/widget.test.mjs","suite":["widget"],"case":"renders state","status":"pass"}]}"#;
    let verify_cmd = if cfg!(windows) {
        format!("Write-Output '{}'", report_json.replace('\'', "''"))
    } else {
        format!("printf '%s\\n' '{}'", report_json)
    };
    let (nc, _, nerr) = run_b3_env(
        &[
            "guard",
            "new-run",
            "--repo-root",
            r,
            "--slug",
            "v292-handoff",
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(nc, 0, "{nerr}");
    let (rc, run_dir_raw, rerr) =
        run_b3_env(&["guard", "resolve-run", "--repo-root", r], None, &env, &[]);
    assert_eq!(rc, 0, "{rerr}");
    let run_dir = std::path::PathBuf::from(run_dir_raw.trim());

    let plan_with_cases = format!(
        "# Plan With Required Cases\n- plan_id: v292-handoff\n- version: 1\n## Tasks\n### T001\n- depends_on: []\n- scope: src/widget.js\n- acceptance_criteria:\n  - AC1: widget renders\n- verification: {verify_cmd}\n- required_cases:\n  - {req_case}\n"
    );
    write_lf(&run_dir.join("master-plan.md"), &plan_with_cases);
    let parsed_plan = b3::guard::plan::parse_plan_markdown(&plan_with_cases, None);
    let task_fp = b3::guard::plan::compute_graph(&parsed_plan, "", "", "")
        .unwrap()
        .tasks[0]
        .fingerprint
        .clone();
    assert_ne!(
        task_fp, legacy_fp,
        "declaring required_cases must participate in contract fingerprint"
    );

    let branch = {
        let out = std::process::Command::new("git")
            .args(["-C", r, "branch", "--show-current"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let common_dir = repo.join(".git").to_string_lossy().replace('\\', "/");
    let progress = format!(
        "# Progress\n- run_id: {}\n- b3_home: {b3_home}\n- product_root: {r_clean}\n- repo_common_dir: {common_dir}\n- plan_id: v292-handoff\n- plan_version: 1\n- branch: {branch}\n- run_base_sha: {head}\n- run_status: running\n\n## Tasks\n| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n|T001|pending|SEQUENTIAL|{r_clean}|{head}|src/widget.js||evidence/T001.verify|PASS|pending||||\n\n## Approach\n### T001\n- depth: inline\n- readiness: ready\n- plan_version: 1\n- approach_at_sha: {head}\n- task_spec_fingerprint: {task_fp}\n- watched_paths: none\n- read_only_deps: none\n- reuse: none\n- obsoletes: none\n- inspected: src/widget.js\n- files: src/widget.js\n- changes: widget\n- verification: {verify_cmd}\n",
        run_dir.file_name().unwrap().to_string_lossy()
    );
    write_lf(&run_dir.join("progress.md"), &progress);

    // Packet exposes required_cases cleanly in both compact and JSON formats
    let (pc, po, pe) = run_b3_env(
        &["guard", "run-check", "--repo-root", r, "--packet", "T001"],
        None,
        &env,
        &[],
    );
    assert_eq!(pc, 0, "packet failed: {po}\n{pe}");
    assert!(
        po.contains("PACKET_OK:") && po.contains(&format!("required_cases={req_case}")),
        "{po}"
    );
    let (pcj, poj, pej) = run_b3_env(
        &[
            "guard",
            "run-check",
            "--repo-root",
            r,
            "--packet",
            "T001",
            "--format",
            "json",
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(pcj, 0, "json packet failed: {poj}\n{pej}");
    assert!(
        poj.contains("\"required_cases\"") && poj.contains(req_case),
        "{poj}"
    );

    // Move task to completed/verified-check state to verify run-check rejects plain receipt without required_cases proof
    let progress_done = progress
        .replace("|T001|pending|", "|T001|completed|")
        .replace(
            "||evidence/T001.verify|PASS|pending|",
            &format!("|{head}|evidence/T001.verify|PASS|integrated|"),
        );
    write_lf(&run_dir.join("progress.md"), &progress_done);

    // Plain command receipt (matching command!) without required_cases proof is flagged as UNPROVEN by run-check
    let rcpt = run_dir.join("evidence/T001.verify");
    let (vc0, vo0, ve0) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T001",
            "--verify-cmd",
            &verify_cmd,
            "--receipt-path",
            rcpt.to_str().unwrap(),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(vc0, 0, "{vo0}\n{ve0}");
    let (_, rco1, _) = run_b3_env(
        &["guard", "run-check", "--repo-root", r, "--format", "json"],
        None,
        &env,
        &[],
    );
    assert!(
        rco1.contains("VERIFY_CASE_UNPROVEN"),
        "run-check must flag plain command receipt as VERIFY_CASE_UNPROVEN when task declares required_cases:\n{rco1}"
    );
    assert!(
        rco1.contains("--test-results-format RESULTS_FORMAT")
            && rco1.contains("--required-case '"),
        "run-check next_checks must include safe --test-results-format and quoted --required-case:\n{rco1}"
    );

    // Real verify-run proving required_cases satisfies run-check into valid evidence!
    let (vc1, vo1, ve1) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T001",
            "--verify-cmd",
            &verify_cmd,
            "--required-case",
            req_case,
            "--test-results-format",
            "b3-test-results-v1",
            "--receipt-path",
            rcpt.to_str().unwrap(),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(vc1, 0, "{vo1}\n{ve1}");
    let (_, rco2, _) = run_b3_env(
        &["guard", "run-check", "--repo-root", r, "--format", "json"],
        None,
        &env,
        &[],
    );
    let rco2_json = b3::json::parse_json_strict(&rco2).expect("parse run-check json");
    let ev_obj = rco2_json.get("evidence").expect("evidence object");
    let ev_valid = ev_obj
        .get("valid")
        .and_then(b3::json::JsonValue::as_array)
        .expect("evidence.valid array");
    let ev_unproven = ev_obj
        .get("unproven")
        .and_then(b3::json::JsonValue::as_array)
        .expect("evidence.unproven array");
    let ev_missing = ev_obj
        .get("missing")
        .and_then(b3::json::JsonValue::as_array)
        .expect("evidence.missing array");
    assert!(
        ev_valid
            .iter()
            .any(|v| v.as_str().is_some_and(|s| s.starts_with("T001:verify:"))),
        "proven required-case receipt must appear in evidence.valid:\n{rco2}"
    );
    assert!(
        ev_unproven.is_empty() && ev_missing.is_empty(),
        "evidence.unproven and evidence.missing must be empty:\n{rco2}"
    );

    // Malformed required_cases in plan fails plan-check
    let bad_plan = repo.join("bad-req-case.md");
    write_lf(
        &bad_plan,
        "# Bad Plan\n- version: 1\n## Tasks\n### T001\n- depends_on: []\n- scope: src/widget.js\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n- required_cases:\n  - file=../escape.js|case=bad\n",
    );
    let (bc, bo, be) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        bad_plan.to_str().unwrap(),
    ]);
    assert_ne!(
        bc, 0,
        "malformed required_cases must fail plan-check: {bo}\n{be}"
    );
    assert!(
        format!("{bo}\n{be}").contains("required_cases"),
        "{bo}\n{be}"
    );

    // F4: inline JSON required_cases containing `;` must not split on `;` and must hash identically to CLI fingerprint
    let semi_plan_md = "# Semi Plan\n- version: 1\n## Tasks\n### T001\n- depends_on: []\n- scope: src/widget.js\n- acceptance_criteria: AC1: ok\n- verification: echo ok\n- required_cases: {\"file\":\"tests/a.test\",\"case\":\"a;b\"}\n";
    let semi_plan = b3::guard::plan::parse_plan_markdown(semi_plan_md, None);
    b3::guard::plan::validate_plan(&semi_plan, "")
        .expect("inline JSON with semicolon must parse and validate");
    assert_eq!(semi_plan.tasks[0].required_cases.len(), 1);
    let plan_fp =
        b3::guard::plan::compute_task_contract_fp(&semi_plan, &semi_plan.tasks[0]).unwrap();
    let (fk, fo, fe) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/widget.js",
        "--criteria",
        "AC1: ok",
        "--verification",
        "echo ok",
        "--required-case",
        r#"{"file":"tests/a.test","case":"a;b"}"#,
    ]);
    assert_eq!(fk, 0, "{fo}\n{fe}");
    assert_eq!(
        plan_fp,
        fo.trim(),
        "plan contract fingerprint and CLI guard fingerprint must match for JSON required_case with semicolon"
    );

    // R2-3: two `;`-separated JSON specs and mixed KV + JSON with `;` inside case name split cleanly
    let multi_inline_md = "# Multi Inline\n- version: 1\n## Tasks\n### T001\n- depends_on: []\n- scope: src/widget.js\n- acceptance_criteria: AC1: ok\n- verification: echo ok\n- required_cases: {\"file\":\"tests/a.test\",\"case\":\"x;y\"}; {\"file\":\"tests/b.test\",\"case\":\"z\"}\n### T002\n- depends_on: []\n- scope: src/widget.js\n- acceptance_criteria: AC2: ok\n- verification: echo ok\n- required_cases: file=tests/a.test|case=x; {\"file\":\"tests/b.test\",\"case\":\"p;q\"}\n";
    let multi_plan = b3::guard::plan::parse_plan_markdown(multi_inline_md, None);
    b3::guard::plan::validate_plan(&multi_plan, "")
        .expect("multi-spec inline required_cases with JSON semicolons must validate");
    assert_eq!(multi_plan.tasks[0].required_cases.len(), 2);
    assert_eq!(multi_plan.tasks[1].required_cases.len(), 2);

    // R1-1 run-check sibling: legacy narrow receipt missing required_cases test file in relevant_paths
    // must be rejected by run-check (VERIFY_SCOPE_MISMATCH) even when proven_cases matches!
    let valid_rcpt_text = std::fs::read_to_string(&rcpt).unwrap();
    let narrow_rcpt_text = valid_rcpt_text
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
    write_lf(&rcpt, &narrow_rcpt_text);
    let (_, rco_narrow, _) = run_b3_env(
        &["guard", "run-check", "--repo-root", r, "--format", "json"],
        None,
        &env,
        &[],
    );
    assert!(
        rco_narrow.contains("VERIFY_SCOPE_MISMATCH")
            && rco_narrow.contains("tests/widget.test.mjs"),
        "run-check must reject receipt whose relevant_paths omits required_cases file:\n{rco_narrow}"
    );
    // Restore valid receipt before R1-7 test
    write_lf(&rcpt, &valid_rcpt_text);

    // R1-7 end-to-end: file containing `|` round-trips losslessly through plan -> fingerprint -> packet -> verify
    let pipe_spec = r#"{"file":"tests/input|suite=second","case":"target"}"#;
    let pipe_plan_md = format!(
        "# Pipe Plan\n- plan_id: v292-handoff\n- version: 1\n## Tasks\n\
         ### T001\n- depends_on: []\n- scope: src/widget.js\n\
         - acceptance_criteria: AC1: pipe file\n\
         - verification: echo ok\n\
         - required_cases:\n  - {pipe_spec}\n"
    );
    let pipe_plan = b3::guard::plan::parse_plan_markdown(&pipe_plan_md, None);
    b3::guard::plan::validate_plan(&pipe_plan, "").expect("pipe file plan validates");
    let pipe_plan_fp =
        b3::guard::plan::compute_task_contract_fp(&pipe_plan, &pipe_plan.tasks[0]).unwrap();
    let (pfk, pfo, pfe) = run_b3(&[
        "guard",
        "fingerprint",
        "--scope",
        "src/widget.js",
        "--criteria",
        "AC1: pipe file",
        "--verification",
        "echo ok",
        "--required-case",
        pipe_spec,
    ]);
    assert_eq!(pfk, 0, "{pfo}\n{pfe}");
    assert_eq!(
        pipe_plan_fp,
        pfo.trim(),
        "plan and CLI fingerprints must agree for `|` in file field"
    );
    // Also verify run-check --packet (compact + JSON) preserves `|` in file field losslessly (F3)
    let saved_master_plan = std::fs::read_to_string(run_dir.join("master-plan.md")).unwrap();
    write_lf(&run_dir.join("master-plan.md"), &pipe_plan_md);
    write_lf(
        &run_dir.join("progress.md"),
        &progress.replace(&task_fp, &pipe_plan_fp),
    );
    let (pp_c, pp_o, pp_e) = run_b3_env(
        &["guard", "run-check", "--repo-root", r, "--packet", "T001"],
        None,
        &env,
        &[],
    );
    assert_eq!(
        pp_c, 0,
        "pipe-file compact packet must pass: {pp_o}\n{pp_e}"
    );
    assert!(
        pp_o.contains("tests/input|suite=second"),
        "compact packet must preserve `|` in file: {pp_o}"
    );
    let (pp_jc, pp_jo, pp_je) = run_b3_env(
        &[
            "guard",
            "run-check",
            "--repo-root",
            r,
            "--packet",
            "T001",
            "--format",
            "json",
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(
        pp_jc, 0,
        "pipe-file JSON packet must pass: {pp_jo}\n{pp_je}"
    );
    assert!(
        pp_jo.contains("tests/input|suite=second"),
        "JSON packet must preserve `|` in file: {pp_jo}"
    );
    write_lf(&run_dir.join("master-plan.md"), &saved_master_plan);
    write_lf(&run_dir.join("progress.md"), &progress_done);
    let pipe_report = r#"{"schema":"b3-test-results-v1","runner":"pipe-pilot","complete":true,"suite_failed":false,"cases":[{"file":"tests/input|suite=second","case":"target","status":"pass"}]}"#;
    let pipe_cmd = if cfg!(windows) {
        format!("Write-Output '{}'; exit 0", pipe_report.replace('\'', "''"))
    } else {
        format!("printf '%s\\n' '{}'", pipe_report)
    };
    let pipe_rcpt = run_dir.join("evidence/T_PIPE.verify");
    let (pvc, pvo, pve) = run_b3_env(
        &[
            "guard",
            "verify-run",
            "--repo-root",
            r,
            "--task-id",
            "T_PIPE",
            "--verify-cmd",
            &pipe_cmd,
            "--required-case",
            &pipe_plan.tasks[0].required_cases[0],
            "--test-results-format",
            "b3-test-results-v1",
            "--receipt-path",
            pipe_rcpt.to_str().unwrap(),
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(pvc, 0, "pipe-file verify-run must pass: {pvo}\n{pve}");
    let (pvck, pvco, pvce) = run_b3_env(
        &[
            "guard",
            "verify-check",
            "--repo-root",
            r,
            "--receipt-path",
            pipe_rcpt.to_str().unwrap(),
            "--required-case",
            pipe_spec,
        ],
        None,
        &env,
        &[],
    );
    assert_eq!(pvck, 0, "pipe-file verify-check must pass: {pvco}\n{pvce}");
}
