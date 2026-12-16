---
name: b3-ship
description: "Run the autonomous end-to-end delivery lifecycle from requirement/plan to completion, resume, or status. Not for standalone planning, implementation, or review."
---

# b3-ship

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo containing `workflows/ship.md`; else `BLOCKED`) and open `{B3_HOME}/workflows/ship.md` (`Preflight → Plan → [Scope → Build → Verify → Review → Commit] → Finalize`) until `PASS`, `FAIL`, `INCOMPLETE`, or `BLOCKED`. Never copy `skills/` into a product repo. Do not stop after Plan or between ready tasks.

- Arguments: story/requirement/bug/refactor/plan path → run lifecycle; `resume [<run_id>]` → reconcile `{RUN_DIR}` (`b3 guard resolve-run` / `current/<wt-key>` or `<run_id>`) with Git & continue; `status [<run_id>|--all]` → report only.
- Dispatch isolated reviewer/fixer and independent wave workers continuously per `{B3_HOME}/workflows/references/dispatch-naming.md` (no nested worker fan-out); otherwise record `SINGLE_AGENT_LIMIT` in `{RUN_DIR}/progress.md`.
- **PR lifecycle:** when opening or updating a PR on Finalize, follow `{B3_HOME}/workflows/references/pr-template.md` (`b3 pr describe --preserve-human-sections`) and `{B3_HOME}/skills/engineering/pr-feedback/SKILL.md` (coalesced update comments; never auto-merge).
