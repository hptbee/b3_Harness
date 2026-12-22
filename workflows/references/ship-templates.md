# Ship templates

For [`../ship.md`](../ship.md). `{RUN_DIR}`=`resolve-run` (`~/.b3/state/<repo-key>/`). Blank!=proof.

- **Ownership:** `master-plan`=intent/contracts (no `status`); `progress`=ledger+`inline`; `dispatches/*.dispatch`=`run-dispatch`; `approach/T00N`=`notes`/`detailed`; `Context Packet`=`run-check --packet` (read-only); `*.verify`/ledger/Git=proof.

## 1. Master plan (`{RUN_DIR}/master-plan.md`)

```markdown
# <objective>
- plan_id: <stable slug>
- version: 1
- source: <text|path>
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
- estimate: <XS..XXL> (~<f>f,~<L>L,<n>a)
- risk: <LOW|MEDIUM|HIGH|CRITICAL>
- warning: <none|split>
## Tasks
### T001
- depends_on: []
- scope: <paths>
- reqs: <map all REQ/INV IDs at >=M or >=MEDIUM risk>
- interfaces: <Consumes/Produces>
- acceptance_criteria:
  - AC1: <behavior>
  - failure/NFR: <if >=M/>=MEDIUM>
- verification: <cmd|probe>
## Completion criteria
## Plan changes
```

**Rules:** `plan_id` fixed; no `T00N` reuse; `depends_on`=verified; 1 commit/task; clarity→`Ruling:`; contract/REQ/INV edit→bump `version`+`Plan changes` (weaken AC/INV→`BLOCKED`).

## 2. Progress (`{RUN_DIR}/progress.md`)

```markdown
# Progress
- run_id: <id>
- b3_home: <abs>
- product_root: <abs>
- repo_common_dir: <abs>
- plan_id: <stable slug>
- plan_version: 1
- branch: <branch>
- run_base_sha: <SHA>
- baseline_status: <PASS|FAIL|NOT_RUN>
- initial_dirty_paths: <csv|none>
- active_tasks: none
- last_wave: <none|PARALLEL agents=<N>|SEQUENTIAL reason=<r>>
- run_status: running
## Tasks
| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
|T001|pending||||||||||||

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

**Status:** `status`∈`pending|in_progress|completed|blocked|incomplete`; `integration`∈`pending|output_ready|integrated`. Invalidated contract revokes `readiness: draft`, `status: pending`, `integration: pending`, & verify/review (history!=proof); `(impl_agent, dispatch_plan_version, dispatch_fingerprint)` immutable via `run-dispatch` until exit (≠ `task_spec_fingerprint`). Omit `## Approach` entry for `notes`/`detailed` (`approach/T00N.md`).

## 3. Approach (`{RUN_DIR}/approach/T00N.md`, `notes`/`detailed`)

```markdown
# T00N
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
## Edge cases & guarantees
## Changes
## Tests
## Verification
```

**`detailed`:** +`write_paths:` (`>=2` stores+inv), `io_budget:`, `## Data flow`, `## Failure matrix`, `## Architecture`.

## 4. Context Packet (`<=25L` read-only)

```yaml
task_id: T00N
impl_agent: <id>
dispatch_plan_version: <v>
task_spec_fingerprint: <sha>
goal/ACs: <obj + ACs>
files: <owned>
read_only_deps: <csv|none>
contracts: <shared/Produces>
verify_cmd: <cmd>
scope/pending: <scope|csv>
```
