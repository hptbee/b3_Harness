---
name: b3-refactor
description: "Scoped refactor, cleanup, or measured optimization ($b3-refactor). Reuses impl/perf skills; not for baseline audits or full lifecycle delivery."
---

# b3-refactor

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo), infer the requested subset of **Refactor**, **Cleanup**, and **Optimize** (never run unrequested modes), and execute as one scoped request reusing `{B3_HOME}/skills/engineering/problem-solving/SKILL.md` + `{B3_HOME}/skills/engineering/verification/SKILL.md` via `{B3_HOME}/workflows/references/dispatch-naming.md` (inline for small edits; disjoint `SHARED_DISJOINT_WRITES` workers and `SHARED_READ_ONLY` risk-sensitive review when scope/risk warrants).

- **Refactor:** establish contracts, open `{B3_HOME}/skills/engineering/refactoring/SKILL.md`, apply the smallest structural fix, and verify behavior preservation.
- **Cleanup:** route through `{B3_HOME}/skills/engineering/refactoring/SKILL.md` + `{B3_HOME}/skills/engineering/code-review/references/residue-checklist.md` to prove redundancy (callers, exports, adapters, compatibility, tests); preserve `INTENTIONAL COMPLEXITY` when unproven.
- **Optimize:** profile the bottleneck, route to the matching stack skill (`react-performance`, `nodejs-runtime`, `csharp-async`, `ef-core`, `api-design`, `threejs-performance`, `threejs-resources`, `react-three-fiber`) or default tech-neutral `{B3_HOME}/skills/engineering/performance-engineering/SKILL.md` + `{B3_HOME}/agents/b3-performance-reviewer.md` when warranted (never broaden `refactoring/SKILL.md`), measure baseline vs after, and label unmeasured or noisy claims `INCONCLUSIVE`.
- **Stop & report:** preserve public contracts unless explicitly expanded; skip unrelated features, dependency bumps, or formatting churn; stop after verification and risk-sensitive review (never start `/b3-audit`, `/b3-review-loop`, or `/b3-ship`); report changes, rationale, preserved contracts, verification evidence, and before/after metrics.
