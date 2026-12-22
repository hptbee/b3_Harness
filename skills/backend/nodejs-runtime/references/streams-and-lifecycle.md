# Node.js Streams, `AbortSignal`, HTTP Partial Failures & Graceful Drain

Authority: synthesized in original B3 wording from Node.js 20/22/24 LTS release/migration notes (`nodejs/nodejs.org` `21d5dd04`, MIT) and WHATWG/ECMA specs (`mdn/content` `c67af599`). Load on demand from `../SKILL.md`.

## 1. Stream `pipeline` & Backpressure

- **Never chain `.pipe()` in production:** `.pipe()` does not forward errors or destroy upstream/downstream file descriptors when one peer aborts, leaking memory and sockets.
- **Use `node:stream/promises` `pipeline`:**
  ```js
  import { pipeline } from 'node:stream/promises';

  await pipeline(sourceStream, transformStream, destinationStream, { signal });
  ```
  `pipeline` propagates backpressure end-to-end (Node and Web Streams) and destroys every stage on error or `signal` abort. Note: in Node 24+, piping into an already closed/destroyed stream rejects immediately.
- **Manual chunk writing:** if pushing chunks imperatively to a `Writable`, check `if (!writable.write(chunk)) await once(writable, 'drain', { signal });` (`import { once } from 'node:events'`).

## 2. `AbortSignal` & `EventEmitter` Listener Hygiene

- **Compose caller cancellation with per-call deadlines:**
  `const signal = AbortSignal.any([reqSignal, AbortSignal.timeout(5_000)]);` (Node 20.3+).
- **Long-lived signal leak trap:** attaching `longLivedSignal.addEventListener('abort', onAbort, { once: true })` (or `AbortSignal.any([longLivedSignal, ...])` custom listeners) **retains `onAbort` and its closure** whenever the operation finishes normally without aborting. Always remove custom listeners in `finally`:
  ```js
  longLivedSignal.addEventListener('abort', onAbort, { once: true });
  try {
    return await doWork();
  } finally {
    longLivedSignal.removeEventListener('abort', onAbort);
  }
  ```
- **One-shot emitter waits:** pass `{ signal }` to `await once(emitter, 'ready', { signal })` so timeouts clean up pending listeners automatically.

## 3. HTTP Timeouts & Mid-Stream Partial Failure

- **Timeout ordering invariant:**
  1. `upstreamLbIdleTimeout < server.keepAliveTimeout` (plus `headersTimeout > keepAliveTimeout` or Node 22.19+/24.6+ `keepAliveTimeoutBuffer`) so Node never closes an idle keep-alive socket at the exact instant the load balancer reuses it (`502 Bad Gateway` race).
  2. `0 < server.headersTimeout < server.requestTimeout`.
- **Client disconnect propagation:** listen on `res` (never `req.on('close')` alone — in Node 16+, `IncomingMessage` emits `'close'` as soon as the request body finishes reading while the handler is still running!): `res.on('close', () => { if (!res.writableFinished) reqAbortController.abort(); });` so premature socket disconnects cancel downstream DB/fetch/stream work without falsely aborting normal `POST`/`PUT` requests.
- **Mid-stream error guard:** once status/headers flush (`res.headersSent === true`), never call `res.status(...).json(...)` (throws `ERR_HTTP_HEADERS_SENT`); log and call `res.destroy(err)` so the client detects a truncated transfer instead of caching a corrupt `200 OK` payload.

## 4. Graceful `SIGTERM` / `SIGINT` Drain Sequence

1. Flip health/readiness endpoint to `503` so the load balancer stops routing new traffic.
2. Call `server.close(onClosed)` **and** `server.closeIdleConnections()` (Node 18.2+) so idle keep-alive sockets close immediately instead of stalling shutdown.
3. Abort background polling loops via a process `AbortController` and let in-flight requests finish within a bounded shutdown deadline.
4. If the deadline expires, call `server.closeAllConnections()` **and** explicitly close tracked upgraded sockets/WebSockets (`closeAllConnections()` only terminates HTTP connections, skipping upgraded WebSockets).
5. Close DB/cache/queue pools after in-flight handlers settle, then exit with an explicit status code.
