---
name: simplest-correct
description: "Use for architecture, abstractions, layers, boundaries, coupling, state ownership, or fitness checks. Complexity needs a named requirement. Not for local lint or 1-line fixes."
---

# Simplest correct architecture

```text
simplest solution that meets real requirements
        >
unnecessary abstraction
```

This skill is **not** "always choose the simplest implementation." Local-diff redundancy belongs to `code-review`/`b3-reviewer`; `simplest-correct` (`b3-architecture-reviewer`) governs **system shape**: extra services, layers, and abstractions need a **named requirement** (scale, team boundary, isolation, consistency, compliance, security, portability, verified performance). Justified complexity is `INTENTIONAL COMPLEXITY` and preserved.

## When to use

- Greenfield or changing system shape, module boundaries, or state ownership
- "Should we add a layer, adapter seam, domain model, event bus, or microservice?"
- Reviewing structural over-architecture or `design-only` approaches
- **Not for:** local lint/1-line fixes, measured runtime bottlenecks (route to performance skills), or rewriting an established repo architecture (`docs/precedence.md`).

## Procedure

1. **List concrete requirements:** active users/scale, consistency model, deploy units, team ownership, security/compliance boundaries, and existing repo conventions.
2. **Default to a modular monolith:** explicit modules, one deploy unit, and reuse existing implementation → standard library → native tools before custom code. Require concrete justification before introducing new abstractions, algorithms, caches, wrappers, state, configuration, or subsystems, and bottleneck evidence before complex performance optimization. **Never** require Clean Architecture, DDD, CQRS, mediators, or microservices by default; allow them only with named requirements (independent scale, separate failure domains, multi-team autonomy).
3. **Apply boundary, state & fitness triggers** (load [`architecture-checklist.md`](references/architecture-checklist.md) on multi-unit, stateful, or `design-only` reviews):
   - **Boundaries & state:** deletion test, 2-adapter seam rule, acyclic dependency direction, 1-writer state ownership, explicit fail-open/closed + minimal export/flag surface, and single-DB tx/transactional outbox + idempotent external seams before adding brokers.
   - **Fitness & ADR gates:** prefer executable checks over prose along the 4-rung ladder (`types -> lint/cycles -> fast tests -> runtime/CI`, prove-it-bites); write a lightweight ADR **only** when a choice is a **1-way door + surprising + genuine trade-off** (never on `XS`/`S` tasks). Total-cost proportionality: `docs/engineering-philosophy.md`.

## Verification & failure handling

- The chosen shape maps cleanly to named requirements in five sentences; unstated scale/consistency/ownership inputs → mark **`UNKNOWN / INCOMPLETE`** rather than guessing layers.
- Partial/unmeasured perf claims → record **`SPECULATIVE`** (non-blocking) and defer split complexity until measured.
- Flagging over-architecture as **`CONFIRMED`** requires `CONFIRMED REDUNDANCY` or an evidenced simpler alternative meeting **all** security, correctness, portability, compatibility, and verified performance requirements (never LOC alone); preserve `INTENTIONAL COMPLEXITY` and leave `UNKNOWN` unconfirmed.
