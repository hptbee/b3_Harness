# v2.9.11 T012 — Native run reconciliation regression

Status: **ALREADY_SUFFICIENT** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## Source audit & evidence
Inspected `src/guard/runs.rs` (`7133`, `7183-7188`):
- Run reconciliation compares each task's `row.spec_fingerprint` against `compute_all_task_contract_fps()` (per-task contract fingerprint, not `whole_plan_fingerprint`), so global plan version bumps or `## Plan changes` edits never trigger `CONTRACT_FINGERPRINT_CHANGED` on unchanged tasks.
- T004 baseline confirmed all active dispatch, ownership (`DISPATCH_IDENTITY_MISMATCH` RC 2), watched-path staleness (`TASK_INVALIDATED`), completed receipt retention for independent tasks, transitive dependent invalidation (`WAITING_PREREQ`), and resume-packet attention (`RESUME_ATTENTION`) controls behave correctly.

## Disposition & verification
- **Disposition:** `ALREADY_SUFFICIENT` — no production edits to `src/guard/runs.rs`.
- **Verification selector:** `cargo test --offline --locked --test run_intelligence s03_selective_transitive_invalidation_diamond_dag -- --exact` (PASS in authoritative run `20270102-1054-v2911-adaptive-governance-dx`).
