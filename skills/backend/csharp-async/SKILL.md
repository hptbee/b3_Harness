---
name: csharp-async
description: "Use for C# concurrency: async/await, Task, CancellationToken, IDisposable, NRT, channels, outbound timeouts. Not for ASP.NET DI, SQL/ORM query shape, or cold Span/micro-tuning."
---

# C# async and language practice

Async all the way. Honor cancellation. Dispose what you own.

## When to use

- `async Task` services, libraries, workers, channels
- Deadlocks (`.Result`/`.Wait()`), `IDisposable` leaks, outbound timeouts

## When not to use

- Controllers, middleware, Options → `aspnet-core`; SQL/ORM queries & tracking → `database-engineering`
- Rewriting cold admin code to `Span<T>` / `ArrayPool` with no benchmark → do not

## Procedure

1. **Async:** `async Task` / `ValueTask` appropriately; never `async void` except event handlers. Never block (`Result`/`Wait`/`GetAwaiter().GetResult()`).
2. **Cancellation:** pass `CancellationToken` through all I/O; link tokens in composed operations.
3. **Outbound timeouts & retries:** enforce per-call timeouts on `HttpClient`/RPC calls; follow `../../engineering/observability-reliability/SKILL.md` for bounded jittered retries (idempotent transient errors only) and circuit breakers.
4. **NRT:** enable nullable; don't silence with `!`. Prefer `ArgumentNullException.ThrowIfNull`.
5. **Exceptions & logs:** catch specific types; don't use exceptions for expected hot-path control flow. Propagate `Activity` / `ILogger` correlation scopes without catch-log-rethrow (`../../engineering/observability-reliability/SKILL.md`).
6. **IDisposable / IAsyncDisposable:** `using`; dispose what you create, not injected `IHttpClientFactory` instances.
7. **Allocations & concurrency:** pick one synchronization model (`lock`, `SemaphoreSlim`, or `Channel<T>`); for cross-boundary shared-state races, follow `../../engineering/concurrency-safety/SKILL.md`, and for hot-path allocation claims (`ToList`/boxing/closures), follow `../../engineering/performance-engineering/SKILL.md` (cold admin paths: leave alone).

## Verification

Cancel a request and show work stops (or unit test `CancellationToken`). Perf claims require BenchmarkDotNet/`dotnet-trace`/counters before/after evidence; otherwise INCOMPLETE.

## Failure handling

- Old-style `Begin/End` APM — follow existing code or isolate behind `Task.Factory.FromAsync`
- Unity/game loop — out of scope

## Provenance

Established .NET practice (BCL). Microsoft Azure SDK skills rejected as catalog. Product repo conventions win on conflict.
