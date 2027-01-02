# v2.9.11 Wave 12 — Lightweight Workflow & Cross-Agent Handover (T040–T044)

Status: **IMPLEMENTED & VERIFIED** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## Deliverables
- **T040–T041 (Lightweight XS/S execution & adaptive workflow selection):** Refined `workflows/feature-implementation.md` and `workflows/references/context-routing.md` for crisp `XS` (direct build + verify) and `S` (brief plan + targeted test + risk review) fast paths with automatic escalation on any Scope.2 risk promotion (auth/authz, data integrity, shared contract, migration, critical workflow, release infra).
- **T042–T043 (Standardized cross-agent handover & checkpoint resume, `src/guard/packets.rs`):** Extended `b3 guard run-check --resume-packet` (both JSON and compact formats, zero new commands) with 5 portable cross-agent handover fields:
  - `handover_branch`
  - `handover_head`
  - `handover_completed_tasks` (reuses budget-trimmed `completed_ids`)
  - `handover_remaining_tasks` (explicit list of uncompleted task IDs)
  - `handover_auth_boundary=no_host_approval_transfer` (explicitly prevents transferring host-specific approval across agents/sessions)
- **T044 (Context loading optimization):** Added explicit lazy/bounded active-scope disclosure rule in `workflows/references/context-routing.md`; verified static always-on context remains `13,567 B`, `0` warnings (`0 B` growth).

## Verification
- `cargo test --offline --locked --test run_intelligence v2911_w12_` (JSON & compact handover fields)
- `cargo test --offline --locked --test eval_contracts`
- `b3 context measure --strict`: `13,567 B`, 0 warnings.
