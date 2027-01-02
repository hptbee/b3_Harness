# Review loop

The review loop is independent verification plus iterative correction. It answers: **is the implementation actually correct?**

This document is the specification. Orchestration: [`strategy.md`](strategy.md). Coverage intelligence (`S0`), 4-axis analytical finding lineage, convergence trajectories, and optional Bugbot policy (`[review] bugbot = "off" | "auto" | "required"`): [`convergence.md`](convergence.md). A single pass of the `code-review` skill is not the loop.

A single invocation of `commands/b3-review-loop.md` runs **review → validate → fix → verify → fresh review** until a quality gate, non-convergence, or iteration limit. Do not require the user to re-trigger after each fix.

## Default sequence

```text
1.  Define review scope
2.  Understand the change
3.  Review architecture
4.  Review correctness
5.  Review security
6.  Review performance
7.  Review simplification / implementation residue
8.  Review tests
9.  Review maintainability
10. Consolidate findings
11. Validate findings; fix only valid CONFIRMED items
12. Verify (build / relevant tests)
13. Fresh independent review of the current implementation
14. Stop when the quality gate holds or a termination condition is reached
```

Skip a review dimension only when it is out of scope **and** that skip is recorded. “Not relevant” without a reason is not a skip.

The **performance** dimension is always in the general review (light). An extra `b3-performance-reviewer` pass is **risk-based** — [`strategy.md`](strategy.md) routing — not every PR. Hot-path `EVIDENCED RISK` performance findings block the quality gate; `SPECULATIVE` performance items are not quality-gate blockers.

The **simplification / implementation residue** dimension answers: *given the final implementation and current requirements, is all of this code still necessary?* It identifies duplicate authoritative logic, speculative abstractions/optimizations, reimplemented stdlib/native tools, unnecessary defensive layers/wrappers/fallbacks, duplicate state/validation/config, excessive fixture duplication, disproportionate scaffolding, and residue/complexity introduced by earlier fix passes. Only `CONFIRMED REDUNDANCY` or evidenced `CONFIRMED` overengineering — with all four proofs (concrete evidence, the unnecessary behavior/code, a simpler viable alternative, and evidence that required invariants remain preserved) — becomes a fix requirement, fixed via **Delete → Simplify → Optimize** without sacrificing correctness, security, reliability, or concurrency for brevity; do **not** block on personal style, file length, LOC alone, or hypothetical future simplification. `SPECULATIVE` items stay non-blocking, `INTENTIONAL COMPLEXITY` is accepted/preserved, and `UNKNOWN` is never converted into deletion. Local-diff simplification belongs to `code-review`/`b3-reviewer`; system-shape architecture belongs to `simplest-correct`/`b3-architecture-reviewer`. Later loop passes pay special attention to residue and complexity introduced by earlier fix passes.

Adaptive path: `XS`/`S`/`M` = this loop on the full PR. `L`/`XL`/`XXL` = cohesive review **units** (bounded on `L`/`XL`, dynamic on `XXL`) with adaptive concurrency, a mandatory fail-closed coverage ledger, and a **cross-cutting** review (see [`sizing.md`](sizing.md) and [`hierarchical.md`](hierarchical.md)). Size governs partitioning; **Risk** (`LOW|MEDIUM|HIGH|CRITICAL`, never inferred from LOC alone) governs specialist dispatch and verification depth.

## Outcomes

Every check and the loop as a whole must end in one of the five canonical outcomes (`PASS` | `FAIL` | `STUCK` | `INCOMPLETE` | `BLOCKED`):

| Outcome | Meaning |
| --- | --- |
| **PASS** | Required evidence was produced and supports the claim (0 blocking findings, fresh valid verification/ledger) |
| **FAIL** | Evidence shows a required check failed, or a confirmed blocking issue remains |
| **STUCK** | Loop failed to converge (flat/rising blockers, oscillation, no-op fix, or repeated stagnation breaker) |
| **INCOMPLETE** (`UNKNOWN / INCOMPLETE`) | Evidence is missing, a tool failed, scope/coverage was not completed, or iteration/pass budget ran out |
| **BLOCKED** | External/policy prerequisite, unsafe/unapproved action, or rejected `CRITICAL` waiver prevents proceeding |

PASS is never inferred from silence.

## Finding lifecycle

Findings are stateful. They are not a flat bullet list that resets every iteration.

