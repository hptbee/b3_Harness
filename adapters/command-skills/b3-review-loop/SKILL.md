---
name: b3-review-loop
description: "Autonomous review-and-fix loop until PASS, FAIL, STUCK, or cap ($b3-review-loop). Not for single-pass review."
---

# b3-review-loop

**Action now:** resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo) and run `{B3_HOME}/review-loop/strategy.md` to completion (gate, `STUCK`, or cap; skip `commands/b3-review-loop.md`; for 1 pass use `/b3-review`).

- **Lean state:** defer `spec.md`, `sizing.md`, `models.md`; `XS`/`S`/`M` skip L+ procedure, not required-ledger preflight (`hierarchical.md#manual-capacity-planning`); load `{B3_HOME}/skills/engineering/code-review/references/review-quality.md` for root-cause/sibling remediation, behavioral coverage, and anti-anchored final review on `MEDIUM+`/multi-perspective/follow-up runs. Resolve `{RUN_DIR}` via `b3 guard new-run`/`resolve-run` (`{RUN_DIR}/review-loop/<slug>/`, `{RUN_DIR}/evidence/`). Dispatch `SHARED_READ_ONLY` reviews and disjoint fixes per `{B3_HOME}/workflows/references/dispatch-naming.md`.
