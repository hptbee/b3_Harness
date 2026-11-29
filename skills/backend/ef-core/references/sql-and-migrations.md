# SQL Indexing, Transactions, and Zero-Downtime Migrations

Reference for EF-backed databases and general relational SQL/DDL safety.

## Indexing & Query Plans

- **Composite index order (leftmost prefix):** an index on `(tenant_id, status, created_at)` serves predicates on `(tenant_id)`, `(tenant_id, status)`, and `(tenant_id, status, created_at)`, not `(status)` alone. Put equality columns before range columns (`>` / `<` / `BETWEEN`).
- **Selective predicates & covering/partial indexes:** prefer sargable predicates (avoid wrapping indexed columns in functions like `LOWER(col)` unless indexed as an expression); use partial indexes (`WHERE deleted_at IS NULL`) when queries consistently filter a small active slice.
- **Inspect actual plans before adding indexes:**
  - Postgres: `EXPLAIN (ANALYZE, BUFFERS)` — check sequential scans on large tables, actual vs estimated row skew (stale stats), disk temp spills (`external merge`/`Hash`), and shared buffer reads vs hits.
  - SQL Server: Actual Execution Plan + `SET STATISTICS IO, TIME ON` — check table/clustered scans, key lookups, and grant memory spills.

## Transactions, Isolation & Deadlocks

- **Keep transactions short:** never perform outbound HTTP calls, email sends, or slow file I/O inside an open DB transaction.
- **Consistent lock ordering:** when updating multiple rows or parent/child tables in one transaction, acquire locks in a deterministic order (e.g., sort target IDs ascending) to prevent deadlocks.
- **Atomic writes over check-then-insert:** do not `SELECT` to check existence and then `INSERT` under `ReadCommitted`; enforce a `UNIQUE` index and use `INSERT ... ON CONFLICT DO UPDATE/NOTHING` (Postgres) or `MERGE` / catch unique-violation (`23505`, `2601`, `2627`).
- **Isolation level:** use `ReadCommitted` + optimistic concurrency (`rowversion`/`xmin`) for normal updates; escalate to `RepeatableRead`/`Serializable` or advisory locks only when cross-row invariants require it, and retry serialization failures (`40001`).

## Types & Precision

- **Money & exact decimals:** always use `NUMERIC(p, s)` / `DECIMAL(p, s)` (or integer minor units); never store currency in `float` / `double` / `real`.
- **Timestamps:** store UTC (`timestamptz` / `datetimeoffset`) with explicit timezone semantics.

## Expand-Contract Zero-Downtime DDL

1. **Expand:** add new nullable column (or with non-blocking metadata default), new table, or new index (`CREATE INDEX CONCURRENTLY` / `ONLINE = ON` — outside an explicit transaction block in Postgres).
2. **Dual-write & backfill:** deploy app code writing both old and new shapes; backfill existing rows in bounded batches with throttling to avoid lock/WAL spikes.
3. **Switch reads:** verify data parity, then switch app reads to the new column/table.
4. **Contract:** in a **later** release after prior app instances are retired, drop old columns/constraints.

**Irreversible migration guard:** before deploying `DROP COLUMN`, `DROP TABLE`, destructive `ALTER TYPE`, or `TRUNCATE`, confirm zero active readers/writers, take a snapshot/backup, and document a forward-fix recovery path (since `Down()` cannot restore dropped data).
