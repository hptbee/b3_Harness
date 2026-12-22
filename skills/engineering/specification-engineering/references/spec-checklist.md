# Specification Checklist (On-Demand)

Load for **`>=M` size or `>=MEDIUM`-risk tasks (including `XS`/`S` `HIGH`/`CRITICAL` security, authz, data-integrity, or concurrency changes)**; omit **only** on clear `XS`/`S` + `LOW`-risk tasks. Embed only relevant fields inline or in `master-plan.md` (never create a mandatory standalone `spec.md`).

## 1. Requirement Quality Gate

Before planning or coding meaningful-risk work, check:
- **Completeness & clarity:** original objective, observable outcomes, scope/exclusions, and preserved behavior are explicit with concrete pass/fail wording.
- **Consistency & conflicts:** no contradicting requirements, ACs, error shapes, or existing repo contracts; never silently pick a winner between conflicting sources.
- **Testability & measurability:** concrete targets (`p95 <= 200ms`, `<= 1 query`, `WCAG AA`, `0 leaked listeners`); ban vague adjectives (`fast`, `robust`, `clean`) and impl coupling (`calls helper Foo`).
- **Failure & boundary gaps:** underspecified error/timeout/retry/authz denial paths, missing empty/zero/max/duplicate boundaries, and hidden repo-evidenced dependencies are resolved from evidence or escalated to Parent (`clarification-gate.md`).
- **Rule provenance:** separate confirmed repo facts, labeled reversible implementation assumptions, and material user decisions; never invent domain rules.

## 2. Specification Delta Model (Existing Systems)

Classify touched behavior before editing so migrations and preserved guarantees stay explicit:
- **`ADDED`:** new observable behavior, inputs, outputs, and failure handling.
- **`MODIFIED`:** prior contract vs new contract (note affected consumers and compatibility/migration window).
- **`REMOVED`:** **inverted check** — inspect baseline behavior first, prove the old execution path is gone and consumers migrated (never flag a removed requirement as "missing implementation").
- **`RENAMED`:** name changes while behavior stays equivalent; verify new name preserves baseline guarantees without forcing unrelated symbol renames.
- **`PRESERVED`:** existing valid behavior and positive controls that must remain intact after the change.

## 3. Behavioral Acceptance Criteria (`AC1..ACn`)

Every `>=M` or `>=MEDIUM`-risk task requires observable, test-ready ACs covering:
- **Positive:** primary outcome with concrete inputs and expected outputs/state.
- **Failure / error:** explicit invalid input, authz denial (`403`/reject), timeout, or upstream failure (error code/state; zero silent swallow).
- **Boundary / state:** empty/zero/max limits, idempotency, concurrency, or cleanup/invalidation.
- **Measurable NFRs (when applicable):** concrete targets with reproducible probes.

## 4. Bidirectional & Selective Field-Level Traceability (`M:N`)

- **Chain (`REQ/INV -> Task -> Check`):** `REQ / INV -> Contract -> Task -> Behavioral Check -> Executed Evidence` (`0` orphans; one task or integrated check may cover multiple `REQ`/`INV`/`AC`s — never force artificial `1:1` splits).
- **Backward (`Task -> REQ/INV`):** every task traces to `>=1` stated `REQ`/`INV` or shared prereq (`0` scope creep).
- **Selective field-level mapping:** trace exact field names, nullability, constraints, and error shapes on significant API/schema changes, shared structs, state/lifecycle fields, permission/ownership decisions, and data-integrity constraints.
- **Honesty boundary:** deterministic metadata presence (`plan-check`) checks structure and edges, **never** business-logic correctness.

## 5. State Transitions, Invariants & Failure Focus

- **State machine:** enumerate valid states, triggers, preconditions, postconditions, terminal states, and forbidden transitions (explicit rejection; zero silent no-op or partial mutation).
- **Runtime invariants:** pin persistence, idempotency, concurrency/locking, and rollback/cleanup invariants across failure or retry boundaries.
- **Review Focus:** pin the top 2–4 implied failure modes directly to task ACs and checks so `Scope` and `Review` test real hazards.

## 6. Specification Drift & Change-Impact

- **Detect drift:** flag whenever discovered code constraints, upstream contracts, or proposed edits diverge from stated `REQ`/`INV` or `AC1..ACn`.
- **Assess impact:** trace affected `REQ/INV -> Contract -> Task -> Check` links, shared error/type signatures, failure modes, and security/authz assumptions.
- **Re-anchor cleanly:** update or retire stale ACs, mark invalidated tasks/claims as needing re-planning or re-verification, and escalate material requirement conflicts to Parent (`clarification-gate.md`).
