---
name: b3-research-ship
description: "Run the research-first autonomous delivery lifecycle (research, verification, formalization, optional impl, PR, merge gate). Not for lightweight read-only research."
---

# b3-research-ship

Resolve `B3_HOME` (`B3_HOME` env → `.b3/home` → host fallback → repo containing `workflows/research-ship.md`; else `BLOCKED`). Open `{B3_HOME}/workflows/research-ship.md` directly and follow it to the applicable terminal outcome. Never copy skills.

First `b3 guard worktree-lifecycle --namespace research-ship --action status`; `PREPARED` blocks resume/writes. Request/plan → lifecycle; `resume [<run_id>]` → verify per resume procedure before `resolve-run --set-current`; `status [<run_id>|--all]`/no work item → read-only.
