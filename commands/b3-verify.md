---
name: b3-verify
description: "Verify a named claim with executed evidence via verify-run/verify-check and label PASS, FAIL, or INCOMPLETE. Not for unexecuted checks."
---

# b3-verify

**Action now:** resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo) and verify the named claim via `{B3_HOME}/skills/engineering/verification/SKILL.md` (`REUSE|LOCAL|BATCH|FULL` via `verify-run`/`verify-check`) → `PASS` / `FAIL` / `UNKNOWN / INCOMPLETE`.

- Discover native checks once; run trivial checks inline, conflict-free independent checks in `SHARED_READ_ONLY` (`{B3_HOME}/workflows/references/dispatch-naming.md`), and live probes via `verification/references/runtime-verification.md` on demand.
