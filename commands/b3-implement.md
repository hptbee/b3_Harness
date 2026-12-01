---
name: b3-implement
description: "Execute a specified change or plan via the default engineering loop (guards, tests, review). Not for plan-only or full lifecycle delivery."
---

# b3-implement

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo) and open `{B3_HOME}/skills/engineering/problem-solving/SKILL.md` directly (+ `{B3_HOME}/skills/engineering/specification-engineering/SKILL.md` when existing specifications leave gaps and the work is `>=M`, `>=MEDIUM`-risk incl. `XS`/`S` `HIGH`/`CRITICAL`, or behavior/ACs are unclear — skip spec/planning on clear `XS`/`S`+`LOW`-risk; + smallest matched domain/stack skill for React, Node, ASP.NET, Three.js, `database-engineering`, `observability-reliability`, `concurrency-safety`, etc.; load `{B3_HOME}/skills/engineering/verification/references/runtime-verification.md` when verifying live app/API/UI/DB/worker behavior).

- Single-hop execution (`Scope -> Plan -> Build -> Verify -> Review -> Fix -> Verify`); do **not** eagerly load `{B3_HOME}/workflows/feature-implementation.md` on routine tasks (reference only).
- Follow `{B3_HOME}/workflows/references/dispatch-naming.md` and `b3 config get --route implementation`: run 1-slice `XS` + `inline` builds inline on `main` when `implementation` resolves to `auto`; for worthwhile independent slices, run `b3 guard check-wave --partition` against active work and continuously dispatch admitted disjoint slices (`b3-impl-t00N`, no nested subagents) + concurrent `SHARED_READ_ONLY` risk-triggered reviewers (or when a non-`auto` `implementation` model differs from `main`); keep dependent implementation, tests, and docs together. Reuse current specifications, plans, contracts, discovery, and fresh matching worker verification evidence.
- This stays one execution request: do **not** run `/b3-review-loop` (`commands/b3-review-loop.md`) or escalate into `/b3-ship` (`commands/b3-ship.md`) unless explicitly asked.
