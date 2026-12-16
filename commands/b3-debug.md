---
name: b3-debug
description: "Investigate root cause before patching: isolate the broken invariant, add a regression test, and verify. Not for greenfield features or full lifecycle delivery."
---

# b3-debug

**Action now:** resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo), isolate root cause & broken invariant before patching, sweep confirmed siblings, add a regression test, and verify (`b3 guard verify-run`). Never guess-and-patch or make drive-by refactors; stop and escalate after 3 failed fix attempts (diagnostic hypothesis checks do not count).

- **Skills:** open `{B3_HOME}/skills/engineering/debugging/SKILL.md`, then `{B3_HOME}/skills/engineering/verification/SKILL.md` after a fix.
- **Parallel scouts & isolation:** after deterministic diagnostics, on multi-boundary or ambiguous failures, dispatch safe independent `SHARED_READ_ONLY` hypothesis/log scouts via `{B3_HOME}/workflows/references/dispatch-naming.md`; share repro/diagnostic evidence, stop redundant scouts once root cause is isolated, and serialize conflicting edits + `b3 guard verify-run`.
- **Model routing (independent of parallelism):** scope/ambiguity decides inline vs concurrent scouts, never disabled by `model=auto`. Resolve `b3 config get --route debugging` per `dispatch-naming.md`: dispatch when a supported model or effort request differs from the active session, even with model `auto` for an effort-only request. Otherwise keep the chosen schedule and native inheritance.
- **Open PR sync (when requested/authorized):** on branches with an existing open PR, reconcile the living PR description (impact, confirmed root cause, resolution, regression coverage, refreshed verification) per `{B3_HOME}/workflows/references/pr-template.md` and/or post a coalesced update comment per `{B3_HOME}/skills/engineering/pr-feedback/SKILL.md`; never auto-mutate without authorization.
