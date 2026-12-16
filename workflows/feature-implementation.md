# Feature implementation

Default product-work sequence. Does not replace skills or `review-loop/strategy.md`.

```text
Scope → Plan → Build → Verify → Review → Fix → Verify → Commit
```

| Step | Use |
| --- | --- |
| Scope | Read known targets directly (short-circuit) or load [`references/context-routing.md`](references/context-routing.md) on demand for unfamiliar architecture/symbols (optional MCP acceleration, native fallback); inspect callers, constraints, and apply proportional clarity check ([`references/clarification-gate.md`](references/clarification-gate.md) on demand for non-trivial/ambiguous work) |
| Plan | Reuse a current plan; use `skills/engineering/planning` when complexity, risk, or ambiguity warrants deeper planning (split large changes into logical, independently verifiable commit units; no arbitrary quotas or forced fragmentation), otherwise an inline approach |
| Build | `problem-solving` + smallest domain skill (`XS`+`inline` uses the shared dispatch fast-path for model and effort; dispatch independent slices via `b3 guard check-wave --partition`, preferring `ISOLATED_WRITES` when independent incremental commits materially improve throughput without unnecessary worktrees; keep dependent implementation, tests, and docs together per [`references/dispatch-naming.md`](references/dispatch-naming.md)) |
| Verify | `verification` + [`references/static-analysis.md`](references/static-analysis.md) (`REUSE\|LOCAL\|BATCH\|FULL`, Parent-once discovery, batching verification where safe without unnecessarily delaying commits, scoped safe auto-fixes before `verify-run --reuse-from`, baseline attribution vs `PREEXISTING_BASELINE`) |
| Review | Run deterministic checks (`b3 guard diff-scope` + `mechanical-check` + native lint, plus `symbol-check` on refactors or native coverage gaps) before AI review (`static-analysis.md` digest) → diff-first, risk-sensitive `code-review` (concurrent `SHARED_READ_ONLY` `b3-reviewer` + triggered specialists on high risk; optional [`references/context-routing.md`](references/context-routing.md) on demand with native fallback) |
| Fix / Verify | Fix root causes, add regression tests, resolve confirmed simplification blockers (below; leave `SPECULATIVE`/`UNKNOWN` unremoved), re-verify the affected closure after fixes, broadening for unproven closure, cross-boundary impact, risk, or CI; retain fresh evidence after clean review with unchanged inputs (max 2 bounded rounds) |
| Commit | Commit each completed, verified, risk-reviewed unit at the earliest safe opportunity (preserves receipt freshness and single-writer ownership; never wait for unrelated tasks or overall completion, and never commit in a shared worktree while peer writers remain active; no arbitrary quotas, forced fragmentation, or automatic push/merge). Across multiple committed units, use cumulative final review only for cross-cutting issues without repeating review of unchanged verified work |

During **Build** / **Review** / **Fix**, prefer `existing → stdlib → native tools → custom` and delete/simplify before adding. Ask: *given final requirements, is all of this code still necessary?* Fix `CONFIRMED REDUNDANCY` / evidenced over-engineering via **Delete → Simplify → Optimize** per `skills/engineering/code-review/references/residue-checklist.md` (local diff) and `simplest-correct` (system shape) while preserving `INTENTIONAL COMPLEXITY`.

Independent multi-iteration loop: `commands/b3-review-loop.md` → `review-loop/strategy.md`. `/b3-implement` uses the one-pass review here and does not start the review loop.

[`ship.md`](ship.md) reuses `Scope`, `Plan`, `Build`, and `Verify` with Just-in-Time `Scope` + `Gate` (Implementation Readiness Gate). Post-code review is risk-tiered: 1 fresh `b3-reviewer` pass **only** on `inline` + `XS`/`S` + `LOW`-risk tasks (escalating to the loop on any confirmed blocker); full `review-loop` on `>=M`, `>=MEDIUM` risk, `notes`/`detailed` tasks, and `Finalize`. Ready tasks continue without stopping between Gate and Build or between tasks.

Architecture choices: `simplest-correct` (`rules/simplest-correct.md`). When publishing or updating an open PR is requested and authorized, follow [`references/pr-template.md`](references/pr-template.md) and `skills/engineering/pr-feedback/SKILL.md` rather than creating per-commit comments or overwriting human PR edits.
