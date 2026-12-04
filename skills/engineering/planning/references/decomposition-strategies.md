# Decomposition Strategies & Task Contracts (On-Demand)

Load for **`>=M` size or `>=MEDIUM`-risk tasks (including `XS`/`S` `HIGH`/`CRITICAL` security, authz, data-integrity, or concurrency changes)**; omit on clear `XS`/`S` + `LOW`-risk tasks. Pair with [`../../specification-engineering/references/spec-checklist.md`](../../specification-engineering/references/spec-checklist.md) for WHAT/WHY ACs and traceability.

## 1. Strategy Selection Matrix

| Strategy | Best When | Watch Out / Limit |
| --- | --- | --- |
| `vertical/behavior slices` | Default for features & changes; pairs code + tests per user-visible behavior | Keep slices cohesive; avoid micro-slicing single files |
| `contract-first` | Multiple downstream tasks share types, schemas, endpoints, or CLI flags | Extract **early** as small read-only prereqs; avoid speculative abstractions |
| `risk-driven` | `HIGH`/`CRITICAL` authz, migrations, state machines, or concurrency seams | Isolate hazardous seams early; keep routine work unblocked |
| `behavior-driven` | Complex domain rules or multi-scenario workflows anchored in `AC1..ACn` | Bind each behavior group to concrete `REQ/INV -> Task -> Check` |
| `dependency-driven` | Strict upstream/downstream data or build pipelines (`depends_on`) | Never invent fake sequential `depends_on` for mere file overlap |
| `verification-driven` | Refactors, migrations, or bug clusters where regression harnesses gate steps | Do not defer test execution to a trailing catch-all task |
| `module-based` | Truly independent packages/subsystems with clean owned `files` boundaries | Only when modules verify standalone without cross-module stubs |

**Why horizontal layer splits are rejected by default:** slicing `models -> services -> endpoints -> tests` creates fake sequential `depends_on`, defers integration and behavioral proof until the final layer, prevents independent review/rejection of slices, and triggers cross-layer signature churn. Use layer splits **only** if each layer verifies independently with real contracts and zero deferred test debt.

## 2. `Consumes / Produces` Contract (`depends_on` tasks)

```markdown
- interfaces:
  - Produces: `<symbol/endpoint/schema/file + exact shape or exit contract>`
  - Consumes: `<upstream T00X output + required precondition>`
```

## Task Decomposition & Verification Discipline (`>=M`)

- **Separate before serializing & honest checks:** workers emit disjoint per-task outputs (`files`, `approach/T00N.md`, `evidence/T00N.verify`); Parent merges ledgers/commits once ready. Flag `type-check-only != behavioral proof` and silent zero-match/cached test commands before accepting checks.
- **Avoid artificial serialization & resource collisions:** do not add unnecessary preliminary tasks or layer splits that serialize the graph, and check runtime collisions (ports, local DBs, build/temp dirs, mutable fixtures) alongside file paths. Compare alternative decompositions only on complex plans when critical-path benefit justifies reasoning cost (keep `XS`/`LOW` inline).
- **Incremental commit units:** treat each cohesive verified slice as a logical, independently verifiable commit unit committed at the earliest safe opportunity under single-writer ownership; prefer isolated worktrees when independent incremental commits materially improve throughput, and avoid arbitrary commit quotas, forced fragmentation, or unnecessary worktrees.
