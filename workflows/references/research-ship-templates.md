# Research Ship Templates

Checkpoint schemas for [Research Ship](../research-ship.md). Resolve `{RUN_DIR}` via `b3 guard resolve-run --namespace research-ship`. Parent writes plan, progress, index, manifests, `dispatches/*.dispatch` (`run-dispatch`), and authority records.

## 1. Progress (`{RUN_DIR}/progress.md`)

```markdown
# Research Ship Progress
- run_id: <id>
- mode: <research-only|research+implement|research+governed-release|existing-plan>
- b3_home: <abs path>
- product_root: <abs path>
- repo_common_dir: <abs path>
- branch: <branch>
- run_base_sha: <SHA>
- plan_id: <stable slug>
- plan_version: 1
- initial_dirty_paths: <csv or none>
- pr_number: <num or none>
- merge_status: <NONE|PR_READY|LOCAL_ELIGIBLE_ONLY|PROVIDER_UNAVAILABLE|MERGE_BLOCKED|MERGED_VERIFIED>
- last_wave: <none or observed dispatch/isolation>
- run_status: running
- updated: <ISO-8601>

## Units
| id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs | review | impl_agent | dispatch_plan_version | dispatch_fingerprint |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| U001 | pending | C | SHARED_READ_ONLY | . | | | pending | draft | | | | pending | | | |

## Active dispatch
| work_id | phase | subagent_id | dispatch_plan_version | dispatch_fingerprint | read_paths | write_paths |
| --- | --- | --- | --- | --- | --- | --- |

## Blockers
## Next action
## Limitations
```

`phase` is next while pending and certified for accepted output. Keep `impl_agent`, `dispatch_plan_version` and `dispatch_fingerprint` on Units after host-confirmed exit until advancing the stage. `unit_spec_fingerprint` tracks the contract. Keep dispatch scope/base/root/mode fixed. Integration: `pending|output_ready|integrated`. Integrate isolated writes before use. Issue packets via `run-check --namespace research-ship --packet <U00N>` and return worker/stage identity.

## 2. Research Plan (`{RUN_DIR}/research-plan.md` or one unit inline)

```markdown
# Research Plan: <objective>
- plan_id: <stable slug>
- version: 1
- single_writer_paths: <csv or none>
- protected_paths: <csv or none>

### U001
- question: <bounded question>
- requirements: <IDs>
- claims: <IDs>
- current_knowledge: <verified baseline and gaps>
- required_sources: <source IDs or unresolved search targets>
- schools_or_domains: <applicable domains>
- depends_on: <hard claim/unit IDs and required output stages, or []>
- owned_files: <disjoint output paths>
- read_paths: <source/repo dependencies>
- acceptance_criteria:
  - AC1: <source/code outcome>
- verification: <source + technical check>
- implication: <doc|knowledge|impl|release-candidate|internal-only>

## Plan changes
```

`unit_spec_fingerprint` binds applicable requirements, `question`, `current_knowledge`, claims/conditions/uncertainty, source snapshots, prerequisite outputs, scope, ACs and checks via one canonical contract fingerprint (`b3 guard plan-check` / extended `b3 guard fingerprint`, excluding global plan version). Stage packets bind only inputs required by that stage; unresolved inputs cannot prove later output.

## 3. Evidence Index (`{RUN_DIR}/evidence-index.md`)

```markdown
# Evidence Index
| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |
| --- | --- | --- | --- | --- |

| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §<section> | [] | <scope> | AGREED | <notes> |
```

Manifest entries own source digests. Keep distinct contradictory citations. `class` ∈ `primary|secondary-scholarly|repo-evidence|prior-verified|unverified|conflicting`. Keep historical rows or snapshots out of the current evidence set.

## 4. Product Policy & Profile

Optional in product `.b3/`: `research-profile.md` (sources, school rules, authority, editorial policy, single-writer paths), `policy.toml` ([example](../../config/policy.example.toml); trunk authority). Follow [merge gates](research-ship-gates.md#4-provider-neutral-merge-eligibility--post-merge-phases-jk).
