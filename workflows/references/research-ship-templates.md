# Research Ship Templates

Schemas for [Research Ship](../research-ship.md). `{RUN_DIR}`=`resolve-run --namespace research-ship`. Parent owns plan, progress, index, manifests, `dispatches/*.dispatch` (`run-dispatch`), and authority records.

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
- invocation_inherit: <optional inherited model/effort>
- pr_number: <num or none>
- merge_status: <NONE|PR_READY|LOCAL_ELIGIBLE_ONLY|PROVIDER_UNAVAILABLE|MERGE_BLOCKED|MERGED_VERIFIED>
- last_wave: <none or observed dispatch/isolation>
- run_status: running
- updated: <ISO-8601>

## Units
| id | status | phase | exec_mode | worker_root | base_sha | scope | integration | readiness | unit_spec_fingerprint | commit_shas | evidence_refs | review | impl_agent | dispatch_plan_version | dispatch_fingerprint | attempt_id |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| U001 | pending | C | SHARED_READ_ONLY | . | | | pending | draft | | | | pending | | | | |

## Active dispatch
| work_id | phase | subagent_id | dispatch_plan_version | dispatch_fingerprint | attempt_id | read_paths | write_paths |
| --- | --- | --- | --- | --- | --- | --- | --- |

## Blockers
## Next action
## Limitations
```

`phase`=next while pending, certified when accepted. Keep `(impl_agent, dispatch_plan_version, dispatch_fingerprint, attempt_id)` on Units until advancing stage (never invent `attempt_id`). `unit_spec_fingerprint` tracks contract; dispatch scope/base/root/mode fixed. `integration`∈`pending|output_ready|integrated`. Packets: `run-check --namespace research-ship --packet <U00N>`.

## 2. Research Plan (`{RUN_DIR}/research-plan.md` or 1 unit inline)

```markdown
# Research Plan: <objective>
- plan_id: <slug>
- version: 1
- single_writer_paths: <csv|none>
- protected_paths: <csv|none>
## Original requirements
- REQ1: <req>
## Invariants
- INV1: <invariant>
## Size and split check
- estimate: <XS..XXL>
- risk: <LOW|MEDIUM|HIGH|CRITICAL>

## Units
### U001
- question: <bounded question>
- requirements: <REQ/INV IDs (>=M/>=MEDIUM)>
- claims: <IDs>
- current_knowledge: <baseline/gaps>
- required_sources: <IDs/targets>
- schools_or_domains: <domains>
- depends_on: <hard claim/unit+stage|[]>
- owned_files: <disjoint paths>
- read_paths: <source/repo deps>
- acceptance_criteria:
  - AC1: <outcome>
- verification: <source+tech check>
- required_cases: <optional selectors>
- implication: <doc|knowledge|impl|release-candidate|internal-only>

## Plan changes
```

`unit_spec_fingerprint` binds reqs, `question`, `current_knowledge`, claims/conditions/uncertainty, sources, prereq outputs, scope, ACs, checks via one canonical contract fingerprint (`plan-check`/`fingerprint`, excl. global version). Stage packets bind stage inputs only.

## 3. Evidence Index (`{RUN_DIR}/evidence-index.md`)

```markdown
# Evidence Index
| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |
| --- | --- | --- | --- | --- |

| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C001 | U001 | primary | S001 §<section> | [] | <scope> | AGREED | <notes> |
```

Manifest entries own source digests. Keep distinct contradictory citations. `class` ∈ `primary|secondary-scholarly|repo-evidence|prior-verified|unverified|conflicting`. Exclude historical rows/snapshots from the active evidence set.

## 4. Product Policy & Profile

Optional in `.b3/`: `research-profile.md` (sources, school rules, authority, editorial policy, single-writer paths), `policy.toml` ([example](../../config/policy.example.toml); trunk authority). See [merge gates](research-ship-gates.md#4-provider-neutral-merge-eligibility--post-merge-phases-jk).
