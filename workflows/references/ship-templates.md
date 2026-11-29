# Ship checkpoint templates

Schemas for [`../ship.md`](../ship.md). `{RUN_DIR}` = `.b3/ship/runs/<run_id>/` via `.b3/ship/CURRENT`. Empty headings != evidence.

- **Ownership:** `master-plan.md`=versioned intent/contracts (no live `status`); `progress.md`=Parent ledger + `inline` only; `approach/T00N.md`=`notes`/`detailed` only; `Context Packet`=read-only; `evidence/*.verify`, `review-ledger.md`, Git=proof.

## 1. Master plan (`{RUN_DIR}/master-plan.md`)

```markdown
# <objective>
- version: 1
- source: <user text or path>

## Original requirements
## Scope
## Exclusions
## Invariants
- INV1: <cross-task invariant>
## Shared contracts
## Technical context
- canonical_checks: <build+typecheck+lint+test>
## Architecture
## Assumptions
## Risks
## Size and split check
- estimate: <XS|S|M|L|XL|XXL> (~<f>f, ~<L>L, <n> areas) | risk: <LOW|MEDIUM|HIGH|CRITICAL>
- warning: <none or split note>

## Tasks
### T001 — <title>
- depends_on: []
- scope: <owned paths>
- reqs: <ids if >=M or >=MEDIUM-risk>
- interfaces: <Consumes / Produces if deps or external seam>
- acceptance_criteria:
  - AC1: <observable behavior>
  - failure/NFR: <error/authz/boundary/NFR if >=M or >=MEDIUM-risk>
- verification: <command or probe>

## Completion criteria
## Plan changes
```

**Rules:** `plan_id` stays stable (`<slug>`); never recycle `T00N`; `depends_on`=verified-output deps (`integration` ∈ `pending|output_ready|integrated`); 1 commit/task; minor clarity→`Ruling:`; contract/REQ/INV edit→bump `version`+`Plan changes` (weakened ACs/`Invariants`→`BLOCKED`).

## 2. Progress & inline approach (`{RUN_DIR}/progress.md`)

```markdown
# Progress
- run_id: <YYYYMMDD-HHMM-slug>
- b3_home: <abs> | product_root: <abs>
- plan_id: <stable slug> | plan_version: 1
- branch: <branch> | run_base_sha: <SHA>
- baseline_status: <PASS | FAIL(detail) | NOT_RUN(verify_green)>
- initial_dirty_paths: <csv or none>
- current_task: T001
- last_wave: <none or dispatch=PARALLEL agents=<N> isolation=<mode> | dispatch=SEQUENTIAL reason=<reason>>
- run_status: running

## Tasks
| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| T001 | in_progress | | | | | | | | | |

## Approach
### T001
- depth: inline
- readiness: draft
- plan_version: 1
- approach_at_sha:
- task_spec_fingerprint:
- watched_paths:
- read_only_deps:
- reuse:
- obsoletes:
- inspected:
- files:
- changes:
- verification:

## Blockers
## Next action
## Limitations
```

**Status (`progress.md` only):** `status` ∈ `pending|in_progress|completed|blocked|incomplete`. Omit `## Approach` entry for `notes`/`detailed` (`approach/T00N.md`).

## 3. Persistent approach (`{RUN_DIR}/approach/T00N.md`, `notes`/`detailed`)

```markdown
# T00N approach
- depth: notes
- readiness: draft
- plan_version: 1
- approach_at_sha:
- task_spec_fingerprint:
- watched_paths:
- read_only_deps:
- reuse:
- obsoletes:

## Inspected
## Current / desired
## Files and functions
## Contracts
## Edge cases
## Changes
## Tests
## Verification
```

**Risk-Adaptive (`detailed`):** add only when triggered: `write_paths:` (`>=2` stores+invalidation), `io_budget:`, `## Data flow`, `## Failure matrix`, `## Architecture`.
