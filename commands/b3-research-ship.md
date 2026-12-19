---
name: b3-research-ship
description: "Run the research-first autonomous delivery lifecycle (research, verification, formalization, optional impl, PR, merge gate). Not for lightweight read-only research."
---

# b3-research-ship

Resolve `B3_HOME` (`B3_HOME` env → `.b3/home` → host fallback → repo containing `workflows/research-ship.md`; else `BLOCKED`). Open `{B3_HOME}/workflows/research-ship.md` directly and follow it to the applicable terminal outcome. Never copy skills into the product repo.

Research request or existing plan → run. `resume [<run_id>]` → run read-only `b3 guard run-check --namespace research-ship` (`workflows/references/research-ship-resume.md`) before `resolve-run --set-current` and continue. `status [<run_id>|--all]` → read-only report.
