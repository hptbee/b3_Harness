---
name: b3-ship
description: "Autonomous end-to-end delivery lifecycle ($b3-ship, resume, status). Not for standalone steps."
---

# b3-ship

**Action now:** run the full lifecycle (`Preflight → Plan → [Scope → Build → Verify → Review → Commit] → Finalize`) until `PASS`, `FAIL`, `INCOMPLETE`, or `BLOCKED`. Do not stop after Plan or between ready tasks — continue in this session.

1. Resolve `B3_HOME` (first match containing `workflows/ship.md`: `B3_HOME` env, product `.b3/home`, host global fallback, or this repo; else `BLOCKED`). Never copy B3 `skills/` into the product repo.
2. **Single-hop load:** open and follow `{B3_HOME}/workflows/ship.md` directly (do not waste a hop reading `commands/b3-ship.md`).
3. Write checkpoints under `{RUN_DIR}` (`~/.b3/state/<repo-key>/ship/runs/<run_id>/` via `b3 guard new-run`/`resolve-run` and `current/<wt-key>`) and commit in this product repo. Dispatch independent wave workers and isolated reviewer/fixer subagents continuously per `{B3_HOME}/workflows/references/dispatch-naming.md` (no nested worker fan-out); otherwise record `SINGLE_AGENT_LIMIT` in `{RUN_DIR}/progress.md`.
4. Arguments: story/requirement/bug/refactor/plan path → run lifecycle; `resume [<run_id>]` → reconcile `{RUN_DIR}` (`b3 guard resolve-run` / `current/<wt-key>` or `<run_id>`) with Git & continue; `status [<run_id>|--all]` → report only.
5. **PR lifecycle:** follow `{B3_HOME}/workflows/references/pr-template.md` (`b3 pr describe --preserve-human-sections`) and `{B3_HOME}/skills/engineering/pr-feedback/SKILL.md` for cumulative PR descriptions and coalesced update comments (no auto-merge).
