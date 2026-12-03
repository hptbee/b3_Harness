---
name: problem-solving
description: "End-to-end changes (scope -> plan -> build -> verify) when no narrower skill fits. Not for debug, plan-only, refactor, review, test, verify, or research."
---

# Problem solving

Loop: Scope → Plan → Build → Verify → Review → Fix → Verify → Commit.

## When to use / not use

- **Use:** implementation when the cause or spec is clear, incl. after debugging (applies standalone without B3 commands).
- **Do not use:** review-only (`code-review`), unknown-cause bugs (`debugging`), external pattern mining (`research-engineering-patterns`), pure Q&A, or independent loops (`review-loop/strategy.md`).
- **Context routing (on demand):** load `workflows/references/context-routing.md` for unfamiliar cross-file/impact nav (skip direct-known edits; never implicitly escalate standalone work into `/b3-ship`, pushes, PR mutations, or host config edits).

## Procedure

1. **Scope** — Restate problem/constraints; reuse existing → stdlib → native tools before custom, and reuse current specs, contracts, plans, and discovery. Justify new abstractions/algorithms/caches/wrappers/state/config/subsystems (plus bottleneck evidence for complex perf optimizations), preserving security/correctness/portability. For `>=M`, `>=MEDIUM`-risk (incl. `XS`/`S` `HIGH`/`CRITICAL`: authz, schema, concurrency, contracts), or unclear behavior, load `../specification-engineering/SKILL.md` (skip on clear `XS`/`S`+`LOW`-risk); read targets directly.
2. **Plan** — Reuse a valid plan; else inline (`XS`/`S`+`LOW`) or `../planning/SKILL.md`. Split large work into logical, independently verifiable commit units (code, tests, docs; no quotas/forced splits). `/b3-ship` uses `Scope`+`Gate`.
3. **Build** — Execute in scope (`dispatch-naming.md`): delete/simplify before adding code (`obsoletes`, duplicate removal). 1-slice `XS` runs inline; dispatch independent slices via `b3 guard check-wave --partition` (prefer isolated worktrees when independent commits boost throughput without extra WTs; single-writer parent integration), else sequential. Keep packets lean; bugfixes need pre-fix-failing regression tests. Do not force `/b3-ship`.
4. **Verify (`REUSE|LOCAL|BATCH|FULL`)** — Run assigned checks (`verification` + `static-analysis.md`; `verify-run` to `{RUN_DIR}/evidence/<slug>.verify` w/ `--reuse-from`) on current `HEAD` + tree; reuse fresh matching worker receipts, batch safely, & note `pending_shared_checks`. Missing evidence → `UNKNOWN / INCOMPLETE`.
5. **Review (risk-sensitive)** — Run `b3 guard diff-scope` + `mechanical-check` (+ `symbol-check` on refactors) first; check callers, tests, & residue (`residue-checklist.md`):
   - **Low-risk:** 1 `b3-reviewer` pass (else self-review noting `SINGLE_AGENT_LIMIT`).
   - **High-risk** (authz, schema, concurrency, hot perf, shared contracts): concurrent `SHARED_READ_ONLY` `b3-reviewer` + matching `b3-{security,architecture,performance}-reviewer` (`SINGLE_AGENT_LIMIT` → `INCOMPLETE`). Not `/b3-review-loop` or `/b3-ship`.
6. **Fix** — Fix confirmed causes in scope, add regression tests, fix `CONFIRMED` residue/overengineering via Delete → Simplify → Optimize per `residue-checklist.md` (keep `SPECULATIVE`/`INTENTIONAL COMPLEXITY`/`UNKNOWN`).
7. **Verify & Commit** — If review is clean and inputs remain unchanged, retain fresh evidence. After fixes, reverify the affected closure + delta review; broaden checks when closure is unproven, cross-boundary, or CI requires it (max 2 fix-verify rounds). Commit each verified unit at earliest safe opportunity under single-writer ownership (never wait for unrelated tasks, never commit while shared-WT peers write; no quotas, forced splits, or auto-push/merge). Cumulative final review checks cross-cutting issues only (no re-review of unchanged verified work). Else → `FAIL`/`INCOMPLETE` or `/b3-review-loop`.

## Failure handling

Cannot reproduce → `debugging`; missing evidence or tools → `UNKNOWN / INCOMPLETE`.
