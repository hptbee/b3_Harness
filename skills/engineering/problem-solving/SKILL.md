---
name: problem-solving
description: "End-to-end feature/fix delivery (scope -> plan -> build -> verify) when no narrower skill fits. Not debug, plan-only, refactor, review, test-strategy, verify-only, or research."
---

# Problem solving

Choose depth per [engineering principles](../../../rules/engineering-principles.md). Use for clear-spec/cause builds (incl. standalone without B3 commands); unknown bugs -> `debugging`; review -> `code-review`; cross-file nav -> `context-routing.md`.

## Procedure

Before inline build, resolve `b3 config get --route implementation` and apply `dispatch-naming.md`'s model-and-effort fast-path.

- **XS/S Low-Risk Fast Path:** Clear 1-file `XS`/`S`+`LOW`, any `review.bugbot` `off|auto|required`, no risk promotion, compatible model and effort. Build inline, run `diff-scope + mechanical-check` before verification (`FULL` on `recommended_verify_scope=full`, unproven closure, manifest/config, contract, CI, or cross-boundary; else `LOCAL`), then one `b3-reviewer`, the Bugbot gate below and Commit. Skip planning, specification and optional references. Escalate on risk or size promotion.
1. **Scope** — `existing -> stdlib -> native -> custom`; reuse valid specs/contracts/plans/receipts. On `>=M`, `>=MEDIUM`, or unclear behavior, load `../specification-engineering/SKILL.md`; read ACs, invariants, conventions, callers/consumers/siblings, owned scope, reusable helpers, and expected checks before editing.
2. **Plan** — Reuse a valid plan; else inline (`XS`/`S`+`LOW`) or `../planning/SKILL.md` (adaptive `b3-planner`). `/b3-ship` uses `Scope`+`Gate`.
3. **Build (incremental)** — `delete/simplify before adding`; follow `dispatch-naming.md` ownership. Define independent expectations before behavioral code (`../testing-strategy/SKILL.md`; bugfixes RED->GREEN). Preserve valid behavior, wire complete paths, keep rules consistent across entrypoints with one source of truth, handle error/cleanup explicitly (no silent failure/speculative code/unrelated edits), remove authorized obsolete code, and update affected consumers + tests together. Reassess/selectively replan if assumptions break (never silently mutate ACs).
4. **Verify (`REUSE|LOCAL|BATCH|FULL`)** — Verify each coherent behavior immediately (`LOCAL`), then integration (`verification` + `static-analysis.md`; `verify-run` `--reuse-from` on `HEAD` + tree; note `pending_shared_checks`). Compiles/green tests alone != requirement proof.
5. **Pre-review Convergence** — On `>=M` or `>=MEDIUM`, run [`references/implementation-convergence.md`](references/implementation-convergence.md) (`MISSING|PARTIAL|CONTRADICTS|UNREQUESTED|UNVERIFIED` + self-check, incl. post-integration cross-task wiring). Fix confirmed in-scope gaps & reverify before Review; never substitute for independent review.
6. **Review (risk-sensitive)** — Reuse `b3 guard diff-scope`; require `mechanical-check` (+ `symbol-check` refactors) and `review-quality.md`. `LOW`: 1 `b3-reviewer` (self-review+`SINGLE_AGENT_LIMIT` if unavailable); `MEDIUM`: 1 independent + triggered specialists; `HIGH`/`CRITICAL`: independent + all applicable specialists (`SHARED_READ_ONLY`; missing -> `INCOMPLETE`). `off` skips Bugbot; `auto`/`required` applies `review-loop/convergence.md` §5 (`required` needs fresh full-target evidence before commit; reconcile on clean `HEAD`).
7. **Fix & Commit** — Fix confirmed causes, add regression tests, resolve `CONFIRMED` residue via Delete -> Simplify -> Optimize (`residue-checklist.md`; keep `SPECULATIVE`/`INTENTIONAL COMPLEXITY`/`UNKNOWN`). Reverify affected closure & review delta (max 2 rounds). Commit verified units early under single-writer ownership (never commit while shared-WT peers write; no forced splits/auto-push/merge). Unresolved -> `FAIL`/`INCOMPLETE`. Loop needs separate request.

## Failure handling

Reproduction gap -> `debugging`. Missing evidence/tools -> `UNKNOWN / INCOMPLETE`.
