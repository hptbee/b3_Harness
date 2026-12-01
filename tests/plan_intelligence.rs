//! End-to-end regression tests for `b3 guard plan-check`, extended `b3 guard fingerprint`,
//! and `check-wave` admission integration across Ship and Research Ship plans.

mod common;

use common::{create_dir_link, init_fresh_git_repo, run_b3, write_lf, TempDirGuard};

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
        fo.contains("task|T001|") && fo.contains("|trans_deps=T002,T003,T004|unlocks=3|"),
        "{fo}"
    );
    assert!(
        fo.contains("task|T004|")
            && fo.contains("|prereqs=T002,T003|trans_prereqs=T001,T002,T003|"),
        "{fo}"
    );

    // Admit independent ready tasks T001 & T005 via check-wave
    let (ac, ao, ae) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        fan_md.to_str().unwrap(),
        "--admit",
    ]);
    assert_eq!(ac, 0, "{ao}\n{ae}");
    assert!(
        ao.contains("wave|1|PARALLEL|agents=2|tasks=T001,T005"),
        "{ao}"
    );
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

    // Active worker on T001 with output_ready unlocks T003 cleanly via --admit + --active-specs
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
        "--admit",
        "--active-specs",
        "T001=src/base.rs",
    ]);
    assert_eq!(c_act, 0, "{o_act}\n{e_act}");
    assert!(o_act.contains("eligible=T003"), "{o_act}");
    assert!(o_act.contains("admitted_tasks=T003"), "{o_act}");

    // check-wave continuous partial deferral (exit 0) + full conflict (exit 2) propagated cleanly
    let (c_part, o_part, e_part) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        stage_md.to_str().unwrap(),
        "--completed-tasks",
        "T001",
        "--verified-outputs",
        "T001=integrated",
        "--admit",
        "--active-specs",
        "T999=src/int.rs",
    ]);
    assert_eq!(c_part, 0, "{o_part}\n{e_part}");
    assert!(o_part.contains("deferred_tasks=T002"), "{o_part}");
    assert!(o_part.contains("admitted_tasks=T003"), "{o_part}");

    let (c_conf, o_conf, e_conf) = run_b3(&[
        "guard",
        "plan-check",
        "--repo-root",
        r,
        "--plan-path",
        stage_md.to_str().unwrap(),
        "--completed-tasks",
        "T001",
        "--verified-outputs",
        "T001=integrated",
        "--admit",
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
        rso.contains("invalidated|U002|kind=direct|stage=D|"),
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
        "--max-concurrency",
        "99",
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
        r#"# Research Plan: Stage G on Research Only
- version: 1

### U001
- depends_on: []
- claims: C001
- owned_files: docs/u1.md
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

    // Claim-to-unit consumer propagation via --changed-tasks U001 + admit filtering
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
        "--admit",
    ]);
    assert_eq!(c_ct, 0, "{o_ct}\n{e_ct}");
    assert!(o_ct.contains("invalidated|U001|kind=direct|"), "{o_ct}");
    assert!(o_ct.contains("invalidated|U002|kind=consumer|"), "{o_ct}");
    assert!(o_ct.contains("unaffected=U003"), "{o_ct}");
    assert!(o_ct.contains("tasks=U003"), "{o_ct}");
    assert!(
        o_ct.contains("WAVE_OK: disjoint (1 tasks, 1 paths)"),
        "{o_ct}"
    );

    // Directory prefix overlap via --changed-paths src/dir/nested.rs + admit blocked when U001 invalidated and U003 completed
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
        "--admit",
    ]);
    assert_eq!(c_dir, 2, "{o_dir}\n{e_dir}");
    assert!(o_dir.contains("invalidated|U001|kind=direct|"), "{o_dir}");
    assert!(o_dir.contains("invalidated|U002|kind=consumer|"), "{o_dir}");
    assert!(
        o_dir.contains("admission=BLOCKED_BY_INVALIDATION"),
        "{o_dir}"
    );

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
