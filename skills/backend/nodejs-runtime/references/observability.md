# Observability: Logging, Tracing, and Metrics

Reference for Node services (and shared structured-observability principles across backends).

## Structured Logging & Correlation

- **JSON logs:** emit single-line JSON with `timestamp`, `level`, `msg`, `service`, `env`, `traceId`/`requestId`, and structured error metadata (`err.code`, `err.name`; stack only internally).
- **Trace correlation:** propagate `traceparent` / `x-request-id` across inbound HTTP, outbound HTTP calls, and queue messages via `AsyncLocalStorage` (Node) or `Activity`/scopes (.NET).
- **No catch-log-rethrow:** never log an error and immediately rethrow it (creates duplicate alerts and splits context). Either handle and log once at the boundary, or wrap/enrich and rethrow without logging.

## PII & Secret Redaction

- Configure serializer-level redaction (`pino` `redact` paths or log filter) for `authorization`, `cookie`, `set-cookie`, `x-api-key`, `password`, `token`, `secret`, and sensitive PII fields.
- Never log raw request/response bodies or full headers by default.

## Metrics & SLI Burn Signals

- **Bound label cardinality:** never use `userId`, `requestId`, `email`, full URLs with IDs, or unbounded error strings as metric labels/tags. Normalize routes (`/orders/:id`) and bucket statuses (`2xx`/`4xx`/`5xx`).
- **SLI burn signals:** alert on availability (`5xx`/total), latency (`p95`/`p99` vs SLO), and saturation (event-loop lag, DB pool wait queue, heap/RSS trend) rather than noisy raw CPU thresholds.
