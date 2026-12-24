---
name: b3-refactor
description: "Scoped behavior-preserving refactor, dead-code cleanup, or measured optimization. Not for new features, baseline audits, or full lifecycle delivery."
---

# b3-refactor

Resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo). Run only the requested modes and preserve public contracts unless scope is explicitly expanded.

- **Refactor and Cleanup:** Open `{B3_HOME}/skills/engineering/refactoring/SKILL.md` for behavior characterization, consumer/contract impact closure, and behavioral equivalence proof. Use the review skill's `residue-checklist.md` when redundancy is uncertain. Remove only confirmed redundancy and preserve `INTENTIONAL COMPLEXITY`.
- **Optimize:** Open the matching stack performance skill or `{B3_HOME}/skills/engineering/performance-engineering/SKILL.md`. Require evidence of the limiting resource before editing and matched before/after measurements before claiming a gain. Mark insufficient evidence `INCONCLUSIVE` (`UNKNOWN / INCOMPLETE`).

Choose investigation tools and order based on the evidence gaps. Share characterization and fresh evidence across modes. Consult `{B3_HOME}/skills/engineering/problem-solving/SKILL.md` when integration scope needs investigation and `{B3_HOME}/workflows/references/dispatch-naming.md` when routing or partitioning work, honoring `--inherit`.

In every mode, use `{B3_HOME}/skills/engineering/verification/SKILL.md` and require `b3 guard diff-scope` (or matching `review-inventory`), `mechanical-check`, native lint, and applicable `symbol-check` (refactoring, cleanup/deletions, or coverage gaps; reuse fresh matching guards and `verify-run --reuse-from`) before one independent review via `{B3_HOME}/skills/engineering/code-review/SKILL.md`. Require a fresh `b3-reviewer` and risk-triggered specialists on `HIGH`/`CRITICAL`, including `b3-performance-reviewer.md` where optimization risk warrants. On `review.bugbot=auto|required`, apply `{B3_HOME}/review-loop/convergence.md` §5 (`off` skips Bugbot). If required independence is unavailable, report `SINGLE_AGENT_LIMIT` and `INCOMPLETE` on those tiers.

Stop after scoped verification and review. Report the changes, preserved contracts, and executed checks or measured comparisons. Full lifecycle delivery requires a separate request.
