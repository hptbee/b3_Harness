---
name: simplest-correct
description: "System shape: layers, boundaries, coupling, state ownership, fitness checks; require named justification. Not 1-line fixes."
---

# Simplest correct architecture

`simplest solution meeting real requirements > unnecessary abstraction`

Local-diff residue belongs to `code-review`/`b3-reviewer`. `simplest-correct` (`b3-architecture-reviewer`) governs **system shape**: extra services, layers, and abstractions require a **named requirement** (scale, team boundary, isolation, consistency, compliance, security, portability, verified performance). Justified complexity is `INTENTIONAL COMPLEXITY` and preserved.

## When to use

- Greenfield or changing system shape, module boundaries, or state ownership
- "Should we add a layer, adapter seam, domain model, event bus, or microservice?"
- Reviewing structural over-architecture or `design-only` approaches
- **Not for:** local lint/1-line fixes, measured runtime bottlenecks (route to performance skills), or rewriting an established repo architecture (`docs/precedence.md`).

## Procedure

1. **List concrete requirements:** active users/scale, consistency model, deploy units, team ownership, security/compliance boundaries, and existing repo conventions.
2. **Default to a modular monolith & correct-by-design:** explicit modules, one deploy unit, and `existing -> stdlib -> native tools -> custom`. Prefer designs making invalid states/transitions harder to introduce: single authoritative mutable-state owner, explicit state transitions, strong typing, centralized invariant enforcement, clear I/O contracts, consistent multi-entrypoint validation, idempotency, atomic ops with cleanup on success + failure, explicit error propagation, and fail-closed policy boundaries. Compare plausible alternatives on **correctness, complexity, compatibility, maintainability, and execution cost** for material decisions.
3. **Require demonstrated necessity:** extra layers, dependencies, abstractions, caches, wrappers, state, or subsystems need named requirements (+ measured bottleneck evidence for complex perf splits). Multi-service, CQRS, or mediator shapes require named drivers (scale, failure domains, team autonomy).
4. **Apply boundary, data-flow & fitness gates** (load [`architecture-checklist.md`](references/architecture-checklist.md) on multi-unit, stateful, or `design-only` reviews): trace significant data/execution flows pre-code, check producer/consumer clarity and acyclic direction, enforce along the 4-rung fitness ladder (`types -> lint/cycles -> fast tests -> runtime/CI`, prove-it-bites), and write a lightweight ADR **only** on a **1-way door + surprising + genuine trade-off** (never on `XS`/`S`).

## Verification & failure handling

- Chosen shape maps cleanly to named requirements in five sentences; unstated scale/consistency/ownership inputs → **`UNKNOWN / INCOMPLETE`** rather than guessing layers.
- Unmeasured perf claims → **`SPECULATIVE`** (non-blocking); defer split complexity until measured.
- Flagging over-architecture as **`CONFIRMED`** requires `CONFIRMED REDUNDANCY` or an evidenced simpler alternative meeting **all** security, correctness, portability, compatibility, and verified performance requirements (never LOC alone); preserve `INTENTIONAL COMPLEXITY` and leave `UNKNOWN` unconfirmed.
