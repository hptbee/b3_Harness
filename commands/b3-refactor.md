---
name: b3-refactor
description: "Scoped behavior-preserving refactor, dead-code cleanup, or measured optimization. Not for new features, baseline audits, or full lifecycle delivery."
---

# b3-refactor

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo), infer the requested subset of **Refactor**, **Cleanup**, and **Optimize** — execute **only** the inferred subset — and run as one scoped request reusing `{B3_HOME}/skills/engineering/problem-solving/SKILL.md` and `{B3_HOME}/skills/engineering/verification/SKILL.md`.

- **Dispatch & isolation:** follow `{B3_HOME}/workflows/references/dispatch-naming.md` — run small edits inline; use disjoint `SHARED_DISJOINT_WRITES` workers and concurrent `SHARED_READ_ONLY` risk-sensitive review only when scope or risk warrants it.
- **Refactor:** establish contracts, open `{B3_HOME}/skills/engineering/refactoring/SKILL.md`, make the smallest structural change for the named problem, and verify behavior preservation.
- **Cleanup:** route through `{B3_HOME}/skills/engineering/refactoring/SKILL.md` and `{B3_HOME}/skills/engineering/code-review/references/residue-checklist.md` to prove redundancy (callers, exports, adapters, compatibility, tests); preserve `INTENTIONAL COMPLEXITY` when unproven.
- **Optimize:** profile the named bottleneck, route to the matching stack skill (`react-performance`, `nodejs-runtime`, `csharp-async`, `ef-core`, `api-design`, `threejs-performance`, `threejs-resources`, `react-three-fiber`) or default tech-neutral `{B3_HOME}/skills/engineering/performance-engineering/SKILL.md` plus `{B3_HOME}/agents/b3-performance-reviewer.md` when warranted (do **not** broaden `refactoring/SKILL.md`), compare baseline vs after, and label unmeasured or noisy claims `INCONCLUSIVE`.
- **Scope & stop boundaries:** preserve public contracts unless explicitly expanded; skip unrelated features, dependency bumps, or formatting churn. Stop after verification and risk-sensitive review — never start `/b3-audit`, `/b3-review-loop`, or `/b3-ship`.
- **Output:** report changes, rationale, preserved contracts, executed verification evidence, and before/after measurements.
