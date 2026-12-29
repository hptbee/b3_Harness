---
name: problem-solving
description: "End-to-end feature/fix delivery (scope -> plan -> build -> verify) when no narrower skill fits. Not debug, plan-only, refactor, review, test-strategy, verify-only, or research."
---

# Problem solving

[Engineering principles](../../../rules/engineering-principles.md). Clear spec/cause, standalone without B3 commands; unknown bugs -> `debugging`; review -> `code-review`; nav -> `workflows/references/context-routing.md`.

## Procedure

Standalone resolves route once; dispatched worker consumes assigned route, reports drift/missing to Parent. Use `dispatch-naming.md` ownership/freshness/capability gates even on `--inherit`.

**Before fast path:** standalone promotes XS/S LOW to detailed per Ship Scope.2 (API/contract/schema/auth/migration/concurrency/data-integrity/prod/new layer/subsystem/cache/custom algo or parser); recheck gates. Worker drift blocks affected edits.

- **XS/S Low-Risk Fast Path:** Use all `workflows/feature-implementation.md` Fast-path gates (`ship.md` as applicable); no promotion/packet/resume/handoff; any `review.bugbot` `off|auto|required`; `diff-scope + mechanical-check`, `verify-run` (`FULL` on `recommended_verify_scope=full` or any Fast-path FULL trigger, else `LOCAL`), 1 `b3-reviewer`, Bugbot gate, Commit; escalate on promotion.
1. **Scope** - `existing -> stdlib -> native tools -> custom`; reuse current specs, contracts, plans, and discovery. Load `../specification-engineering/SKILL.md` on `>=M`, `>=MEDIUM` risk, or unclear behavior, or promotion; check ACs, invariants, callers/consumers/siblings, scope/helpers/checks.
2. **Plan** - Reuse valid plan; else inline (`XS`/`S`+`LOW`) if unpromoted/unpacketized, or `../planning/SKILL.md` (adaptive `b3-planner`). `/b3-ship` uses `Scope`+`Gate`.
3. **Build (incremental)** - `delete/simplify before adding`; follow `dispatch-naming.md` ownership. Promoted, consequential or packetized work requires [`references/build-method.md`](references/build-method.md) pre-edit. Set independent expectations (`../testing-strategy/SKILL.md`; bugfixes RED->GREEN); update consumers+tests together; replan on broken assumptions (never mutate ACs).
4. **Verify (`REUSE|LOCAL|BATCH|FULL`)** - Verify behavior (`LOCAL`), integrate (`verification` + `static-analysis.md`; `verify-run --reuse-from`; reuse fresh matching worker receipts; broaden checks when closure is unproven; note `pending_shared_checks`). Separate command success, required-case execution, and AC proof (`green tests != req proof`).
5. **Convergence** - On `>=M` or `>=MEDIUM`, run [`references/implementation-convergence.md`](references/implementation-convergence.md) (`MISSING|PARTIAL|CONTRADICTS|UNREQUESTED|UNVERIFIED` + self-check, post-integration). Fix gaps; reverify pre-Review; skip if review is clean and inputs remain unchanged. Not a substitute for independent review.
6. **Review (risk-sensitive)** - `diff-scope` + `mechanical-check` (+ `symbol-check` refactors) and `review-quality.md`. `LOW`: 1 `b3-reviewer` (`SINGLE_AGENT_LIMIT` fallback); `MEDIUM`: 1 independent + triggered specialists; `HIGH`/`CRITICAL`: independent + applicable specialists (`SHARED_READ_ONLY`; missing -> `INCOMPLETE`). `off` skips Bugbot; `auto`/`required` follows `review-loop/convergence.md` §5 (`required` needs fresh full-target evidence before commit; reconcile on clean `HEAD`).
7. **Fix & Commit** - Fix confirmed causes + regression tests; `CONFIRMED` residue via Delete → Simplify → Optimize (`residue-checklist.md`; keep `SPECULATIVE`/`INTENTIONAL COMPLEXITY`/`UNKNOWN`). Then reverify the affected closure & review delta (max 2 fix-verify rounds). Commit verified units at earliest safe opportunity (single writer; never commit while shared-WT peers write; no re-review of unchanged verified work; no forced splits/auto-push/merge). Unresolved -> `FAIL`/`INCOMPLETE`. Loop needs separate request.

## Failure handling

Reproduction gap -> `debugging`. Missing evidence/tools -> `UNKNOWN / INCOMPLETE`.
