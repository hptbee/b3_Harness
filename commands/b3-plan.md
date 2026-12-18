---
name: b3-plan
description: "Produce a scoped, dependency-aware implementation plan with verification steps without editing product code. Not for implementation or full lifecycle delivery."
---

# b3-plan

Resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo). Open `{B3_HOME}/skills/engineering/planning/SKILL.md` directly for a scoped, dependency-aware plan with observable acceptance criteria and exact checks.

Reuse a current plan, spec, and repository evidence. Validate a supplied structured plan once with `b3 guard plan-check --plan-path <path>`. Investigate only the gaps that affect readiness.

When planning remains, resolve `b3 config get --route planning` per `{B3_HOME}/workflows/references/dispatch-naming.md` and honor explicit supported preferences, including `--inherit`. Choose discovery tools, order, and safe parallelism based on the gaps and expected benefit.

Return the ready plan or report what remains unresolved. Stop at plan-only unless implementation is explicitly requested.
