---
name: specification-engineering
description: "WHAT/WHY specs: requirements, behavioral ACs, boundaries, invariants, traceability, drift. Not task plans or impl."
---

# Specification Engineering

Define observable **WHAT & WHY** (requirements, boundaries, invariants, behavioral acceptance criteria) so planning and verification stay unambiguous—without forcing `spec.md` files.

## When to Use / Boundaries

- **Use:** new or changing behavior needing crisp requirements, behavioral `AC1..ACn` (positive, failure, boundary, measurable NFRs), state invariants, behavior deltas, spec ambiguity/drift analysis, or `REQ/INV` traceability.
- **Boundaries:** **Spec** = WHAT & WHY; **Planning** (`../planning/SKILL.md`) = HOW/deps/schedule; **Clarification** (`../../../workflows/references/clarification-gate.md`) = Parent blocking gates & batched questions; **Testing** (`../testing-strategy/SKILL.md`) = test design; **Verification** (`../verification/SKILL.md`) = executed proof; **Review** (`../code-review/SKILL.md`) = independent review.

## Risk-Adaptive Depth & Output

- **`XS`/`S` + `LOW`-risk + clear:** keep inline (objective, bounds, `REQ`/`INV`, concise ACs); `0` extra spec files.
- **`>=M` OR `>=MEDIUM`-risk (incl. `XS`/`S` `HIGH`/`CRITICAL`):** load [`spec-checklist.md`](references/spec-checklist.md) on demand; cover requirement quality, deltas (`ADDED|MODIFIED|REMOVED|RENAMED|PRESERVED`), failure/boundary modes, state invariants, and `M:N` `REQ/INV -> Contract -> Task -> Check -> Evidence` traceability.
- **No mandatory `spec.md`:** deliver inline for standalone spec requests, or feed directly into `planning/SKILL.md` / `master-plan.md` (on `/b3-ship`).

## Procedure

1. **Objective, scope & preserved behavior:** state the original user objective, observable expected outcomes, explicit **in-scope / out-of-scope** bounds, existing behavior to preserve, actors/trust boundaries, and repo/domain constraints.
2. **Behavior deltas & `REQ`/`INV`:** on existing systems, classify behavior as `ADDED|MODIFIED|REMOVED|RENAMED|PRESERVED`. Enumerate atomic testable `REQ1..REQn` and invariants (`INV1..INVn`: authz, state transitions, idempotency, data integrity, cleanup); separate confirmed facts, labeled reversible assumptions, and material unresolved decisions.
3. **Behavioral ACs (`AC1..ACn`):** define observable **positive**, **failure/error**, **boundary/state**, and measurable **NFR** outcomes—ban vague adjectives (`fast`, `robust`, `clean`) and impl coupling (`calls helper Foo`).
4. **Quality, ambiguity & drift check:** resolve discoverable questions from repo code, docs, contracts, and decisions first (never invent domain rules or silently replace requirements with assumptions). Escalate material contradictions or decisions to Parent (`clarification-gate.md`), and check drift per [`spec-checklist.md`](references/spec-checklist.md).
5. **Handoff or stop:** pass settled `REQ`/`INV`, deltas, and `AC1..ACn` to `planning/SKILL.md` / `b3-planner` (`plan-only`), or stop cleanly on spec-only requests.

## Failure Handling

- Unresolved material ambiguity or conflicting requirements → escalate to Parent (`clarification-gate.md`); do not guess security, authz, or irreversible contracts.
- Unobservable or impl-coupled ACs → rewrite into measurable input/output/state outcomes before handoff.
