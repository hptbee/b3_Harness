---
name: ef-core
description: "Use for EF Core LINQ, tracking, Include/N+1, pagination, SQL plans, transactions, concurrency, and migrations. Not for Dapper/ADO.NET, DbContext DI (aspnet-core), or unmeasured indexes."
---

# EF Core

Query what you need. Tracking is a cost. N+1 is a defect on list endpoints.

## When to use

- LINQ to Entities, `SaveChanges`, EF migrations
- Slow **EF** SQL, cartesian explosions, identity resolution surprises, concurrency/lock bugs

## When not to use

- Hand-written SQL / Dapper → product patterns (general SQL/DDL notes in `references/sql-and-migrations.md`)
- DbContext DI lifetimes → `aspnet-core`; API BOLA → `api-security` (still filter by tenant in queries)

## Procedure

1. **Projection:** `.Select` to DTO for reads; never materialize full entity graphs for lists.
2. **Tracking:** `AsNoTracking()` for read-only; don't mix tracked graphs carelessly.
3. **N+1 / round trips:** no `foreach` + extra query; bounded `Include`/`AsSplitQuery` or explicit join/projection.
4. **Lists:** `Skip`/`Take` or keyset pagination; unbounded `ToListAsync` on a table is a defect.
5. **Indexes & timing:** add indexes only with query/plan evidence; follow `../../engineering/performance-engineering/SKILL.md` for baseline/after proof.
6. **Filters:** global query filters for tenancy; still authorize in the application.
7. **Transactions & atomic writes:** explicit transactions for multi-`SaveChanges`; replace check-then-insert (`AnyAsync` then `Add`) with a unique constraint + atomic `ON CONFLICT`/UPSERT or unique-violation handling.
8. **Concurrency:** rowversion / `IsConcurrencyToken` where lost updates matter.
9. **Migrations:** expand/contract; never drop columns/tables in the same release old app instances still read.

See `references/sql-and-migrations.md` for composite indexes, `EXPLAIN (ANALYZE, BUFFERS)`, lock order, `NUMERIC` money types, and zero-downtime DDL.

## Verification

Log SQL (`ToQueryString` or EF logging) for the endpoint and show one bounded query, not N; include before/after plan or timing for index/perf changes. Otherwise INCOMPLETE.

## Failure handling

- In-memory provider tests ≠ SQL Server/Postgres behavior — state explicitly
- Lazy loading enabled — treat as N+1 risk

## Provenance

EF Core docs (query performance). Product repos using EF + Dapper keep Dapper paths in product conventions.
