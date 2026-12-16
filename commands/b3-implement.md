---
name: b3-implement
description: "Execute a specified change or plan via the default engineering loop (guards, tests, review). Not for plan-only or full lifecycle delivery."
---

# b3-implement

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host fallback, or this repo) and open `{B3_HOME}/skills/engineering/problem-solving/SKILL.md` directly (+ `{B3_HOME}/skills/engineering/specification-engineering/SKILL.md` when specs have gaps on `>=M`, `>=MEDIUM`-risk incl. `XS`/`S` `HIGH`/`CRITICAL`, or unclear ACs — skip spec/planning on clear `XS`/`S`+`LOW`-risk; + smallest matched domain skill for React, Node, .NET, Three.js, `database-engineering`, `observability-reliability`, `concurrency-safety`; + `verification/references/runtime-verification.md` for live runtime probes).

- Single-hop (`Scope -> Plan -> Build -> Verify -> Review -> Fix -> Verify`); do **not** eagerly load `{B3_HOME}/workflows/feature-implementation.md` on routine tasks.
- Per `{B3_HOME}/workflows/references/dispatch-naming.md` & `b3 config get --route implementation`: use the shared dispatch fast-path for 1-slice `XS` + `inline`; for independent slices, run `b3 guard check-wave --partition` against active work and dispatch disjoint slices (`b3-impl-t00N`, no nested subagents) + concurrent `SHARED_READ_ONLY` risk-triggered reviewers. Keep dependent code, tests, and docs together; reuse current specs, plans, contracts, discovery, and fresh matching receipts.
- Stays one request: do **not** run `/b3-review-loop` or escalate into `/b3-ship` unless explicitly asked.
- When working on a branch with an existing open PR and PR communication is requested/authorized, reconcile the living PR description (`{B3_HOME}/workflows/references/pr-template.md`) and/or post a coalesced update comment (`{B3_HOME}/skills/engineering/pr-feedback/SKILL.md`); never auto-mutate without authorization.
