# Specification Checklist (On-Demand)

Load for **`>=M` size or `>=MEDIUM`-risk tasks (including `XS`/`S` `HIGH`/`CRITICAL` security, authz, data-integrity, or concurrency changes)**; omit **only** on clear `XS`/`S` + `LOW`-risk tasks. Embed only relevant fields inline or in `master-plan.md` (never create a mandatory standalone `spec.md`).

## 1. Behavioral Acceptance Criteria (`AC1..ACn`)

Every `>=M` or `>=MEDIUM`-risk task requires observable, test-ready ACs covering:
- **Positive:** primary outcome with concrete inputs and expected outputs/state.
- **Failure / error:** explicit invalid input, authz denial (`403`/reject), timeout, or upstream failure (error code/state; zero silent swallow).
- **Boundary / state:** empty/zero/max limits, idempotency, concurrency, or cleanup/invalidation.
- **Measurable NFRs (when applicable):** concrete targets (`p95 <= 200ms`, `<= 1 query`, `WCAG AA`, `0 leaked listeners`)—**ban** vague adjectives (`fast`, `robust`, `clean`) and impl-coupled ACs (`calls helper Foo`).

## 2. Review Focus (Failure Modes)

Pin the top 2–4 implied failure modes for the risk tier (e.g., stale cache, partial write, authz bypass, race, compat break) directly to task ACs and checks so `Scope` and `Review` test real hazards.

## 3. Bidirectional Traceability (`M:N`) & Signature Consistency

- **Many-to-many (`M:N`) forward (`REQ/INV -> Task -> Check`):** every `Original requirement` and `INV` maps to `>=1` task and `>=1` concrete check (`0` orphans; one task or integrated check may verify multiple `REQ`/`INV`/`AC`s, and a cross-cutting `REQ`/`INV` may span multiple tasks—never force artificial `1:1` splits).
- **Backward (`Task -> REQ/INV`):** every task traces to `>=1` stated `REQ`/`INV` or shared prereq (`0` scope creep).
- **Cross-task consistency:** verify shared types, endpoints, CLI flags, error shapes, and `files`/`read_only_deps` match across producer and consumer tasks.

## 4. State Transitions & Invariants

- **State machine:** enumerate valid states, triggers, preconditions, postconditions, and terminal states before implementation.
- **Forbidden transitions:** specify invalid state jumps and required rejection behavior (explicit error/status; zero silent no-op or partial mutation).
- **Runtime invariants:** pin persistence, idempotency, concurrency/locking, and rollback/cleanup invariants across failure or retry boundaries.

## 5. Specification Drift & Change-Impact

- **Detect drift:** flag whenever discovered code constraints, upstream contracts, or proposed edits diverge from stated `REQ`/`INV` or `AC1..ACn`.
- **Assess impact:** trace affected `REQ/INV -> Task -> Check` links, shared error/type signatures, failure modes, and security/authz assumptions.
- **Re-anchor cleanly:** update or retire stale ACs, mark invalidated tasks/claims as needing re-planning or re-verification, and escalate material requirement conflicts to Parent (`clarification-gate.md`).
