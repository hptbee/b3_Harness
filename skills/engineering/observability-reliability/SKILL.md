---
name: observability-reliability
description: "Use for structured logs, redaction, OTel traces, RED/USE SLOs, probes, timeouts, retries, circuit breakers, DLQ, outbox. Not Node event loop."
---

# Observability and reliability

Emit structured correlated telemetry without leaking secrets. Bound every outbound call and async failure path.

## When to use

- Structured JSON logs, PII/secret redaction, OpenTelemetry tracing, RED/USE golden signals, SLOs, and health probes
- Outbound HTTP/RPC/broker resilience: timeouts, retries, circuit breakers, bulkheads, graceful degradation, DLQs, and outbox (.NET, Go, Rust, Python, Node)

## When not to use

- Node event loop, streams, `SIGTERM` drain → `../../backend/nodejs-runtime/SKILL.md`
- C# `Task`/`CancellationToken`/`IDisposable` → `../../backend/csharp-async/SKILL.md`
- HTTP contracts, `Idempotency-Key`/`If-Match`, webhook HMAC → `../../backend/api-design/SKILL.md`

## Observability

1. **Structured JSON logs:** emit single-line JSON (`timestamp`, `level`, `msg`, `service`, `env`, `traceId`/`requestId`, `err.code`/`err.name`; stacks internal only). Never catch-log-rethrow — log once at the boundary, or wrap and rethrow without logging.
2. **PII & secret redaction:** redact `authorization`, `cookie`, `set-cookie`, `x-api-key`, `password`, `token`, `secret`, and PII at the serializer/filter layer; never log raw bodies or full headers.
3. **Trace propagation:** propagate `traceparent` / `x-request-id` across inbound calls, outbound HTTP/RPC, and queues (`AsyncLocalStorage`, `Activity`, `context.Context`).
4. **Metrics & SLOs:** track RED (Rate, Errors, Duration) and USE (Utilization, Saturation, Errors). Bound label cardinality (normalize routes `/orders/:id`, bucket statuses `2xx`/`4xx`/`5xx`; never `userId`/`requestId`/`email`). Alert on SLO burn (`5xx`, `p95`/`p99`, pool/queue saturation), not raw CPU.
5. **Health probes:** **liveness** checks process responsiveness only; **readiness** checks critical dependencies/warmup so unhealthy instances drain traffic without crash-looping.

## Outbound & Async Reliability

6. **Per-call timeouts:** set connect + total timeouts on every outbound HTTP, RPC, DB, or broker call; never use infinite defaults.
7. **Bounded jittered retries:** retry **only** idempotent/keyed operations on transient errors (`408`, `429`, `502`, `503`, `504`, timeouts), respecting `Retry-After`, with exponential backoff + jitter and an attempt/time cap. Never retry `400`/`401`/`403`/`404`/`422`.
8. **Circuit breakers, bulkheads & degradation:** bound downstream concurrency pools, open circuits on failure thresholds to fail fast, and degrade gracefully (stale/fallback or shed non-critical work).
9. **DLQ & transactional outbox:** route exhausted poison messages to a DLQ with error metadata and replay path. Never dual-write DB + broker — write domain state and `outbox_events` in the **same** DB transaction, then relay to idempotent consumers.

## Verification

Show correlated redacted logs/traces, probe behavior under dependency failure, or retry/timeout/circuit/outbox behavior under simulated transient faults; otherwise INCOMPLETE.

## Failure handling

- No local collector — verify JSON schema, redaction, and correlation header propagation directly
- Non-idempotent downstream without idempotency key — do not auto-retry; fail explicitly or route to DLQ

## Provenance

OpenTelemetry trace context, SRE RED/USE golden signals, Kubernetes probe semantics, and distributed reliability patterns.
