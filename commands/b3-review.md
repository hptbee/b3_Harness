---
name: b3-review
description: "Single-pass evidence-based review of a diff or PR. Not for baseline audits or iterative review-and-fix loops."
---

# b3-review

Resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo). Open `{B3_HOME}/skills/engineering/code-review/SKILL.md` and its `references/review-quality.md` directly for a single-pass, read-only review of the named diff, branch, or PR. Apply adaptive perspectives (`A..E`), full-scope multi-defect and sibling discovery (do not stop on the first blocker), behavioral coverage accounting, bounded inexpensive validation of high-impact `SPECULATIVE` hypotheses, and unchanged-caller inspection. On follow-up reviews, revalidate prior findings as `RESOLVED`, `UNRESOLVED` (incomplete fix), or `NEW` (regression/newly discovered). Follow `{B3_HOME}/workflows/references/dispatch-naming.md` when routing or dispatching independent `SHARED_READ_ONLY` coverage, honoring `--inherit`.

Return evidence-backed findings and coverage via the skill's `references/review-template.md`. An empty named diff or missing required evidence is `UNKNOWN / INCOMPLETE`. Stop after reporting. A single pass must never auto-fix, create persistent run state, or escalate into a loop. Fixes or `/b3-review-loop` require a separate request.

For GitHub use `references/github-pr-review.md`. Explicit `--post` delegates authorized GitHub PR publication to `{B3_HOME}/skills/engineering/pr-feedback/SKILL.md`.
