---
name: b3-ship
description: "Run the autonomous end-to-end delivery lifecycle from requirement/plan to completion, resume, or status. Not for standalone planning, implementation, or review."
---

# b3-ship

**Action now:** resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo; `BLOCKED` if missing) and open `{B3_HOME}/workflows/ship.md` (`Preflight → Plan → [Scope → Build → Verify → Review → Commit] → Finalize`) until `PASS`, `FAIL`, `INCOMPLETE`, or `BLOCKED`. Never copy `skills/` into a product repo or stop between ready tasks.

- Input: requirement/plan → run lifecycle (`b3 guard new-run`/`resolve-run`); `resume [<run_id>]` → reconcile `{RUN_DIR}` with Git & continue; `status [<run_id>|--all]` → report only.
- Dispatch isolated reviewers/fixers and independent waves continuously per `{B3_HOME}/workflows/references/dispatch-naming.md`; else record `SINGLE_AGENT_LIMIT` in `{RUN_DIR}/progress.md`.
