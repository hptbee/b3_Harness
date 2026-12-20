---
name: b3-plan
description: "Produce a scoped, dependency-aware implementation plan with verification steps without editing product code. Not for implementation or full lifecycle delivery."
---

# b3-plan

Resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo). Start with the supplied plan, current spec and repository evidence. Validate each structured plan revision once with `b3 guard plan-check --plan-path <path>`. Reuse a plan that passes applicable checks and covers current scope, dependencies, risks, observable acceptance criteria and exact verification. Investigate only readiness gaps.

When planning remains, resolve `b3 config get --route planning` once per `{B3_HOME}/workflows/references/dispatch-naming.md`. Honor an explicit supported preference, including `--inherit`. Choose discovery tools, order and safe parallelism by readiness gaps.

For clear `XS`/`S`+`LOW`, fill gaps with a compact plan. Work inline when model and effort are compatible, or use one scoped read-only `b3-planner` (`agents/b3-planner.md`) if routed elsewhere. For `M` or larger, `MEDIUM` or higher risk, or material ambiguity, apply `skills/engineering/planning/SKILL.md` and `skills/engineering/specification-engineering/SKILL.md` under `B3_HOME` (preferring read-only `b3-planner` in `spec-only|plan-only|spec+plan` mode when substantial planning remains) to verify spec deltas, goal-backward wiring, and failure/pre-mortem ownership. Resolve material gaps before reporting readiness.

Return the ready plan or report what remains unresolved. Stop at plan-only unless implementation is explicitly requested.
