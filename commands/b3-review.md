---
name: b3-review
description: "Single-pass evidence-based review of a diff or PR. Not for baseline audits or iterative review-and-fix loops."
---

# b3-review

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo) and run one review pass via `{B3_HOME}/skills/engineering/code-review/SKILL.md` (single-pass; never auto-fix or start `/b3-review-loop`, never load `review-loop/spec.md`; add smallest matched domain skill only):
- **Local diff/branch (provider-neutral):** run `b3 guard diff-scope` (or `b3 guard review-inventory` directly on known `L+` diffs so `diff-scope`/`review-inventory` own `review_files` + noise filtering) + `mechanical-check` (+ `symbol-check` on refactors/deletions) once per unchanged target and share their compact evidence. For multi-unit (`L`/`XL`/`XXL`) or risk-triggered specialist scopes, fan out independent `review-inventory` units and matched specialists concurrently in `SHARED_READ_ONLY` (`{B3_HOME}/workflows/references/dispatch-naming.md`), dispatching only matching risks and deduplicating by root cause into 1 read-only report via `references/review-template.md`.
- **Optional GitHub PR / publication:** read-only by default via `{B3_HOME}/skills/engineering/code-review/references/github-pr-review.md`; on explicit `--post`, delegate authorized publication to `{B3_HOME}/skills/engineering/pr-feedback/SKILL.md`.
