---
name: api-design
description: "HTTP/REST contracts: errors, ProblemDetails, pagination, idempotency, webhooks, rate limits. Not object authz, DB N+1, or Node loop."
---

# API design

Contract first. Validate at the edge. Prefer additive change.

## When to use

- New endpoints, DTOs, public module interfaces, webhooks
- Error shape, pagination, versioning/deprecation, rate limits
- HTTP idempotency (`Idempotency-Key`), `If-Match` concurrency contracts

## When not to use

- "Is this BOLA-safe?" → `api-security`
- Node HTTP server timeouts / event-loop stalls → `nodejs-runtime`
- .NET DI lifetimes, middleware order, or C# async plumbing → `dotnet-backend`
- Outbound timeouts/retries, circuit breakers, DLQ, outbox → `../../engineering/observability-reliability/SKILL.md`
- Non-HTTP CAS, lock ordering, general race bugs → `../../engineering/concurrency-safety/SKILL.md`
- DB/ORM N+1 SQL → `database-engineering`; React props → `react-components`
- "Add Redis for scale" on a 20-row admin list with no latency SLO → do not

## Procedure

1. **Define input/output types** before handlers (OpenAPI, TS, or C# records); encode 64-bit IDs (`> 2^53 - 1`) and exact decimals/money as strings (or safe integer minor units) and timestamps as ISO-8601 — never rely on lossy IEEE-754 JSON floats, raw `BigInt`, or `Map`/`Set` serialization.
2. **One error shape:** Node structured JSON or ASP.NET `ProblemDetails`; map `400`/`401`/`403`/`404`/`409`/`412`/`422`/`429`/`500` consistently.
3. **Validate untrusted input** consistently across every entrypoint (body, query, headers, third-party JSON); update all affected consumers when contracts evolve. Internal code trusts parsed types.
4. **Lists paginate with deterministic sort:** never return unbounded collections; pair sort fields with a unique tie-breaker (e.g., `(created_at DESC, id DESC)`) so pages do not drift or duplicate rows.
5. **Chatty I/O & latency:** avoid N+1 HTTP round-trips for list+detail screens when one bounded contract can carry it. For caching/latency claims, follow `../../engineering/performance-engineering/SKILL.md`.
6. **Additive evolution & deprecation:** add optional fields only; never mutate types in place. Version breaking changes and publish a deprecation window (`Deprecation` / `Sunset` headers) before removal.
7. **Idempotency & CAS:** enforce atomic uniqueness (`Idempotency-Key` + DB unique constraint, not check-then-insert) for unsafe retries, and `If-Match` / version CAS for concurrent updates.
8. **Rate limits:** return `429 Too Many Requests` with `Retry-After` when throttling.
9. **Authz boundary:** IDs in URLs still require object-level authz via `api-security`.

See `references/reliability-and-idempotency.md` for HTTP webhook verification and `Idempotency-Key` / `If-Match` contracts, `../../engineering/concurrency-safety/SKILL.md` for non-HTTP CAS/races, and `../../engineering/observability-reliability/SKILL.md` for outbound retries, circuit breakers, DLQs, and transactional outbox.

## Verification

Contract tests or example request/response payloads; breaking change without migration/deprecation window is FAIL. Idempotent/webhook paths need duplicate-delivery test evidence.

## Failure handling

- GraphQL/gRPC: same contract, pagination, and compatibility rules; don't force REST URLs
- Existing inconsistent API — don't silently rewrite all error shapes unless scoped

## Provenance

ADOPT RFC 9457 `ProblemDetails` + established HTTP contract, deterministic pagination, JSON wire-precision, and idempotency/deprecation practices (`decision-008`, `decision-019`, `decision-024`).
