---
name: problem-solving
description: "End-to-end feature/fix delivery (scope -> plan -> build -> verify) when no narrower skill fits. Not debug, plan-only, refactor, review, test-strategy, verify-only, or research."
---

# Problem solving

Choose brief depth and investigation per [engineering principles](../../../rules/engineering-principles.md).

Use for implementation with a clear cause or spec, including standalone without B3 commands. Use `debugging` for unknown bugs and `code-review` for review.
- **Context routing:** `workflows/references/context-routing.md` for cross-file impact. Stay within the authorized workflow and Git/host scope.

## Procedure

Before inline build, resolve `b3 config get --route implementation` and apply `dispatch-naming.md`'s model-and-effort fast-path.

- **XS/S Low-Risk Fast Path:** Clear 1-file `XS`/`S`+`LOW`, any `review.bugbot` `off|auto|required`, no risk promotion, compatible model/effort. Build inline, run `diff-scope + mechanical-check` (`FULL` on `recommended_verify_scope=full`, unproven closure, manifest/config, contract, CI, or cross-boundary; else `LOCAL`), one `b3-reviewer`, Bugbot gate below, and Commit. Skip planning/spec/optional refs; escalate on promotion.
1. **Scope** — Prefer `existing → stdlib → native tools → custom`; reuse current specs, contracts, plans, and discovery. Load `../specification-engineering/SKILL.md` on `>=M`, `>=MEDIUM` risk, or unclear behavior (capture ACs, guarantees, invariants, callers, failure modes).
2. **Plan** — Reuse valid plan; else inline (`XS`/`S`+`LOW`) or `../planning/SKILL.md`. Split into verifiable commit units. `/b3-ship` uses `Scope`+`Gate`.
3. **Build** — `delete/simplify before adding`; follow `dispatch-naming.md` for inline/worker ownership. Bugfixes need failing-first regression tests.
4. **Verify (`REUSE|LOCAL|BATCH|FULL`)** — `verification`+`static-analysis.md`; `verify-run` `--reuse-from` on `HEAD`/tree; reuse fresh matching worker receipts; note `pending_shared_checks`.
5. **Review (risk-sensitive)** — Reuse `diff-scope`; require `mechanical-check` (+`symbol-check` refactors) & `review-quality.md`. `LOW`: 1 `b3-reviewer` (`SINGLE_AGENT_LIMIT` if unavail); `MEDIUM`: independent + triggered specialists; `HIGH`/`CRITICAL`: independent + all specialists (`SHARED_READ_ONLY`). Gaps→`INCOMPLETE`. `off` skips Bugbot; `auto`/`required`: `convergence.md` §5.
6. **Fix** — Root causes + regression tests; `CONFIRMED` residue via Delete → Simplify → Optimize (`residue-checklist.md`; keep `SPECULATIVE`/`INTENTIONAL COMPLEXITY`/`UNKNOWN`).
7. **Verify & Commit** — Reuse fresh evidence if review is clean and inputs remain unchanged; after fixes reverify the affected closure + delta (max 2 fix-verify rounds; broaden checks when closure is unproven/cross-boundary/CI). Commit verified units at the earliest safe opportunity (never commit while shared-WT peers write; no auto-push/merge). Cumulative review checks cross-cutting issues (no re-review of unchanged verified work). Unresolved→`FAIL`/`INCOMPLETE`.

## Failure handling

Reproduction gap → `debugging`. Missing evidence or tools → `UNKNOWN / INCOMPLETE`.
