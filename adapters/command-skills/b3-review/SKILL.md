---
name: b3-review
description: "Single-pass evidence-based diff or PR review via code-review ($b3-review). Not for baseline audits or iterative review loops."
---

# b3-review

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo) and run one review pass via `{B3_HOME}/skills/engineering/code-review/SKILL.md` (single-pass; never auto-fix or start `/b3-review-loop`, never load `review-loop/spec.md`; add smallest matched domain skill only):
- **Local diff/branch:** run `b3 guard diff-scope` (or `b3 guard review-inventory` directly on known `L+` diffs so `diff-scope`/`review-inventory` own `review_files` + noise filtering) + `mechanical-check` (+ `symbol-check` on refactors/deletions) once per unchanged target; share compact evidence; fan out independent `review-inventory` units + only risk-matched specialists concurrently in `SHARED_READ_ONLY` (`{B3_HOME}/workflows/references/dispatch-naming.md`), deduplicating by root cause into 1 report.
- **GitHub PR / render:** read-only by default; open `{B3_HOME}/skills/engineering/code-review/references/github-pr-review.md` for PR inspection and format via `{B3_HOME}/skills/engineering/code-review/references/review-template.md`. On explicit `--post`, delegate authorized publication to `{B3_HOME}/skills/engineering/pr-feedback/SKILL.md`.
