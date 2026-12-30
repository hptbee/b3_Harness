# Unified Review Quality Standards (On-Demand)

Central canonical owner of review quality requirements shared across `/b3-review`, `/b3-review-loop`, `/b3-ship`, `/b3-research-ship`, and `/b3-audit`. Loaded on demand so always-on context stays minimal while preserving full investigation depth across standalone and internal reviews.

Command boundaries stay distinct:
- `/b3-review`: single-pass, read-only, evidence-based defect discovery (never auto-fixes, creates persistent run state, starts a loop, or posts without authorization).
- `/b3-review-loop`: iterative independent review, root-cause remediation, verification, and delta+impact re-review within bounded budgets (explicit verified scope growth only per the [charge contract](../../../../review-loop/spec.md#ledger-charge-accounting)).
- `/b3-ship`: applies standards from pre-code readiness through Task Review, integration, and fresh independent final review.
- `/b3-research-ship`: applies standards to implementation/executable stages (`E`/`F`/`G`/`I`); engineering verification never substitutes for research provenance, claim validation, or editorial authority.
- `/b3-audit`: read-only baseline inspection including unchanged files (empty diff allowed); classifies `BASELINE_DEFECT` separately from PR-introduced regressions.

## 1. Unified Quality Requirements (P1–P5 + Behavioral)

- **P1 — Scope completeness & tooling evidence:** Confirm exact baseline, target/HEAD, working-tree/index state, and deterministic scope (`diff-scope` / `review-inventory`). Reuse matching guard/static-analysis receipts (`static-analysis.md`). Truncated diff, uninspected required unit, or missing mandatory evidence yields `UNKNOWN / INCOMPLETE` — never `PASS`.
- **P2 — Correctness, removed-line invariants & domain logic:** Check acceptance criteria, domain rules, input/output contracts, guarantees lost by deleted or edited lines, error handling and failure propagation, state transitions and recovery, and AI-debt signals (swallowed errors, missing cleanup, calls absent from lockfiles/types).
- **P3 — Downstream execution tracing, blast radius & perf:** Trace execution paths end-to-end across wire, DB, config, flag, async, and cross-module boundaries; inspect affected unchanged callers/consumers; check ownership/isolation, concurrency/ordering, performance hot paths (`CONFIRMED` / `EVIDENCED RISK` / `SPECULATIVE`), and composition of independently verified changes.
- **P4 — Outside-diff (Ignorance vs Paranoia):** Cite an existing repo artifact when flagging reimplemented helpers, wrong home, or duplicate rules; keep defensive guards unless unreachability or caller tolerance is proven.
- **P5 — Tests, simplification, residue, security & architecture boundaries:** Run the 5-question test gate (see [`residue-checklist.md`](residue-checklist.md) for full details):
  1. Required behavioral scenarios covered (normal, boundary, failure/recovery, negative controls)?
  2. Assertions prove intended invariants (not weak truthiness, logs, or tautologies)?
  3. Test would fail *before* the fix (no pre-fix passing false-positive tests)?
  4. Mocks do not hide real contract, serialization, filesystem, or integration breaks?
  5. Minimal maintainable scaffolding with no weakened assertions or altered expectations solely to turn green?
  Flag `CONFIRMED REDUNDANCY` or evidenced overengineering (duplicate authoritative logic, unnecessary wrappers/abstractions, speculative features/defensive branches/caches, stdlib/native reimplementation, redundant state/config, excessive fixture duplication, complexity from prior remediation rounds) via `Delete → Simplify → Optimize` only with all 4 proofs: concrete evidence, the unnecessary behavior/code, a simpler viable alternative, and preserved invariants. Never block on personal style, file length, LOC alone, or hypothetical future simplification; keep `INTENTIONAL COMPLEXITY` required by correctness, security, reliability, and concurrency. Route deep system-shape issues to `b3-architecture-reviewer`, auth/trust issues to `b3-security-reviewer`, and measured hot-path issues to `b3-performance-reviewer`.

## 2. First-Pass Full-Scope Discovery

- Before remediation, establish acceptance criteria, expected behavior, preserved guarantees, critical invariants, affected callers/consumers, shared contracts, failure modes, and unchanged-code interactions on meaningful-risk (`MEDIUM+` or contract/state/authz) changes.
- Inspect the entire applicable change scope in Pass 1 — **continue investigating independent defect classes after finding the first blocker**.
- Do not let implementation rationales or the first finding narrow discovery.
- Sweep equivalent sibling paths and examine relevant unchanged callers before reporting.
- For MEDIUM+ or material contract/state/trust/integration changes (even if labeled LOW), challenge the strongest plausible counterexample to a changed invariant in P2/P3: trace the condition and consequence, use bounded targeted validation where practical in the current pass, and report observed evidence separately from unproven `SPECULATIVE` hypotheses. Missing mandatory evidence remains `INCOMPLETE`. No extra exercise for genuine LOW changes without such impact; this supplements, never replaces, triggered specialists, full-scope discovery or required independent final review.
- For plausible high-impact `SPECULATIVE` hypotheses, perform bounded inexpensive targeted validation when practical; keep unproven hypotheses separate from `CONFIRMED` defects.

## 3. Adaptive Complementary Perspectives (`A..E`)

Consume `recommended_perspectives` emitted by `b3 guard diff-scope` / `review-inventory`:

| Perspective | Focus |
| --- | --- |
| **A. `correctness_logic`** | Acceptance criteria, domain rules, I/O contracts, state transitions, missing conditions, contradictions. |
| **B. `regression_edge`** | Prior valid behavior, removed guarantees, boundary inputs, failure/recovery, retry/idempotency, partial completion, fix-induced regressions. |
| **C. `test_quality`** | Missing behavioral scenarios, weak assertions, pre-fix passing tests, excessive mocking, negative controls, unnecessary test scaffolding. |
| **D. `integration_boundary`** | Caller/consumer compatibility, cross-module state/contracts, config/platform differences, end-to-end composition. |
| **E. Specialists (`security`, `architecture`, `performance`)** | Reuse `b3-security-reviewer`, `b3-architecture-reviewer`, `b3-performance-reviewer` when triggered by risk signals or `recommended_specialists`. |

Selection rule:
- Bounded `XS`/`S`/`M` changes: one effective reviewer may cover all applicable perspectives without spawning extra agents.
- `HIGH`/`CRITICAL`, `L+`, cross-boundary changes, or repeated defects: dispatch independent complementary/specialist reviewers with distinct perspective briefs (avoid duplicate identical prompts). Preserve independent discovery in parallel before sharing conclusions.

## 4. Lightweight Risk-Driven Behavioral Coverage

Consume `required_behavioral_dims` (subset of the 15 canonical dimensions emitted by `src/guard/scope.rs` `derive_review_guidance`):
`normal_execution`, `boundary_inputs`, `failure_recovery`, `retry_idempotency`, `state_transitions_recovery`, `concurrency_ordering`, `ownership_isolation`, `authz_trust_boundaries`, `data_integrity`, `cache_freshness`, `cross_component_integration`, `configuration_differences`, `platform_filesystem`, `cleanup_lifecycle`, `compatibility_contracts`.

Classify each applicable dimension honestly — file coverage, line counts, and green test counts alone never imply behavioral coverage:
- **`VERIFIED`**: demonstrated by executable verification (requires a covering `verify_receipt` for code files in `review-ledger`).
- **`INSPECTED`**: verified by concrete `file:line` code trace when executable proof is not required.
- **`N_A(<reason>)`**: non-empty justification rejecting literal `none` or `WAIVER:` self-waivers. Disallowed on `HIGH`/`CRITICAL` security, trust, and integrity dimensions (`authz_trust_boundaries`, `ownership_isolation`, `data_integrity`).
- **`UNVERIFIED`**: missing required evidence — blocks `PASS` (`LEDGER_INCOMPLETE` / `UNKNOWN / INCOMPLETE`).

`b3-review-ledger-v1` keeps `behavioral_coverage` schema-optional for legacy parsing compatibility, not as an effective-gate waiver. `/b3-ship`, `/b3-research-ship` (engineering diffs), and `/b3-review-loop` require a passing review ledger on effective (`max(declared, live)`) `HIGH`/`CRITICAL`, `L`/`XL`/`XXL`, `final_review_required=true`, `review.bugbot=required`, or an initialized ledger, and both `b3 guard run-check` and `review-ledger --action check` enforce `--behavioral-coverage` presence fail-closed when required dimensions exist and effective risk is `HIGH`/`CRITICAL`, size is `L`/`XL`/`XXL`, or `final_review_required=true` (`review-ledger --action check` also validates it whenever recorded; `review.bugbot=required` alone on `XS`/`S` `LOW` with `final_review_required=false` preserves `v2.4.5` Bugbot-only ledger compatibility). For 0-unit risk-bearing noise-only ledgers, record specialist evidence via `--specialists <csv>` (or exact-path non-waiver `--rationale <text>` on non-`CRITICAL` noise) and optional `--receipt-path <path>` without `--unit-id`; `specialist_tree_hash` invalidates on subsequent drift. Standalone `/b3-review` and `/b3-audit` remain strictly read-only and never create or mutate ledgers.

## 5. Root-Cause & 9-Surface Sibling Remediation

Before editing for any confirmed finding, establish: (1) violated invariant, (2) root cause, (3) trigger conditions, (4) affected execution paths, (5) related callers/siblings, (6) positive and negative controls, and (7) required regression evidence.

Sweep all applicable sibling surfaces before patching:
1. Sibling callers.
2. Shared utilities.
3. Alternative entry points.
4. Read and write paths.
5. Fresh and reuse paths.
6. Normal and failure paths.
7. Parent and worker behavior.
8. Related host adapters.
9. Other implementations of the same contract.

For each discovered sibling, record its location, contract (violated invariant if defective), root cause/trigger conditions where applicable, and disposition: confirmed in-scope (fix and verify), valid lookalike (preserve with evidence of the distinct contract), or unresolved/unowned (return evidence and requested scope to Parent; no edit or closure by the worker). Do not infer equivalence from spelling alone or blanket-replace similar conditions. Batch compatible fixes sharing one root cause; independently verify each affected path and distinct defect. Reject symptom-only patches when equivalent defects remain in scope. Prefer the simplest complete correction without speculative hardening or unrelated refactoring.

## 6. Regression-Aware Delta+Impact Re-Review & Follow-Up Revalidation

For every meaningful fix:
- Compare pre-fix and post-fix behavior; confirm the original defect is resolved and previously valid behavior remains intact.
- Check for newly introduced failure modes, affected downstream callers, and interactions across batched fixes.
- Verify both positive and negative controls; prefer RED-to-GREEN regression proof when reproducible. Never weaken assertions or alter expected behavior solely to get green tests.
- **Acceptance per finding:** Map the original failing witness, applicable preservation controls, and confirmed sibling paths/valid lookalikes to actual case identities, outcomes, exact candidate and fresh evidence (receipt where required). State why an otherwise expected witness is inapplicable; no universal three tests. Rerun affected witnesses on drift or prove evidence reuse. Missing required witness leaves the edit `FIXED` and evidence `UNVERIFIED`, never `VERIFIED` or resolved by a generic green check. This does not replace independent review or ledger gates.
- Use delta-first review with impact expansion: skip unrelated unchanged work, **but invalidate and re-review previously reviewed files whenever a shared contract or invariant changes**.

For standalone follow-up `/b3-review`:
- Pin current base and candidate (`HEAD` / working tree).
- Revalidate each prior finding against current code/behavior as **`RESOLVED`**, **`UNRESOLVED`** (incomplete fix), or **`NEW`** (newly discovered or fix-induced regression).
- Do not repeat already `RESOLVED` findings without new evidence; widen investigation when prior findings expose a broader systemic defect class.

## 7. Fresh Anti-Anchored Independent Final Review

Triggered when `final_review_required=true` as emitted by `src/guard/scope.rs` `derive_review_guidance` (`high_or_critical_risk`, `contract_or_invariant_change` [`>=1` contract or behavioral instruction file], `substantial_integrated_change` [`L`/`XL`/`XXL`], or `cross_boundary_change` [`>=3` module groups] — **including qualifying 1-task runs**), or dynamically on repeated same-class findings, significant fix-induced edits, or late discovery of missed behavioral defects.

Protocol:
1. Evaluate the actual integrated candidate cumulatively against the correct baseline (`base_sha..HEAD`).
2. Supply requirements, acceptance criteria, invariants, and shared contracts.
3. **Anti-anchoring:** Perform independent discovery **before** reading prior reviewer `PASS` verdicts or implementer justifications.
4. Reconcile historical findings only after independent discovery; check regressions, overlooked execution paths, and remaining behavioral coverage gaps.
5. Reuse an existing independent review **only** when candidate identity (SHA/tree hash over all reviewed + risk-bearing noise files), baseline, scope, freshness, `INDEPENDENT` status, and behavioral coverage remain demonstrably sufficient. Any material change invalidates affected evidence (`final_review_tree_hash`, `cross_unit_tree_hash`, `unit_tree_hash`). `b3-review-ledger-v1` keeps `final_review_status` schema-optional for legacy parsing compatibility, not as an effective-gate waiver; `/b3-ship`, `/b3-research-ship` (engineering diffs), and `/b3-review-loop` require `--final-review-status REVIEWED` and `review_independence=INDEPENDENT` whenever `final_review_required=true` (both `b3 guard run-check` and `review-ledger --action check` enforce required presence, status, freshness, and independence fail-closed; `review-ledger --action check` also validates a recorded status, and per-component blocker reconciliation preserves unresolved final-review blockers). Standalone `/b3-review` and `/b3-audit` never initialize or mutate ledgers.
