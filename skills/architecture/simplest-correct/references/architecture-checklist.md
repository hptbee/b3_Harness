# Architecture checklist

On-demand reference for [`../SKILL.md`](../SKILL.md) on multi-unit, stateful, or `design-only` reviews. Never require as mandatory ceremony on `XS`/`S` tasks.

## 1. Boundaries & Coupling

- **Deletion test:** if removing an intermediate layer, pass-through wrapper, or wrapper DTO still satisfies all named requirements, cut it.
- **2-adapter seam rule:** avoid abstract interfaces, provider registries, or factories for 1 implementation unless a named test/isolation/plugin boundary demands it.
- **Acyclic dependency direction:** point dependencies inward toward domain contracts; domain/core must not import transport, UI, or persistence adapters, and cross-unit cycles are forbidden.
- **Anti-astronautics guard:** never require Clean Architecture, DDD, CQRS, event buses, or microservices by default; require named scale, team-ownership, isolation, consistency, or compliance drivers first.

## 2. Data Flow, Correct-by-Design State & Blast Radius

- **Trace data & execution flow pre-code:** walk inputs -> validation -> state mutation -> side effects -> error/cleanup -> consumers before implementing multi-component changes.
- **1-writer state ownership & minimal shared mutable state:** assign one authoritative writer per mutable state slice; reject multi-writer split-brain caches or unowned shared tables.
- **Explicit transitions, centralized invariants & consistent entrypoints:** represent valid states/transitions with strong typing where supported, enforce invariants in one place, and validate untrusted inputs consistently across every entrypoint.
- **Atomic completion & cleanup:** ensure multi-step writes are atomic or have explicit compensating rollback/cleanup on **both** success and failure; propagate errors explicitly (never swallow).
- **Surface-area budget:** minimize new public exports, config flags, and cross-unit call edges; prefer cohesive module APIs over chatty hooks.
- **Fail-open vs fail-closed:** declare per trust/external seam whether failure rejects (`fail-closed`) or degrades safely (`fail-open`); never fail open on security/integrity by accident.
- **DB durability / outbox before new broker:** exhaust single-DB transactions and a transactional outbox before adding a message broker or distributed saga.
- **Idempotent external seams:** external calls, webhooks, and retries need idempotency keys, bounded timeouts, and backpressure.

## 3. Executable Fitness Functions

Prefer automated structural enforcement over prose along the **4-rung enforcement ladder**:
1. **Rung 1 — Type system & compiler:** encode invariants, ownership, and disallowed states in types/visibility.
2. **Rung 2 — Import/lint/cycle rules:** enforce module boundaries and dependency direction in lint/module config.
3. **Rung 3 — Fast structural/size/boot tests:** assert acyclic graphs, size budgets, or cold-boot smoke invariants in fast CI.
4. **Rung 4 — Runtime/CI policy checks:** verify runtime contracts or topology gates only where static/fast checks cannot reach.

- **Prove-it-bites:** confirm a new fitness rule fails on a deliberate boundary violation rather than passing silently.
- **Non-lying commands:** run the real project build/check/boundary command before claiming enforcement; unexecuted checks are `UNKNOWN / INCOMPLETE`.
- **`// SIMPLIFIED:` ceiling markers:** document intentional simplification ceilings inline (`// SIMPLIFIED: single-writer local store; split only if multi-region write throughput is required`) so readers know the evolution trigger.

## 4. Lightweight ADR Gate

- **3-test trigger:** write a short ADR **only** when a decision is **(1) hard to reverse**, **(2) surprising** to future readers, and **(3) resolves a real multi-option trade-off**. Never mandate ADRs or artifacts on `XS`/`S` tasks.
- **1-way vs 2-way door:** reversible (`2-way`) choices stay in code/PR notes; reserve ADRs for `1-way` doors (data model, protocol, trust boundary, deploy split).
- **Supersede, never rewrite:** when decisions change, add a new ADR superseding the prior one rather than rewriting historical ADRs in place.
