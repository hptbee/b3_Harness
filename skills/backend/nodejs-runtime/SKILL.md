---
name: nodejs-runtime
description: "Node.js runtime: event loop, promises, AbortSignal, stream pipeline, timeouts, SIGTERM drain. Not React, .NET, or authz."
---

# Node.js runtime

Keep the event loop responsive. Own every stream, timer, listener, and socket. Fail explicitly.

## When to use

- Express/Fastify/`node:http` servers, workers, streams, and CLIs
- Event-loop stalls, `unhandledRejection`, unbounded concurrency, backpressure, or memory/listener leaks
- `AbortSignal` cancellation, partial HTTP responses, `SIGTERM` drain, or ESM/CJS boundaries

## When not to use

- Authn/BOLA/secrets → `../api-security/SKILL.md`; REST schemas/pagination → `../api-design/SKILL.md`
- Logs, OTel traces, SLOs, probes, retries/breakers → `../../engineering/observability-reliability/SKILL.md`
- .NET / ASP.NET → `../dotnet-backend/SKILL.md`; TS/JSON boundary types → `../../frontend/typescript-contracts/SKILL.md`

## Procedure

1. **Async & cancellation:** never swallow promises (`unhandledRejection` throws; never silence with a no-op handler). Bound concurrency (queues/semaphores) over unbounded `Promise.all`; propagate `AbortSignal` (`AbortSignal.timeout(ms)` / `AbortSignal.any()`), and remove custom listeners from long-lived signals/emitters in `finally` (`{ once: true }` leaks if never fired).
2. **Event loop & CPU:** ban `*Sync` I/O/crypto/zlib after startup and cap body sizes before `JSON.parse`/regex. Don't reflexively offload to `worker_threads` — `postMessage` structured-clones object graphs synchronously on the main thread; stream/partition first, using a bounded worker pool (with transferable `ArrayBuffer`s) only when measured CPU dominates copy cost.
3. **I/O & streams:** don't `await` independent calls in a loop; use `pipeline` (`node:stream/promises` + `{ signal }`) over `.pipe()`, honor `write()`/`drain` backpressure, and never buffer whole uploads/downloads ([`references/streams-and-lifecycle.md`](references/streams-and-lifecycle.md)).
4. **Memory & profiling:** unbounded maps/caches, closures, and unremoved listeners are leak suspects; follow `../../engineering/performance-engineering/SKILL.md`.
5. **HTTP timeouts & partial responses:** set non-zero `headersTimeout < requestTimeout`, keep `keepAliveTimeout` above LB/proxy idle timeouts, attach socket `error` handlers, and guard errors with `if (res.headersSent) return res.destroy(err)`.
6. **Graceful shutdown:** on `SIGTERM`/`SIGINT`, fail readiness, call `server.close()` + `server.closeIdleConnections()`, drain in-flight work under a deadline, then call `server.closeAllConnections()` (explicitly closing upgraded WebSockets) and close pools.
7. **Startup, context & modules (Node 20/22/24 LTS):** fail fast on bad config, separate operational vs programmer errors, and propagate `AsyncLocalStorage` context. Use `node:` built-ins (never in client bundles), `import.meta.dirname` (20.11+) / `new URL(..., import.meta.url)` in ESM (`with { type: 'json' }` in 22+), and `require(esm)` for sync ESM (20.19+/22.12+/24+).

Do not add a cache or worker pool because a ten-item list "might grow".

## Progressive disclosure

- [`references/streams-and-lifecycle.md`](references/streams-and-lifecycle.md) — `pipeline`, `AbortSignal`, partial HTTP, `SIGTERM` drain
- [`references/threats.md`](references/threats.md) — Slowloris/HashDoS, prototype pollution, `--permission`, supply chain

## Verification

Test rejection, backpressure/abort, partial-response, or shutdown paths (or before/after load/heap metrics); else `INCOMPLETE`. `npm audit` ≠ runtime proof.

## Failure handling

- `--permission` (Node 22.13+/24; `--experimental-permission` in 20) is a trusted-code seatbelt, **not** a hostile-code sandbox — use OS/container isolation.
- Unknown proxy/LB timeouts → record assumption.

## Provenance

ADAPT Node.js 20/22/24 LTS release/CVE advisories (`nodejs/nodejs.org` `21d5dd04`, MIT) and ECMA/WHATWG specs (`mdn/content` `c67af599`, original B3 prose).
