---
name: b3-refactor
description: "Scoped behavior-preserving refactor, dead-code cleanup, or measured optimization. Not for new features, baseline audits, or full lifecycle delivery."
---

# b3-refactor

Resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo). Run only the requested modes and preserve public contracts unless scope is explicitly expanded.

- **Refactor:** open `{B3_HOME}/skills/engineering/refactoring/SKILL.md` for structural change and behavior characterization.
- **Cleanup:** use the refactoring skill's production-consumer verification and scoped safe fixes (+ `code-review/references/residue-checklist.md` when redundancy is uncertain). Preserve `INTENTIONAL COMPLEXITY`; remove only confirmed redundancy.
- **Optimize:** open the smallest matching stack perf skill or `{B3_HOME}/skills/engineering/performance-engineering/SKILL.md`. Profile the limiting resource (or reuse a compatible profile) before editing; compare matched baseline vs treatment and label unmeasured/noisy claims `INCONCLUSIVE`.
- Share scope, characterization, native analysis, and evidence across modes. Load `problem-solving/SKILL.md` when change/integration scope needs investigation, `workflows/references/dispatch-naming.md` when partitioning work, and `b3-performance-reviewer.md` when optimization risk warrants specialist review; run small edits inline.
- In every mode, even when `problem-solving` is skipped, require `b3 guard diff-scope`, `mechanical-check`, native lint, and `symbol-check` (on refactors, cleanup/deletions, or coverage gaps) before review; reuse matching fresh results, resolve blockers, and prove scope via `verification/SKILL.md`.
- Run one risk-sensitive independent review (`code-review/SKILL.md`): fresh `b3-reviewer` + risk-triggered specialists on `HIGH`/`CRITICAL` (if unavailable, report `SINGLE_AGENT_LIMIT` and `INCOMPLETE` for those tiers). Stop after scoped verification and review; exclude unrelated cleanup, features, upgrades, or formatting, and report changes, preserved contracts, and executed checks or measured comparisons. When updating an existing open PR is requested/authorized, reconcile its description (preserved behavior & affected boundaries) per `workflows/references/pr-template.md` and `skills/engineering/pr-feedback/SKILL.md`.
