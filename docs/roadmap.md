# B3 Harness roadmap

**Current baseline (2026-12-27):** [`v2.9.5`](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.5) is published at `4d7d16e40e8de52fbcbfa4e5e7caa78927af77b5`; Windows x64 prebuilt plus checksum, Linux/macOS source build. v2.9.4 included v2.9.3 PRs A-E and pre-v3.0 integration hardening (#115). The initial [Antigravity pilot](../research/validation/v2-9-4-antigravity-pilot-results.md) is documented on `main` (#116); full-lifecycle and controlled efficiency evidence remain incomplete. Use [`CHANGELOG.md`](../CHANGELOG.md) for shipped release history and [`system-lifecycle.md`](system-lifecycle.md) for current component maturity.

## North star

Deliver more changes that pass independent checks on the first attempt while reducing **total cost per verified result** (implementation, review, fixes, re-verification, integration, and human intervention).

Keep the [architecture](architecture.md) host-neutral: the host runs the model and tools; Rust `b3` enforces deterministic contracts, permissions, and evidence. Preserve zero-Git paths, the dependency-free runtime, and thin adapters. Reuse existing commands, roles, and on-demand guidance before expanding the catalog.

## Path to v3.0 Stable

The active [v2.9.6 quality and reliability plan](https://github.com/hptbee/b3_Harness/blob/d6faa6ff428cb006b0d0f78a7163216d91173150/research/validation/v2-9-6-master-plan.md) prioritizes first-pass correctness, fewer escaped defects and fewer unnecessary review rounds. That plan sets the scope for this release. Carry any outstanding host, CI and maintenance checks forward to the integrated audit. Deferred checks remain unverified.

```mermaid
flowchart TD
    Done["v2.9.4 released: core reliability + integration hardening"] --> Field["Field validation on frozen baseline"]
    Field --> Tune["v2.9.5 released: Adaptive Execution & Context Efficiency"]
    Tune --> Hosts["v2.9.6: Quality, Review Effectiveness & Host Integration"]
    Hosts --> Audit["v2.9.7: Full Audit & Real-World Validation"]
    Audit --> Prevent["Fix root causes and test for recurrence"]
    Prevent --> Cost["v2.9.8: Execution efficiency"]
    Cost --> Evaluate["v2.9.9: Harness self-evaluation"]
    Evaluate --> RC["v3.0 Release Candidate"]
    RC --> Q{"Release evidence complete?"}
    Q -->|Yes| S["v3.0 Stable"]
    Q -->|No| Fix["Stay on 2.x and close gaps"]
    Fix --> Audit
```

For each version, intermediate PRs target its release branch. One cumulative release PR targets `main`. The owner retains the final merge, tag and publication decisions.

### Completed on `main` (v2.9.1 – v2.9.4)

| Delivered | Scope |
| --- | --- |
| **v2.9.1** (#104, `decision-023`) | Read-only `b3-planner`, deterministic `plan-check` traceability/contract/placeholder validation, `run-check` readiness guards, pre-review implementation convergence |
| **v2.9.2** (#106 `decision-024`, #107 `decision-025`) | Shared `build-method.md`, structured required-case proof (`src/guard/test_proof.rs`), paired pilot fixtures (`tests/fixtures/v292/paired-pilot/`), domain skill effectiveness & activation precision (`-48 B` always-on) |
| **v2.9.3 PRs A–E** (#108–#112, #114) | **PR A** (#108) reliability test foundation (`tests/reliability/`); **PR B** (#109) unified evidence lifecycle & dispatch attempt identity; **PR B.1** (#110) minimal sufficient change guidance; **PR C** (#111) centralized typed lifecycle transitions; **PR D** (#112) unified canonical contracts & serialization; **PR E** (#114) parse-once `PreparedPlanGraph`, `RunVerifyPreload`, and `PlanContractContext` optimizations (broad submodule splits of `runs.rs`/`plan.rs`/`verify.rs` explicitly deferred under `simplest-correct` to avoid unnecessary file churn while preserving the 20-module guard layout) |
| **v2.9.4** (#113, #115 and release follow-up; includes v2.9.3 work above) | Documentation simplification, cross-layer verification and reuse freshness, wave/ledger recovery, workflow and host-adapter parity, hook-install preflight, CI/release hardening. Windows release checks passed; Linux/macOS release binaries and live host runtime checks were not verified by the release. |
| **Initial field evidence** (#116, post-release) | Six Antigravity implementation attempts: Native 2/3 vs B3 3/3 hidden-graded task passes on captured candidates. See the [pilot report](../research/validation/v2-9-4-antigravity-pilot-results.md) for limitations; this is not a completed Ship lifecycle or a controlled efficiency comparison. |

### Quality and field validation through v2.9.7

The remaining version labels `v2.9.6`–`v2.9.7` below are a proposed split of the remaining adaptive execution, stabilization and validation work, not approved release commitments. The owner may consolidate them or skip a separate minor release if its work is already complete. Field validation starts now and continues throughout; only confirmed gaps justify implementation changes. No new subsystem is required to fill a version.

#### Field validation — historical v2.9.4 pilot and current v2.9.5 baseline

- Keep the released binary and starting repository SHAs fixed for comparisons; use existing small fixtures as smoke checks and representative multi-module product tasks (UI/React/TypeScript, API/data contracts, concurrency and recovery) for field validation.
- The initial Antigravity pilot found a missed cancellation requirement in one Native candidate. B3 stopped before independent review on all three tasks; two Native pre-review snapshots were unavailable. Actual subagent model/effort, runtime tokens, billed cost and comparable end-to-end duration remain `UNKNOWN`. Do not infer speedup or general quality gains from these counts.
- For a targeted comparison, match host/model/effort, prompt intent, starter SHA, budgets and independent hidden acceptance checks; isolate workspaces and state roots, repeat pairs, and capture the [A / B / C observation boundaries](evaluation.md#v291-observation-boundary-quality-protocol-a--b--c) plus finalization. Separate active execution, operator waits and overlap; account for Plan, Build, Review, Fix, Verify, integration and human intervention. Report unavailable fields as `UNKNOWN`, never zero.
- Prioritize two existing [paired-pilot manifest specifications](../tests/fixtures/v292/paired-pilot/README.md): **P07** (serialized API response envelope, wire JSON keys, content type, status/error compatibility and no internal information leaks) and **P12** (actual producer-to-consumer wiring, shared contracts, worker LOCAL receipts vs Parent integrated checks, required-case propagation and ownership/completion of `pending_shared_checks`). Independently passing components are not proof of a passing integration. Both are manifest-only specifications for future live trials; neither is an executable offline replay fixture or a completed live trial. The existing P05/P08 replay controls remain unchanged.
- Use the results to distinguish deterministic CLI overhead, host orchestration overhead, repeated context and review/fix work before selecting optimizations. Live workflow validation is expected; **benchmarking remains optional**, with no benchmark framework, dashboard or campaign required.

#### v2.9.5 — Adaptive Execution & Context Efficiency

- **[Published on 2026-12-27](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.5), Windows x64 prebuilt only; Linux/macOS build from source:** integrated historical v2.9.5 **T001** ([#123](https://github.com/hptbee/b3_Harness/pull/123) `bf31a9c`, same immutable snapshot ledger hash reuse), **T002** ([#124](https://github.com/hptbee/b3_Harness/pull/124) `6321ddc`, route ownership, adaptive execution, brief reuse/freshness and authorization preservation), and **T014** ([#125](https://github.com/hptbee/b3_Harness/pull/125) `b099771`, review charge accounting, manual capacity advisory and exact-cap/exhaustion guidance).
- **Research closure and deferred optimizations:** see [decision-028](../research/decisions/decision-028-v2-9-5-research-closure-and-deferred-optimizations.md) for canonical Windows synthetic experiment dispositions (historical v2.9.5 task IDs) — **T004** (deferred from production as a conditional v2.9.6+ candidate), **T005** (high-priority conditional v2.9.6 optimization candidate gated on observation/freshness contract clarity), and other deferred and closed research items (`T003`, `T006`–`T012`, and T014 native budget advisory deferred; `T013` closed as intentional compatibility and layered enforcement).
- **Acceptance:** relevant routing, freshness, permission and review regressions pass; no weaker evidence or false `PASS`, no speculative abstraction or default-context growth. Live host efficiency and lifecycle-wide speedups remain `UNKNOWN / NOT_VERIFIED` until substantiated with matched measurements of verified outcomes and total lifecycle cost.

#### v2.9.6 — Quality, Review Effectiveness & Host Integration

- Exercise existing thin adapters and native orchestration on Cursor, Codex, Claude Code and Antigravity; verify actual command/skill discovery, dispatch and review isolation, hook support, context handoffs and recovery. Prefer native capabilities over duplicated orchestration; no new external runtime API.
- Confirm remote [CI](ci-architecture.md) on the candidate SHA across Windows, Linux and macOS, including Rust 1.75 MSRV. Exercise install, sync, upgrade, recovery and hook-conflict paths; document supported capabilities and host-owned or unsupported limitations explicitly.
- **Acceptance:** supported host/platform paths have reproducible evidence, docs and adapter contracts agree, and unexecuted checks remain `NOT_VERIFIED` rather than inferred from static wiring.

##### Core Maintainability & Structural Simplification

Before the v2.9.7 audit, revisit the structural complexity of the ledger, verification, run, plan and configuration modules and responsibility-heavy integration tests. Respect the v2.9.3 PR E deferral of broad splitting; file size alone is not evidence to refactor. Audit control flow, parameter cohesion, ownership, duplicated rules, coupling, repeated I/O or parsing, error/transitions, test discoverability, change locality and review/context cost. See [decision-027](../research/decisions/decision-027-core-maintainability-structural-simplification.md) for pinned observations and rationale.

- Indicative work packages (consolidate, reorder or skip based on findings): A. Complexity/coverage and responsibility audit; B. Review ledger/lifecycle; C. Verification receipt validation, execution, freshness, fingerprints and reuse; D. Run admission, dispatch, recovery, reconciliation and ownership; E. Planning/configuration; F. Test organization and genuinely duplicate fixtures/coverage; G. Integrated regression and maintainability review.
- Prefer focused functions/modules and cohesive typed inputs only where justified, single-authority invariant logic, better change locality and test discoverability, preserving existing performance. Each change is independently reviewable, behavior-preserving, reversible and separated from unrelated features. No arbitrary LOC/module targets, mechanical splitting, speculative layers, new dependencies/subsystems or default context growth; retain modules that have no justified improvement.
- **Maintenance acceptance:** before/after behavioral evidence preserves CLI/exit/output contracts, persisted schemas, verification identities/freshness, ledger and independent review, permissions/governance/merge policy, ownership/concurrency/worktree isolation, recovery/retry/rollback/resume, cross-platform support, dependency-free Rust and host-neutral architecture. Assess actual complexity, duplication, locality, dependencies, tests, runtime overhead and representative task context where relevant; do not weaken or remove unique regression coverage or claim unmeasured gains.

#### v2.9.7 — Root Cause & Recurrence Prevention

Use the full audit to find out why a defect returned and which change would prevent it across all affected paths.

1. Compare findings across tasks and PRs using the [review convergence criteria](../review-loop/convergence.md). Match the violated invariant, trigger conditions and root cause. Group duplicate reports of one incident. Distinguish an incomplete fix from a regression after a verified fix.
2. Investigate related entry points on the second independent occurrence, or immediately for a severe defect. Fix confirmed defects as they arise. Keep product-specific fixes in the product repository and follow the [lesson review process](system-lifecycle.md) for reusable changes.
3. Prefer one authoritative implementation that rules out the invalid state. Where that is impractical, make the failure observable with a type, lint rule or existing guard. Add regression coverage and reserve written guidance for decisions that still need judgment.
4. Reproduce the original failure, replay the same case after the fix and check a valid alternative. For example, if a review requirement disappears from one entry point, the check should catch that omission while still accepting a genuinely low-risk change.

For each fix, link the failing and passing cases to the revisions tested and identify any untested paths. Report recurrences per comparable opportunity after a verified fix. When the number of opportunities is unknown, give counts only.

##### Full audit and real-world validation

- Audit any completed v2.9.6 maintenance work for behavioral equivalence, cross-module integration, state-transition parity, evidence ownership/freshness, serialization/compatibility, concurrent execution and recovery, authorization/review gates, regression coverage, unnecessary new abstractions and relevant performance regressions. Release readiness depends on correctness and resolved blockers, not arbitrary refactoring targets.
- Re-audit cross-layer identity, paths, evidence ownership/freshness, dispatch, review ledger, merge-policy and failure recovery across the integrated changes since v2.9.1. Rerun full lifecycle regressions on the candidate SHA; remediate confirmed root causes and sibling paths.
- Extend the existing cross-component audit across APIs, FE/BE, services, shared libraries, events and data boundaries. Exercise serialization, nullability, DTO, error/status-code drift, misleading mocks, unchanged consumers, missing wiring, contract changes and rollback, parallel work on incompatible contract revisions, and stale or incomplete integration evidence. Reuse current planning, Build convergence, verification and cross-unit review rather than adding a dedicated Integration Agent or mandatory FE/BE checkpoint.
- Exercise authorization freshness through material replanning/scope expansion, newly destructive actions, wrong operation or revision, changed PR HEAD, interrupted governance changes and revised research/editorial content. Distinguish user authorization, human approval, independent technical review, verification evidence, PR mutation, merge authorization and editorial authority. Stale decisions must not authorize materially different work; unrelated harmless changes should not force reapproval. Validate existing controls before considering a new mechanism.
- Complete representative product-repo workflows across the supported hosts; distinguish local results, remote CI and live observations. Use targeted paired comparisons where needed to validate an optimization or quantify a claim, not to mandate a benchmark campaign.
- **Evaluation hypotheses (pending live measurement, NOT claimed results):** `>= 85%` first-pass acceptance; relative to baseline, `50%` fewer pre-review defects, `70%` fewer high/critical defects, `70%` fewer missed requirements, `60%` fewer missed edge cases, `40%` fewer review/fix tokens, `30%` fewer total tokens, and `< 5%` extra elapsed time on small low-risk tasks. Missing measurements remain `UNKNOWN / NOT_VERIFIED`.
- **Acceptance:** required regression, platform and live workflow checks pass for the documented support scope; known blockers and false `PASS` outcomes are resolved. Report residual limitations and optional efficiency measurements honestly; a missing optional benchmark alone is not a release blocker.

### Proposed follow-up milestones

#### v2.9.8 — Execution Efficiency

Start with the largest measured source of repeated work. Divide the cost of all attempts, including retries and failures, by the number of independently verified results. If none pass, report the total cost and zero completions. Leave the ratio undefined.

- Compare matched tasks using the [evaluation protocol](evaluation.md). Separate active work, human intervention and wait time. Count redundant dispatches, repeated context reads, verification reruns and valid evidence reuse. Report billed tokens and cost only when observed.
- Remove unnecessary work first. Move repeatable checks into existing CLI paths where measurements justify the change. Use filtered events where the host supports them and compact handoffs for fresh reviewers.
- Test both reuse and invalidation. An unchanged scope with valid evidence can avoid duplicate checks. A changed contract, stale revision or affected dependency must trigger the required reassessment.

Retain a change only when matched runs show a benefit and preserve defect detection, coverage, evidence freshness, authorization and independent review. In [the v2.9.6 cache experiment](https://github.com/hptbee/b3_Harness/pull/137), the prototype ran faster on stable inputs but accepted stale results under simulated faults. The historical v2.9.5 T004 and T005 optimizations remain deferred.

#### v2.9.9 — Harness Self-Evaluation

Use the existing [read-only audit](../commands/b3-audit.md) and [skill evaluation criteria](evaluation.md#skill-quality-capability-detail) to examine skills, commands, roles and workflows. Start with repeated failures, overlapping responsibilities or unusually costly steps in existing evidence.

- Compare current and simplified variants on the same held-out tasks in isolated workspaces. Keep mandatory checks active in both variants. Include intended triggers, near misses and valid alternatives. Have an independent reviewer assess results blind to the variant where possible.
- Recommend `KEEP`, `SIMPLIFY`, `MERGE`, `REMOVE`, `AUTOMATE` or `INVESTIGATE` for each item reviewed. Cite the supporting cases, unique behavior at risk, proposed change and how to reverse it. Sparse usage alone cannot justify removal.
- Keep recommendations separate from changes. Require human approval before promoting lessons into shared instructions. Recheck adopted changes on fresh cases for recurrence, missed defects, false positives and cost.

Deliver a read-only report with evidence gaps and follow-up results. Preserve unique coverage and the default context budget. Use existing records without adding a standing role, scheduled model call or persistent feedback store.

### v3.0 Release Candidate → v3.0 Stable

Review the integrated candidate against the original failing cases, representative host workflows and any adopted simplifications. Distinguish structural checks from observed behavior. Carry forward unresolved limitations and label missing measurements `UNKNOWN`.

Stabilize CLI contracts, configuration precedence, state and receipt formats, host capabilities, and migration/rollback paths from 2.x. Evaluate configuration/instruction fingerprinting only where needed for contract identity, freshness or migration, reusing existing mechanisms rather than adding a speculative subsystem. Exercise clean installs, upgrades with existing user files, interrupted migration, and rollback against release artifacts.

Validate resuming interrupted work after a same-`B3_HOME` upgrade, relevant workflow instructions, applicable `AGENTS.md`/`CLAUDE.md`, skills/rules, routing/configuration and verification requirements change. Check old run state with the newer binary, interrupted upgrade and rollback. Preserve unaffected evidence (including orchestration-only preferences); selectively revalidate affected work. Require a reproducible compatibility or freshness gap before extending version awareness or fingerprints. Full workflow or agent snapshots are not release prerequisites.

**Release gate:** ship `v3.0 Stable` only when supported contracts and migration paths are documented and tested, required checks pass on the exact candidate SHA, and zero known false `PASS` results or unresolved release blockers remain. Otherwise stay on `2.x`.

## Standing Guardrails

- Keep `b3 context measure --strict` (`telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`), `[context]` config packets, `run-check --resume-packet`, `context-cache --reuse-from`, regression tests, platform checks, and real workflow validation in normal development; static byte counts never establish runtime token savings, and live host hooks (`PreCompact` / `UNKNOWN(host_owned)`) remain `NOT_VERIFIED` until executed on live hosts.
- Keep [Bugbot](../review-loop/convergence.md) optional (`off` default; preserve `auto` fallback and `required` evidence) and retain canonical domain skill boundaries (`dotnet-backend`, `nodejs-runtime`, `typescript-contracts`, etc.) per [`decision-020`](../research/decisions/decision-020-v2-1-intelligent-minimalism.md).
- Keep proprietary specs, credentials, endpoints, source code, and raw usage logs out of public fixtures.

## Deferred Work

The following remain **DEFERRED** outside the v3.0 release sequence unless supported by an approved concrete use case:

- **Multi-repository orchestration:** Current run state, worktree and merge-policy guards are single-repository scoped. Consider incremental, separately justified slices:
  - **Repository intelligence:** Read-only workspace/repository discovery, ownership, dependencies and evidence-backed relationship graphs with unknown links marked; revisit on repeated cross-repo discovery friction, with verified representative relationships and ambiguity handling.
  - **Cross-repository planning:** Master plan, shared APIs/contracts, producer/consumer ordering, repository-specific ownership, independent baselines and acceptance; revisit when an approved multi-repo use case cannot be planned reliably by current independent plans, with traced dependencies and scope evidence.
  - **Verified cross-repository handoff:** Bind source/target repository and revisions, run/attempt identities, evidence ownership/freshness and dependency; revisit when a real dependent delivery needs a trusted handoff, with stale, failed, cancelled and unauthorized handoff rejection demonstrated.
  - **Multi-repository execution:** Isolated execution, dependency-aware scheduling, independent verification/recovery and integrated checks; revisit only after verified handoff and a demonstrated coordination gap, with partial failure, cancellation and independent execution for unrelated work proven.
- **External CLI integration (historical Phase 6, [`decision-021`](../research/decisions/decision-021-v2-4-runtime-portability-defer.md)):** Retain the existing entry gate: an authorized external coding-agent CLI and unmet workflow need. A minimal capability-oriented launch/observe/cancel boundary, optional resume and provider usage could complement deterministic guards; require inspected permission, isolation, lifecycle and failure behavior before implementation. No second scheduler, workflow DSL, daemon, model gateway or standalone runtime without demonstrated need.
- **Observability platform / persistent telemetry:** Persistent or hosted infrastructure remains deferred. Consider a read-only local viewer of existing runs, tasks/dependencies, verification evidence and review ledger only if repeated operator investigation shows value and a prototype proves correct status, freshness and access boundaries without new state or default context. Keep opt-in summaries ephemeral (`runtime_tokens=UNKNOWN` unless host-provided).

See [`decision-026`](../research/decisions/decision-026-capability-assessment-validation-and-deferred-work.md) for evidence, trade-offs and conditions for revisiting these opportunities; none is scheduled or required for v3.0 Stable.

## Historical Baseline & Decisions

Release history from the `0A`/`0B` baseline and `v2.0` through `v2.9.5` (including `v2.4` **Adaptive Execution & Context Intelligence** per [`decision-022`](../research/decisions/decision-022-v2-4-adaptive-context-intelligence.md), `v2.5`–`v2.8.1` stabilization, and `v2.9` review effectiveness) is preserved in [`CHANGELOG.md`](../CHANGELOG.md), [`../research/decisions/README.md`](../research/decisions/README.md), and [`../research/validation/README.md`](../research/validation/README.md).
