---
name: b3-plan
description: "Produce a scoped, dependency-aware implementation plan with verification steps without editing product code. Not for implementation or full lifecycle delivery."
---

# b3-plan

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo) and produce a scoped, dependency-aware implementation plan; keep single-area edits inline/lightweight and stay plan-only unless implementation was explicitly requested.

- **Skills:** `{B3_HOME}/skills/engineering/planning/SKILL.md` (+ `{B3_HOME}/skills/engineering/specification-engineering/SKILL.md` when `>=M`, `>=MEDIUM`-risk incl. `XS`/`S` `HIGH`/`CRITICAL`, or unclear requirements — skip on clear `XS`/`S`+`LOW`-risk; `{B3_HOME}/skills/architecture/simplest-correct/SKILL.md` when choosing system shape).
- **Parallel discovery:** on multi-area work, run concurrent `SHARED_READ_ONLY` codebase/dep/risk scouts per `{B3_HOME}/workflows/references/dispatch-naming.md`; Parent synthesizes 1 plan (single-area stays inline).
- **Sizing, 3-way deps & critical path:** size cohesively (`>~800 LOC`/`>2` areas heuristic, module + unit tests paired, no micro-slices), extract small shared contracts early to unlock parallel work, separate hard `depends_on` vs `files`+`read_only_deps` RW conflicts vs single-writer/worktree integration constraints (no fake `depends_on`), and order ready tasks by downstream unlocks, grounded complexity/runtime, and risk/isolation cost.
- **Model routing (independent of parallelism):** scheduling (inline vs concurrent scouts) is decided by task scope/dependencies above, never disabled by `model=auto`. Resolve `b3 config get --route planning` per `dispatch-naming.md`: if the host supports subagents and the routed `planning` model differs from `main` (non-`auto`), run dispatched planning subagent(s) (or a read-only planning subagent for single-area work) on that model; when `auto`/unset, keep the chosen inline or parallel schedule on `main`'s model.
