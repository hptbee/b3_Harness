---
name: code-review
description: "Single evidence-based review pass on a diff/PR (arch, correctness, security, perf, residue, tests). Not fixing or full review-loop."
---

# Code review

Single-pass read-only review on a defined change (never auto-fix or escalate to loop). Loops use `review-loop/strategy.md`; `S0` coverage, 4-axis finding lineage, and optional `[review] bugbot` reuse follow `review-loop/convergence.md`.

## Procedure

1. **Scope (delta-first)** — target (`delta_files` + callers Iter 2+); empty/wrong → `UNKNOWN / INCOMPLETE`. Skip noise:
   - **Pinned diff (local or PR):** Use `b3 guard review-inventory` directly for known `L`/`XL`/`XXL`; otherwise run `diff-scope`. If it reports `L`/`XL`/`XXL`, require matching inventory before completing review. Reuse guards only for matching base, target/tree, scope, options and relevant worktree state. `PARTITION_INCOMPLETE` → `INCOMPLETE`; suggest splitting if separable. Require `mechanical-check` (+ `symbol-check` on refactors). `NOISE_ONLY` needs green checks for `PASS`; review files from `review_files` or inventory units. Triage exits via [`references/residue-checklist.md`](references/residue-checklist.md).
   - **GitHub PR (`#<id>` / URL):** open [`references/github-pr-review.md`](references/github-pr-review.md) — `gh pr view --json ...`, filter noise first.
   - **Baseline audit (`/b3-audit`):** inspect unchanged targets via [`references/baseline-audit.md`](references/baseline-audit.md) (empty diff OK; never fake diff or treat `EMPTY_DIFF` as `PASS`).
   - **Post (`--post`):** read-only default; post via `skills/engineering/pr-feedback/SKILL.md` (`COMMENT`, `CONFIRMED` only).
2. **Understand** — diff-first on contracts/ACs. Use `context-routing.md` on demand (native fallback). Read-only receipt/CI reuse per `static-analysis.md`: get `--expected-scope` from matching `diff-scope` before `verify-check`; run missing scope only if accepting a receipt. Skip unrelated unchanged `PREEXISTING_BASELINE`.
3. **Review coverage** — Review dimensions in any order after scoping. Follow `dispatch-naming.md` for independent `SHARED_READ_ONLY` coverage of every inventory unit. Use scope or inventory `recommended_specialists` at any size and inventory `l1_specialists` for shared contracts. Share guard evidence and report coverage gaps.
   - **P1 Scope & tooling:** verify delta scope, `static-analysis.md` digest, and mechanical/symbol signals.
   - **P2 Correctness & removed lines:** check **removed-line invariants** (guarantees lost by deleted/edited lines) + AI-debt signals (swallowed errors, missing `finally`, calls absent from lockfile/types).
   - **P3 Blast radius & perf:** verify **1 safety fact** per risky boundary + downstream non-grep trace (wire/DB/flag/async); classify perf (`CONFIRMED`, `EVIDENCED RISK`, `SPECULATIVE`; hot paths → `b3-performance-reviewer.md`).
   - **P4 Outside-diff (Ignorance vs Paranoia):** require an artifact citation for reimplemented helpers/wrong home/duplicate rules; keep defensive guards unless unreachability/tolerance is proven.
   - **P5 Tests & residue:** run the **5-question test & scaffolding gate** + local simplification/residue triage via [`references/residue-checklist.md`](references/residue-checklist.md) (fix confirmed overengineering via **Delete → Simplify → Optimize**; system shape → `b3-architecture-reviewer`/`simplest-correct`; never refactor unrelated code).
4. **Deduplicate & render** — deduplicate by invariant/root cause (retaining affected locations and distinct defects) via [`references/review-template.md`](references/review-template.md) (skip in `/b3-review-loop` subagents): follow its severity, confidence, status, ID, category, location, evidence, and fix contract. State invariant/`bug_class` + sibling callers.
5. **Evidence and stop** — Report checks and exits, coverage and skips. Use `UNKNOWN / INCOMPLETE` for gaps and distinguish `SPECULATIVE` findings. Stop after one pass.
