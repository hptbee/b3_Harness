# Feature implementation

Default product-work sequence. Does not replace skills or `review-loop/strategy.md`.

```text
Scope → Plan → Build → Verify → Review → Fix → Verify → Commit
```

| Step | Use |
| --- | --- |
| Fast-path | On clear `XS`/`S`+`LOW` single-file fixes (any `review.bugbot` `off\|auto\|required`, no `Scope` risk promotion, not resume/handoff): read target directly, implement inline, run `diff-scope` + `mechanical-check` **before** accepting verification evidence (`FULL` if `recommended_verify_scope=full`, unproven closure, manifest/config, contract, cross-boundary, or CI independently of `XS`/`S`+`LOW`; else `LOCAL`), run `verify-run` + 1 `b3-reviewer.md` pass (+parent-owned native Bugbot via [`../review-loop/convergence.md`](../review-loop/convergence.md) §5 on demand for `auto`/`required`; 0 overhead on `off`, fail-closed on `required`) + `precommit` (skip [`references/context-routing.md`](references/context-routing.md), [`references/clarification-gate.md`](references/clarification-gate.md), [`references/static-analysis.md`](references/static-analysis.md), `planning`, `residue-checklist.md`; escalate to loop/specialists if `diff-scope` promotes risk/size) |
| Scope | Read known targets directly (short-circuit) or [`references/context-routing.md`](references/context-routing.md) on demand (native fallback); inspect callers/constraints; [`references/clarification-gate.md`](references/clarification-gate.md) on non-trivial ambiguity |
| Plan | Reuse a current plan; use `skills/engineering/planning` when complexity/risk/ambiguity warrants it (logical verifiable commit units), otherwise inline |
| Build | `problem-solving` + smallest domain skill (`XS`+`inline` uses the shared dispatch fast-path for model and effort; independent slices via `b3 guard check-wave --partition`, preferring `ISOLATED_WRITES` when independent incremental commits improve throughput, per [`references/dispatch-naming.md`](references/dispatch-naming.md)) |
| Verify | `verification` + [`references/static-analysis.md`](references/static-analysis.md) (`REUSE\|LOCAL\|BATCH\|FULL`, Parent-once discovery, batching safely without delaying commits, `verify-run --reuse-from`, `PREEXISTING_BASELINE` attribution) |
| Review | `diff-scope` + `mechanical-check` + lint (+ `symbol-check` on refactors) before AI review → `code-review` (`SHARED_READ_ONLY` `b3-reviewer` + specialists on high risk; [`references/context-routing.md`](references/context-routing.md) on demand) |
| Fix / Verify | Fix root causes, add regression tests, resolve confirmed blockers, re-verify affected closure (broaden on unproven closure/cross-boundary/CI); retain fresh evidence when clean+unchanged (max 2 rounds) |
| Commit | Commit each completed, verified unit at the earliest safe opportunity (never commit in a shared worktree while peer writers remain active; no quotas/auto-push/merge); across multiple units, cumulative final review checks cross-cutting issues without repeating review of unchanged verified work |

During **Build** / **Review** / **Fix**, prefer `existing → stdlib → native tools → custom` and delete/simplify before adding. Ask: *given final requirements, is all of this code still necessary?* Fix `CONFIRMED REDUNDANCY` / evidenced over-engineering via **Delete → Simplify → Optimize** per `skills/engineering/code-review/references/residue-checklist.md` (local diff) and `simplest-correct` (system shape) while preserving `INTENTIONAL COMPLEXITY`.

Independent multi-iteration loop: `commands/b3-review-loop.md` → `review-loop/strategy.md`. `/b3-implement` uses the one-pass review here and does not start the review loop.

[`ship.md`](ship.md) reuses `Scope`, `Plan`, `Build`, and `Verify` with Just-in-Time `Scope` + `Gate` (Implementation Readiness Gate). Post-code review is risk-tiered: 1 fresh `b3-reviewer` pass **only** on `inline` + `XS`/`S` + `LOW`-risk tasks (escalating to the loop on any confirmed blocker); full `review-loop` on `>=M`, `>=MEDIUM` risk, `notes`/`detailed` tasks, and `Finalize`. Ready tasks continue without stopping between Gate and Build or between tasks.

Architecture choices: `simplest-correct` (`rules/simplest-correct.md`).
