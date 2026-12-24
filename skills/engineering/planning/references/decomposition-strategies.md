# Task Decomposition & Verification Discipline (On-Demand)

Load for **`>=M` size or `>=MEDIUM`-risk tasks (including `XS`/`S` `HIGH`/`CRITICAL` security, authz, data-integrity, or concurrency changes)**; omit on clear `XS`/`S` + `LOW`-risk tasks. Pair with [`../../specification-engineering/references/spec-checklist.md`](../../specification-engineering/references/spec-checklist.md) for WHAT/WHY ACs and traceability.

## 1. Strategy Selection Matrix

| Strategy | Best When | Watch Out / Limit |
| --- | --- | --- |
| `vertical/behavior slices` | Default for features & changes; pairs code + tests per user-visible behavior | Keep slices cohesive; avoid micro-slicing single files |
| `contract-first` | Multiple downstream tasks share types, schemas, endpoints, or CLI flags | Extract **early** as small read-only prereqs; avoid speculative abstractions |
| `risk-driven` | `HIGH`/`CRITICAL` authz, migrations, state machines, or concurrency seams | Validate high-risk assumptions, uncertain integrations, and 1-way doors early; thin E2E slice when integration risk dominates |
| `behavior-driven` | Complex domain rules or multi-scenario workflows anchored in `AC1..ACn` | Bind each behavior group to concrete `REQ/INV -> Contract -> Task -> Check` |
| `dependency-driven` | Strict upstream/downstream data or build pipelines (`depends_on`) | Never invent fake sequential `depends_on` for mere file overlap |
| `verification-driven` | Refactors, migrations, or bug clusters where regression harnesses gate steps | Do not defer test execution to a trailing catch-all task |
| `module-based` | Truly independent packages/subsystems with clean owned `files` boundaries | Only when modules verify standalone without cross-module stubs |

**Why horizontal layer splits are rejected by default:** slicing `models -> services -> endpoints -> tests` creates fake sequential `depends_on`, defers integration and behavioral proof until the final layer, prevents independent review/rejection of slices, and triggers cross-layer signature churn. Use layer splits **only** if each layer verifies independently with real contracts and zero deferred test debt.

**Smallest sufficient boundary:** before proposing new components, identify the smallest sufficient change boundary and inspect existing authoritative implementations. Separate required current behavior from speculative improvements, keep unrelated improvements outside the task, and avoid unnecessary task fragmentation or speculative abstraction. Preserve legitimate cross-cutting changes and migrations when requirements demand them; never add extra mandatory planning artifacts.

## 2. Goal-Backward Completeness Check

Before admitting a plan, trace backward from every observable objective:
- What must be true, observable, created/changed, kept compatible, and actively wired together?
- Which task establishes each outcome, and which executed check proves it?
- Reject plans where all tasks could finish while the objective remains unmet: backend capability with unwired frontend, UI control without persistence, validation helper never invoked, contract change with unmigrated consumers, success path missing cleanup, config option with no active execution path, or passing tests that never exercise the feature.

## 3. Failure-Mode Selection & Bounded Pre-Mortem

Select **only** the highest-value plausible scenarios for this design (never generic unverified checklists):
- Empty/missing/invalid input · boundary values & combinations · previously valid behavior · partial completion · duplicate ops · retry/idempotency · state transitions · cancellation/interruption · concurrent execution · ordering/races · ownership/isolation · stale state/cache invalidation · authz boundaries · data integrity · resource lifecycle · cleanup/rollback · dependency failure · cross-component integration · platform behavior.
- **Decision-variable isolation:** for identity, permission, and state-dependent logic, include cases varying **one** variable at a time while holding others constant; use **pairwise** interactions when multiple rules combine (avoid unbounded Cartesian products).
- **Bounded pre-mortem (`HIGH`/`CRITICAL` or high uncertainty):** assume delivery shipped a serious defect; list the 2–4 most plausible causes, preventive design change, owning task, and observable check.

## 4. Complete Task Contract (`>=M` / `>=MEDIUM`)

Each meaningful task establishes: (1) intent, (2) `reqs`/`invs`, (3) owned `files`, (4) `read_only_deps`/`watched_paths`, (5) genuine hard `depends_on` (separate from `order_after` and parallel write conflicts), (6) `Consumes`/`Produces` contracts, (7) observable behavior, (8) preserved behavior, (9) mapped failure scenarios, (10) exact verification cmd/probe, and (11) completion/integration conditions.

```markdown
- interfaces:
  - Produces: `<symbol/endpoint/schema/file + exact shape or exit contract>`
  - Consumes: `<upstream T00X output + required precondition>`
- required_cases: # optional; add when specific test cases prove ACs (omit for lint/build probes)
  - file=<path>|suite=<suite>|case=<test name>
```

- **Separate before serializing & honest checks:** workers emit disjoint per-task outputs (`files`, `approach/T00N.md`, `evidence/T00N.verify`); Parent merges ledgers/commits once ready. Flag `type-check-only != behavioral proof` and silent zero-match/cached test commands before accepting checks.
- **Incremental commit units:** check runtime collisions (ports, local DBs, build/temp dirs, mutable fixtures) alongside file paths. Keep implementation and relevant tests together in the same commit unit when practical; commit verified units early under single-writer ownership without arbitrary quotas or forced fragmentation.
