---
name: b3-refactor
description: "Scoped behavior-preserving refactor, dead-code cleanup, or measured optimization. Not for new features, baseline audits, or full lifecycle delivery."
---

# b3-refactor

Resolve `B3_HOME` from the environment, product `.b3/home`, host fallback, or this repo. Select only the requested modes and preserve public contracts unless the user explicitly expands scope.

- **Refactor.** Open `{B3_HOME}/skills/engineering/refactoring/SKILL.md` for the structural change and behavior characterization.
- **Cleanup.** Open the refactoring skill and use its production-consumer verification and scoped safe fixes. Apply `code-review/references/residue-checklist.md` when redundancy is uncertain. Keep `INTENTIONAL COMPLEXITY`; remove only confirmed redundancy.
- **Optimize.** Open the matching stack performance skill when available or `{B3_HOME}/skills/engineering/performance-engineering/SKILL.md` for general profiling and benchmark discipline. Profile the limiting resource or reuse a compatible profile before editing. Compare matched baseline and treatment and report unmeasured or noisy claims as `INCONCLUSIVE`.
- Share the scope, characterization, native analysis, and relevant evidence across selected modes. Load `problem-solving/SKILL.md` when change or integration scope needs investigation, `workflows/references/dispatch-naming.md` when partitioning work, and `b3-performance-reviewer.md` when optimization risk warrants independent specialist review. Run small edits inline.
- In every mode, even when `problem-solving` is skipped, require `b3 guard diff-scope`, `mechanical-check`, applicable native lint, and `symbol-check` (for refactors, cleanup/deletions, or native coverage gaps) before independent review. Reuse matching fresh results and resolve blocking findings. Use `verification/SKILL.md` for scoped proof.
- Use `code-review/SKILL.md` for one risk-sensitive independent review. Require a fresh `b3-reviewer` and the risk-triggered specialists on `HIGH`/`CRITICAL`. If the required independent review cannot run, report `SINGLE_AGENT_LIMIT` and `INCOMPLETE` for those tiers. Stop after scoped verification and risk-sensitive review. Keep unrelated cleanup, features, upgrades, and formatting outside the scope. Report the change, preserved contracts, and executed checks or measured comparison.
