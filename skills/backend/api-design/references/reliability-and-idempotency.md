# API Reliability, Webhooks, and Idempotency

Reference for idempotent writes, webhook ingestion, outbound call resilience, and async durability.

## Atomic Idempotency & Concurrency Control

- **Never check-then-insert:** querying `exists()` then inserting races under concurrent requests. Enforce a DB unique constraint on `(scope, idempotency_key)` and insert/upsert atomically.
- **Key semantics:** store request payload hash + status + serialized response; return the stored response on exact replay, and `409 Conflict` / `422` if the same key is reused with a different payload.
- **Optimistic CAS:** accept `If-Match` (ETag) or explicit `version` on `PUT`/`PATCH`; fail stale writes with `412 Precondition Failed` or `409 Conflict`.

## Webhook Ingestion

1. **Verify signature on raw bytes:** compute HMAC over the exact unparsed request body bytes before JSON parsing or re-serialization; compare with constant-time equality (`timingSafeEqual` / `FixedTimeEquals`) and enforce a tight timestamp tolerance window to block replays.
2. **Fast `2xx` ACK + async processing:** persist/enqueue the verified event (deduped by provider `event_id` unique key) and return `200`/`202` immediately; never run slow downstream work inline before ACKing.
3. **Reconciliation backstop:** pair webhooks with a scheduled pull/reconciliation job for missed or out-of-order events.

## Outbound Call Resilience

- **Explicit per-call timeouts:** set connect + total request timeouts on every outbound HTTP/RPC call (never rely on infinite client defaults).
- **Bounded jittered retries:** retry **only** idempotent operations (or operations with an `Idempotency-Key`) on transient errors (`408`, `429`, `502`, `503`, `504`, network timeouts), respecting `Retry-After`, with exponential backoff + jitter and a strict max-attempt/total-budget cap. Never retry `400`/`401`/`403`/`404`/`422`.
- **Circuit breakers & bulkheads:** isolate slow/failing downstreams with bounded concurrency pools and open circuits after threshold failure rates so callers fail fast instead of exhausting threads/sockets.

## Async Durability: DLQ & Transactional Outbox

- **Dead-letter queue (DLQ):** route messages exceeding bounded retry attempts to a DLQ with error metadata and an operator replay path; prevent poison messages from blocking consumers.
- **Transactional outbox:** never dual-write DB state + message broker in separate steps. Write domain changes and an `outbox_events` row in the **same** DB transaction, then relay to the broker asynchronously with idempotent consumers.
