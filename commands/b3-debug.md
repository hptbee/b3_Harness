---
name: b3-debug
description: "Investigate root cause before patching: isolate the broken invariant, add a regression test, and verify. Not for greenfield features or full lifecycle delivery."
---

# b3-debug

Resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo). Open `{B3_HOME}/skills/engineering/debugging/SKILL.md` directly. Reproduce and establish the root cause, broken invariant, and eliminated alternative hypotheses before a scoped fix. Report the reproduction, affected callers or sibling boundaries, and RED-to-GREEN regression evidence from `{B3_HOME}/skills/engineering/verification/SKILL.md`.

Choose diagnostics and safe parallelism based on the evidence gaps, independent of model routing. Resolve `b3 config get --route debugging` per `{B3_HOME}/workflows/references/dispatch-naming.md` and honor `--inherit`. Dispatch a scoped diagnostic when a supported model or effort request differs from the active session.

Stop when the fix is verified or the debugging skill's stop condition is reached. For `HIGH`/`CRITICAL` fixes (`b3 guard diff-scope`), require `mechanical-check` and one fresh independent `b3-reviewer` (plus triggered specialists; report `SINGLE_AGENT_LIMIT` and `INCOMPLETE` if unavailable) before declaring `PASS`. After 3 failed fix attempts, stop patching and escalate the diagnosis or report incomplete. Count only patches that fail verification toward the cap. Keep unrelated changes and lifecycle delivery outside the request.
