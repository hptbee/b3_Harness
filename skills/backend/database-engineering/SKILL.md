---
name: database-engineering
description: "Use for SQL plans, indexes, locks, isolation, pooling, DDL migrations, PITR (Postgres/SQL Server/MySQL/SQLite/Dapper/raw SQL). Not for EF LINQ."
---

# Database engineering

Measure query plans before tuning. Keep transactions short. Never drop live schema in one release.

## When to use

- Postgres, SQL Server, MySQL, or SQLite schema, indexing, and query-plan (`EXPLAIN`) work
- Dapper, ADO.NET, `pg`/`mysql2`/`sqlite3`, or raw parameterized SQL
- Transactions, isolation levels, deadlocks, atomic writes, and connection pooling
- Zero-downtime DDL migrations, backups, PITR, and restore verification

## When not to use

- EF Core LINQ, change tracking, `Include`/N+1, `SaveChanges` → `../ef-core/SKILL.md`
- DbContext DI lifetimes → `../aspnet-core/SKILL.md`; SQL injection/authz → `../api-security/SKILL.md`
- Unmeasured "add an index just in case" changes → get plan/timing evidence first

## Procedure

1. **Parameterize & bind:** pass user values via bound parameters (`$1`, `@p0`, `?`) and allowlist dynamic identifiers/sort columns (`../api-security/references/web-and-crypto-threats.md`).
2. **Query plans & indexes:** capture `EXPLAIN (ANALYZE, BUFFERS)` (Postgres) or Actual Execution Plan + `STATISTICS IO` (SQL Server) before adding indexes. Order composite keys equality-first, leftmost-prefix; keep predicates sargable. Follow `../../engineering/performance-engineering/SKILL.md` for before/after proof.
3. **Transactions & isolation:** keep transactions brief — never make outbound HTTP/RPC or slow file I/O while holding a DB transaction. Default to `ReadCommitted` + optimistic version/CAS; avoid relying on `RepeatableRead` for cross-row invariants (Postgres `REPEATABLE READ` snapshot isolation allows write skew on distinct rows without error); use `Serializable` + whole-transaction retry (`40001`), or explicit locking/constraints (`SELECT ... FOR UPDATE`, parent/advisory locks, `UNIQUE`/exclusion constraints).
4. **Atomic writes & lock order:** replace check-then-insert with `UNIQUE` constraints + `ON CONFLICT` / `ON DUPLICATE KEY` / `MERGE` or unique-violation handling. Acquire multi-row/parent-child locks in deterministic ID order to avoid deadlocks.
5. **Connection pooling:** bound `instances * pool_size` below DB `max_connections` (or use a pooler), set acquire/idle/`statement_timeout`/`lock_timeout`, and release connections in scoped blocks (`using`/`try-finally`).
6. **Types & precision:** use `NUMERIC`/`DECIMAL` (or integer minor units) for money and UTC-aware timestamps (`timestamptz`/`datetimeoffset`).
7. **Zero-downtime DDL & backups:** migrate via expand → dual-write/backfill → switch reads → contract in a later release. Verify PITR/backups and run restore drills; gate `DROP`/`TRUNCATE` on zero active readers/writers and a verified restore point.

See `references/sql-and-migrations.md` for plan diagnostics, isolation/deadlock rules, pooling limits, expand-contract steps, and PITR restore drills.

## Verification

Provide actual `EXPLAIN`/execution-plan before/after evidence for index/query changes, migration dry-run + lock check for DDL, or restore-drill output for backup claims; otherwise INCOMPLETE.

## Failure handling

- Empty/toy dev table — warn that planner may pick seq scan; test with realistic row counts/skew
- Destructive migration without verified backup/zero readers — block until snapshot and cutover are confirmed

## Provenance

Established relational database engineering practice (PostgreSQL, SQL Server, MySQL, SQLite) and zero-downtime expand-contract DDL + PITR verification patterns.
