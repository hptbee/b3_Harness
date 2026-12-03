---
name: dotnet-backend
description: "ASP.NET Core & C# backend: DI lifetimes, middleware, Options, BackgroundService, async/Task, CancellationToken, IDisposable, NRT. Not BOLA, REST, or SQL."
---

# .NET backend (ASP.NET Core & C# async)

Keep DI lifetimes and middleware order honest. Stay async all the way. Honor cancellation and dispose what you own.

## When to use

- ASP.NET Core Web/minimal APIs, DI lifetimes, middleware order, `IOptions`, `BackgroundService`
- C# `async Task`/`ValueTask`, `.Result`/`.Wait()` deadlocks, `CancellationToken`, `IDisposable`, NRT, channels, outbound timeouts

## When not to use

- Per-id authz/BOLA (`[Authorize]` ≠ object check) → `../api-security/SKILL.md`; REST/pagination/`ProblemDetails` → `../api-design/SKILL.md`
- SQL/ORM N+1, tracking, projections → `../database-engineering/SKILL.md`
- Logs/traces/retries/breakers → `../../engineering/observability-reliability/SKILL.md`; cross-boundary races → `../../engineering/concurrency-safety/SKILL.md`
- Unmeasured cold-path `Span<T>`/`ArrayPool` rewrites → do not

## Procedure

1. **DI lifetimes:** thread-safe singletons; never inject scoped services (`DbContext`) into singletons (captive dep). Prefer `IHttpClientFactory`.
2. **Middleware order:** `exception -> HTTPS -> authn -> authz -> endpoints`; no second pipeline. Default-deny `[Authorize]`/policies, boundary `ValidationProblem`, `ProblemDetails` without prod stacks.
3. **Options & workers:** `IOptions`/`IOptionsMonitor` with `ValidateOnStart()`. Honor `StoppingToken` in `BackgroundService`; no uncancelled loops.
4. **Async:** `async Task`/`ValueTask` appropriately; never `async void` except event handlers; never `.Result`, `.Wait()`, or `GetAwaiter().GetResult()`.
5. **Cancellation & timeouts:** pass `CancellationToken` through all I/O, link composed tokens, set per-call outbound timeouts (retries/breakers → `observability-reliability`).
6. **NRT & exceptions:** keep nullable on, no `!` suppression, `ArgumentNullException.ThrowIfNull`; catch specific exceptions (not hot-path flow); propagate `Activity`/`ILogger` scopes without catch-log-rethrow.
7. **Disposal:** `using` on `IDisposable`/`IAsyncDisposable`; dispose what you create, not injected `IHttpClientFactory` instances.
8. **Sync & allocs:** pick one sync primitive (`lock`, `SemaphoreSlim`, or `Channel<T>`); route cross-boundary races to `concurrency-safety` and measured hot-path allocs (`ToList`/boxing/closures) to `../../engineering/performance-engineering/SKILL.md`.

## Verification

Verify the responsibility you changed (else `INCOMPLETE`):
- **Async / cancellation:** cancel test proving `CancellationToken` stops work and resources dispose cleanly.
- **ASP.NET middleware / auth / endpoints:** unauthorized (`401`/`403`), validation (`400`), and happy-path checks.
- **Performance claims:** BenchmarkDotNet, `dotnet-trace`, or counters before/after.

## Failure handling

- Minimal APIs vs controllers → follow repo; legacy `Begin/End` APM → follow repo or isolate via `Task.Factory.FromAsync`.
- Azure specifics → project requirements; Unity/game loops → out of scope.

## Provenance

Official ASP.NET Core & .NET BCL patterns; delegates authz/REST/DB/observability/concurrency/perf to canonical owners.
