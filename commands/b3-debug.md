---
name: b3-debug
description: "Investigate root cause before patching: isolate the broken invariant, add a regression test, and verify. Not for greenfield features or full lifecycle delivery."
---

# b3-debug

**Action now:** resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo), isolate root cause & broken invariant before patching, sweep confirmed siblings, add a regression test, and verify (`b3 guard verify-run`). Never guess-and-patch or make drive-by refactors; stop and escalate after 3 failed fix attempts (diagnostic hypothesis checks do not count).

- **Skills:** open `{B3_HOME}/skills/engineering/debugging/SKILL.md`, then `{B3_HOME}/skills/engineering/verification/SKILL.md` after a fix.
- **Parallel scouts & isolation:** after deterministic diagnostics, on multi-boundary or ambiguous failures, dispatch safe independent `SHARED_READ_ONLY` hypothesis/log scouts via `{B3_HOME}/workflows/references/dispatch-naming.md`; share repro/diagnostic evidence, stop redundant scouts once root cause is isolated, and serialize conflicting edits + `b3 guard verify-run`.
- **Model routing (independent of parallelism):** scope/ambiguity decides inline vs concurrent scouts, never disabled by `model=auto`. Resolve `b3 config get --route debugging` per `dispatch-naming.md`: when subagents are supported and the non-`auto` route differs from `main`, run dispatched debugging subagent(s) (or a single read-only diagnosis subagent, no nesting) on that model; on `auto`/unset, keep the chosen schedule on `main`'s model.
