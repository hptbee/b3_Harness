---
name: b3-verify
description: "Run executed verification for a named claim via verification ($b3-verify) for PASS, FAIL, or INCOMPLETE."
---

# b3-verify

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo), treat a named claim as a verification problem, select `REUSE|LOCAL|BATCH|FULL` (`verify-run --reuse-from` / `verify-check --expected-scope` for compatible `b3-verify-v1` receipts), and label `PASS` / `FAIL` / `UNKNOWN / INCOMPLETE`. Discover native checks once; share assigned commands, scope, inputs, constraints and evidence. Run trivial checks inline; parallelize independent checks only when build dirs, DBs, ports, and temps are conflict-free (`SHARED_READ_ONLY` via `{B3_HOME}/workflows/references/dispatch-naming.md`), preserving exact exit codes and receipts.

Open `{B3_HOME}/skills/engineering/verification/SKILL.md` (`{B3_HOME}/rules/verification.md`), plus `{B3_HOME}/skills/engineering/verification/references/runtime-verification.md` for live boot, API/authz, UI/E2E, DB migration, or worker/queue probes (and `database-engineering`, `observability-reliability`, or `concurrency-safety` on demand when verifying those seams).
