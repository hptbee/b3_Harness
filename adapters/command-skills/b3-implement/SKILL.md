---
name: b3-implement
description: "Execute one specified change or plan ($b3-implement). Not for plan-only or full lifecycle."
---

# b3-implement

**Action now:** resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo) and execute one change/plan (`Scope -> Plan -> Build -> Verify -> Review -> Fix -> Verify`; never run `/b3-review-loop` or `/b3-ship` unless explicitly asked).

- Open `{B3_HOME}/skills/engineering/problem-solving/SKILL.md` directly (single-hop; skip `workflows/feature-implementation.md` on routine tasks) + `{B3_HOME}/skills/engineering/specification-engineering/SKILL.md` when specs have gaps on `>=M`, `>=MEDIUM`-risk incl. `XS`/`S` `HIGH`/`CRITICAL`, or unclear ACs (skip spec/planning on clear `XS`/`S`+`LOW`-risk) + smallest domain skill / `runtime-verification.md` on demand.
- Per `{B3_HOME}/workflows/references/dispatch-naming.md` & `b3 config get --route implementation`: use the shared dispatch fast-path for 1-slice `XS` + `inline`; else run `b3 guard check-wave --partition` and dispatch disjoint slices (`b3-impl-t00N`, no nested subagents) + `SHARED_READ_ONLY` risk-triggered reviewers. Reuse current specs, plans, contracts, discovery, and fresh receipts.
