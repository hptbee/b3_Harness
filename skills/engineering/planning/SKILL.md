---
name: planning
description: "Multi-step task decomposition, files, dep order, and checks before coding. Not for 1-file fixes, impl, or specs alone."
---

# Planning

Produce one executable HOW plan. Use `../specification-engineering/SKILL.md` for WHAT and WHY. Skip for standalone specs, known-bug diagnosis, tiny implementation edits, pattern mining, and Ship's per-task Scope/Gate.

1. **Start with valid inputs.** Confirm goal, bounds, top-level check, and which supplied plan, `REQ`/`INV`, behavioral ACs, or repo facts still apply. Reuse inputs already validated for this request. Check only unvalidated or changed inputs and discover missing facts. Return the current plan as-is if it satisfies the request.
2. **Select depth.**
   - Clear `XS`/`S` + `LOW` stays inline with files, tasks, ACs, and checks. No extra artifact or specification pass.
   - For `>=M`, `>=MEDIUM` risk (including `XS`/`S` `HIGH`/`CRITICAL`), or unclear requirements, open `../specification-engineering/SKILL.md` when behavioral facts need discovery or revision. Keep shared contracts, failure cases, write and invalidation paths, and load [decomposition strategies](references/decomposition-strategies.md) when task splitting warrants it. Use `architecture/simplest-correct` when choosing system shape.
3. **Close discovery gaps.** Parent reads common entrypoints, contracts and check commands once. Use direct known targets first. Give each `SHARED_READ_ONLY` scout a distinct question, owned search scope, shared facts, and expected evidence. Dispatch only when independent work offsets handoff cost. Stop when evidence covers the plan. Reuse the selected planning model route, or resolve it once if absent, per `workflows/references/dispatch-naming.md`. If it requires a different supported model, have one scoped planner or an already routed scout synthesize from the evidence; Parent validates and publishes one plan.
4. **Choose cohesive commit units.** Prefer independently verifiable vertical/behavior slices (code, tests, docs) and early shared contracts when unlocking work. Commit each verified unit early without arbitrary quotas, forced fragmentation, or splitting healthy modules. Reuse existing checks.
5. **Classify 3-way dependencies.**
   - **Hard dependency (`depends_on`).** Consume a prerequisite's verified and available output.
   - **Read/write conflict (`files` + `read_only_deps`).** Isolate or serialize access (prefer isolated worktrees when independent incremental commits materially boost throughput without unnecessary WTs).
   - **Integration constraint.** Never commit in a shared worktree while peer writers run; serialize single-writer updates and integrate isolated work before downstream use.
   - Order ready work by critical path using unlocks, grounded complexity/runtime, and risk/isolation cost.
6. **Set verification contracts.** Record each task's intent, files, read-only dependencies, hard prerequisites, testable `AC1..ACn`, and an exact check. For broader or riskier work, state what each dependency produces and consumes. Map `REQ/INV <-> Task <-> Check` many-to-many (`M:N`) with no orphan requirement, invariant or AC. A compile-only check does not prove behavior.
7. **Check readiness and stop.** Apply `workflows/references/clarification-gate.md` proportionally, resolve material gaps and report unknown checks. For `>=M` or `>=MEDIUM` markdown plans, optionally run `b3 guard plan-check --plan-path <path>` for deterministic validation, critical-path unlocks, and transitive invalidation (never force plan files onto `XS`/`S`+`LOW` work). Treat unresolved required checks or `TBD` dependencies as incomplete. Keep one plan. Ship uses `master-plan.md`; plan-only requests stop before product edits.

Context routing: `workflows/references/context-routing.md` (cross-file nav; skip known targets, no `/b3-ship`/commit/host escalation).

Pattern sources include Superpowers, Spec Kit, OpenSpec, Agents, pstack, and Agent Skills.
