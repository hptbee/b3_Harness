---
name: b3-ship
description: "Run the autonomous end-to-end delivery lifecycle from requirement/plan to completion, resume, or status. Not for standalone planning, implementation, or review."
---

# b3-ship

**Action now:** resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo; `BLOCKED` if missing) and open `{B3_HOME}/workflows/ship.md` (`Preflight → Finalize`) until `PASS`, `FAIL`, `INCOMPLETE`, or `BLOCKED`. Never copy `skills/`; continue all ready tasks.

- Input: first `b3 guard worktree-lifecycle --action status`; `PREPARED` blocks resume/writes. Requirement/plan → lifecycle; `resume [<run_id>]` → verify before `resolve-run --set-current`; `status [<run_id>|--all]`/no work item → read-only.
- Dispatch isolated reviewers/fixers and independent waves continuously per `{B3_HOME}/workflows/references/dispatch-naming.md`; else record `SINGLE_AGENT_LIMIT` in `{RUN_DIR}/progress.md`.
