# Feature implementation

Default product-work gates. The [guidance rule](../rules/engineering-principles.md) controls brief depth. Apply the [model and effort fast-path](references/dispatch-naming.md#model-routing--preferences) before any inline build.

```text
Scope → Plan → Build → Verify → Review → Fix → Verify → Commit
```

| Step | Use |
| --- | --- |
| Fast-path | On clear `XS`/`S`+`LOW` single-file fixes (shared model/effort gate permits inline, `[review] bugbot="off"`, no `Scope` risk promotion, not resume/handoff): read target directly, implement inline, run `diff-scope` + `mechanical-check` **before** accepting verification evidence (`FULL` if `recommended_verify_scope=full`, unproven closure, manifest/config, contract, cross-boundary, or CI independently of `XS`/`S`+`LOW`; else `LOCAL`), run `verify-run` + 1 `b3-reviewer.md` pass + `precommit` (skip [`references/context-routing.md`](references/context-routing.md), [`references/clarification-gate.md`](references/clarification-gate.md), [`references/static-analysis.md`](references/static-analysis.md), `planning`, `residue-checklist.md`; escalate to loop/specialists if `diff-scope` promotes risk/size) |
| Scope | Establish owned paths, constraints and observable acceptance criteria. Resolve material ambiguity via [clarification](references/clarification-gate.md). |
| Plan | Reuse a current plan; use `skills/engineering/planning` when complexity/risk/ambiguity warrants it (logical verifiable commit units), otherwise inline |
| Build | Apply `problem-solving` and the smallest relevant domain skill. Use [dispatch](references/dispatch-naming.md) for model and effort, inline eligibility and ownership. |
| Verify | `verification` + [`references/static-analysis.md`](references/static-analysis.md) (`REUSE\|LOCAL\|BATCH\|FULL`, Parent-once discovery, batching safely without delaying commits, `verify-run --reuse-from`, `PREEXISTING_BASELINE` attribution) |
| Review | Reuse current `diff-scope`. Require `mechanical-check` and applicable lint and `symbol-check` before `code-review`. Use the risk and Bugbot gates in `problem-solving` for both inline and worker builds. |
| Fix / Verify | Fix root causes, add regression tests, resolve confirmed blockers, re-verify affected closure (broaden on unproven closure/cross-boundary/CI); retain fresh evidence when clean+unchanged (max 2 rounds) |
| Commit | Commit each completed, verified unit at the earliest safe opportunity (never commit in a shared worktree while peer writers remain active; no quotas/auto-push/merge); across multiple units, cumulative final review checks cross-cutting issues without repeating review of unchanged verified work |

Independent multi-iteration loop: `commands/b3-review-loop.md` → `review-loop/strategy.md`. `/b3-implement` uses the one-pass review here and does not start the review loop.

[`ship.md`](ship.md) reuses `Scope`, `Plan`, `Build`, and `Verify` with Just-in-Time `Scope` + `Gate` (Implementation Readiness Gate). Post-code review is risk-tiered: 1 fresh `b3-reviewer` pass **only** on `inline` + `XS`/`S` + `LOW`-risk tasks (escalating to the loop on any confirmed blocker); full `review-loop` on `>=M`, `>=MEDIUM` risk, `notes`/`detailed` tasks, and `Finalize`. Ready tasks continue without stopping between Gate and Build or between tasks.

Architecture choices: `simplest-correct` (`rules/simplest-correct.md`).
