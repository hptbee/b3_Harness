---
name: b3-pr-resolve
description: "Handle PR review feedback end-to-end: validate, fix confirmed root causes, verify, reply, and resolve eligible threads. Not for PR merge."
---

# b3-pr-resolve

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo) and run `resolve` in `{B3_HOME}/skills/engineering/pr-feedback/SKILL.md`; after verified fixes, reconcile any living PR description (`{B3_HOME}/workflows/references/pr-template.md`) and/or post one coalesced update comment when authorized. Parent owns authorized remote mutations (`PR_MUTATION_OWNER_REQUIRED`).
