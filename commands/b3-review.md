---
name: b3-review
description: "Single-pass evidence-based review of a diff or PR. Not for baseline audits or iterative review-and-fix loops."
---

# b3-review

**Action now:** resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo) and run one single-pass review via `{B3_HOME}/skills/engineering/code-review/SKILL.md` (never auto-fix or start `/b3-review-loop`):

- **Local diff/branch:** run `b3 guard diff-scope` (or `review-inventory` for `L+`) + `mechanical-check` (+ `symbol-check` on refactors) once per unchanged target; fan out `SHARED_READ_ONLY` units/specialists per `{B3_HOME}/workflows/references/dispatch-naming.md`, reporting via `references/review-template.md`.
- **GitHub PR / `--post`:** read-only via `references/github-pr-review.md`; explicit `--post` delegates publication to `{B3_HOME}/skills/engineering/pr-feedback/SKILL.md`.
