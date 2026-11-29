---
name: api-design
description: "Use for HTTP/REST contracts, errors, ProblemDetails, pagination, idempotency, webhooks, rate limits, and resilient calls. Not for object authz, EF N+1, or Node timeouts/event loop."
---

# API design

Contract first. Validate at the edge. Prefer additive change.

## When to use

- New endpoints, DTOs, public module interfaces, webhooks
- Error shape, pagination, versioning/deprecation, rate limits
- Idempotency, concurrency control, outbound HTTP resilience

## When not to use

- "Is this BOLA-safe?" → `api-security`
- Node HTTP server timeouts / event-loop stalls → `nodejs-runtime`
- EF N+1 SQL → `ef-core`; React props → `react-components`
- "Add Redis for scale" on a 20-row admin list with no latency SLO → do not

## Procedure

1. **Define input/output types** before handlers (OpenAPI, TS, or C# records).
2. **One error shape:** Node structured JSON or ASP.NET `ProblemDetails`; map `400`/`401`/`403`/`404`/`409`/`412`/`422`/`429`/`500` consistently.
3. **Validate untrusted input** at the boundary (body, query, headers, third-party JSON). Internal code trusts parsed types.
4. **Lists paginate with deterministic sort:** never return unbounded collections; pair sort fields with a unique tie-breaker (e.g., `(created_at DESC, id DESC)`) so pages do not drift or duplicate rows.
5. **Chatty I/O & latency:** avoid N+1 HTTP round-trips for list+detail screens when one bounded contract can carry it. For caching/latency claims, follow `../../engineering/performance-engineering/SKILL.md`.
6. **Additive evolution & deprecation:** add optional fields only; never mutate types in place. Version breaking changes and publish a deprecation window (`Deprecation` / `Sunset` headers) before removal.
7. **Idempotency & CAS:** enforce atomic uniqueness (`Idempotency-Key` + DB unique constraint, not check-then-insert) for unsafe retries, and `If-Match` / version CAS for concurrent updates.
8. **Rate limits:** return `429 Too Many Requests` with `Retry-After` when throttling.
9. **Authz boundary:** IDs in URLs still require object-level authz via `api-security`.

See `references/reliability-and-idempotency.md` for webhook verification, outbound timeouts/retries, circuit breakers, DLQs, and transactional outbox.

## Verification

Contract tests or example request/response payloads; breaking change without migration/deprecation window is FAIL. Idempotent/webhook paths need duplicate-delivery test evidence.

## Failure handling

- GraphQL/gRPC: same contract, pagination, and compatibility rules; don't force REST URLs
- Existing inconsistent API — don't silently rewrite all error shapes unless scoped

## Provenance

ADAPT tikivn api-and-interface-design (Hyrum, boundaries, pagination) + ASP.NET `ProblemDetails` + standard HTTP reliability patterns.
