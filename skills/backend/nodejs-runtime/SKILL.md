---
name: nodejs-runtime
description: "Use for Node.js services: event loop, streams, backpressure, HTTP timeouts, shutdown, CPU/memory leaks. Not for React, .NET, or API authz."
---

# Node.js runtime

Do not block the event loop. Own resource lifecycle. Fail explicitly.

## When to use

- Express/Fastify/HTTP servers, workers, CLIs in Node
- Hangs, memory growth, `unhandledRejection`, stream backpressure
- Timeouts, graceful shutdown, CPU-heavy work

## When not to use

- REST BOLA/authz catalog → `api-security`; REST contracts → `api-design`
- Structured logs, OTel traces, RED/USE SLOs, probes, retries → `../../engineering/observability-reliability/SKILL.md`
- ASP.NET → `aspnet-core`; Frontend TS types → `typescript-contracts`

## Procedure

1. **Async:** never swallow promises; `unhandledRejection` is a defect. Bound concurrency (queues), don't `Promise.all` unbounded lists.
2. **Event loop:** no sync CPU on the request path; use `worker_threads`/offload. Watch large `JSON.parse`/`stringify` stalls.
3. **I/O & streams:** don't `await` independent calls in a loop; batch or pipeline; respect stream backpressure (`stream.pipeline`); don't buffer entire uploads.
4. **Memory & profiling:** unbounded arrays/maps, listeners, and buffers are leak suspects. Follow `../../engineering/performance-engineering/SKILL.md` for baseline/after proof (heap snapshot/`clinic` when available).
5. **HTTP:** set `headersTimeout`, `requestTimeout`, `keepAliveTimeout`, socket `error` handlers, and outbound per-call timeouts.
6. **Shutdown:** listen `SIGTERM`; stop accepting; drain in-flight work; close DB/Redis pools; bounded timeout then exit.
7. **Config & secrets:** fail fast on missing config; never commit or log credentials.
8. **Errors & logs:** distinguish operational vs programmer errors; never leak stacks to clients; log structured JSON with `AsyncLocalStorage` trace correlation and redaction (`../../engineering/observability-reliability/SKILL.md`).

Do not add a cache or worker pool because a list of ten items “might grow”.

See `references/threats.md` for Node security/supply-chain checks and `../../engineering/observability-reliability/SKILL.md` for logging/tracing/SLIs/resilience.

## Verification

Reproduce the hang/leak/timeout or run a smoke under load with before/after measurements; otherwise INCOMPLETE. `npm audit` is supply-chain evidence, not runtime proof.

## Failure handling

- `--permission` is experimental — do not require it
- Missing infra (reverse proxy, collector) — record assumption

## Provenance

ADAPT Node.js security best practices (`research/sources/nodejs-security-best-practices.md`) + production Node observability & supply-chain practice.
