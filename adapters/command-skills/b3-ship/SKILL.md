---
name: b3-ship
description: "Autonomous end-to-end delivery lifecycle ($b3-ship, resume, status). Not for standalone steps."
---

# b3-ship

**Action now:** resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo; `BLOCKED` if missing) and open `{B3_HOME}/workflows/ship.md` directly (`Preflight → Finalize`; skip `commands/b3-ship.md`). Continue until `PASS`, `FAIL`, `INCOMPLETE`, or `BLOCKED`. Never copy `skills/`.

- State in `{RUN_DIR}`; product repo commits. Dispatch continuously per `{B3_HOME}/workflows/references/dispatch-naming.md` (else `SINGLE_AGENT_LIMIT` in `{RUN_DIR}/progress.md`).
- Input: first `b3 guard worktree-lifecycle --action status`; `PREPARED` blocks resume/writes. Requirement/plan → lifecycle; `resume [<run_id>]` → verify before `resolve-run --set-current`; `status [<run_id>|--all]`/no work item → read-only.
