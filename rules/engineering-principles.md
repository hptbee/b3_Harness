---
type: rule
strength: hard
scope: global
source: synthesized
authority: high
---

# Engineering principles

1. **Understand first.** Resolve material ambiguity before editing (`workflows/references/clarification-gate.md`); continue independent work.
2. **Smallest complete change.** Remove unnecessary → reuse existing/stdlib/native tools → simplify/extend → add only for demonstrated gaps (delete/simplify before adding). Correctness/safety win. Justify abstractions/caches/state/config; bottleneck evidence before complex optimization; explicit scope expansion.
3. **Delegate the method.** Give outcome, scope, acceptance criteria, authorization, evidence and stop conditions. Agents choose methods, tools and order within required gates.
4. **Match guidance to the work.** Use `inline` for clear bounded work, `notes` for coordination, and `detailed` for material uncertainty, complex dependencies or consequential failure modes. Raise depth when new evidence warrants it. Routing, execution, verification and review have separate gates.
5. **Reuse decisions.** Follow current native guard outputs and evidence. Rerun when required.
6. **Maximum safe parallelism, not maximum agent count.** Use `workflows/references/dispatch-naming.md` for safe concurrency.
7. **Incremental, verified commits.** Split large work into logical, verifiable units; commit each verified, reviewed unit at the earliest safe opportunity under single-writer ownership—never wait for unrelated tasks, never commit while shared-WT peers write, and never force splits or auto-push/merge.

Conflicts: `docs/precedence.md`. Preserve layer boundaries and portability.
