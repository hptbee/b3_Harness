---
name: database-engineering
description: "SQL/ORM tuning: EXPLAIN plans, N+1, tracking, projections, indexes, locks, isolation, pooling, DDL, PITR. Not DI, async, or casual DB talk."
---

# Database engineering

Measure query plans before tuning. Keep transactions short. Never drop live schema in one release.

## When to use

- Postgres, SQL Server, MySQL, SQLite schema, indexes, and query-plan (`EXPLAIN`) work
- ORMs (EF Core, Prisma, TypeORM, SQLAlchemy, Hibernate), Dapper, or raw SQL
- Query shape (N+1, projections, tracking, pagination), isolation, deadlocks, pooling, DDL, PITR

## When not to use

- ORM/DbContext DI lifetimes or C# async `.Result` blocking → `../dotnet-backend/SKILL.md`
- Object authz/SQLi → `../api-security/SKILL.md`; HTTP pagination shape → `../api-design/SKILL.md`
- Casual mentions of "database" without query/schema/tx/pooling work, or unmeasured "add an index just in case" changes → get plan/timing evidence first

## Procedure

1. **Parameterize & bind:** bind user values (`$1`, `@p0`, `?`) and allowlist dynamic identifiers/sorts (`../api-security/references/web-and-crypto-threats.md`).
2. **ORM query shape:** project reads to DTOs (no full entity graphs on lists); use no-tracking/detached reads (`AsNoTracking`) and avoid mixing tracked graphs; stop N+1/lazy-loading via bounded eager/split/join queries; use keyset/bounded pagination (unbounded reads are defects); keep query-level tenant filters alongside app authz.
3. **Query plans & indexes:** inspect `EXPLAIN (ANALYZE, BUFFERS)` (Postgres) or Actual Execution Plan + `STATISTICS IO` (SQL Server) before indexing; order keys equality-first, leftmost-prefix, sargable; prove delta via `../../engineering/performance-engineering/SKILL.md`.
4. **Transactions & isolation:** keep transactions short (no outbound HTTP/RPC/slow I/O inside). Default `ReadCommitted` + optimistic CAS (`rowversion`/version); don't rely on `RepeatableRead` for cross-row invariants (Postgres `REPEATABLE READ` allows write skew without error); use `Serializable` + whole-transaction retry (`40001`), `SELECT ... FOR UPDATE`, or `UNIQUE`/exclusion constraints.
5. **Atomic writes & locks:** replace check-then-insert (`Any`/`SELECT`-then-`INSERT`) with `UNIQUE` + `ON CONFLICT`/`ON DUPLICATE KEY`/`MERGE` or unique-violation handling; wrap multi-step writes in one atomic transaction/rollback boundary (zero partial-failure orphan state); acquire multi-row locks in deterministic ID order.
6. **Pooling:** bound `instances * pool_size` below `max_connections`, set acquire/idle/`statement_timeout`/`lock_timeout`, and release in scoped blocks (`using`/`try-finally`).
7. **Types:** use `NUMERIC`/`DECIMAL` (or integer minor units) for money; UTC timestamps (`timestamptz`/`datetimeoffset`).
8. **Zero-downtime DDL & PITR:** expand → dual-write/backfill → switch reads → contract later; verify PITR/restore drills and gate `DROP`/`TRUNCATE` on zero active readers/writers + fresh restore point.

See `references/sql-and-migrations.md` for plan diagnostics, isolation/deadlocks, pooling, expand-contract, and PITR drills.

## Verification

Show generated SQL (ORM logs/`ToQueryString`) with one bounded query instead of N, `EXPLAIN`/plan before/after for index/query edits, migration dry-run + lock check for DDL, or restore-drill output; else INCOMPLETE.

## Failure handling

- In-memory / SQLite test provider ≠ Postgres/SQL Server/MySQL behavior — state explicitly
- Lazy loading enabled — treat as N+1 risk
- Toy/empty dev table — warn planner may seq-scan; test realistic volume/skew
- Destructive DDL without verified backup/zero readers — block until confirmed

## Provenance

Relational DB engineering (PostgreSQL, SQL Server, MySQL, SQLite), cross-stack ORM query discipline, expand-contract DDL, and PITR verification.
