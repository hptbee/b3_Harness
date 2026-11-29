---
name: planning
description: "Use when multi-step work needs task decomposition, files, dependency order, and checks before coding. Not for 1-file fixes, impl, or WHAT/WHY specs alone."
---

# Planning

Write an executable **HOW** plan (decomposition, dependencies, ordering, and verification contracts) without inventing scope, optimizing **verified independent completion** and **parallelism** (no `TBD`).

## When to use / not use

- **Use:** multi-file/layer work; task breakdown, order, or architecture check (`+ architecture/simplest-correct`).
- **Delegate WHAT/WHY:** use `../specification-engineering/SKILL.md` for requirements, invariants, behavioral ACs, or spec drift.
- **Skip:** spec-only (`specification-engineering`); known bug (`debugging`); tiny edit (`problem-solving`); pattern mining (`research-engineering-patterns`); `/b3-ship` `Scope`/`Gate` (`workflows/ship.md`).

## Procedure

1. **Goal, bounds & specs:** 1-sentence goal, **in/out-of-scope** bounds, top-level check. For `>=M` or `>=MEDIUM`-risk (incl. `XS`/`S` `HIGH`/`CRITICAL`), settle `REQ`/`INV` and behavioral ACs via `../specification-engineering/SKILL.md`.
2. **Map files & reuse:** fan out `SHARED_READ_ONLY` scouts on multi-area work (`workflows/references/dispatch-naming.md`); keep single-area inline. Reuse existing modules/stdlibs; prefer direct flows (`architecture/simplest-correct`).
3. **Risk-adaptive depth:** list security/authz, consistency, perf, a11y, or 3D risks + domain skills.
   - **XS/S + LOW-risk + clear:** inline bypass (`0` extra artifacts; `files`, ACs, tasks, checks).
   - **`>=M` OR `>=MEDIUM`-risk (incl. `XS`/`S` `HIGH`/`CRITICAL`):** capture shared contracts, failure modes, and write/invalidation paths; load [`decomposition-strategies.md`](references/decomposition-strategies.md).
4. **Decomposition, 3-way deps & critical path:** Parent synthesizes 1 plan:
   - **Strategy & sizing:** Prefer **vertical/behavior slices** + **early** **contract-first** **shared** prereqs (read-only upstream schemas/types) + risk-isolated seams; reject horizontal layer splits (`models -> services -> endpoints -> tests`) unless layers verify independently, bundle tests per slice, and split only when verifiable independently (`>~800 LOC`/`>2` areas heuristic; [`decomposition-strategies.md`](references/decomposition-strategies.md)).
   - **3-way dependency classification:**
     - *Hard (`depends_on`):* `B` needs `A`'s verified output; no fake sequential `depends_on`.
     - *Read/write conflict (`files` + `read_only_deps`):* concurrent races (`check-wave --partition` isolates).
     - *Integration constraint:* needs serialized commit, single-writer ledger update, or isolated-WT integration before downstream use.
   - **Critical path:** Order ready tasks by unlocked dependents, complexity/runtime, and risk/isolation cost so blockers run first.
5. **Task verification contracts (`T00N`):** intent, `files`/`read_only_deps`, deps, testable `AC1..ACn`, exact check (no `TBD`; `type-check-only != behavioral proof`). For `>=M` or `>=MEDIUM`-risk: add `Consumes`/`Produces` on `depends_on` tasks and many-to-many (`M:N`) `REQ/INV <-> Task <-> Check` coverage (`>=1` task & check per `REQ`/`INV`/`AC`, `0` orphans; never force artificial `1:1` splits).
6. **Readiness & stop:** apply `workflows/references/clarification-gate.md` proportionally; verify `REQ/INV <-> Task <-> Check` `M:N` coverage, reuse, and simplest-correct fit; ask conflicts/missing deps first. **Stop** unless asked to implement.

## Links, failure handling & provenance

- Specs: `../specification-engineering/SKILL.md`; Impl: `../problem-solving/SKILL.md` (`workflows/feature-implementation.md`); Clarity: `workflows/references/clarification-gate.md`; `/b3-ship` plans `master-plan.md` once.
- Conflict → ask; unknown stack → read repo; missing checks → incomplete.
- ADAPT `obra/superpowers`, `spec-kit`, `OpenSpec`, `agents`, `pstack`, `agent-skills` (critical-path & decomposition).
