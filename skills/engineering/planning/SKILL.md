---
name: planning
description: "Multi-step task decomposition, files, dep order, and checks before coding. Not for 1-file fixes, impl, or specs alone."
---

# Planning

Produce one executable HOW plan. Use `../specification-engineering/SKILL.md` for WHAT/WHY. Skip standalone specs, known-bug diagnosis, tiny edits, pattern mining, and Ship's JIT Scope/Gate.

1. **Reuse valid inputs.** Confirm goal, bounds, canonical check, and whether a supplied plan still covers current reqs, scope/deps, contracts, ACs, checks, and failure modes. Check only gaps; return a still-valid plan as-is.
2. **Select depth & adaptive planner.**
   - Clear `XS`/`S`+`LOW` stays inline (`files`, tasks, ACs, checks; `0` planner/spec/pre-mortem).
   - Prefer `agents/b3-planner.md` (`spec-only|plan-only|spec+plan`, `b3 config get --route planning` per `workflows/references/dispatch-naming.md`) when requirements are ambiguous, multiple modules/contracts/schemas change, business rules interact, state/concurrency/data-integrity is involved, multiple workers coordinate, prior attempts repeatedly failed, `HIGH`/`CRITICAL` planning remains, or existing plans are stale. One authoritative plan per run — never repeat Parent's full planning in `b3-planner`, and never simulate an unrun agent.
   - On `>=M`, `>=MEDIUM` risk, or unclear reqs, load `../specification-engineering/SKILL.md` + [decomposition strategies](references/decomposition-strategies.md). Prefer `existing -> stdlib -> native -> custom` and `architecture/simplest-correct` (standalone `design-only` review on disproportionate complexity; `/b3-ship` owns pre-code review in Scope/Gate).
3. **Impact & discovery (adaptive).** Use `workflows/references/context-routing.md`'s 5-tier ladder (direct read -> native search -> LSP/serena -> fresh graph -> bounded `SHARED_READ_ONLY` scout). Resolve directory-local instructions (`b3 context resolve`) once. Trace entrypoints, callers/consumers, shared contracts, persistence, state owners, caches/invalidation, error/cleanup paths, config/platform deps, protected tests, and equivalent siblings; reassess if new evidence invalidates assumptions.
4. **Goal-backward & failure-mode planning.** Reason backward from observable outcomes (`truths -> observables -> components -> active wiring -> task -> check`) so finishing all tasks cannot leave the goal unwired. Map top plausible failure modes (and bounded `HIGH`/`CRITICAL` pre-mortem) to owning tasks + observable checks per [decomposition strategies](references/decomposition-strategies.md).
5. **Cohesive risk-first slices.** Prefer independently verifiable behavior slices (code + tests together), early high-risk assumptions/shared contracts, and a thin end-to-end slice when integration risk dominates. Avoid horizontal layer splits unless independently verifiable, oversized/micro tasks, artificial deps, and repeated ownership conflicts. Commit verified units early.
6. **3-way deps & verification contracts.** Distinguish `depends_on` (hard verified output), `files` vs `read_only_deps`/`watched_paths` (RW conflict), and integration constraints. Order ready work by critical path. Record intent, reqs/invs, scope, deps, `Consumes`/`Produces`, observable behavior + preserved guarantees, failure scenarios, and exact check (`M:N` `REQ/INV <-> Contract <-> Task <-> Check`; compile-only != behavior proof).
7. **Readiness & stop.** Apply `clarification-gate.md` proportionally. Run `b3 guard plan-check --plan-path <path>` on structured `>=M`/`>=MEDIUM` markdown plans (never force plan files on `XS`/`S`+`LOW`). Unresolved checks, placeholders, or missing producer/consumer links = incomplete. Ship uses `master-plan.md`; plan-only stops before edits.
