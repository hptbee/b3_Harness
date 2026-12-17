---
name: code-review
description: "Single evidence-based review pass on a diff/PR (arch, correctness, security, perf, residue, tests). Not fixing or full review-loop."
---

# Code review

Single-pass read-only review on a defined change (never auto-fix or escalate to loop). Loops use `review-loop/strategy.md`; `S0` coverage, 4-axis finding lineage, and optional `[review] bugbot` reuse follow `review-loop/convergence.md`.

## Procedure

1. **Scope (delta-first)** — target (`delta_files` + callers Iter 2+); empty/wrong → `UNKNOWN / INCOMPLETE`. Skip noise:
   - **Local / branch diff:** `b3 guard diff-scope` (`size_class`, `risk_level`, `recommended_specialists`; `NOISE_ONLY` + green checks = `PASS`; `L`/`XL`/`XXL` adds `review-inventory`) + `mechanical-check` (+ `symbol-check` on refactors), then `git diff <base>...<target> -- <review_files>`. Run guards once and share a compact digest; reuse only when base, target/tree, scope, options, and relevant WT state match. Triage `exit 2` vs `exit 0` advisories per [`references/residue-checklist.md`](references/residue-checklist.md).
   - **GitHub PR (`#<id>` / URL):** open [`references/github-pr-review.md`](references/github-pr-review.md) — `gh pr view --json ...`, filter noise first.
   - **Baseline audit (`/b3-audit`):** inspect unchanged targets via [`references/baseline-audit.md`](references/baseline-audit.md) (empty diff OK; never fake diff or treat `EMPTY_DIFF` as `PASS`).
   - **Post (`--post`):** read-only default; post via `skills/engineering/pr-feedback/SKILL.md` (`COMMENT`, `CONFIRMED` only).
2. **Understand** — diff-first on contracts/ACs; `workflows/references/context-routing.md` on demand (native fallback on MCP fail), read-only `REUSE` of `verify-check` (`--expected-scope`)/CI + `static-analysis.md` digest (skip unrelated unchanged `PREEXISTING_BASELINE`).
3. **5-pass review (parallel `SHARED_READ_ONLY` on multi-unit/risk)** — run trivial single-unit passes inline; else fan out independent `review-inventory` units and risk-matched `b3-{security,architecture,performance}-reviewer` roles (`workflows/references/dispatch-naming.md`), noting skips. Share discovery/guard evidence while keeping independent semantic reasoning:
   - **P1 Scope & tooling:** verify delta scope, `static-analysis.md` digest, and mechanical/symbol signals.
   - **P2 Correctness & removed lines:** check **removed-line invariants** (guarantees lost by deleted/edited lines) + AI-debt signals (swallowed errors, missing `finally`, calls absent from lockfile/types).
   - **P3 Blast radius & perf:** verify **1 safety fact** per risky boundary + downstream non-grep trace (wire/DB/flag/async); classify perf (`CONFIRMED`, `EVIDENCED RISK`, `SPECULATIVE`; hot paths → `b3-performance-reviewer.md`).
   - **P4 Outside-diff (Ignorance vs Paranoia):** require an artifact citation for reimplemented helpers/wrong home/duplicate rules; keep defensive guards unless unreachability/tolerance is proven.
   - **P5 Tests & residue:** run the **5-question test & scaffolding gate** + local simplification/residue triage via [`references/residue-checklist.md`](references/residue-checklist.md) (fix confirmed overengineering via **Delete → Simplify → Optimize**; system shape → `b3-architecture-reviewer`/`simplest-correct`; never refactor unrelated code).
4. **Deduplicate & render** — deduplicate by invariant/root cause (retaining affected locations and distinct defects) via [`references/review-template.md`](references/review-template.md) (skip in `/b3-review-loop` subagents): follow its severity, confidence, status, ID, category, location, evidence, and fix contract. State invariant/`bug_class` + sibling callers.
5. **Verification & boundary** — render via [`references/review-template.md`](references/review-template.md) (checks + exits, checked/skipped dims, `UNKNOWN / INCOMPLETE` on gaps, `SPECULATIVE` separate). Standalone `/b3-review` is single-pass: no auto-fix or `/b3-review-loop`.
