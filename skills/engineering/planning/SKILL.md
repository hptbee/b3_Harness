---
name: planning
description: "Multi-step task decomposition, files, dep order, and checks before coding. Not for 1-file fixes, impl, or specs alone."
---

# Planning

Produce one executable HOW plan. Use `../specification-engineering/SKILL.md` for WHAT/WHY. Skip standalone specs, known-bug diagnosis, tiny edits, pattern mining, and Ship's JIT Scope/Gate.

1. **Reuse valid inputs.** Confirm goal, bounds, canonical check, and whether a supplied plan still covers current reqs, scope/deps, contracts, ACs, checks, and failure modes. Check only gaps; return a still-valid plan as-is.
2. **Select depth & adaptive planner.**
   - Clear `XS`/`S`+`LOW` stays inline (`files`, tasks, ACs, checks; `0` planner/spec/pre-mortem).
   - Prefer `agents/b3-planner.md` (`spec-only|plan-only|spec+plan`; Standalone/Parent owns route per `workflows/references/dispatch-naming.md`; dispatched planner reuses assigned route, reports drift/missing to Parent) when requirements are ambiguous, multiple modules/contracts/schemas change, business rules interact, state/concurrency/data-integrity is involved, multiple workers coordinate, prior attempts repeatedly failed, `XS`/`S` `HIGH`/`CRITICAL` or `HIGH`/`CRITICAL` planning remains, or existing plans are stale. One authoritative plan per run — never repeat Parent's full planning in `b3-planner`, and never simulate an unrun agent.
   - On `>=M`, `>=MEDIUM` risk, or unclear reqs, load `../specification-engineering/SKILL.md` + [decomposition strategies](references/decomposition-strategies.md). Prefer `existing -> stdlib -> native -> custom` and `architecture/simplest-correct` (standalone `design-only` review on disproportionate complexity; under `/b3-ship`, JIT Scope/Gate in `workflows/ship.md` owns pre-code review).
3. **Impact (adaptive).** Use `workflows/references/context-routing.md` (direct read -> search -> LSP/serena -> fresh graph -> bounded `SHARED_READ_ONLY` scout). Run `b3 context resolve` once. Trace entrypoints, callers/consumers, contracts, persistence, state/caches/invalidation, error/cleanup, config/platform deps, protected tests, and siblings; reassess on new evidence.
4. **Goal-backward & failure modes.** Trace `truths -> observables -> components -> active wiring -> task -> check`. Map plausible failure modes (+ bounded `HIGH`/`CRITICAL` pre-mortem) to tasks + checks ([decomposition](references/decomposition-strategies.md)).
5. **Smallest sufficient slices.** Find the smallest sufficient boundary and existing authoritative implementations before proposing new components; separate required vs speculative/unrelated work; avoid unnecessary fragmentation or speculative abstraction; keep legitimate cross-cutting migrations (no extra mandatory artifacts). Prefer vertical/behavior slices (code + tests), early high-risk contracts, and thin E2E slice when integration risk dominates; avoid unverified layer splits, oversized/micro tasks, fake deps, and ownership conflicts. Choose cohesive commit units; Never commit in a shared worktree while peer writers run.
6. **3-way deps & contracts.** Separate `depends_on` (hard output), `files` vs `read_only_deps`/`watched_paths`, and integration constraints. Order by critical path. Record intent, reqs/invs, scope, deps, `Consumes`/`Produces`, observable + preserved behavior, failure cases, and exact check (`M:N` `REQ/INV <-> Contract <-> Task <-> Check`; compile-only != behavior proof).
7. **Readiness.** Apply `clarification-gate.md` proportionally. Run `b3 guard plan-check --plan-path <path>` on `>=M`/`>=MEDIUM` plans (never force files on `XS`/`S`+`LOW`). Unresolved checks, placeholders, or missing producer/consumer links = incomplete. Ship uses `master-plan.md`; plan-only stops before edits.
