---
name: concurrency-safety
description: "Use for TOCTOU, CAS/If-Match, atomic keys, lock order, races. Not C# async/CancellationToken, Node event loop, React hooks, or SQL query/isolation."
---

# Concurrency safety

Eliminate check-then-act races with atomic operations. Confine mutable state or enforce deterministic lock order.

## When to use

- Time-of-check to time-of-use (TOCTOU) file, cache, quota, or state-transition races
- Lost updates, optimistic compare-and-swap (`If-Match`/ETag/`version`), and atomic uniqueness/idempotency keys
- Shared mutable state ownership, single-writer guards, and deadlock avoidance across locks/resources

## When not to use

- C# `async`/`Task`/`CancellationToken`/`IDisposable` → `../../backend/csharp-async/SKILL.md`
- Node event loop, `Promise.all`, streams → `../../backend/nodejs-runtime/SKILL.md`
- React `useEffect`/stale closures → `../../frontend/react-hooks/SKILL.md`
- SQL `EXPLAIN`, isolation levels, or DB connection pooling → `../../backend/database-engineering/SKILL.md`
- HTTP webhook HMAC / `Idempotency-Key` response contract → `../../backend/api-design/SKILL.md`

## Procedure

1. **Eliminate TOCTOU:** replace `check()` followed by `act()` (existence checks, quota/balance checks, file `exists()` before `open()`) with one atomic conditional operation (`O_CREAT | O_EXCL`, atomic conditional write, or DB constraint/atomic predicate update).
2. **Enforce atomic uniqueness & idempotency:** replace `SELECT`/`exists()`-then-`INSERT` with a unique key + atomic upsert/insert-on-conflict or unique-violation catch so concurrent duplicate requests cannot both succeed.
3. **Prevent lost updates with CAS:** guard read-modify-write updates with compare-and-swap (`WHERE id = @id AND version = @expected`, `If-Match` ETag, Redis `WATCH`/Lua, or atomic `CompareExchange`); reject stale writes (`412`/`409`) or re-read and retry boundedly.
4. **Deterministic lock ordering:** when acquiring multiple locks, semaphores, or row/key locks, always acquire in a fixed canonical order (e.g., sorted resource IDs ascending) to prevent lock-order inversion deadlocks.
5. **Minimize lock scope & avoid I/O under locks:** keep in-process mutex/critical sections purely in memory and O(1)/bounded; never perform network, disk, or blocking waits while holding an in-process lock.
6. **Own shared mutable state:** prefer confined ownership, immutable snapshots, or a single-writer actor/channel/queue over shared mutable maps/globals. When shared state is required, protect every read and write with the same synchronization primitive.

## Verification

Provide a concurrency repro or test (parallel tasks/threads racing the state transition, duplicate submission, or stale CAS token) proving no duplicate creation, lost update, or deadlock occurs; otherwise INCOMPLETE.

## Failure handling

- Race requires distributed coordination beyond one process — enforce atomic CAS/uniqueness at the authoritative datastore or lease store, not in-memory locks
- Unreproducible timing under single-threaded test — inject deterministic barrier/latch hooks in tests or mark race fix verification INCOMPLETE

## Provenance

Established concurrent systems practice (TOCTOU elimination, optimistic CAS, Coffman deadlock-prevention ordering, confined single-writer ownership).
