# Antigravity Host Validation & Outcome Feedback (`v1`)

**Date:** 2026-12-04  
**Host:** Antigravity (Windows; host version `UNKNOWN`)  
**Baseline revision:** `d9404f6e97c0521cd7c2b8a0e858e1555aace319` (`feat/v2.2-execution-reliability`, B3 `2.1.0`)  
**Scope:** Targeted real-host acceptance for `/b3-ship` execution on `D:\Project\b3_Harness` (T007).

## Observed Host Behavior vs. Static/Native Evidence

| Surface | Classification | Observed Evidence / Boundary |
| --- | --- | --- |
| `/b3-ship` command-skill activation | **Directly observed on Antigravity** | Loaded `adapters/command-skills/b3-ship/SKILL.md`, resolved `B3_HOME`, and executed `Preflight -> Plan -> Scope -> Build -> Verify -> Review` using `{RUN_DIR}`. |
| Parallel read-only subagent dispatch (`research`) | **Directly observed on Antigravity** | Dispatched 3 concurrent `research` subagents (`83c1969f`, `3315fd03`, `9ad219a8`) for `R02–R07`; all 3 returned independent structured findings to parent. |
| Independent review subagent (`b3-reviewer`) | **Directly observed on Antigravity** | Dispatched `b3-reviewer` (`fb46189d`) with `Model: pro` on the `T002–T006` diff. |
| Model routing (`requested` vs `actual`) | **Native verified / `actual_model=UNKNOWN`** | `b3 config get --route research --complexity medium --risk HIGH --host antigravity` returned `requested_model=pro`, `actual_model=UNKNOWN`; host does not expose subagent actual model ID to CLI. |
| Native deterministic guards (`b3 guard`, `b3 context`) | **Directly observed & native verified** | `new-run`, `resolve-run`, `plan-check`, `verify-run`, `precommit`, `review-ledger`, and `context measure --strict` ran directly in workspace (`0` LLM tokens for checks). |
| Billed token / latency / IDE hook telemetry | **`UNKNOWN` / `NOT_VERIFIED`** | Host billing/token counters and live IDE `PreCompact`/hook auto-triggers are not exposed to B3; never inferred from static byte counts. |
| Cross-host live parity (Cursor, Codex, Claude) | **`NOT_VERIFIED` on v2.2** | Covered statically via `adapters_and_hosts` and `hook_integration` suites; live UI runs deferred to v2.3. |

## Causal Closed-Loop Outcome Correlation (Sample)

- **Trigger:** `R02/R03` & `R04` audit (`T001`) identified gaps in shared-WT commit barrier enforcement (`precommit`), run replacement/missing-run ownership safety (`runs.rs`), and allowing `REVIEWED` status while unresolved findings remain (`review-ledger`).
- **Decision & Execution:** Fixed `src/guard/runs.rs` + `src/guard/precommit.rs` (`T002`) and `src/guard/ledger.rs` (`T004`, rejecting `REVIEWED` when unresolved findings remain without adding extra stagnation metadata), plus `0 B` always-on doc clarifications in `dispatch-naming.md`, `static-analysis.md`, and `runtime-verification.md` (`T003`, `T006`).
- **Observed Outcome & Recovery:** `eval_contracts` caught a `48 B` cap overrun on `static-analysis.md` (`6548 B > 6500 B`) -> tightened prose -> `15/15` pass; review-loop findings hardened `worker_root` matching, `GIT_*` env validation, run replacement locking, missing-run-dir fail-closed checks, and simplified ledger checks.
