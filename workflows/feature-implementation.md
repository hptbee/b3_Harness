# Feature implementation

Default product-work gates. The [guidance rule](../rules/engineering-principles.md) controls brief depth. Apply the [model and effort fast-path](references/dispatch-naming.md#model-routing--preferences) before any inline build. Before fast path, apply Ship Scope.2 intent promotion from [problem-solving](../skills/engineering/problem-solving/SKILL.md), even for one-file edits; recheck gates. Workers report route drift to Parent.

```text
Scope → Plan → Build → Verify → Review → Fix → Verify → Commit
```

| Step | Use |
| --- | --- |
| Fast-path | Clear `XS`/`S`+`LOW` single-file fix (adaptive routing: `XS`=direct build+verify; `S`=brief plan+targeted test+risk review), any `review.bugbot` `off\|auto\|required`, compatible model/effort, no risk promotion, `final_review_required=false`, no packet/resume/handoff. Read target and build inline. Run `diff-scope` + `mechanical-check` before verify (`FULL` on `recommended_verify_scope=full`, unproven closure, manifest/config, contract, cross-boundary, or CI; else `LOCAL`), then one `b3-reviewer`, Bugbot gate, and `precommit`. Skip optional context, clarification, static analysis, planning, and residue refs; escalate automatically on any Scope.2 risk promotion (auth/authz, data integrity, shared contract, migration, critical workflow, release infra). |
| Scope | Establish owned paths, constraints, preserved guarantees, invariants, failure modes, spec deltas (`ADDED..PRESERVED`), callers/siblings, and observable `AC1..ACn`. Resolve material ambiguity via [clarification](references/clarification-gate.md). Classify mid-task discoveries: `in-scope defect` (fix), `intent-change` (replan), or `unrequested scope-creep` (record brief backlog; never silently expand). |
| Plan | Reuse a valid plan; else `skills/engineering/planning` (adaptive `b3-planner`) when complexity/risk/ambiguity warrants it (goal-backward, risk-first commit units), or inline only on unpromoted/unpacketized `XS`/`S`+`LOW` |
| Build | Apply `problem-solving` (`build-method.md` on promoted/consequential/packetized work) and the smallest relevant domain skill. Use [dispatch](references/dispatch-naming.md) for model and effort, inline eligibility and ownership. |
| Verify | `verification` + [`references/static-analysis.md`](references/static-analysis.md) (`REUSE\|LOCAL\|BATCH\|FULL`, incremental behavior checks, required-case proof when mandated, `verify-run --reuse-from`, `PREEXISTING_BASELINE`) + pre-review convergence (`problem-solving/references/implementation-convergence.md` on `>=M`/`>=MEDIUM`) |
| Review | Reuse current `diff-scope`. Require `mechanical-check` and applicable lint and `symbol-check` before `code-review` (`review-quality.md`). Use the risk and Bugbot gates in `problem-solving` for both inline and worker builds. |
| Fix / Verify | Fix root causes, add regression tests, resolve confirmed blockers, re-verify affected closure (broaden on unproven closure/cross-boundary/CI); retain fresh evidence when clean+unchanged (max 2 rounds) |
| Commit | Commit each completed, verified unit at the earliest safe opportunity (never commit in a shared worktree while peer writers remain active; no quotas/auto-push/merge). Separate `output_ready` (code written) vs `verified` (fresh receipt) vs `completed` (verified + reviewed + committed SHA); blocked tasks never halt independent eligible tasks; push only when explicitly authorized. Across multiple units, cumulative final review checks cross-cutting issues without repeating review of unchanged verified work |

Independent multi-iteration loop: `commands/b3-review-loop.md` → `review-loop/strategy.md`. `/b3-implement` routes directly through `problem-solving` with applicable fast-path gates, not another workflow pass; consult this table only for gate disambiguation and never start the review loop implicitly.

[`ship.md`](ship.md) reuses `Scope`, `Plan`, `Build`, and `Verify` with Just-in-Time `Scope` + `Gate` (Implementation Readiness Gate). Post-code review is risk-tiered: 1 fresh `b3-reviewer` pass **only** on `inline` + `XS`/`S` + `LOW`-risk tasks (escalating to the loop on any confirmed blocker); full `review-loop` on `>=M`, `>=MEDIUM` risk, `notes`/`detailed` tasks, and `Finalize`. Ready tasks continue without stopping between Gate and Build or between tasks.

Architecture choices: `simplest-correct` (`rules/simplest-correct.md`).
