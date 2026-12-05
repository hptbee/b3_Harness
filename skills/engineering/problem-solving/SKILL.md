---
name: problem-solving
description: "End-to-end feature/fix delivery (scope -> plan -> build -> verify) when no narrower skill fits. Not debug, plan-only, refactor, review, test-strategy, verify-only, or research."
---

# Problem solving

Loop: Scope → Plan → Build → Verify → Review → Fix → Verify → Commit.

## When to use / not use

- **Use:** implementation when cause or spec is clear, incl. after debugging (standalone without B3 commands).
- **Not for:** review-only (`code-review`), unknown bugs (`debugging`), pattern mining (`research-engineering-patterns`), pure Q&A, or loops (`review-loop/strategy.md`).
- **Context routing:** load `workflows/references/context-routing.md` on demand for cross-file/impact nav (skip known edits; never auto-escalate into `/b3-ship`, pushes, PR, or host edits).

## Procedure

1. **Scope** — Restate constraints; prefer existing → stdlib → native tools before custom, and reuse current specs, contracts, plans, and discovery. Justify new layers/algorithms/caches/wrappers/state/config/subsystems (plus bottleneck proof for complex perf), keeping security/correctness/portability. For `>=M`, `>=MEDIUM`-risk (incl. `XS`/`S` `HIGH`/`CRITICAL`: authz, schema, concurrency, contracts), or unclear behavior, load `../specification-engineering/SKILL.md` (skip on clear `XS`/`S`+`LOW`-risk); read targets directly.
2. **Plan** — Reuse a valid plan; else inline (`XS`/`S`+`LOW`) or `../planning/SKILL.md`. Split large work into logical, verifiable commit units. `/b3-ship` uses `Scope`+`Gate`.
3. **Build** — Execute in scope (`dispatch-naming.md`): delete/simplify before adding code (`obsoletes`, duplicate removal). Run 1-slice `XS` inline when the dispatch fast-path applies; dispatch independent slices via `b3 guard check-wave --partition` (isolated WTs when independent commits boost throughput; single-writer parent integration), else sequential. Keep packets lean; bugfixes need failing-first regression tests.
4. **Verify (`REUSE|LOCAL|BATCH|FULL`)** — Run checks (`verification` + `static-analysis.md`; `verify-run` to `{RUN_DIR}/evidence/<slug>.verify` w/ `--reuse-from`) on current `HEAD` + tree; reuse fresh matching worker receipts, batch safely, & note `pending_shared_checks`.
5. **Review (risk-sensitive)** — Run `b3 guard diff-scope` + `mechanical-check` (+ `symbol-check` on refactors) first; check callers, tests, & residue (`residue-checklist.md`):
   - **Low-risk:** 1 `b3-reviewer` pass (else self-review noting `SINGLE_AGENT_LIMIT`).
   - **High-risk** (authz, schema, concurrency, hot perf, shared contracts): concurrent `SHARED_READ_ONLY` `b3-reviewer` + matching `b3-{security,architecture,performance}-reviewer` (`SINGLE_AGENT_LIMIT` → `INCOMPLETE`).
6. **Fix** — Fix confirmed causes, add regression tests, fix `CONFIRMED` residue/overengineering via Delete → Simplify → Optimize (`residue-checklist.md`; keep `SPECULATIVE`/`INTENTIONAL COMPLEXITY`/`UNKNOWN`).
7. **Verify & Commit** — If review is clean and inputs remain unchanged, retain fresh evidence. After fixes, reverify the affected closure + delta review; broaden checks when closure is unproven, cross-boundary, or CI requires it (max 2 fix-verify rounds). Commit each verified unit at earliest safe opportunity under single-writer ownership (never wait for unrelated tasks, never commit while shared-WT peers write; no quotas, forced splits, or auto-push/merge). Cumulative final review checks cross-cutting issues only (no re-review of unchanged verified work). Else → `FAIL`/`INCOMPLETE` or `/b3-review-loop`.

## Failure handling

Cannot reproduce → `debugging`; missing evidence or tools → `UNKNOWN / INCOMPLETE`.
