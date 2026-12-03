---
name: nodejs-runtime
description: "Node.js runtime: event loop, streams, backpressure, HTTP timeouts, SIGTERM drain, leaks. Not React, .NET, or API authz."
---

# Node.js runtime

Do not block the event loop. Own resource lifecycle. Fail explicitly.

## When to use

- Express/Fastify/HTTP servers, workers, CLIs in Node
- Hangs, memory growth, `unhandledRejection`, stream backpressure
- Timeouts, graceful shutdown, CPU-heavy work

## When not to use

- REST BOLA/authz/secrets catalog → `api-security`; REST contracts → `api-design`
- Structured logs, OTel traces, RED/USE SLOs, probes, retries → `../../engineering/observability-reliability/SKILL.md`
- .NET / ASP.NET → `dotnet-backend`; Frontend TS types → `typescript-contracts`

## Procedure

1. **Async & concurrency:** never swallow promises; `unhandledRejection` is a defect. Bound concurrency (queues), don't `Promise.all` unbounded lists.
2. **Event loop:** no sync CPU on the request path; offload to `worker_threads`. Watch large `JSON.parse`/`stringify` stalls.
3. **I/O & streams:** don't `await` independent calls in a loop; batch or pipeline; respect backpressure (`stream.pipeline`) and never buffer entire uploads in memory.
4. **Memory & profiling:** unbounded arrays/maps, listeners, and buffers are leak suspects; follow `../../engineering/performance-engineering/SKILL.md` for baseline/after proof (heap snapshot/`clinic` when available).
5. **HTTP timeouts:** set `headersTimeout`, `requestTimeout`, `keepAliveTimeout`, socket `error` handlers, and outbound per-call timeouts.
6. **Graceful shutdown:** listen for `SIGTERM`; stop accepting, drain in-flight work, close DB/Redis pools, enforce a bounded exit timeout.
7. **Startup & runtime errors:** fail fast on missing config, distinguish operational vs programmer errors, and propagate `AsyncLocalStorage` request context cleanly (delegate secret hygiene to `api-security` and logging/tracing/SLIs to `observability-reliability`).

Do not add a cache or worker pool because a list of ten items “might grow”.

See [`references/threats.md`](references/threats.md) for Node security/supply-chain checks.

## Verification

Reproduce the hang/leak/timeout or run a smoke under load with before/after measurements; otherwise INCOMPLETE. `npm audit` is supply-chain evidence, not runtime proof.

## Failure handling

- `--permission` is experimental — do not require it
- Missing infra (reverse proxy, collector) — record assumption

## Provenance

ADAPT Node.js security best practices (`research/sources/nodejs-security-best-practices.md`) + production Node runtime & supply-chain practice.
