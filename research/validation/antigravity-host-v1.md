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

## Targeted Live Continuous Implementation Trace (Disposable Local Repo)

- **Setup:** Disposable Git repo `b3-ag-live-trace` (`base=1999c85`, deleted after completion), `b3 2.2.0`, `max_concurrency=2`, `SHARED_DISJOINT_WRITES`, DAG `A -> B` (`A@output_ready`) and independent `E` (`plan-check`: `PLAN_OK: tasks=3 eligible=2 critical_path=A->B metric=hops`).
- **Observed Wave 1 & Continuous Unlock Timeline (UTC):**
  1. `11:38:42Z`: `check-wave --partition --max-concurrency 2 --wave-specs "A=a.txt;E=e.txt"` -> `WAVE_OK: disjoint (2 tasks, 2 paths)`; recorded dispatches `A:ag-a` and `E:ag-e`.
  2. `11:38:49Z`–`11:38:50Z`: Dispatched real concurrent `self` subagents `A` (`a0eae065`) and `E` (`3b439cb9`).
  3. `11:39:03Z`: `A` (`a0eae065`) completed (`output_ready`, `a.txt` modified) 3s before `E` (`3b439cb9`, which completed at `11:39:06Z` with `CLI_VERSION=b3 2.2.0`).
  4. `11:39:15Z`–`11:39:22Z`: Reconciled `A` (`DISPATCH_EXITED`, `A.verify` `VERIFY_PASS` on `a.txt`) while `E` remained un-reconciled in state, then ran `check-wave --partition --max-concurrency 2 --active-specs "E=e.txt" --verified-dirty-paths a.txt --wave-specs "B=b.txt" --wave-reads "B=a.txt"` -> `admitted_tasks=B available_slots=1 active_tasks=E` (proving `check-wave` admission respects active state and unlocks `B`).
  5. `11:39:31Z`–`11:39:44Z`: Exited `E` (`E.verify` `VERIFY_PASS`) first, then dispatched `self` subagent `B` (`5da6b085`), which read `a.txt` and wrote `consumed: output_ready from worker A` to `b.txt`, exited (`DISPATCH_EXITED`), passed `ALL.verify` (`VERIFY_PASS`) + `PRECOMMIT_OK`, and committed (`f0dee1e`).
- **Observed Boundaries / `UNKNOWN`:** `actual_model` and billed token counts remain `UNKNOWN` (not exposed by Antigravity); live Wave 1 concurrency (`A` + `E` active together) was directly observed, whereas `E` exited before `B` launched so live overlapping `B`+`E` subagent execution was **`NOT_VERIFIED`** (covered deterministically in `tests/run_intelligence.rs` `s32`). `mechanical-check --worker-changes` without `--wave-specs` returned `MECHANICAL_FAIL` (strict attribution flag preserved); temp directories removed cleanly after trace.

## v2.3 Environment Engineering & Targeted Continuous Overlap Probes (`f3348ac` / `44fe027`)

### 1. Disposable Local Env Behavioral & Persistence Probe (`T005`)
- **Setup:** Disposable directory `$env:TEMP\b3-v23-env-probe` running a bounded Python `ThreadingHTTPServer` bound to `127.0.0.1:0` with SQLite `probe.db` and `server.log`.
- **Observed Binding & Behavior:**
  - Verified exact instance binding via `GET /health` -> `200` (`pid=24144`, `port=14735`, bound to `probe.db`).
  - Verified persistence via `POST /items` (`{"name":"v23-probe-item"}`) -> `201` (`id=1`) followed by `GET /items` -> `200` (`count=1`, `item0=v23-probe-item`).
  - Inspected `server.log` (`STARTED pid=24144 port=14735`, `PERSIST id=1 name=v23-probe-item`, HTTP access entries), then terminated PID `24144` (`EXITED=True`) and deleted temp dir (`CLEANED=True`).

### 2. Targeted Antigravity Continuous Dispatch & Overlap Trace (`T006`)
- **Setup:** Disposable Git repo `b3-v23-overlap-trace` (`base=1e2cd42`, isolated `B3_STATE_DIR`, cleaned after completion), `max_concurrency=2`, `SHARED_DISJOINT_WRITES`, DAG `A -> B` and independent `E` (`plan-check`: `PLAN_OK: tasks=3 eligible=2 critical_path=A->B metric=hops`; `check-wave`: `WAVE_OK: disjoint (2 tasks, 2 paths)`).
- **Observed Timeline (UTC):**
  1. `12:26:49Z`–`12:26:51Z`: Parent launched concurrent `self` subagents `A` (`c7dc6552`) and `E` (`8ceb33f0`).
  2. `12:27:01.935Z`–`12:27:01.965Z`: `A` wrote `a.txt` (`output_ready from worker A`); completion delivered at `12:27:05Z`.
  3. `12:27:04.822Z`–`12:27:25.998Z`: `E` ran its bounded ~21s multi-tick local check and wrote `e.txt` (`E` message delivered at `12:27:35Z`).
  4. `12:27:12Z`–`12:27:13.863Z` (**while `E` was actively executing**): Parent reconciled `A` (`DISPATCH_EXITED`, `A.verify` `VERIFY_PASS`) and ran `check-wave --partition --max-concurrency 2 --active-specs "E=e.txt" --verified-dirty-paths a.txt --wave-specs "B=b.txt" --wave-reads "B=a.txt"` -> `admitted_tasks=B available_slots=1 active_tasks=E`.
  5. `12:27:18Z`–`12:27:26Z` (**before `E` exited on disk at `12:27:25.998Z` / `12:27:35Z` delivery**): Parent invoked `self` subagent `B` (`4bc8b7f0`, created `12:27:26Z`). Due to Antigravity subagent turn startup latency (~5–13s), `B`'s command executed at `12:27:31.692Z`–`12:27:31.726Z` (consuming `a.txt` into `b.txt`, message delivered `12:27:36Z`).
  6. Shared-WT commit barrier blocked premature commit (`exit=1`, `PRECOMMIT_FAIL`) while `B, E` were active; after exiting `E` & `B`, `ALL.verify` (`VERIFY_PASS`) + `PRECOMMIT_OK` committed `de47f01` and removed all temp dirs (`TRACE_CLEANED=True`).
- **Honest Boundary:** Parent `check-wave` admission (`available_slots=1`) and `invoke_subagent` launch of `B` (`12:27:18Z`) occurred genuinely while `E` was active on disk (`12:27:04.8Z`–`12:27:25.998Z`) and before `E`'s completion event arrived (`12:27:35Z`). However, because subagent turn startup took ~5–13s, `B`'s shell command timestamp (`12:27:31.692Z`) fell ~5.7s after `E`'s final file write (`12:27:25.998Z`). True simultaneous OS-process execution of `B`+`E` subagent tool commands remains **`NOT_VERIFIED`** under Antigravity turn scheduling.