```text
NEW
 ↓
INVESTIGATING
 ├── CONFIRMED
 │      ↓
 │    FIXED
 │      ↓
 │   VERIFIED
 │      ↓
 │    CLOSED
 │
 ├── FALSE_POSITIVE
 │
 └── SPECULATIVE
```

| Status | Meaning |
| --- | --- |
| `NEW` | Reported, not yet examined |
| `INVESTIGATING` | Evidence is being gathered |
| `CONFIRMED` | Evidence supports that the issue exists |
| `FIXED` | A change was made that is intended to address it |
| `VERIFIED` | The verification that would catch it was run and passed |
| `CLOSED` | Done (verified fix, or accepted false positive / out of scope with a reason) |
| `FALSE_POSITIVE` | Investigation showed it is not a real issue |
| `SPECULATIVE` | Too thin to confirm; parked, not blocking |

`FIXED` without `VERIFIED` is not closed. `SPECULATIVE` must not be presented as `CONFIRMED`, and `UNKNOWN` must not become deletion. Runtime shorthand statuses (`OPEN` = blocking `CONFIRMED` / `CONFIRMED REDUNDANCY` / evidenced `CONFIRMED` overengineering / hot-path `EVIDENCED RISK`, `REJECTED` = `FALSE_POSITIVE`, `ACCEPTED` = `INTENTIONAL COMPLEXITY` / out-of-scope with reason) map directly to this lifecycle ([`strategy.md`](strategy.md) §0.3).

## Finding schema (conceptual)

Runtime may store this as YAML, JSON, or a table. Fields are conceptual; do not require a database.

```yaml
id:
severity:
confidence:
status:
category:
location:
description:
evidence:
suggested_fix:
verification:
```

| Field | Role |
| --- | --- |
| `id` | Stable across iterations |
| `severity` | How harmful **if the issue is real** |
| `confidence` | How sure the reviewer is that it **exists** |
| `status` | Lifecycle value above |
| `category` | See below |
| `location` | File / symbol / surface |
| `description` | What is wrong |
| `evidence` | Why we believe it (required for `CONFIRMED` whenever reasonably possible) |
| `suggested_fix` | Optional, not a mandate to over-scope |
| `verification` | What check would prove the fix |

### Categories

```text
correctness
security
performance
architecture
simplification
maintainability
testing
reliability
ux
```

### Severity vs confidence

**Severity** is harm. **Confidence** is certainty that the defect is real.

Suggested severity: `critical`, `high`, `medium`, `low`. Suggested confidence: `high`, `medium`, `low`. Keep these short; do not invent a ten-point scale.

```text
critical + low confidence
```

must **not** automatically be treated as a confirmed critical defect. Investigate or leave `SPECULATIVE` / `INVESTIGATING`. Do not block the world on an ungrounded scare, and do not ignore a high-confidence critical with evidence.

Avoid noisy speculative findings. A long list of guesses is a failed review, not a thorough one.

## False-convergence protection

The loop is not done because the latest write-up looks tidy.

### No review target

If the change/diff is empty, the branch is wrong, or the review target cannot be established:

```text
UNKNOWN / INCOMPLETE
```

not PASS.

### Tool failure

If a required test, build, lint, reviewer, or verification tool fails to **run** (unavailable, timeout, missing credential, skipped suite):

```text
UNKNOWN / INCOMPLETE
```

not PASS.

Distinguish:

- **The product failed a real check** → FAIL
- **The check did not run** → UNKNOWN / INCOMPLETE

Never declare success because a tool failed.

### Stagnation

Detect and refuse a fake green:

- the same finding repeating without a material change
- the same fix repeatedly failing verification
- no meaningful code change across an iteration that claimed to fix issues
- identical review result across iterations
- reviewer disagreement without resolution
- stale findings that refer to code no longer present
- repeated tool failures

Any of these → stop, escalate, or mark **INCOMPLETE** — not success.

### Iteration & resource limits

Default **`MAX_ITERATIONS = 5`** for a full-PR (`XS`/`S`/`M`) scope. `L`/`XL`/`XXL` PRs use bounded per-unit/cross-cutting iteration limits and a mandatory fail-closed coverage ledger (see [`sizing.md`](sizing.md) and [`hierarchical.md`](hierarchical.md)). Iteration limits govern convergence; resource and charge budgets govern bounded work, not permission to waive required units, risk checks, or verification.

