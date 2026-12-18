---
name: problem-solving
description: "End-to-end feature/fix delivery (scope -> plan -> build -> verify) when no narrower skill fits. Not debug, plan-only, refactor, review, test-strategy, verify-only, or research."
---

# Problem solving

Use the [guidance rule](../../../rules/engineering-principles.md) to choose depth. Choose investigation order and permitted tools within the gates below.

## When to use / not use

- **Use:** implementation when cause or spec is clear, incl. after debugging (standalone without B3 commands).
- **Not for:** review-only (`code-review`), unknown bugs (`debugging`), pattern mining (`research-engineering-patterns`), pure Q&A, or loops (`review-loop/strategy.md`).
- **Context routing:** load `workflows/references/context-routing.md` on demand for cross-file/impact nav (skip known edits; never auto-escalate into `/b3-ship`, pushes, PR, or host edits).

## Procedure

Resolve `b3 config get --route implementation` before any inline build. Apply the model-and-effort fast-path in `dispatch-naming.md`.

- **XS/S Low-Risk Fast Path:** On a clear 1-file `XS`/`S`+`LOW` fix (`[review] bugbot="off"`, no `Scope` risk promotion), read target, implement inline, run `diff-scope + mechanical-check` **before** verifying (`FULL` on `recommended_verify_scope=full`, unproven closure, manifest/config, contract, CI, or cross-boundary independently of `XS`/`S`+`LOW`; else `LOCAL`) + 1 `b3-reviewer.md` + `Commit` (escalate if `diff-scope` promotes risk/size), skipping `planning`, `specification-engineering`, `context-routing.md`, `static-analysis.md`, & `residue-checklist.md`.
1. **Scope** — Prefer `existing → stdlib → native tools → custom`; reuse current specs, contracts, plans, and discovery. Justify new layers/caches/wrappers/config/subsystems (plus bottleneck proof for complex perf). Load `../specification-engineering/SKILL.md` on `>=M`, `>=MEDIUM`-risk (incl. `XS`/`S` `HIGH`/`CRITICAL`), or unclear behavior (skip on clear `XS`/`S`+`LOW`-risk); read targets directly.
2. **Plan** — Reuse a valid plan; else inline (`XS`/`S`+`LOW`) or `../planning/SKILL.md`. Split large work into logical, verifiable commit units. `/b3-ship` uses `Scope`+`Gate`.
3. **Build** — Use `delete/simplify before adding`. Follow `dispatch-naming.md` for inline eligibility and worker ownership. Bugfixes need failing-first regression tests.
4. **Verify (`REUSE|LOCAL|BATCH|FULL`)** — Run checks (`verification` + `static-analysis.md`; `verify-run` `{RUN_DIR}/evidence/<slug>.verify` w/ `--reuse-from`) on current `HEAD` + tree; reuse fresh matching worker receipts, batch safely, & note `pending_shared_checks`.
5. **Review (risk-sensitive)** — Reuse current `b3 guard diff-scope`. Require `mechanical-check` (+ `symbol-check` on refactors) before reviewing callers, tests and residue (`residue-checklist.md`): 1 `b3-reviewer` on low-risk (else self-review `SINGLE_AGENT_LIMIT`), or concurrent `SHARED_READ_ONLY` specialists on `HIGH`/`CRITICAL` (`SINGLE_AGENT_LIMIT` → `INCOMPLETE`).
6. **Fix** — Fix confirmed causes, add regression tests, resolve `CONFIRMED` residue/overengineering via Delete → Simplify → Optimize (`residue-checklist.md`; keep `SPECULATIVE`/`INTENTIONAL COMPLEXITY`/`UNKNOWN`).
7. **Verify & Commit** — If review is clean and inputs remain unchanged, retain fresh evidence. After fixes, reverify the affected closure + delta review; broaden checks when closure is unproven, cross-boundary, or CI requires it (max 2 fix-verify rounds). Commit each verified unit at earliest safe opportunity under single-writer ownership (never wait for unrelated tasks, never commit while shared-WT peers write; no quotas, forced splits, or auto-push/merge). Cumulative final review checks cross-cutting issues only (no re-review of unchanged verified work). Else → `FAIL`/`INCOMPLETE` or `/b3-review-loop`.

## Failure handling

Cannot reproduce → `debugging`; missing evidence or tools → `UNKNOWN / INCOMPLETE`.
