# Node.js Streams, HTTP Error Ownership, `AbortSignal` & Graceful Drain

Authority: synthesized in original B3 wording from Node.js 20/22/24 LTS release/migration notes (`nodejs/nodejs.org` `21d5dd04`, MIT) and WHATWG/ECMA specs (`mdn/content` `c67af599`). Load on demand from `../SKILL.md`.

## 1. Stream `pipeline`, Backpressure & HTTP Error Ownership

Prefer `node:stream/promises` `pipeline(..., { signal })` over raw `.pipe()` (raw `.pipe()` neither forwards errors nor destroys peers on abort). If an alternative streaming pattern is needed (e.g., pre-header HTTP error ownership), explicitly manage backpressure (`write()`/`once(w, 'drain', { signal })`), `error` forwarding, and `destroy()`/`finished()` teardown.

| HTTP Streaming Boundary | Behavior / Trap | Required Handling |
| --- | --- | --- |
| **Upstream initialization failure** (before `200` headers) | Calling `pipeline(source, res)` directly before validating/opening upstream destroys `res` on error (`headersSent=false`, `destroyed=true`, client sees `ECONNRESET`) | Open/validate upstream (or gate readiness / first chunk) **before** committing `200` headers so structured `4xx`/`5xx` JSON/ProblemDetails can still be written |
| **Pre-header error** (`!res.headersSent && !res.destroyed && res.writable`) | Response can still send an error status | Destroy upstream, write structured error status/body, and end `res` cleanly |
| **Post-header error** (`res.headersSent === true`) | Calling `res.status(...).json(...)` throws `ERR_HTTP_HEADERS_SENT` | Log error, destroy upstream, and call `res.destroy(err)` so clients detect truncation instead of caching a corrupt `200 OK` |
| **Destroyed / non-writable response** (`res.destroyed \|\| !res.writable`) | Writing throws or leaks upstream | Stop writing immediately and destroy upstream source |
| **Premature client disconnect** | In Node 16+, `req.on('close')` fires on normal `POST`/`PUT` body EOF while the handler is still running | Bind `res.on('close', () => { if (!res.writableFinished) ac.abort(); })` to cancel downstream work cleanly |
| **Normal completion** (`res.writableFinished === true`) | Must not trigger false abort | Clean up listeners/timers in `finally` without aborting |

## 2. `AbortSignal` & `EventEmitter` Listener Hygiene

- Compose caller cancellation + per-call deadline: `AbortSignal.any([reqSignal, AbortSignal.timeout(5_000)])` (Node 20.3+).
- **Long-lived signal retention:** `longLivedSignal.addEventListener('abort', onAbort, { once: true })` retains `onAbort` and its closure if the signal never aborts — always call `removeEventListener` in `finally`.
- Pass `{ signal }` to `once(emitter, 'ready', { signal })` so timeouts remove pending listeners automatically.

## 3. HTTP Timeout Ordering & `SIGTERM` Drain

- **Timeouts:** keep `upstreamLbIdleTimeout < server.keepAliveTimeout` (`headersTimeout > keepAliveTimeout`, or Node 22.19+/24.6+ `keepAliveTimeoutBuffer`) and `0 < headersTimeout < requestTimeout`.
- **Drain sequence:** (1) fail readiness (`503`), (2) `server.close(onClosed)` + `server.closeIdleConnections()` (Node 18.2+), (3) abort background loops and drain in-flight requests under a deadline, (4) on deadline expiry call `server.closeAllConnections()` **and** explicitly close tracked upgraded WebSockets (`closeAllConnections()` skips upgraded sockets), (5) close DB/queue pools and exit.
