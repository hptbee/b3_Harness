---
name: b3-ship
description: "Autonomous end-to-end delivery lifecycle ($b3-ship, resume, status). Not for standalone steps."
---

# b3-ship

**Action now:** resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo; `BLOCKED` if missing) and open `{B3_HOME}/workflows/ship.md` directly (`Preflight → Plan → [Scope → Build → Verify → Review → Commit] → Finalize`; skip `commands/b3-ship.md`). Continue until `PASS`, `FAIL`, `INCOMPLETE`, or `BLOCKED`. Never copy `skills/`.

- State under `{RUN_DIR}` (`b3 guard new-run`/`resolve-run`); commits in product repo. Dispatch continuously per `{B3_HOME}/workflows/references/dispatch-naming.md` (else `SINGLE_AGENT_LIMIT` in `{RUN_DIR}/progress.md`).
- Input: requirement/plan → run lifecycle; `resume [<run_id>]` → reconcile `{RUN_DIR}` & continue; `status [<run_id>|--all]` → report only.
