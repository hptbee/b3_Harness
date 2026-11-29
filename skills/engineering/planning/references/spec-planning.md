# Adaptive Spec Planning Checklist (On-Demand)

Load **only** for `>=M` size or `>=MEDIUM`-risk plans (skip on `XS/S`). Embed only relevant fields in `master-plan.md`.

## 1. Behavioral Acceptance Criteria (`AC1..ACn`)

Every `>=M` / `>=MEDIUM` task requires observable, test-ready ACs covering:
- **Positive:** primary outcome with concrete inputs and expected outputs/state.
- **Failure / error:** explicit invalid input, authz denial, timeout, or upstream failure (error code/state; zero silent swallow).
- **Boundary / state:** empty/zero/max limits, idempotency, concurrency, or cleanup/invalidation.
- **Measurable NFRs (when applicable):** concrete targets (`p95 <= 200ms`, `<= 1 query`, `WCAG AA`, `0 leaked listeners`)—**ban** vague adjectives (`fast`, `robust`, `clean`) and impl-coupled ACs (`calls helper Foo`).

## 2. Review Focus (Failure Modes)

Pin the top 2–4 implied failure modes for the risk tier (e.g., stale cache, partial write, authz bypass, race, compat break) directly to task ACs and checks so `Scope` and `Review` test real hazards.

## 3. Bidirectional Traceability & Signature Consistency

- **Forward (`REQ/INV -> Task -> Check`):** every `Original requirement` and `INV` maps to `>=1` task and `>=1` concrete check (0 orphans).
- **Backward (`Task -> REQ/INV`):** every task traces to a stated `REQ`/`INV` or shared prereq (0 scope creep).
- **Cross-task consistency:** verify shared types, endpoints, CLI flags, error shapes, and `files`/`read_only_deps` match across producer and consumer tasks.

## 4. `Consumes / Produces` Contract (`depends_on` tasks)

```markdown
- interfaces:
  - Produces: `<symbol/endpoint/schema/file + exact shape or exit contract>`
  - Consumes: `<upstream T00X output + required precondition>`
```
