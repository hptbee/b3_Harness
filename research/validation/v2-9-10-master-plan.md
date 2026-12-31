# v2.9.10 Master Plan — Harness Self-Evaluation & Workflow Quality
- plan_id: v2910-self-evaluation
- version: 3
- source: Owner-approved campaign, 2026-12-31; [roadmap](../../docs/roadmap.md#v2910--harness-self-evaluation--workflow-quality)

## Original requirements
- REQ1: Synchronize exact baseline and preserve past evidence; one canonical validated Ship plan.
- REQ2: Prioritize ledger initial feasibility, capacity, reconciliation and independent obligations.
- REQ3: Prioritize measured workflow overhead and evidence reuse without loss of coverage.
- REQ4: Audit canonical skills, rules, commands, roles, workflows and adapters using evidence and precedence.
- REQ5: Compare quality on eligible paired evidence; preserve separation of populations and grading independence.
- REQ6: Investigate OBS-01/02 and Decision 027 concrete maintainability friction; no speculative implementation.
- REQ7: Deliver scoped assessment, backlog, independent review, exact evidence and one cumulative Draft PR.

## Scope
Base 28f4f281c0eeb1c067c74b0947eab115312717e9; tree c032c1d1c441b997755c4f5a75d03bfc8e148026. Released v2.9.9 source edb9a9ce2e2a6c2deac459bf51a638800291db5d; separate report-only milestone. Native Windows installed version 2.9.9. Local Windows and WSL, existing B3 commands, Dot workers. Production and canonical guidance are read-only; experiment changes isolated and discarded, report files only.

## Exclusions
No runtime or default/config/contract changes, no version bump, no new dependencies/roles/commands, telemetry store or agent runtime, no Codex CLI, no hosted Actions, no merge/tag/release/Ready/automerge. No new 270-attempt campaign. Never inherit historical exceptions.

## Invariants
- INV1: Preserve identity, historical accounting, blockers, current independent review obligations; no fake evidence, resets or arbitrary capacity amendments.
- INV2: Exact revision, scope, command, options, inputs, environment and freshness for each verification claim; preserve negatives and failures.
- INV3: Read-only audits/research and one integration writer; preserve production, existing default context and host-neutral architecture.
- INV4: Separate historical cohorts, experimental arms, raw private evidence and published sanitized reports; UNKNOWN for unavailable telemetry. No hidden answer/context exposure.
- INV5: One cumulative Draft PR on version branch; owner retains publication/merge authority.

## Shared contracts
B3 native plan/run/receipt/ledger contracts are authoritative. Audit results recommend, not promote. REQ/INV map to tasks and acceptance checks; actual recorded receipt versus independently reviewed substance separate. Isolated experiments use disposable fixture repos and local state, with no historical ledger mutation.

## Technical context
- canonical_checks: b3 guard plan-check --plan-path research/validation/v2-9-10-master-plan.md; b3 context measure --strict; git diff --check
- baseline_status: NOT_RUN (report-only; no unrelated production suite)
- measured static context: 13,567 B, zero warnings (native strict).
- workflow: b3-ship via commands/b3-ship.md and workflows/ship.md; b3-plan via canonical planning/specification methods; parent executes native guards; audits/research read-only.

## Architecture
Independent read-only workers for ledger and overhead audits; parent owns all evidence and integrated writes; one cumulative review and applicable native gates. Use compatible bounded local target dirs only for non-scored work; no duplicated full suites. Public evidence paths limited to research/validation/v2-9-10-*.

## Assumptions
No open PR or version branch before synchronization; current version branch created from observed origin/main. Historical evidence may be absent locally; reconstruct and label, never imply exact replay. Native model telemetry unknown.

## Risks
Ledger feasibility shortfall or stale evidence; misleading paired timing; private data exposure; invalid context separation; report-only scope escape. Control by read-only audits, disposable independent replays, frozen identities and reviewer checks; hold material blocked claims rather than waiving gates.

## Size and split check
- estimate: M (~8f,~900L,9a)
- risk: MEDIUM
- warning: none

## Tasks
### T001
- depends_on: []
- scope: research/validation/v2-9-10-master-plan.md
- read_only_deps: docs/roadmap.md, workflows/ship.md, workflows/references/ship-templates.md, research/validation/v2-9-9-benchmark-summary.md
- reqs: REQ1, INV1, INV3, INV5
- acceptance_criteria:
  - AC1: Verify exact origin/main, tree, released source and installed binary; new isolated branch/run; preserve dirty original.
  - AC2: Native PLAN_OK, independent review of scope and DAG before integration, checkpoint memory readback.
- verification: b3 guard plan-check --plan-path research/validation/v2-9-10-master-plan.md
- owner: Parent; independent planner reviewer. Evidence: private Ship run; invalidate on material plan/base drift; discard only scoped plan changes.

### T002
- depends_on: [T001]
- scope: research/validation/v2-9-10-ledger-feasibility.md
- read_only_deps: review-loop/spec.md, review-loop/hierarchical.md, docs/configuration.md, src/guard/ledger.rs, src/guard/inventory.rs, src/guard/scope.rs
- reqs: REQ2, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Audit S/M HIGH min charges including cross/final, cap source, remaining and reserve; distinguish low path and unchanged shortfall from growth.
  - AC2: Disposable case matrix cap5, 4/5/6/8 units plus final => min5/6/7/9, slack 0/-1/-2/-4; LOW ledger-free; resume cap7/spent5 ->2 available/min2; unchanged shortfall ineligible; growth eligible and ineligible; missing independent coverage incomplete. Cite actual observations separately from reconstruction; no historical writes.
- verification: git diff --cached --check -- research/validation/v2-9-10-ledger-feasibility.md
- Evidence / substantive verification: b3 config get --key review.max_iterations; b3 guard review-inventory --base-sha <fixture-base> --target-ref <fixture-head>; observed native replay and recorded exit codes
- owner: ledger audit worker; independent accounting reviewer; parent executes fixtures and writes report. Discard fixture, invalidate on policy/inventory drift.

### T003
- depends_on: [T001]
- scope: research/validation/v2-9-10-workflow-overhead.md
- read_only_deps: workflows/ship.md, review-loop/convergence.md, src/guard/verify.rs, src/guard/runs.rs
- reqs: REQ3, INV1, INV2, INV3, INV4
- acceptance_criteria:
  - AC1: Classify repeated reads/dispatch/checks with evidence identity and required versus eligible reuse, measure critical path without overlap.
  - AC2: Apply eligible reuse from start; report saved operations, elapsed/wait split and counterbalanced repeated measurements. Compare exact unchanged variant, changed source/dependency/scope/command/stale/failed controls and legitimate alternative; count operations and wall time, avoid causal extrapolation.
- verification: git diff --cached --check -- research/validation/v2-9-10-workflow-overhead.md
- Evidence / substantive verification: b3 guard verify-run on disposable fixture; b3 guard verify-check for changed/stale controls; record observed runtime, receipt identities and exit codes
- owner: overhead audit worker; independent freshness reviewer; parent runs fixtures and writes. Invalidate on input/command/scope drift; discard fixtures.

### T004
- depends_on: [T002, T003]
- scope: research/validation/v2-9-10-wave1-checkpoint.md
- reqs: REQ2, REQ3, INV1, INV2, INV4
- acceptance_criteria:
  - AC1: Integrate actual ledger reproduction and paired overhead observation or explicit incomplete evidence; current campaign ledger pre-init decision, avoided operations, ranked options.
- verification: git diff --cached --check -- research/validation/v2-9-10-wave1-checkpoint.md
- Evidence / substantive verification: git diff --check; independent arithmetic and evidence audit; native review-inventory on named candidate
- owner: Parent; independent reviewer; invalidate if either source report changes.

### T005
- depends_on: [T004]
- scope: research/validation/v2-9-10-canonical-audit.md
- read_only_deps: AGENTS.md, docs/precedence.md, docs/evaluation.md, commands, rules, skills, agents, workflows, adapters
- reqs: REQ4, INV2, INV3
- acceptance_criteria:
  - AC1: Inventory canonical surfaces and recommendation matrix with consumers, precedence, unique coverage, risks, verification, reversal; reuse Wave 1 evidence.
- verification: git diff --cached --check -- research/validation/v2-9-10-canonical-audit.md
- Evidence / substantive verification: b3 context measure --strict; independent audit of source mappings and conflicts
- owner: audit workers, parent writer; read-only dependency drift invalidates affected assessment.

### T006
- depends_on: [T005]
- scope: research/validation/v2-9-10-quality-comparison.md
- read_only_deps: docs/evaluation.md, research/validation/v2-9-9-benchmark-summary.md
- reqs: REQ5, INV2, INV4
- acceptance_criteria:
  - AC1: Separate three historical cohorts and observation boundaries, denominators and confounders; Separate Native/B3 from current/simplified B3. Fresh pilot only with preregistered equal model/effort/tools/budget, verified grader/participant isolation and resources; never rerun 270 campaign; otherwise explicit blocked fields.
- verification: git diff --cached --check -- research/validation/v2-9-10-quality-comparison.md
- Evidence / substantive verification: independent recomputation of reported pairs/counts; frozen acceptance checks for any eligible fresh pilot
- owner: evidence worker; independent grader, parent writer; invalidate on cohort or protocol change.

### T007
- depends_on: [T006]
- scope: research/validation/v2-9-10-observations.md
- read_only_deps: research/validation/v2-9-9-review-observations.md, docs/evaluation.md
- reqs: REQ6, INV2, INV3, INV4
- acceptance_criteria:
  - AC1: Assess OBS-01 ordering and OBS-02 selection, positive/negative controls and historical replay compatibility; no production modifications.
- verification: git diff --cached --check -- research/validation/v2-9-10-observations.md
- Evidence / substantive verification: inspect existing replay/selector controls; only applicable deterministic fixture replay, record exact selectors and exit codes
- owner: observation worker; independent reviewer; discard experiments.

### T008
- depends_on: [T005, T007]
- scope: research/validation/v2-9-10-maintainability.md
- read_only_deps: research/decisions/decision-027-core-maintainability-structural-simplification.md, src/guard/ledger.rs, src/guard/verify.rs, src/guard/runs.rs
- reqs: REQ6, INV2, INV3
- acceptance_criteria:
  - AC1: Identify concrete ownership/testing friction and characterization/parity requirements; reject LOC-only split, retain no-change when unproven.
- verification: git diff --cached --check -- research/validation/v2-9-10-maintainability.md
- Evidence / substantive verification: independent source and existing test mapping audit; targeted characterization only when applicable
- owner: architecture worker, independent reviewer; invalidate if relevant source changes.

### T009
- depends_on: [T005, T006, T007, T008]
- scope: research/validation/v2-9-10-self-evaluation.md
- reqs: REQ7, INV1, INV2, INV3, INV4, INV5
- acceptance_criteria:
  - AC1: Concise ranked backlog with observed results, residual risks and decisions; no unsubstantiated performance or release claims.
  - AC2: Exact cumulative independent review, arithmetic, links/privacy/scope, strict context, appropriate native verification and one Draft PR.
- verification: git diff --cached --check -- research/validation/v2-9-10-self-evaluation.md
- Evidence / substantive verification: b3 context measure --strict; git diff --check; b3 guard plan-check --plan-path research/validation/v2-9-10-master-plan.md; native final inventory/mechanical/verify/precommit gates as applicable
- owner: Parent; independent cumulative reviewer; revalidate on candidate drift.

## Completion criteria
Every authorized task has honest observed disposition, all evidence fresh for the claimed boundary, unresolved claims explicitly listed, one Draft PR only. Do not change runtime or publish a release.

## Plan changes
- v1: Owner-authorized read-only campaign; both P0 tasks parallel after validated T001; no production change.
- v2: Independent plan review corrected source dependency, wave ordering, explicit case expectations and paired comparison boundaries. Freeze concrete fixture commands and evidence paths in JIT approach before any replay.
- v3: Native run-check detected mismatch between prose experiment verification and exact scoped report receipt command. Specify exact document check as the native receipt command and keep all original substantive evidence requirements separately; no behavioral obligation waived, prior completed raw experiments retained. Revalidate affected document receipts after amendment.
