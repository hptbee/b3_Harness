---
name: b3-verify
description: "Verify a named claim with executed evidence via verify-run/verify-check and label PASS, FAIL, or INCOMPLETE. Not for unexecuted checks."
---

# b3-verify

**Action now:** resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo), verify the named claim via `{B3_HOME}/skills/engineering/verification/SKILL.md` (`{B3_HOME}/rules/verification.md`), select `REUSE|LOCAL|BATCH|FULL` (`verify-run --reuse-from` / `verify-check --expected-scope` for compatible `b3-verify-v1` receipts), and label `PASS` / `FAIL` / `UNKNOWN / INCOMPLETE`.

- **Checks:** discover native checks once; share commands, scope, inputs, constraints, and evidence. Run trivial checks inline; parallelize independent checks only when build dirs, DBs, ports, and temps are conflict-free (`SHARED_READ_ONLY` via `{B3_HOME}/workflows/references/dispatch-naming.md`), preserving exact exit codes and receipts.
- **Runtime & domain probes:** load `{B3_HOME}/skills/engineering/verification/references/runtime-verification.md` for live boot, API/authz, UI/E2E, DB migration, or worker probes (build/mocks never prove runtime; add `database-engineering`, `observability-reliability`, or `concurrency-safety` on demand).