#### Ledger charge accounting

For any required ledger, including reuse/resume, complete [capacity preflight](hierarchical.md#manual-capacity-planning) before init, reuse/resume or new charges after drift; small scopes need only that section, not the L+ procedure. The native initial forecast is optional; use the manual equivalent if unavailable, and reconcile actual spent capacity for existing ledgers. Resolve UNKNOWN or a deficit before proceeding with mandatory charges; zero headroom warns, never waives coverage. The ledger has a separate charge budget for mandatory coverage and other recorded work. A review **unit** is an inventory-defined scope; an **iteration** bounds one review/fix/verify/fresh-review round. Reviewer invocations and review records provide evidence for coverage; they are not interchangeable with iterations, pass-log entries, or consumed charges. The initial `max_passes` is an explicit positive cap or the resolved [configuration default](../docs/configuration.md#21-advisory-preferences-configtoml). Ordinary updates may retain or lower it to a positive value, never raise it; only the explicit Adaptive Review Budget transition below may recalculate it for verified scope growth. `passes_used` is monotonic under updates: explicit counts cannot reduce or bypass consumed charges. A nonpositive cap or reduced/undercharged update returns `LEDGER_FAIL`; raising the cap by ordinary update, an unsupported historical increase, or a stored count below the pass-log total returns `LEDGER_CORRUPT`. Use supported CLI updates, not direct ledger edits, tampering, deletion or reinitialization to erase usage or blockers.

- One qualifying terminal unit update (`REVIEWED`/`INCOMPLETE`/`BLOCKED`) or newly recorded/refreshed qualifying unit specialist evidence costs one charge; terminal cross-unit and final-review updates each cost one. Genuinely bundled unit specialist evidence is not charged again; a qualifying ledger-level specialist refresh without a unit/cross-unit/final charge costs one.
- A single update can consume several charges; a pass-log entry records their combined delta, not one agent call or round. A STALE/PENDING status alone does not consume a charge; repeated terminal review costs another charge even after evidence becomes stale; recording incomplete/blocked work consumes capacity but does not satisfy coverage. Applicable Bugbot accounting includes abandoned-dispatch charges and non-reused terminal outcomes when no other non-Bugbot charge applies; compatible reuse is not a new dispatch charge; where mandatory, shared Bugbot capacity is a separate constraint (see [`convergence.md`](convergence.md)).
- Fresh minimum `R = U + C + F`: required unit-review charges (`U` from actual inventory), cross-unit charge (`C=1` on multi-unit `L/XL/XXL`, else 0), required final-review charge (`F=1` when effective triggers require it, else 0). Final triggers include HIGH/CRITICAL, contract/instruction changes, broad size, three or more code-module groups, and dynamic workflow triggers; use actual guidance, not unit count as a substitute. A genuine HIGH/CRITICAL zero-unit noise-only scope still requires independent final review, behavioral coverage and applicable specialists.
- This is only a lower bound for a fresh ledger: no prior spend, remediation, stale evidence or additional unbundled charges; specialist obligations genuinely satisfied; optional Bugbot excluded unless included. Include other known required charges for planning; verify actual required coverage. For resume, `remaining_capacity = max_passes - passes_used`; `minimum_remaining_obligations = missing/stale unit charges + outstanding mandatory cross-unit charges + outstanding mandatory final-review charges + other known required charges` (no double-counting bundles); `planning_slack = remaining_capacity - minimum_remaining_obligations`. Reuse only current applicable evidence and recalculate on scope, risk, freshness or effective-trigger changes; if inputs (including mandatory shared Bugbot capacity) are unresolved, report UNKNOWN. See [manual capacity planning](hierarchical.md#manual-capacity-planning) for examples.

Exact-cap completion is valid when all required evidence and gates pass and the ledger is not marked exhausted. A count above `max_passes` or explicit `EXHAUSTED` fails closed; lowering the cap below consumed charges exhausts it, and `EXHAUSTED` cannot be reset to `OK`. Zero remaining charge capacity is not authorization for further charged work (including shared Bugbot dispatch), nor automatic failure of otherwise complete evidence. When required work is unfinished and its budget/iteration limit prevents completion, stop INCOMPLETE, not PASS.

**Revision continuity:** For dirty precommit task review use the exact working-tree snapshot (omit `--target-ref`; inventory against the task base, including owned edits). When a task ledger is required, use a task-specific active ledger distinct from the cumulative final ledger. A clean committed cumulative campaign whose candidate will advance initializes against its explicit local branch ref (`--target-ref refs/heads/<authorized-branch>`) and exact integration merge base, not a literal commit or ambiguous `HEAD`. Branch inventory excludes dirty work; never use it to review uncommitted changes. Preserve separate task/campaign ledgers and charges, with no unproved approval transfer, relabel, retarget, reset or migration. A literal commit remains an immutable review target. Obtain fresh actual independent cumulative evidence where required, not a transferred task approval. For fresh or reconciled mutable committed targets, bind review updates with `--target-ref <recorded snapshot_sha>` (exact reviewed SHA, not the branch name or `HEAD`); reject moved candidates as `LEDGER_STALE` and reconcile first, even for same-tree commit moves. Immutable literal and legacy working-tree fresh ledgers preserve omitted-target compatibility. Use exact committed HEAD for final merge-policy. Mandatory behavioral/final obligations are determined from effective scope: fresh init records outstanding coverage as `UNVERIFIED` and required final review as `PENDING` unless explicit valid state is supplied. Neither absent metadata nor earlier review lineage waives mandatory evidence.

**Scope evolution (Parent only):** run `b3 guard review-ledger --action reconcile --ledger-path <active> --base-sha <exact-current-merge-base>` against the same repository/lineage (no `--force`, cap/pass changes, or ignored paths). Native inventory/path sets and hashes determine correspondence; identical whole-tree evidence with applicable scope carries forward; absent complete dependency proof, material tree changes invalidate all unit approvals. On clean committed snapshots (`target_ref != working_tree`) carrying tamper-evident v1 dependency witnesses (`reconcile_dep_witness_version=v1`, `reconcile_dep_witness_snapshot`, `reconcile_dep_witness_sha256`, `reconcile_unit_witnesses`), `reconcile` selectively reuses unaffected units whose deterministic closure witness is unchanged (pure documentation units and single-crate Rust module closures without global triggers) and emits per-unit diagnostics (`reconcile_mode`, `directly_changed_units`, `dependency_affected_units`, `unknown_dependency_units`, `global_invalidation_reason`, `invalidation_reasons`). Any global trigger (policy escalation, unit repartition, delete/rename/typechange, manifest/build, shared contract, behavioral instructions, risk-bearing noise, changed macros or cross-module `impl`s, working-tree target, or legacy ledger missing witnesses) fails closed conservatively and invalidates all units. Retain prior receipt bindings until a fresh covering receipt replaces them. History is digest-linked beside the active ledger; never use archives as active ledgers. `LEDGER_RECONCILED` reports spent/cap, remaining charges, pending coverage, deficit, and unified `CapacityDiagnostics` (`reviewed_applicable`, `invalidated_count`, `mandatory_remaining`, `remaining_after_mandatory`, `capacity_origin`, `headroom_status`, `available_action`; Bugbot-enabled totals are a local B3 lower bound); RC2 can mean state persisted but budget is insufficient, not `LEDGER_GATE_PASS`. For fresh review/specialist/behavioral evidence use `update --target-ref <recorded snapshot_sha>` and explicit independent declaration where required. Recheck native gates. Unchanged repeat is idempotent; interrupted reconciliation resumes through reconcile. No dependency-proof guarantee is retroactively claimed for legacy same-HEAD delta updates.


**Adaptive Review Budget (explicit transition):** Parent may run `b3 guard review-ledger --action capacity-proposal --ledger-path <active> --base-sha <exact-current-merge-base>` after reconciliation. The read-only proposal binds the clean candidate, policy, ledger, history and comparable native inventories. RC2 `LEDGER_CAPACITY_ELIGIBLE` reports eligibility only, with `transition_kind=v1|mandatory_v2`, `mandatory_floor`, `planning_reserve`, `max_remediation_cap`, `remediation_ceiling`, `mandatory_transitions_used`, `progress_reason`, and `capacity_proposal_sha256`. In a writer-authorized lifecycle, Parent alone may invoke `review-ledger --action adapt-capacity --ledger-path <active> --base-sha <exact-current-merge-base> [--proposal-sha256 <exact-64-hex>]` with no caller-supplied cap; the native transition revalidates eligibility (and optional `--proposal-sha256` digest pin) under lock. Two active bounded transitions exist (plus backward-compatible replay validation for historical `mandatory_v1` archives): (1) **`v1` (scope growth):** the absolute ceiling is `max(current_cap, current_scope_default)` (not an additive grant) on a same-base descendant with retained prior review paths, non-decreasing file count, increased review lines, increased size or unit count, a changed existing review path, and a higher standard ceiling; (2) **`mandatory_v2` (progress-aware bounded-reserve mandatory remediation):** when a genuine reconciled candidate change on an unchanged size/tier (or after a `v1` step that leaves a remaining deficit) creates an unavoidable mandatory-review deficit (`spent + mandatory_remaining > current_cap`), computes `mandatory_floor = spent + mandatory_remaining`, bounded integer planning reserve `planning_reserve = ceil(mandatory_remaining * 0.25) = (mandatory_remaining + 3) / 4`, and `proposed_cap = min(remediation_ceiling, mandatory_floor + planning_reserve)` where `remediation_ceiling = 2 * current_scope_default`. No arbitrary fixed transition-count limit blocks a 3rd, 4th, or later legitimate remediation cycle; instead, continuation is bounded by the `2 * current_scope_default` numerical ceiling (`MANDATORY_CEILING_EXCEEDED` -> `available_action=ESCALATE_CEILING_REACHED` when `mandatory_floor > remediation_ceiling`) and deterministic anti-abuse/convergence guards: distinct canonical Git trees (`pre_tree != post_tree`), distinct tracked candidate hashes, no candidate oscillation (`A -> B -> A` against all prior reconciled trees/candidates -> `CANDIDATE_OSCILLATION`), no formatting/whitespace-only churn (`NO_PROGRESS_FORMATTING_ONLY`), no untouched `BLOCKED` unit (`NO_PROGRESS_UNRESOLVED_FINDING`), no 3-strike consecutive identical unresolved finding stagnation (`NO_PROGRESS_STAGNATION`), no post-reconcile or manual `--passes-used` inflation (`EXPLICIT_PASS_INFLATION`), and no noise-only commits (`NO_MATERIAL_SCOPE_GROWTH`). Reserve is allocated only when `deficit > 0`, never counts as completed review, never waives mandatory obligations, and never obligates spending extra passes; existing historical `mandatory_v1` archives remain validated under their original rules without retroactive invalidation. Adaptation requires recorded default-cap origin and unchanged effective classification inputs/implementation identity (`scope.rs`/`inventory.rs`); history is replayed with the frozen validated policy values. Missing legacy origin (`CAP_ORIGIN_UNKNOWN`), explicit initial cap (`EXPLICIT_CAP_RESTRICTION`), cap reductions/restrictions, changed policy, stale/incompatible identity, missing history, exhaustion, and unresolved shared Bugbot budget fail closed. A supported legacy ledger remains usable under its original limits; never infer its cap origin or reinitialize it to obtain eligibility. Current native and retained historical mandatory obligations govern the minimum (`N_A` metadata cannot waive cross-unit or final charges). Repeated or shrink-and-restore scope cannot accumulate capacity. RC0 `LEDGER_CAPACITY_ADAPTED` reports the absolute applied ceiling, `mandatory_floor`, `planning_reserve`, `remediation_ceiling`, `transition_kind`, `mandatory_transitions_used`, `available_action` (`PROCEED_MANDATORY_REVIEWS` or `RUN_CAPACITY_PROPOSAL` if a `v1` step still has `remaining_deficit > 0`), and remaining deficit, and explicitly leaves gate acceptance `NOT_EVALUATED`; RC0 `LEDGER_CAPACITY_UNCHANGED` grants no capacity. RC2 `LEDGER_CAPACITY_INELIGIBLE`, STALE or INCOMPLETE do not grant capacity. Preserve charges, blockers, findings, archives, receipt obligations, independence and review requirements; append independently validated transition evidence. If the adjusted budget still cannot cover mandatory obligations, remain INCOMPLETE. Otherwise complete actual outstanding reviews and check gates; neither successful diagnostic is `LEDGER_GATE_PASS`. Publication archives the exact predecessor under the state lock before atomic active-ledger replacement and pointer update. Interrupted first adaptation may retry only against the exact still-active source archive; a pending archive after an adaptive edge must resume the native update or reconcile operation, not another capacity grant. Read-only inspection reports unresolved history as STALE. This budget policy does not authorize merge, waiver or any other human decision.

If confirmed issues still remain, the overall outcome may be FAIL **and** incomplete — never PASS because the budget ran out.

Also required: **critical-issue escalation** (do not grind forever on security/data-loss) and **human decision points** (scope too large, values conflict, irreversible change).

### Evidence

Every `CONFIRMED` finding should have evidence whenever reasonably possible. No evidence → do not confirm. Speculative items stay `SPECULATIVE` or are dropped.

When consolidating, drop stale items, merge duplicates, and carry evidence and `id`s forward. Fixes must map to findings. Unrelated cleanup is out of loop scope unless the human expanded scope.

## Quality gate

Shared review quality requirements live in [`skills/engineering/code-review/references/review-quality.md`](../skills/engineering/code-review/references/review-quality.md) (adaptive perspectives `A..E`, risk-driven behavioral coverage classified `VERIFIED | INSPECTED | N_A(<reason>) | UNVERIFIED`, 9-surface root-cause/sibling remediation, and fresh anti-anchored final review tracked via `behavioral_coverage`, `final_review_status`, and `final_review_tree_hash` ledger keys — ledger required on effective `HIGH`/`CRITICAL`, `L`/`XL`/`XXL`, `final_review_required=true`, or `review.bugbot=required`; `--behavioral-coverage` required by `run-check` on effective `HIGH`/`CRITICAL`, `L`/`XL`/`XXL`, or `final_review_required=true` and validated fail-closed whenever recorded; `--final-review-status REVIEWED` + `INDEPENDENT` required whenever `final_review_required=true`; both keys schema-optional only for legacy standalone `b3-review-ledger-v1` CLI compatibility).

A scope passes when blocking `OPEN` items are zero (**critical = 0**, **high = 0**, **medium = 0**, **CONFIRMED REDUNDANCY / evidenced overengineering = 0**, hot-path **EVIDENCED RISK = 0**), all required units & cross-unit checks (plus fail-closed coverage ledger on effective `L`/`XL`/`XXL`, `HIGH`/`CRITICAL`, `final_review_required=true`, or `review.bugbot=required`, with `behavioral_coverage` required on effective `L`/`XL`/`XXL`, `HIGH`/`CRITICAL`, or `final_review_required=true` and validated whenever recorded, and `final_review_status=REVIEWED` + `INDEPENDENT` whenever `final_review_required=true`) are complete without stale contracts/receipts, required behavioral dimensions have valid evidence, and required build/tests are **PASS**. LOW/NIT and non-blocking `SPECULATIVE` items may remain and must be listed. Missing tool/coverage evidence → `INCOMPLETE` (`UNKNOWN / INCOMPLETE`) or `BLOCKED`, never `PASS`.

Note command boundaries: standalone `/b3-review` and `/b3-audit` are strictly read-only and never initialize or mutate `~/.b3/state/` ledgers, receipts, or runs (they only inspect existing ledgers/receipts read-only when present).

Runtime IDs (`R001`…) and `OPEN`/`FIXED`/`REJECTED`/`ACCEPTED`/`VERIFIED`/`SPECULATIVE` statuses: [`strategy.md`](strategy.md) §0.3.

## Independence

Implementation and review should not be the same unchecked voice. Role boundaries for the three core slots (orchestrator, reviewer, fixer) and optional host model assignments live in [`models.md`](models.md); risk-triggered specialists are `b3-security-reviewer`, `b3-architecture-reviewer`, and `b3-performance-reviewer`. When a host lacks subagent isolation, perform an explicit hat-change and record `review_independence: SINGLE_AGENT_LIMIT` in the stop report.

## Verification inside the loop

Verification uses the verification skill and the verification rule:

- run the relevant tests, builds, or probes
- record what ran and what did not
- re-verify after fixes (`FIXED` → `VERIFIED` or back to `CONFIRMED`)
- then a **fresh** review of the current implementation (not “confirm the old ID list”)

## Termination

Stop when:

- no in-scope blocking CONFIRMED findings remain (`critical`/`high`/`medium` = 0) **and** required verification is PASS, or
- a termination condition fires (iteration limit, stagnation, escalation, human stop)

Record the stop reason. Do not imply completeness when a limit prevents satisfying required evidence. An unfinished scope at the iteration limit is **INCOMPLETE**, not PASS.
