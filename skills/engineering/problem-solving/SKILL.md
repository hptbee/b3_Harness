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

- **XS/S Low-Risk Fast Path:** On a clear 1-file `XS`/`S`+`LOW` fix (shared model/effort gate permits inline, `[review] bugbot="off"`, no `Scope` risk promotion), read target, implement inline, run `diff-scope + mechanical-check` **before** verifying (`FULL` on `recommended_verify_scope=full`, unproven closure, manifest/config, contract, CI, or cross-boundary; else `LOCAL`) + 1 `b3-reviewer.md` + `Commit` (escalate if `diff-scope` promotes risk/size), without loading planning, specification or optional references.
1. **Scope** — Prefer `existing → stdlib → native tools → custom`; reuse current specs, contracts, plans, and discovery. Load `../specification-engineering/SKILL.md` on `>=M`, `>=MEDIUM` risk, or unclear behavior; read targets directly.
2. **Plan** — Reuse a valid plan; else inline (`XS`/`S`+`LOW`) or `../planning/SKILL.md`. Split large work into logical, verifiable commit units. `/b3-ship` uses `Scope`+`Gate`.
3. **Build** — Use `delete/simplify before adding`. Follow `dispatch-naming.md` for inline eligibility and worker ownership. Bugfixes need failing-first regression tests.
4. **Verify (`REUSE|LOCAL|BATCH|FULL`)** — Run checks (`verification` + `static-analysis.md`; `verify-run` `{RUN_DIR}/evidence/<slug>.verify` w/ `--reuse-from`) on current `HEAD` + tree; reuse fresh matching worker receipts, batch safely, & note `pending_shared_checks`.
5. **Review (risk-sensitive)** — Reuse current `b3 guard diff-scope`. Require `mechanical-check` (+ `symbol-check` on refactors). Review callers, tests and residue (`residue-checklist.md`) using current risk and specialist triggers. `LOW` gets one `b3-reviewer` (self-review with `SINGLE_AGENT_LIMIT` if unavailable). `MEDIUM` requires one independent reviewer plus applicable triggered specialists. `HIGH` and `CRITICAL` require independent review and all applicable specialist coverage. Use `SHARED_READ_ONLY` for independent reviews. Missing required coverage → `INCOMPLETE`. On either build route, Bugbot `off` skips all Bugbot work. On `auto`/`required`, the parent follows `review-loop/convergence.md` §5. `required` needs fresh full-target evidence before commit or completion.
6. **Fix** — Fix confirmed causes, add regression tests, resolve `CONFIRMED` residue/overengineering via Delete → Simplify → Optimize (`residue-checklist.md`; keep `SPECULATIVE`/`INTENTIONAL COMPLEXITY`/`UNKNOWN`).
7. **Verify & Commit** — Reuse fresh evidence if review is clean and inputs remain unchanged. After fixes, reverify the affected closure and review the delta (max 2 fix-verify rounds). Also broaden checks when closure is unproven, cross-boundary, or CI requires it. Commit verified units at the earliest safe opportunity. Under single-writer ownership, never commit while shared-WT peers write. Continue independent tasks. Avoid forced splits, quotas and auto-push/merge. Review cross-cutting issues on integration (no re-review of unchanged verified work). Report unresolved work as `FAIL`/`INCOMPLETE`. A review loop needs a separate request.

## Failure handling

Reproduction gap → `debugging`. Missing evidence or tools → `UNKNOWN / INCOMPLETE`.
