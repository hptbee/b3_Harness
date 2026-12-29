# Shared Build Method (On-Demand)

Loaded from `problem-solving/SKILL.md` Build step for promoted, consequential or packetized tasks, inline or dispatched. Skip on clear `XS`/`S`+`LOW` fast-path edits only after intent promotion is ruled out (Ship Scope.2); if a packet signals higher intent/risk than its assigned route, report drift to Parent before affected edits. Keep test design in `testing-strategy` and evidence rules in `verification`.

## 1. Context, Identity & Contract Reuse

- Consume the current task packet (`b3 guard run-check --packet <T00N>`) or equivalent inline context, including legacy plans/packets without newer optional planner fields.
- Reuse declared ACs, invariants, owned paths, read-only dependencies, dependency outputs, checks, and fingerprints without rediscovering what Parent already established.
- Revalidate task identity and scope on resume or input drift. Return material contract gaps to Parent while continuing independent work.

## 2. Prevent the Wrong Implementation

Before editing promoted, consequential or packetized behavior (no mandatory reasoning transcript):
1. Establish **what must change** and **what must remain true**.
2. Inspect the relevant caller, state owner or side effect, and nearest existing pattern.
3. Identify 1-3 realistic counterexamples: plausible wrong implementations and the smallest observations distinguishing them from the required result. Reuse applicable planning pre-mortem/failure-mode witnesses; let them influence implementation and check choice.
4. Derive the expected outcome independently of the new code.

Implement the **smallest complete observable behavior** (correctness and safety take precedence over brevity; keep routine low-risk changes lightweight):
- Order of preference: remove unnecessary behavior → reuse existing authoritative implementation → simplify or extend existing behavior → introduce new code only for demonstrated gaps.
- Prefer one authoritative write or decision point; avoid parallel implementations of the same invariant and speculative fallback paths or compatibility layers.
- Require a concrete current need for new abstractions, configuration, persistence, or dependencies.
- Reconsider the approach when a small behavioral change produces disproportionate implementation complexity.
- Cover relevant alternate entry points, retries, and fallbacks; preserve necessary error handling, lifecycle boundaries, concurrency guarantees, and recovery behavior.
- Verify one representative path before propagating a pattern across siblings.
- Remove superseded implementation residue within scope; avoid speculative hardening, unrequested layers, or unrelated cleanup.

## 3. Check & Tool Selection

- Select checks by **intent, domain, phase, and risk**. File extensions and packet `suggested_skills` are hints; a trimmed hint must never remove a required check.
- Reuse Parent check discovery and read known targets directly. Use native search or live Serena for symbol references, and a fresh Codebase Memory graph when cross-module impact warrants it; fall back to current source if unavailable or stale.

## 4. Lightweight Self-Check & Bounded Repair Before Handoff

Before handing off to independent review (lightweight within Build; **cannot** issue an independent review verdict or self-certify):
1. Inspect the cumulative owned diff against accepted criteria and invariants (`implementation-convergence.md` on `>=M`/`>=MEDIUM`): catch missing, partial, contradictory, or unrequested behavior, unintended side effects, and missing evidence.
2. Classify confirmed in-scope failures before patching:
   - `product_defect` — fix the authoritative root cause, not a symptom.
   - `faulty_test` — prove why the expectation contradicts the spec/contract before updating (never weaken tests or mutate ACs to turn green).
   - `selection_mistake` — fix target filter/file/suite so the required case actually executes.
   - `infrastructure_failure` — report honestly (`UNKNOWN / INCOMPLETE`) instead of masking or retrying blindly.
3. Preserve earlier evidence. Retry only with new evidence or a changed hypothesis within existing budgets. Stop on no progress, missing authority, ownership conflict, or unresolved contract drift.
4. While iterating, rerun the **failing case plus the smallest related set** that could catch a regression from the fix (including a valid control), or run the required suite directly when cheaper. Preserve `REUSE`/`LOCAL`/`BATCH`/`FULL` and every `FULL` trigger; invalidate affected proof after edits.

## 5. Ownership & Compact Handoff

- **Workers:** run assigned `LOCAL` verification and return receipts plus `pending_shared_checks`. No nested agents, plan edits, shared-ledger writes, commits, or self-certification.
- **Parent:** owns shared checks (`BATCH`/`FULL`), integration, final independent review, Git commits, and delivery.
- **Compact handoff:** map each criterion to observed outcome, evidence ref, changed scope, remaining gaps, and `pending_shared_checks`. Send the relevant failure delta and log ref, preserving independent failures without repeating full logs.
