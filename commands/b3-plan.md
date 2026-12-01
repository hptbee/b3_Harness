---
name: b3-plan
description: "Produce a scoped, dependency-aware implementation plan with verification steps without editing product code. Not for implementation or full lifecycle delivery."
---

# b3-plan

Resolve `B3_HOME` from the environment, product `.b3/home`, host fallback, or this repo. Stay plan-only unless the user explicitly requests implementation.

- Start from a supplied or known plan, specification, and repository facts. Validate their scope and current inputs once (using `b3 guard plan-check --plan-path <path>` when a structured plan exists; never force extra artifacts onto `XS`/`S`+`LOW`). Return a still-valid plan directly, or pass validated portions into planning with only the remaining gaps to check.
- When planning work remains, resolve `b3 config get --route planning` once per `workflows/references/dispatch-naming.md`. Honor an explicit supported preference and pass the resolved route into planning. Choose parallel discovery by independent scope and expected benefit regardless of the selected model. Use the inherited model when the route is `auto` or the host cannot switch.
- For clear `XS`/`S` + `LOW` work, use known targets for a compact plan with files, dependencies, observable acceptance criteria, and exact checks. Default to inline. Skip full planning and specification procedures on this path. If the role model must differ, send the same narrow scope to one read-only planner.
- For remaining work, open `{B3_HOME}/skills/engineering/planning/SKILL.md` directly. It owns adaptive specification activation (including `XS`/`S` `HIGH`/`CRITICAL`), read-only discovery, and task decomposition.
