---
name: nodejs-runtime
description: "Node.js runtime: event loop, promises, AbortSignal, stream pipeline, timeouts, SIGTERM drain. Not React, .NET, or authz."
---

# Node.js runtime

Keep the event loop responsive. Own every stream, timer, listener, and socket. Fail explicitly.

## When to use

- Express/Fastify/`node:http` servers, workers, streams, and CLIs
- Event-loop stalls, `unhandledRejection`, unbounded concurrency, backpressure, or listener/memory leaks
- `AbortSignal` cancellation, HTTP streaming error ownership, `SIGTERM` drain, or ESM/CJS boundaries

## When not to use

- Authn/BOLA/secrets → `../api-security/SKILL.md`; REST schemas/pagination → `../api-design/SKILL.md`
- Logs, OTel, SLOs, probes, retries/breakers → `../../engineering/observability-reliability/SKILL.md`
- .NET → `../dotnet-backend/SKILL.md`; TS/JSON boundary types → `../../frontend/typescript-contracts/SKILL.md`

## Procedure

1. **Async & cancellation:** never swallow rejections; bound concurrency over unbounded `Promise.all`; propagate `AbortSignal` (`AbortSignal.timeout`/`any`), and remove listeners from long-lived signals in `finally` (`{ once: true }` leaks if never fired).
2. **Event loop & CPU:** ban `*Sync` I/O/crypto/zlib after startup and cap body sizes before `JSON.parse`/regex. Don't reflexively offload to `worker_threads` (`postMessage` structured-clones on the main thread); use a bounded pool (transferable `ArrayBuffer`s) only when measured CPU dominates copy cost.
3. **Streams & HTTP error ownership:** prefer `node:stream/promises` `pipeline(..., { signal })` over raw `.pipe()`, and honor `write()`/`drain` backpressure. When an HTTP contract requires structured `4xx`/`5xx` JSON on pre-header failures, acquire/validate upstream readiness **before** committing headers — `pipeline(source, res)` can destroy `res` before headers flush (`headersSent=false`, `destroyed=true`, client `ECONNRESET`) ([`references/streams-and-lifecycle.md`](references/streams-and-lifecycle.md)).
4. **HTTP timeouts & disconnect:** enforce `headersTimeout < requestTimeout`, keep `keepAliveTimeout` above LB idle timeouts, detect premature client disconnect via `res.on('close')` + `!res.writableFinished` (never `req.on('close')` alone), and handle post-header errors via `if (res.headersSent) return res.destroy(err)`.
5. **Graceful shutdown:** on `SIGTERM`/`SIGINT`, fail readiness, call `server.close()` + `server.closeIdleConnections()`, drain under a deadline, then `server.closeAllConnections()` (explicitly closing upgraded WebSockets) and close pools.
6. **Modules (Node 20/22/24 LTS):** use `node:` built-ins (never in client bundles), `import.meta.dirname` (20.11+), `with { type: 'json' }` (22+), `require(esm)` for sync ESM (20.19+/22.12+/24+), and `AsyncLocalStorage` for request context.

## Progressive disclosure

- [`references/streams-and-lifecycle.md`](references/streams-and-lifecycle.md) — HTTP stream error ownership, `pipeline`, `AbortSignal`, `SIGTERM` drain
- [`references/threats.md`](references/threats.md) — Slowloris/HashDoS, prototype pollution, `--permission`, supply chain

## Verification

Match proof to changed runtime surface (else `INCOMPLETE`): executed test for the changed rejection, stream/error-ownership, disconnect, timeout, or shutdown path (or before/after load/heap metrics). `npm audit` ≠ runtime proof.

## Failure handling

- `--permission` (Node 22.13+/24; `--experimental-permission` in 20) is a trusted-code seatbelt, **not** a hostile-code sandbox — use OS/container isolation.
- Unknown proxy/LB timeouts → record assumption.

## Provenance

ADAPT Node.js 20/22/24 LTS advisories (`nodejs/nodejs.org` `21d5dd04`, MIT) & ECMA/WHATWG specs (`mdn/content` `c67af599`).
