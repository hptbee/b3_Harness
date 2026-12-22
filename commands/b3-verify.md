---
name: b3-verify
description: "Verify a named claim with executed evidence via verify-run/verify-check and label PASS, FAIL, or INCOMPLETE. Not for unexecuted checks."
---

# b3-verify

Resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo). Verify each named claim against executed behavior (with positive/negative controls where applicable) on the relevant revision and environment through `{B3_HOME}/skills/engineering/verification/SKILL.md`. Use `{B3_HOME}/workflows/references/dispatch-naming.md` for routing and concurrency, including `--inherit`.

Stop with the checks, scope, and evidence from `verify-run` or `verify-check` supporting `PASS`, `FAIL`, or `UNKNOWN / INCOMPLETE`. Keep product edits outside this verify-only request.
