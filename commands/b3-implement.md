---
name: b3-implement
description: "Execute a specified change or plan via the default engineering loop (guards, tests, review). Not for plan-only or full lifecycle delivery."
---

# b3-implement

**Action now:** resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo) and open `{B3_HOME}/skills/engineering/problem-solving/SKILL.md` directly (+ `{B3_HOME}/skills/engineering/specification-engineering/SKILL.md` when specs have gaps on `>=M`, `>=MEDIUM`-risk incl. `XS`/`S` `HIGH`/`CRITICAL`, or unclear ACs — skip spec/planning on clear `XS`/`S`+`LOW`-risk; + smallest matched domain skill / `runtime-verification.md` on demand).

- Single-hop (`Scope -> Plan -> Build -> Verify -> Review -> Fix -> Verify`); do **not** eagerly load `{B3_HOME}/workflows/feature-implementation.md` on routine tasks.
- Per `{B3_HOME}/workflows/references/dispatch-naming.md` & `b3 config get --route implementation`: use the shared dispatch fast-path for 1-slice `XS` + `inline`; else run `b3 guard check-wave --partition` and dispatch disjoint slices (`b3-impl-t00N`, no nested subagents) + `SHARED_READ_ONLY` risk-triggered reviewers. Reuse current specs, plans, contracts, discovery, and fresh receipts.
- Stays one request: do **not** run `/b3-review-loop` or escalate into `/b3-ship` unless explicitly asked.
