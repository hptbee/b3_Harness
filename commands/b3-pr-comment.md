---
name: b3-pr-comment
description: "Publish an existing verified B3 review result to a PR (default both; or summary, inline, draft) with SHA freshness checks. Not for PR merge."
---

# b3-pr-comment

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo) and run `comment` in `{B3_HOME}/skills/engineering/pr-feedback/SKILL.md` (default mode `both` with stable `finding_id` cross-round dedup, or incremental PR update comments via `{B3_HOME}/workflows/references/pr-template.md` `--mode summary`; never silently downgrade to summary-only on inline failure). Parent owns authorized remote mutations (`PR_MUTATION_OWNER_REQUIRED`).
