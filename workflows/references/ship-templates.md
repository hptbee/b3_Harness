# Ship templates

For [`../ship.md`](../ship.md). `{RUN_DIR}`=`resolve-run`. Blank!=proof. Owners: `master-plan`=intent; `progress`=ledger+`inline`; `dispatches/*`=`run-dispatch`; `approach/*`=`notes`/`detailed`; `Context Packet`=`--packet`; `*.verify`/ledger/Git=proof.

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
- reqs: <REQ/INV (>=M/>=MEDIUM)>
- interfaces: <Consumes/Produces>
- acceptance_criteria:
  - AC1: <behavior>
- verification: <cmd|probe>
- required_cases: <selectors>
## Completion criteria
## Plan changes
```

**Rules:** `plan_id` fixed; no `T00N` reuse; `depends_on`=verified; 1 commit/task; clarity→`Ruling:`; contract/REQ/INV edit→bump `version`+`Plan changes` (weaken→`BLOCKED`).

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
- invocation_inherit: <optional>
- active_tasks: none
- last_wave: <none|PARALLEL|SEQUENTIAL>
- run_status: running
## Tasks
| id | status | mode | worker_root | task_base | scope | commit | verification | review | integration | impl_agent | dispatch_plan_version | dispatch_fingerprint | attempt_id |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
|T001|pending|||||||||||||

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

**Status:** `status`∈`pending|in_progress|completed|blocked|incomplete`; `integration`∈`pending|output_ready|integrated`. Invalidated contract revokes `readiness: draft`, `status: pending`, `integration: pending` & evidence; `(impl_agent, dispatch_plan_version, dispatch_fingerprint, attempt_id)` immutable until exit. Omit `## Approach` entry for `notes`/`detailed`.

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

**`detailed`:** +`write_paths:`, `io_budget:`, `## Data flow`, `## Failure matrix`, `## Arch`.

## 4. Context Packet (`run-check --packet <T00N>`)

Never invent `attempt_id`/proof. Binding: `impl_agent: <id>`, `dispatch_plan_version: <v>`, `task_spec_fingerprint: <sha>` + `run_id`, `task_id`, `attempt_seq`/`attempt_id`, `contract_fingerprint`, `snapshot_stable`, `ownership_status`, `can_adopt`, `objective`, `invariants`, `acceptance_criteria`, `owned_paths`, `read_only_paths`, `local_instructions`, `suggested_skills`, `verification_cmd`, `required_cases`, `artifact_refs`, `packet_budget`.
