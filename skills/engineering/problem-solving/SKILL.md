---
name: problem-solving
description: "Use for end-to-end changes (scope -> plan -> build -> verify) when no narrower skill fits. Not for debugging, plan-only, refactoring, review, testing, verification, or research."
---

# Problem solving

Loop: Scope → Plan → Build → Verify → Review → Fix → Verify.

## When to use / not use

- **Use:** implementation when the cause or spec is clear, including after debugging.
- **Do not use:** review-only (`code-review`), unknown-cause bugs (`debugging`), external pattern mining (`research-engineering-patterns`), pure Q&A, or independent loops (`review-loop/strategy.md`).

## Procedure

1. **Scope** — Restate problem, behavior, and constraints; reuse current specs, contracts, plans, and discovery. For `>=M`, `>=MEDIUM`-risk (incl. `XS`/`S` `HIGH`/`CRITICAL`: authz, schema, concurrency, shared contracts), or unclear behavior, load `../specification-engineering/SKILL.md` only to resolve missing or ambiguous `REQ`/`INV` and behavioral ACs (skip spec/planning on clear `XS`/`S`+`LOW`-risk tasks); probe uncertainty. Read targets directly.
2. **Plan** — Reuse a current plan when it covers the request; otherwise use an inline approach for clear `XS`/`S`+`LOW` work and `../planning/SKILL.md` when complexity, risk, or ambiguity requires deeper planning. Record approach, risks, verification, and, when needed, `files`/`depends_on`; split only when useful. Keep behavior, its tests, and documentation together when splitting would introduce dependencies. Inside `/b3-ship`, this is `Scope` + `Gate`.
3. **Build** — Execute without silent scope expansion (`dispatch-naming.md`): 1-slice `XS` runs inline; for independent, worthwhile slices, validate against active work via `b3 guard check-wave --partition` and continuously dispatch admitted disjoint workers when ready (single-writer parent integration); otherwise run sequentially. Share discovery and contracts in lean packets. Post-`debugging` fixes must include a regression test that fails pre-fix (or state why impossible). Do not force `/b3-ship`.
4. **Verify (`REUSE|LOCAL|BATCH|FULL`)** — Run assigned checks (`verification` + `static-analysis.md`; `b3 guard verify-run` to `{RUN_DIR}/evidence/<slug>.verify` via `resolve-run`/`new-run` w/ `--reuse-from` when valid) on current `HEAD` + tree; reuse fresh matching worker receipts and run only missing checks; report `pending_shared_checks` if Parent owns `BATCH`/`FULL`. Missing evidence → `UNKNOWN / INCOMPLETE`.
5. **Review (risk-sensitive)** — Run `b3 guard diff-scope` + `mechanical-check` (+ `symbol-check` on refactors) first; check plan alignment, callers, tests, and residue (`skills/engineering/code-review/references/residue-checklist.md`):
   - **Low-risk:** 1 `b3-reviewer` pass if subagents exist (else self-review noting `SINGLE_AGENT_LIMIT`).
   - **High-risk** (authz, schema, concurrency, hot perf, shared contracts): fan out `b3-reviewer` + matching `b3-{security,architecture,performance}-reviewer` concurrently in `SHARED_READ_ONLY` (`SINGLE_AGENT_LIMIT` caps to `INCOMPLETE`). Not `/b3-review-loop` or `/b3-ship`.
6. **Fix** — Fix confirmed causes in scope, add regression tests, act only on `CONFIRMED` residue/overengineering per `residue-checklist.md` (leave `SPECULATIVE`/`INTENTIONAL COMPLEXITY`/`UNKNOWN` untouched); map each edit to a finding.
7. **Verify (re-run)** — If review is clean and inputs remain unchanged, retain the fresh verification evidence without rerunning checks. After fixes, reverify the affected closure and perform a fresh delta review; broaden checks when closure is unproven, cross-boundary impact, risk, or CI requires it (max 2 fix-verify rounds). Still blocked → `FAIL`/`INCOMPLETE` or suggest `/b3-review-loop` (never silently escalate).

## Failure handling

Cannot reproduce → `debugging`; missing evidence or tools → `UNKNOWN / INCOMPLETE`.
