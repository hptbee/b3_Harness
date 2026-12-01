---
name: b3-debug
description: "Root-cause diagnosis before patching via debugging ($b3-debug). Not for guess-and-patch, greenfield features, or full lifecycle."
---

# b3-debug

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo) and isolate root cause & broken invariant before patching (never guess-and-patch or make unrelated refactors). Stop/escalate after 3 failed fix attempts; diagnostic hypothesis checks do not count.

- **Skills:** open `{B3_HOME}/skills/engineering/debugging/SKILL.md` directly (then `{B3_HOME}/skills/engineering/verification/SKILL.md` + `b3 guard verify-run` after a fix).
- **Parallel scouts & isolation:** after deterministic diagnostics, on multi-boundary or ambiguous failures, run safe independent `SHARED_READ_ONLY` hypothesis/log scouts via `{B3_HOME}/workflows/references/dispatch-naming.md`; share reproduction and diagnostic evidence, and stop redundant scouts once evidence isolates root cause; serialize conflicting edits + `b3 guard verify-run`.
- **Model routing (independent of parallelism):** scheduling (inline vs concurrent scouts) is decided by failure scope/ambiguity above, never disabled by `model=auto`. Resolve `b3 config get --route debugging` per `dispatch-naming.md`: if the host supports subagents and the routed `debugging` model differs from `main` (non-`auto`), run dispatched debugging subagent(s) (or a read-only diagnosis subagent for single-boundary work, no nested subagents) on that model; when `auto`/unset, keep the chosen inline or parallel schedule on `main`'s model.
