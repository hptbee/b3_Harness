---
name: ef-core
description: "Use for EF Core LINQ, tracking, Include/N+1, pagination, SaveChanges. Not raw SQL/Dapper/DDL/pooling (database-engineering) or DI (aspnet-core)."
---

# EF Core

Query what you need. Tracking is a cost. N+1 is a defect on list endpoints.

## When to use

- LINQ to Entities, `SaveChanges`, EF migrations
- Slow **EF** SQL, cartesian explosions, identity resolution surprises, concurrency tokens

## When not to use

- Hand-written SQL, Dapper, Postgres/SQL Server/MySQL/SQLite plans, isolation/locks, pooling, zero-downtime DDL, or PITR → `../database-engineering/SKILL.md`
- DbContext DI lifetimes → `../aspnet-core/SKILL.md`; API BOLA → `../api-security/SKILL.md` (still filter by tenant in queries)

## Procedure

1. **Projection:** `.Select` to DTO for reads; never materialize full entity graphs for lists.
2. **Tracking:** `AsNoTracking()` for read-only; don't mix tracked graphs carelessly.
3. **N+1 / round trips:** no `foreach` + extra query; bounded `Include`/`AsSplitQuery` or explicit join/projection.
4. **Lists:** `Skip`/`Take` or keyset pagination; unbounded `ToListAsync` on a table is a defect.
5. **Indexes & timing:** add EF index/query changes only with plan evidence (`../database-engineering/SKILL.md`) and baseline/after proof (`../../engineering/performance-engineering/SKILL.md`).
6. **Filters:** global query filters for tenancy; still authorize in the application.
7. **Transactions & atomic writes:** explicit transactions for multi-`SaveChanges`; replace `AnyAsync`-then-`Add` with a unique constraint + atomic upsert or unique-violation handling (`../database-engineering/references/sql-and-migrations.md`).
8. **Concurrency:** `rowversion` / `IsConcurrencyToken` where lost updates matter.
9. **Migrations:** expand/contract; follow `../database-engineering/references/sql-and-migrations.md` for zero-downtime DDL and backup/PITR gates.

## Verification

Log SQL (`ToQueryString` or EF logging) for the endpoint and show one bounded query, not N; include before/after plan or timing for index/perf changes. Otherwise INCOMPLETE.

## Failure handling

- In-memory provider tests ≠ SQL Server/Postgres behavior — state explicitly
- Lazy loading enabled — treat as N+1 risk

## Provenance

EF Core docs (query performance). Product repos using EF + Dapper keep Dapper paths in product conventions.
