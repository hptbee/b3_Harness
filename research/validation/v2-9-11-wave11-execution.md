# v2.9.11 Wave 11 — Agent Execution Quality (T034–T039)

Status: **IMPLEMENTED & VERIFIED** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## Deliverables
- **T034 (Automatic continuation & blocker handling):** Codified in `workflows/feature-implementation.md` — blocked tasks never halt independent eligible tasks; dependent tasks wait cleanly on DAG prerequisites without assuming owner authorization.
- **T035 (Dependency-aware cross-wave scheduling):** Verified native `b3 guard plan-check` on the 48-task 13-Wave DAG (`PLAN_OK: kind=ship version=3 tasks=48`, 0 cycles, exact critical path and cross-wave eligibility).
- **T036 (Scope creep prevention):** Added 3-way mid-task discovery classification in `workflows/feature-implementation.md` (`in-scope defect` → fix; `intent-change` → replan; `unrequested scope-creep` → brief backlog, never silently absorb).
- **T037 (Progress checkpoint & incremental push):** Clarified verified local commits as incremental checkpoints while push/merge require explicit authorization (`workflows/feature-implementation.md`).
- **T038 (Evidence-based task completion):** Separated `output_ready` (code written) vs `verified` (fresh receipt) vs `completed` (verified + reviewed + committed SHA), preventing premature completion from narrative summaries alone.
- **T039 (Stalled execution detection & recovery):** Added explicit **Stall signatures & deterministic recovery** in `review-loop/convergence.md` (identical failed-command repeat, unchanged recurring finding, `A -> B -> A` oscillation, fixer zero-diff churn, repeated full-suite runs without code delta → pivot approach, shrink repro, continue independent tasks, or halt honestly `STUCK`/`INCOMPLETE`; zero background daemon).

## Verification
- `cargo test --offline --locked --test eval_contracts` (enforces all workflow contracts & byte caps)
- `b3 context measure --strict`: `13,567 B`, 0 warnings (`0 B` always-on growth).
