---
name: b3-review
description: "Single-pass evidence-based review of a diff or PR. Not for baseline audits or iterative review-and-fix loops."
---

# b3-review

**Action now:** resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo) and run one single-pass review via `{B3_HOME}/skills/engineering/code-review/SKILL.md` (never auto-fix, start `/b3-review-loop`, or load `review-loop/spec.md`; add smallest matched domain skill only):

- **Local diff/branch:** run `b3 guard diff-scope` (or `review-inventory` directly on known `L+` diffs for `review_files` + noise filtering) + `mechanical-check` (+ `symbol-check` on refactors/deletions) once per unchanged target; share compact evidence. Fan out independent `review-inventory` units and only risk-matched specialists concurrently in `SHARED_READ_ONLY` (`{B3_HOME}/workflows/references/dispatch-naming.md`), deduplicating by root cause into 1 read-only report via `references/review-template.md`.
- **Optional GitHub PR / publication:** read-only by default via `{B3_HOME}/skills/engineering/code-review/references/github-pr-review.md`; on explicit `--post`, delegate authorized publication to `{B3_HOME}/skills/engineering/pr-feedback/SKILL.md` (preserve stable `finding_id` across rounds, inline-first, no summary duplication).
