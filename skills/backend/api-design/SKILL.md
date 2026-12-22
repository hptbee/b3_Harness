---
name: api-design
description: "HTTP/REST contracts: errors, ProblemDetails, pagination, idempotency, webhooks, rate limits. Not object authz, DB N+1, or Node loop."
---

# API design

Contract first. Validate at the edge. Prefer additive change.

## When to use

- New endpoints, DTOs, public module interfaces, webhooks
- Error shape, pagination, versioning/deprecation, rate limits, `Idempotency-Key`, `If-Match` CAS

## When not to use

- BOLA/authz → `api-security`; Node HTTP server/event loop → `nodejs-runtime`; .NET DI/async → `dotnet-backend`
- Outbound retries/breakers/DLQ/outbox → `../../engineering/observability-reliability/SKILL.md`
- Non-HTTP CAS/races → `../../engineering/concurrency-safety/SKILL.md`; DB N+1 → `database-engineering`; React props → `react-components`
- Speculative caching on a 20-row list with no latency SLO → do not

## Procedure

1. **Contract & wire types:** define input/output schemas before handlers (OpenAPI, TS, C# records); encode 64-bit IDs (`> 2^53 - 1`) and exact decimals/money as strings (or safe minor units) and timestamps as ISO-8601 — never rely on lossy JSON floats, `BigInt`, or `Map`/`Set`.
2. **One error shape:** consistent structured JSON or RFC 9457 `ProblemDetails`; map `400`/`401`/`403`/`404`/`409`/`412`/`422`/`429`/`500` consistently.
3. **Edge validation:** validate untrusted input once at entrypoints; update affected consumers on evolution.
4. **Deterministic pagination:** bound all list endpoints with a unique sort tie-breaker (e.g., `(created_at DESC, id DESC)`).
5. **Chatty I/O:** avoid N+1 HTTP round-trips when one bounded contract fits; prove perf claims via `../../engineering/performance-engineering/SKILL.md`.
6. **Additive evolution:** add optional fields only; version breaking changes with `Deprecation`/`Sunset` headers.
7. **Idempotency, CAS & limits:** enforce atomic uniqueness (`Idempotency-Key` + DB unique constraint) for retries, `If-Match` CAS for concurrent writes, `429` + `Retry-After` for rate limits, and object authz via `api-security`.

See [`references/reliability-and-idempotency.md`](references/reliability-and-idempotency.md) for webhook verification and `Idempotency-Key`/`If-Match` contracts.

## Verification

Contract tests or example request/response payloads matching the changed endpoint; breaking change without migration/deprecation window is FAIL. Idempotent/webhook changes require duplicate-delivery test evidence.

## Failure handling

- GraphQL/gRPC: apply the same contract, pagination, and compatibility rules without forcing REST URLs.
- Existing inconsistent API: don't silently rewrite unrelated error shapes unless scoped.

## Provenance

ADOPT RFC 9457 `ProblemDetails` + established HTTP contract, deterministic pagination, JSON wire-precision, and idempotency/deprecation practices (`decision-008`, `decision-019`, `decision-025`).
