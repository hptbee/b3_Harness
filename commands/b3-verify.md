---
name: b3-verify
description: "Verify a named claim with executed evidence via verify-run/verify-check and label PASS, FAIL, or INCOMPLETE. Not for unexecuted checks."
---

# b3-verify

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo), treat a named claim as a verification problem, select `REUSE|LOCAL|BATCH|FULL` (`verify-run --reuse-from` / `verify-check --expected-scope` for compatible `b3-verify-v1` receipts), and label PASS / FAIL / UNKNOWN / INCOMPLETE.

- **Checks:** discover native checks once; share assigned commands, scope, inputs, resource constraints and evidence. Run trivial checks inline; parallelize independent commands only when build dirs, DBs, ports, and temp paths are conflict-free (`SHARED_READ_ONLY`, `{B3_HOME}/workflows/references/dispatch-naming.md`); keep exact exit codes and receipts.
- **Live runtime & domain probes:** load `{B3_HOME}/skills/engineering/verification/references/runtime-verification.md` for live boot, API/authz, UI/E2E, DB migration, or worker/queue probes (build/mock checks never prove runtime behavior; match `database-engineering`, `observability-reliability`, or `concurrency-safety` on demand when verifying those seams).

**Skill:** `{B3_HOME}/skills/engineering/verification/SKILL.md`

**Rule:** `{B3_HOME}/rules/verification.md`
