---
name: planning
description: "Use when a multi-step change needs explicit files, task order, risks, and verification before coding. Not for trivial 1-file fixes, impl execution, or external research."
---

# Planning

Write an executable plan without inventing scope, optimizing **verified independent completion** and **parallelism** (no `TBD` decisions).

## When to use / not use

- **Use:** multi-file/layer work; plan/design/breakdown requested; unclear order; architecture check (+ `architecture/simplest-correct`).
- **Skip:** known bug (`debugging`); tiny edit now (`problem-solving`); pattern mining (`research-engineering-patterns`); `/b3-ship` `Scope`/`Gate` (`workflows/ship.md`).

## Procedure

1. **Goal & bounds:** 1 sentence with explicit **in-scope / out-of-scope** bounds and top-level verification command/probe.
2. **Map files & reuse:** fan out `SHARED_READ_ONLY` scouts on multi-area work (`workflows/references/dispatch-naming.md`); keep single-area inline. Reuse existing modules/stdlibs; prefer direct flows over custom frameworks unless a named requirement justifies them (`architecture/simplest-correct`).
3. **Risk-adaptive depth:** list security/authz, consistency, perf, a11y, or 3D resource risks + domain skills.
   - **XS/S + LOW-risk + clear:** inline bypass (`0` extra artifacts; `files`, ACs, tasks, checks).
   - **`>=M` OR `>=MEDIUM`-risk (incl. `XS`/`S` `HIGH`/`CRITICAL`):** capture shared contracts, failure modes, and write/invalidation paths; load [spec-planning.md](references/spec-planning.md) on demand.
4. **Cohesive decomposition, 3-way deps & critical path:** Parent synthesizes 1 plan:
   - **Strategy & right-sizing:** Prefer **vertical/behavior slices** + early **contract-first** shared prereqs (schemas/types as read-only upstream contracts) + **risk-isolated** auth/state seams; avoid horizontal layer splits (`models -> services -> endpoints -> tests`) unless layers are independent, bundle tests with each slice, and split only when a reviewer can verify/reject parts independently (`>~800 LOC`/`>2` areas heuristic only).
   - **3-way dependency classification:**
     - *Hard (`depends_on`):* `B` needs `A`'s verified output; never add fake sequential `depends_on`.
     - *Read/write conflict (`files` + `read_only_deps`):* concurrent access races (`check-wave --partition` isolates).
     - *Integration constraint:* needs serialized commit, single-writer ledger update, or isolated-WT integration before downstream use.
   - **Critical path:** Order ready tasks by unlocked dependents, grounded complexity/runtime, and risk/isolation cost so critical-path blockers run first.
5. **Per-task contract & traceability:** intent, `files`/`read_only_deps`/contracts, deps, testable `AC1..ACn`, exact check command/probe (no `TBD`). For `>=M` or `>=MEDIUM`-risk: behavioral ACs (positive + failure/negative + boundary + measurable NFRs; no vague adjectives or impl coupling), `Consumes/Produces` on `depends_on` tasks, and bidirectional `REQ/INV <-> Task <-> Check` traceability.
6. **Readiness & stop:** Parent applies `workflows/references/clarification-gate.md` proportionally (on demand), verifies `REQ/INV <-> Task <-> Check`, 1:1 AC-to-check, reuse, and simplest-correct fit; asks conflicts/missing deps first. **Stop** unless asked to implement.

## Links, failure handling & provenance

- Execution: `problem-solving/SKILL.md` (`workflows/feature-implementation.md`); Clarity: `workflows/references/clarification-gate.md` (on demand); `/b3-ship` plans `master-plan.md` once.
- Conflict → ask; unknown stack → read repo (never invent architecture); missing checks → incomplete.
- ADAPT `obra/superpowers`, `spec-kit`, `OpenSpec`, `agents`, `pstack`, `agent-skills` (critical-path & decomposition patterns).
