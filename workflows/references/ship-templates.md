# Ship checkpoint templates

Schemas for [`../ship.md`](../ship.md). `{RUN_DIR}`=`.b3/ship/runs/<id>/` (`CURRENT`). Empty headings != evidence.

- **Ownership:** `master-plan.md`=intent/contracts (no live `status`); `progress.md`=ledger+`inline`; `approach/T00N.md`=`notes`/`detailed`; `Context Packet`=read-only; `*.verify`/`review-ledger.md`/Git=proof.

## 1. Master plan (`{RUN_DIR}/master-plan.md`)

```markdown
# <objective>
- version: 1
- source: <text or path>

## Original requirements
## Scope
## Exclusions
## Invariants
- INV1: <invariant>
## Shared contracts
## Technical context
- canonical_checks: <cmds>
## Architecture
## Assumptions
## Risks
## Size and split check
- estimate: <XS|S|M|L|XL|XXL> (~<f>f,~<L>L,<n>a) | risk: <LOW|MEDIUM|HIGH|CRITICAL>
- warning: <none or split note>

## Tasks
### T001 — <title>
- depends_on: []
- scope: <owned paths>
- reqs: <ids if >=M or >=MEDIUM-risk>
- interfaces: <Consumes/Produces if deps/seam>
- acceptance_criteria:
  - AC1: <behavior>
  - failure/NFR: <if >=M or >=MEDIUM-risk>
- verification: <cmd or probe>

## Completion criteria
## Plan changes
```

**Rules:** `plan_id` fixed (`<slug>`); no `T00N` reuse; `depends_on`=verified deps; 1 commit/task; clarity→`Ruling:`; contract/REQ/INV edit→bump `version`+`Plan changes` (weakened ACs/`Invariants`→`BLOCKED`).

## 2. Progress & inline approach (`{RUN_DIR}/progress.md`)

```markdown
# Progress
- run_id: <id>
- b3_home: <abs> | product_root: <abs>
- plan_id: <stable slug> | plan_version: 1
- branch: <branch> | run_base_sha: <SHA>
- baseline_status: <PASS|FAIL(detail)|NOT_RUN(verify_green)>
- initial_dirty_paths: <csv|none>
- active_tasks: T001
- last_wave: <none|PARALLEL agents=<N> mode=<m>|SEQUENTIAL reason=<r>>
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

**Status (`progress.md` only):** `status` ∈ `pending|in_progress|completed|blocked|incomplete`; `integration` ∈ `pending|output_ready|integrated`. Omit `## Approach` entry for `notes`/`detailed` (`approach/T00N.md`).

## 3. Approach (`{RUN_DIR}/approach/T00N.md`, `notes`/`detailed`)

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

**`detailed` only:** add `write_paths:` (`>=2` stores+invalidation), `io_budget:`, `## Data flow`, `## Failure matrix`, `## Architecture`.

## 4. Context Packet (`<=25L` read-only brief)

```yaml
task_id: T00N | impl_agent: <id> | plan_version: <v> | task_spec_fingerprint: <sha>
goal/ACs: <obj + ACs> | files: <owned> | read_only_deps: <csv|none>
contracts: <shared/Produces> | verify_cmd: <cmd> | scope/pending: <scope|csv>
```
