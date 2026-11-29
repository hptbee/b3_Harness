# HTTP Webhook Ingestion and API Idempotency Contracts

Reference for HTTP idempotency headers, optimistic `If-Match` contracts, and webhook ingestion.

For non-HTTP CAS, lock ordering, and general race elimination, see `../../../engineering/concurrency-safety/SKILL.md`. For outbound timeouts, jittered retries, circuit breakers, DLQs, and transactional outbox, see `../../../engineering/observability-reliability/SKILL.md`.

## API Idempotency & `If-Match` Contracts

- **Atomic uniqueness:** enforce a DB unique constraint on `(scope, idempotency_key)` and insert/upsert atomically — never `SELECT` then `INSERT` (`../../../engineering/concurrency-safety/SKILL.md`).
- **Response replay & mismatch:** store request payload hash + status + serialized response; return the stored response on exact replay, and `409 Conflict` / `422` if the same key is reused with a different payload.
- **Optimistic CAS:** accept `If-Match` (ETag) or explicit `version` on `PUT`/`PATCH`; fail stale writes with `412 Precondition Failed` or `409 Conflict`.

## Webhook Ingestion

1. **Verify signature on raw bytes:** compute HMAC over the exact unparsed request body bytes before JSON parsing or re-serialization; compare with constant-time equality (`timingSafeEqual` / `FixedTimeEquals`) and enforce a tight timestamp tolerance window to block replays.
2. **Fast `2xx` ACK + async processing:** persist/enqueue the verified event (deduped by provider `event_id` unique key) and return `200`/`202` immediately; never run slow downstream work inline before ACKing.
3. **Reconciliation backstop:** pair webhooks with a scheduled pull/reconciliation job for missed or out-of-order events.
