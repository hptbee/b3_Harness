---
name: b3-research-ship
description: "Run the research-first autonomous delivery lifecycle (research, verification, formalization, optional impl, PR, merge gate). Not for lightweight read-only research."
---

# b3-research-ship

Resolve `B3_HOME` (`B3_HOME` env → `.b3/home` → host fallback → repo containing `workflows/research-ship.md`; else `BLOCKED`). Open `{B3_HOME}/workflows/research-ship.md` directly and follow it to the applicable terminal outcome. Never copy skills into the product repo.

Research request or existing plan → run. `resume [<run_id>]` → reconcile via `b3 guard resolve-run --namespace research-ship` and continue. `status [<run_id>|--all]` → read-only report. For PR descriptions, coalesced update comments, and feedback, follow `{B3_HOME}/workflows/references/pr-template.md` (`b3 pr describe --preserve-human-sections`) and `{B3_HOME}/skills/engineering/pr-feedback/SKILL.md`.
