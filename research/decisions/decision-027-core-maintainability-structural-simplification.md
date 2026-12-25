# Decision 027: Core Maintainability & Structural Simplification

**Date:** 2026-12-25

**Baseline:** `origin/main` at `cf763b55d31b989d4d7d26a3d9cc40db5e27faf1` (v2.9.4 package).

**Status:** ADAPT (proposed v2.9.6 maintenance track; documentation and static assessment only, subject to owner review).

## Context and historical decision

[PR #114 (v2.9.3 PR E)](https://github.com/hptbee/b3_Harness/pull/114), merged at [`c011c4ccb66f1933a50e02180b582a9a38eb276e`](https://github.com/hptbee/b3_Harness/commit/c011c4ccb66f1933a50e02180b582a9a38eb276e), chose focused invocation-scoped helpers and borrowing over a speculative generic RunContext. It improved parse-once evaluation, subprocess and read deduplication, and introduced `PreparedPlanGraph`, `RunVerifyPreload` and `PlanContractContext` without changing public CLI/state contracts or adding dependencies. Broad submodule splitting was deferred to avoid file churn under [simplest-correct](../../rules/simplest-correct.md). Its reported Windows performance and regression evidence belongs to that PR's final HEAD, not this baseline.

Preserve that historical decision. A maintenance audit is now useful before the full integrated audit because several core entry points combine complex validation, lifecycle and policy responsibilities; repeated maintenance and independent review may become harder as unrelated behavior is concentrated in the same files. The observed structure is reason to investigate, not proof that smaller modules, lower tokens or faster execution will result. This is an internal engineering decision, separate from the [capability and validation assessment](decision-026-capability-assessment-validation-and-deferred-work.md).

## Static baseline observations

Measured logical source lines (including comments, blanks, and inline tests) from `git show HEAD:<path>` at the baseline; these are not production-only LOC, complexity scores or targets. Declaration locations and parameter counts below are direct source observations, not completed behavioral tests.

| Candidate | Lines | Responsibilities / observed audit cue |
| --- | ---: | --- |
| [ledger.rs](../../src/guard/ledger.rs) | 7,323 | `run` (line 4031, 24 parameters) dispatches init/update/check; parsing, ownership, blockers, specialist/cross-unit evidence and ledger transitions coexist. Review boundary and parameter cohesion are audit candidates. |
| [verify.rs](../../src/guard/verify.rs) | 14,385 | `verify_run_with_options_with_cfg_reader_and_cases` (line 7224, 12 parameters), receipt validation and provenance, tree/config fingerprints, path/log ownership, execution and reuse share one module. Identify cohesive phases without splitting required atomic validation or duplicating checks. |
| [runs.rs](../../src/guard/runs.rs) | 9,109 | `run_dispatch` (line 1949), `run_check` (line 7502), repo-wide active ownership and dispatch/recovery helpers. Examine boundaries between admission, snapshot/evaluation, acceptance/reconciliation and state writes. Existing typed options and parse-once helpers should be reused first. |
| [plan.rs](../../src/guard/plan.rs) | 5,684 | `parse_plan_markdown` (line 774), contract/traceability validation (line 2659), graph/fingerprint invalidation (line 4259). Preserve prepared graph optimization; look for separable parsing/validation and traversal responsibilities. |
| [config.rs](../../src/config.rs) | 3,881 | `run_config_cli` (line 2906, 23 parameters), config resolution/precedence, typed values and model routing. Consider grouping CLI action inputs or separating concerns only when behavior and lifetime boundaries are clear. |
| [run_intelligence.rs](../../tests/run_intelligence.rs) | 22,119 | Many scenarios for resume, dispatch, ownership, packet evidence, recovery, and common plan/progress helper builders. Consider scenario grouping and shared fixtures while retaining assertion-level coverage. |
| [review_convergence_acceptance.rs](../../tests/review_convergence_acceptance.rs) | 15,004 | Snapshot/target identity, Bugbot modes and reuse, verification/PR lifecycle, ledger readiness and convergence fixtures. Audit discoverability and overlapping setup separately from distinct failure conditions. |
| [guard_security_and_behavior.rs](../../tests/guard_security_and_behavior.rs) | 12,939 | Multiple verification, path containment, snapshot, precommit and shared contract regressions; preserve unique adversarial witnesses across any reorganization. |
| [adapters_and_hosts.rs](../../tests/adapters_and_hosts.rs), [plan_intelligence.rs](../../tests/plan_intelligence.rs) | 6,665 / 6,243 | Host lifecycle/installation and plan graph/contract/claim/invalidation scenarios respectively; consider only if the audit supports a cohesive improvement. |

The largest files are useful starting locations, not refactoring mandates. Next audit should trace oversized functions/parameter lists, nesting/control flow, mixed responsibilities and lifecycle ownership, repeated conditionals and domain validation, coupling/implicit dependencies, repeated parsing/filesystem/subprocess operations, inconsistent errors/transitions, needless indirection, test organization and fixture duplication, change locality and review ownership, and impact/regression difficulty. Assess repeated-agent context loading through representative maintenance tasks; no token or maintainability improvement is claimed yet. Inspect other modules if evidence points to them.

## Decision and candidate work

Extend the existing proposed v2.9.6 milestone with a dedicated maintenance track before v2.9.7 integrated audit; keep Host Integration & Developer Experience and all release gates. No new version or mandatory PR count. The [roadmap](../../docs/roadmap.md) remains the authority for scope and ordering.

| Work package | Candidate objective |
| --- | --- |
| A | Complexity/ownership map, baseline coverage and targeted characterization tests where behavior is insufficiently specified; identify concrete issues before altering structure. |
| B | Review ledger and review lifecycle: simplify cohesive validation, transitions and boundaries; consider typed grouping of excessive arguments. |
| C | Verification engine: separate justified receipt validation, execution, freshness, fingerprinting and reuse concerns; preserve ordering, locking and verification identity. |
| D | Run lifecycle: simplify admission/dispatch, recovery, reconciliation and state ownership; retain isolated ownership and typed transition contracts. |
| E | Planning/configuration: simplify parsing, traceability, invalidation and config/CLI routing where evidence demonstrates benefit. |
| F | Test organization: improve responsibility grouping, fixture discoverability and genuinely duplicated coverage without dropping unique failure witnesses or weakening assertions. |
| G | Integrated regression and maintainability review: verify changed boundaries, equivalence and evidence; reject newly introduced unnecessary complexity or perf regressions. |

This sequence is indicative. Consolidate, reorder or skip by evidence. Every change must be small enough to review independently, behavior-preserving, reversible and separated from unrelated features. Improve cohesion and change locality; prefer focused functions, typed inputs, modules or consolidation of truly duplicated logic only when they clarify ownership or correctness. Maintain one authoritative implementation of invariants. Preserve performance and use existing helper types. If there is no justified structural improvement, retain the implementation and record the rationale.

## Acceptance and validation

Before/after behavioral evidence is required for affected surfaces; no numerical LOC, function-size, module-count or speculative coverage targets. Preserve:

- CLI commands, arguments, observable behavior, exit codes and machine-readable outputs.
- Persisted run state and schema/serialization compatibility, receipt identity and freshness, ledger correctness and independent review requirements.
- Authorization, governance/merge policy, dispatch ownership, concurrency/worktree isolation, retry, failure recovery, rollback and resume.
- Supported platforms, Rust core with zero external dependencies, host-neutral architecture and unchanged default context budgets.

Use focused characterization and existing regressions for each package, then assess behavioral equivalence, cross-module integration, state transitions, evidence ownership/freshness, serialization, concurrency/failure recovery, authorization/review gates and coverage in v2.9.7. Compare runtime overhead when relevant; measure complexity/responsibility, duplicated logic, change locality, dependencies, test ownership/discoverability and context required by representative maintenance tasks when practicable. Static file bytes are not billed token counts. Report unavailable measurements as UNKNOWN; never claim performance or maintainability improvements without evidence.

## Non-goals and consequences

No mechanical splitting, arbitrary file/function LOC ceilings, mandatory module counts, one-function-per-file fragmentation, speculative managers/services/factories, public interfaces without need, new runtime subsystems or refactoring-only dependencies. Do not force change just to complete a package, or remove unique tests to make a refactor easier. Keep v3.0 scope and release readiness based on correctness and blockers, not a refactoring quota. No source, tests, runtime instructions, version, configuration, CI or dependency changes are made by this decision. The audit may conclude that an existing structure is simplest and correct; no refactoring in that case.
