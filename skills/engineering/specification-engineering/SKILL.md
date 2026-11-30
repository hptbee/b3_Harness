---
name: specification-engineering
description: "Use for WHAT/WHY specs: requirements, behavioral ACs, failure/boundary cases, invariants, traceability, spec drift. Not for task breakdown, impl, or verify receipts."
---

# Specification Engineering

Define observable **WHAT & WHY** (requirements, boundaries, invariants, behavioral acceptance criteria) so planning and verification stay unambiguous—without forcing `spec.md` files.

## When to Use / Boundaries

- **Use:** new or changing behavior needing crisp requirements, behavioral `AC1..ACn` (positive, failure, boundary, measurable NFRs), state invariants, spec ambiguity/drift analysis, or `REQ/INV` traceability.
- **Layer boundaries (do not conflate):**
  - **Specification Engineering:** WHAT & WHY (requirements, invariants, behavioral ACs, spec drift).
  - **Planning** (`../planning/SKILL.md`): HOW (task decomposition, 3-way deps, critical path, scheduling).
  - **Clarification Gate** (`../../../workflows/references/clarification-gate.md`): Parent blocking gates & batched questions.
  - **Testing Strategy** (`../testing-strategy/SKILL.md`): test design & risk-to-test selection.
  - **Verification** (`../verification/SKILL.md`): executed proof & command receipts.
  - **Code Review** (`../code-review/SKILL.md`): independent correctness/security review.

## Risk-Adaptive Depth & Output

- **`XS`/`S` + `LOW`-risk + clear:** keep inline (goal, bounds, `REQ`/`INV`, concise ACs); `0` extra spec files.
- **`>=M` OR `>=MEDIUM`-risk (incl. `XS`/`S` `HIGH`/`CRITICAL`):** load [`spec-checklist.md`](references/spec-checklist.md) on demand; cover failure/boundary modes, state invariants, and `REQ/INV -> Task -> Check` traceability.
- **No mandatory `spec.md`:** deliver inline in the response for standalone spec requests, or feed directly into `planning/SKILL.md` / `master-plan.md` (on `/b3-ship`).

## Procedure

1. **Scope & non-goals:** state 1-sentence intent, explicit **in-scope / out-of-scope** bounds, actors/trust boundaries, and existing repo constraints (never invent undocumented requirements).
2. **Requirements & invariants (`REQ` / `INV`):** enumerate atomic testable `REQ1..REQn` and invariants (`INV1..INVn`: authz, state transitions, idempotency, data integrity, cleanup); separate hard rules from labeled reversible assumptions.
3. **Behavioral ACs (`AC1..ACn`):** define observable **positive**, **failure/error**, **boundary/state**, and measurable **NFR** outcomes—ban vague adjectives (`fast`, `robust`, `clean`) and impl coupling (`calls helper Foo`).
4. **Ambiguity & drift check:** escalate material unknowns to Parent (`clarification-gate.md`); on spec/code changes, assess drift & `REQ/INV -> Task -> Check` impact per [`spec-checklist.md`](references/spec-checklist.md).
5. **Handoff or stop:** pass settled `REQ`/`INV` and `AC1..ACn` to `planning/SKILL.md` when planning implementation, or stop cleanly on spec-only requests.

## Failure Handling

- Unresolved material ambiguity or conflicting requirements → escalate to Parent (`clarification-gate.md`); do not guess security, authz, or irreversible contracts.
- Unobservable or impl-coupled ACs → rewrite into measurable input/output/state outcomes before handoff.
