---
name: b3-implement
description: "Execute one specified change or plan ($b3-implement). Not for plan-only or full lifecycle."
---

# b3-implement

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host fallback, or this repo) and execute one change/plan (`Scope -> Plan -> Build -> Verify -> Review -> Fix -> Verify`; do **not** run `/b3-review-loop` or escalate into `/b3-ship` unless explicitly asked).

- Open `{B3_HOME}/skills/engineering/problem-solving/SKILL.md` directly (single-hop; skip `workflows/feature-implementation.md` on routine tasks) + `{B3_HOME}/skills/engineering/specification-engineering/SKILL.md` when specs have gaps on `>=M`, `>=MEDIUM`-risk incl. `XS`/`S` `HIGH`/`CRITICAL`, or unclear behavior (skip spec/planning on clear `XS`/`S`+`LOW`-risk) + smallest matching domain skill (`skills/{frontend,backend,threejs,architecture,engineering}/*`, incl. `dotnet-backend`, `threejs`, `database-engineering`, `observability-reliability`, `concurrency-safety`) + `verification/references/runtime-verification.md` for live runtime probes.
- Per `{B3_HOME}/workflows/references/dispatch-naming.md` & `b3 config get --route implementation`: run 1-slice `XS` + `inline` inline on `main` when `auto`; for independent slices, run `b3 guard check-wave --partition` against active work and dispatch disjoint slices (`b3-impl-t00N`, no nested subagents) + concurrent `SHARED_READ_ONLY` risk-triggered reviewers (or when non-`auto` `implementation` differs from `main`). Keep dependent code, tests, and docs together; reuse current specs, plans, contracts, discovery, and fresh matching receipts.
