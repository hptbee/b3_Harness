---
name: b3-plan
description: "Produce a scoped, dependency-aware implementation plan with verification steps without editing product code. Not for implementation or full lifecycle delivery."
---

# b3-plan

Resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo). Stay plan-only unless implementation is explicitly requested.

- Start from any supplied or known plan, spec, and repo facts; validate scope/inputs once (`b3 guard plan-check --plan-path <path>` when a structured plan exists; never force extra artifacts onto `XS`/`S`+`LOW`). Return a still-valid plan directly, or pass validated parts into planning with only remaining gaps.
- When planning remains, resolve `b3 config get --route planning` once per `workflows/references/dispatch-naming.md`. Honor an explicit supported preference and pass the route into planning; choose parallel discovery by independent scope and expected benefit regardless of the selected model (use inherited model on `auto` or unsupported host).
- For clear `XS`/`S` + `LOW` work, produce a compact inline plan from known targets (files, deps, observable ACs, exact checks) and skip full planning/spec procedures (or send the narrow scope to one read-only planner if the role model differs).
- For remaining work, open `{B3_HOME}/skills/engineering/planning/SKILL.md` directly (owns adaptive spec activation incl. `XS`/`S` `HIGH`/`CRITICAL`, read-only discovery, and task decomposition).
