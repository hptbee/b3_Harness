---
name: planning
description: "Multi-step task decomposition, files, dep order, and checks before coding. Not for 1-file fixes, impl, or specs alone."
---

# Planning

Produce one executable HOW plan. Use `../specification-engineering/SKILL.md` for WHAT and WHY. Skip for standalone specs, known-bug diagnosis, tiny implementation edits, pattern mining, and Ship's per-task Scope/Gate.

1. **Start with valid inputs.** Confirm goal, bounds, top-level check, and which supplied plan, `REQ`/`INV`, ACs, or repo facts still apply. Reuse validated inputs; check only unvalidated/changed inputs and missing facts. Return a still-valid plan as-is.
2. **Select depth.**
   - Clear `XS`/`S` + `LOW` stays inline with files, tasks, ACs, and checks. No extra artifact or spec pass.
   - For `>=M`, `>=MEDIUM` risk (incl. `XS`/`S` `HIGH`/`CRITICAL`), or unclear reqs, open `../specification-engineering/SKILL.md` for missing/revised facts, contracts, failure cases, and write/invalidation paths; load [decomposition strategies](references/decomposition-strategies.md) when splitting warrants it. Prefer existing → stdlib → native tools → custom, justify new abstractions/algorithms/caches/wrappers/state/config/subsystems (plus bottleneck evidence for complex perf optimizations), and use `architecture/simplest-correct` (for standalone plans, run `design-only` pre-code review on disproportionate arch/algo complexity; under `/b3-ship`, JIT Scope/Gate in `workflows/ship.md` owns pre-code review to avoid duplicate review).
3. **Close discovery gaps (adaptive exploration).** Keep simple/known tasks inline; resolve directory-local instructions (`b3 context resolve`) and read common entrypoints, contracts, and checks once. Dispatch `SHARED_READ_ONLY` scouts only when complexity, uncertainty, dependency breadth, or risk offsets handoff cost, returning compact evidence (files/symbols, responsibilities, deps, reusable code, constraints/invariants, risks, verify scope) and disclosing actual host read-only enforcement honestly. Reuse/resolve `planning` route once per `workflows/references/dispatch-naming.md`; if routed elsewhere, have one scoped planner synthesize while Parent validates one plan.
4. **Choose cohesive commit units.** Prefer independently verifiable vertical/behavior slices (code, tests, docs) and early shared contracts unlocking work. Commit verified units early without quotas, forced fragmentation, or splitting healthy modules; reuse checks.
5. **Classify 3-way dependencies.**
   - **Hard dependency (`depends_on`).** Consume a prerequisite's verified, available output.
   - **Read/write conflict (`files` + `read_only_deps`).** Isolate or serialize (prefer isolated worktrees when independent commits boost throughput without unnecessary WTs).
   - **Integration constraint.** Never commit in a shared worktree while peer writers run; serialize single-writer updates and integrate isolated work before downstream use.
   - Order ready work by critical path (unlocks, grounded complexity/runtime, risk/isolation cost).
6. **Set verification contracts.** Record intent, `files`, `read_only_deps`, `depends_on`, testable `AC1..ACn`, and an exact check (plus `Consumes`/`Produces` on broader/riskier work). Map `REQ/INV <-> Task <-> Check` (`M:N`, no orphans). Compile-only != behavior proof.
7. **Check readiness and stop.** Apply `workflows/references/clarification-gate.md` proportionally; resolve gaps and report unknown checks. For `>=M` or `>=MEDIUM` markdown plans, optionally run `b3 guard plan-check --plan-path <path>` (never force plan files onto `XS`/`S`+`LOW`). Unresolved checks or `TBD` deps = incomplete. Keep one plan. Ship uses `master-plan.md`; plan-only stops before edits.

Context routing: `workflows/references/context-routing.md` (cross-file nav; skip known targets, no `/b3-ship`/commit/host escalation).

Pattern sources include Superpowers, Spec Kit, OpenSpec, Agents, pstack, and Agent Skills.
