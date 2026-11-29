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
2. **Default to a modular monolith:** explicit modules, one deploy unit, and standard-library/existing-component reuse before custom subsystems. **Never** require Clean Architecture, DDD, CQRS, mediators, or microservices by default; allow them only when named requirements match (independent scale, separate failure domains, multi-team autonomy).
3. **Apply boundaries & state checks:**
   - **Deletion test:** if deleting a layer/wrapper lets callers reach the target without violating a named requirement, remove it.
   - **2-adapter seam rule:** avoid speculative interfaces/factories until `>= 2` real adapters or an explicit isolation/test boundary exists.
   - **Acyclic dependency direction:** domain/core never depends on transport or persistence adapters; forbid cross-module cycles.
   - **1-writer state ownership:** one authoritative writer per mutable state slice; derived state stays computed or explicitly synced.
   - **Fail-open/closed & surface budget:** declare fail-open vs fail-closed per external seam; minimize new exports, flags, and cross-unit edges.
   - **DB durability, outbox & idempotent seams:** use single-DB tx + transactional outbox before adding a broker; give external calls/retries idempotency keys, timeouts, and backpressure.
4. **Enforce 4-rung fitness & ADR gates:** prefer executable checks over prose along the 4-rung ladder (`types -> lint/cycles -> fast tests -> runtime/CI`, prove-it-bites). Write a lightweight ADR **only** when a choice passes all 3 tests: **hard-to-reverse (1-way door) + surprising + genuine trade-off** — **never** mandate ADRs or architecture artifacts on `XS`/`S` tasks.

For multi-unit, stateful, or `design-only` reviews, load [`architecture-checklist.md`](references/architecture-checklist.md) on demand. Total-cost proportionality: `docs/engineering-philosophy.md`.

## Verification & failure handling

- The chosen shape maps cleanly to named requirements in five sentences; unstated scale/consistency/ownership inputs → mark **`UNKNOWN / INCOMPLETE`** rather than guessing layers.
- Partial/unmeasured perf claims → record **`SPECULATIVE`** (non-blocking) and defer split complexity until measured.
- Flagging over-architecture as **`CONFIRMED`** requires `CONFIRMED REDUNDANCY` or an evidenced simpler alternative meeting **all** security, correctness, portability, compatibility, and verified performance requirements (never LOC alone); preserve `INTENTIONAL COMPLEXITY` and leave `UNKNOWN` unconfirmed.
