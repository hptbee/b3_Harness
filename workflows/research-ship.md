# Research Ship Autonomous Workflow

Research-first delivery with optional implementation via [Ship](ship.md). Product profiles supply domain policy.

## Invariants & modes

- `RESEARCHED != VERIFIED != IMPLEMENTED != RELEASED`; `PR_MERGED != RUNTIME_SERVED != DEPLOYED`; `TASK_VERIFIED != DEPENDENCY_OUTPUT_AVAILABLE`.
- Missing/stale evidence, Owner decision, tool failure, or unmet gate → `INCOMPLETE`/`FAIL`/`BLOCKED`, never `PASS`/`PR_READY`. Do not invent sources, witnesses, approvals, or check outcomes. Follow product policy literally, including authorized AI editorial review.
- `status [<run_id>|--all]`: read-only `b3 guard list-runs --namespace research-ship`/`resolve-run` and progress summary. `resume [<run_id>]`: [reconcile](references/research-ship-resume.md) and continue eligible units.
- `research-only`|`research+implement`|`research+governed-release`|`existing-plan`: initialize `{RUN_DIR}`. Local non-PR `research-only` stops after H and skips G/I–K.

## A. Preflight

Resolve `B3_HOME` (`B3_HOME` env → `.b3/home` → host fallback → repo), product root, Git common dir, branch/base, optional open PR and product `.b3/{research-profile.md,policy.toml}`. Record initial dirty/protected paths and existing plans/evidence; preserve research, decisions, and evidence. Create run via `b3 guard new-run --namespace research-ship --slug <slug>` and `resolve-run` (`~/.b3/state/<repo-key>/research-ship/runs/<id>/` or `B3_STATE_DIR`). Load [templates](references/research-ship-templates.md) on create.
- Discover applicable native checks once by Parent ([static-analysis](references/static-analysis.md)). [Context routing](references/context-routing.md) is optional, for `repo-evidence` only.
- Missing home or owned dirty overlap blocks affected work. Require `b3 guard check-worktree --expected-root <root> --require-isolated` for `ISOLATED_WRITES`; fall back to sequential only if safe. Research readers need no isolated worktree.

## B. Plan by claim and output

Reuse a valid existing plan and evidence. Group claims with shared sources, rules, and output; split where ownership, evidence verification, or independent advancement benefits. Map requirements → claims → units, source prerequisites by exact edition, and hard claim/unit edges with required output stage. Validate cycles, references, and stage prerequisites via `b3 guard plan-check --plan-path {RUN_DIR}/research-plan.md --evidence-index {RUN_DIR}/evidence-index.md` before dispatch. Independent work or a shared source alone creates no unit dependency. Record owned/read paths, ACs, and checks. Keep single units inline. Parent owns shared artifacts and [isolates ambiguity](references/clarification-gate.md); continue independent eligible units.

## C–H. Advance each eligible unit

Stages are unit gates, not campaign barriers. Parent applies [selective reconciliation](references/research-ship-resume.md#3-reconcile-effective-contracts-and-sources) whenever inputs change. A stage may start when its own predecessors and declared prerequisite outputs are current.

### C. Source discovery and provenance

Parent owns `evidence-index.md` and SHA-256 manifests. Check the index first. Assign unclaimed retrievals by source, not by unit: reuse exact edition/snapshot and citation locations when fresh. Register each source once with its retrieval ref, local snapshot, digest and freshness conditions. Parent writes each `{RUN_DIR}/evidence/<group>.manifest` via `b3 guard evidence-check --write-manifest` using allowed run or repo source paths. Batch only sources with matching refresh, failure and consumer boundaries. Reuse one accepted freshness check per manifest per unchanged snapshot across dependent units. Recheck changed or unproven inputs; a local digest alone cannot establish that a mutable upstream is current.
- Classify `primary`|`secondary-scholarly`|`repo-evidence`|`prior-verified`|`unverified`|`conflicting`. `EVIDENCE_MISSING` → affected unit incomplete/blocked. Source availability unlocks D, never claims or unit integration.

### D. Claim analysis

Read exact sections and compare evidence for agreement, polarity, exceptions, school differences, conditions, and terminology. Share source facts while analyzing each claim independently. Keep contradictions and uncertainty visible (`UNRESOLVED`/`DISPUTED`); unsupported predicates cannot formalize.

### E. Independent evidence verification

Use fresh `SHARED_READ_ONLY` verifiers (`researcher != verifier`) per [gates §1](references/research-ship-gates.md#1-independent-source-verification-phase-e). Accept `VERIFIED`/`DISPUTED`/`INCOMPLETE` by claim and unit. Publish `output_ready` only for the verified artifact and declared stage; isolate disputed, stale or blocked output. `SINGLE_AGENT_LIMIT` blocks `PASS`/`VERIFIED`/`MERGE_AUTHORIZED` on `HIGH`/`CRITICAL` and auto-merge.

### F. Formalization and knowledge readiness

Choose `research-doc`|`structured-knowledge`|`executable-predicate`|`witness-fixture`|`internal-only`|`impl-spec`|`release-candidate`|`WITHHELD`|`BLOCKED`. Required authority pins and Owner decisions gate use. Keep `WITHHELD`/`internal-only` private.

### G. Implementation (skip in research-only)

Apply [Ship's execution gates](ship.md#execution) within this run once F and required implementation outputs are ready. Carry forward native discovery; use `REUSE|LOCAL|BATCH|FULL` and record receipts and pending shared checks. Pass Parent's `{RUN_DIR}` to isolated verification workers. Record each as `in_progress` with its absolute `worker_root` in `progress.md`. Use `--task-id <unit-id>` and prefix its receipt/log names with `<unit-id>.`. Use `output_ready` + `--verified-dirty-paths` for shared writes; never commit while peer shared writers run. Isolated workers require Parent integration before dependent use. Do not mutate active peer worktrees. Use `mechanical-check --worker-bases` / `--worker-roots` for isolated attribution when Parent HEAD advanced; `UNVERIFIED_COMBINED_ONLY` and `CALLER_ATTRIBUTED` do not satisfy strict worker proof, which needs `VERIFIED_PER_WORKER` or sequential scope ownership.

### H. Technical verification and independent review / editorial gates

Apply separate [Research, Engineering, and Editorial/Authority gates](references/research-ship-gates.md#2-independent-gates-phase-h) to ready output and required integrated scope. Reuse fresh Phase G checks and independent review for the portion they actually cover; run missing closure and fixes. Local research-only runs report results here. Unmet required gates block aggregate promotion without stopping other units.

## I–K. Aggregate branch, publication, and merge gates

- **I. Branch/PR readiness:** [reconcile target](references/research-ship-gates.md#3-branch-readiness--optional-pr-lifecycle-phase-i), require green checks and zero blockers, render `{RUN_DIR}/pr-body.md`. When authorized, reuse/open one GitHub PR and route feedback through `pr-feedback/SKILL.md`. Thread resolution grants no editorial/release authority. Local/non-GitHub repos continue to J.
- **J. Merge eligibility:** [`b3 guard merge-policy-check`](references/research-ship-gates.md#4-provider-neutral-merge-eligibility--post-merge-phases-jk) uses canonical trunk policy. Disabled → `PR_READY`; unverified provider/local-only → `LOCAL_ELIGIBLE_ONLY`; outage → `PROVIDER_UNAVAILABLE` (exit 2). Unmet policy/CI/freshness/clean-tree/independence → `MERGE_BLOCKED` (exit 1); only `MERGE_AUTHORIZED` (exit 0) advances.
- **K. Authorized merge:** on Phase J `MERGE_AUTHORIZED`, merge the authorized HEAD into the approved target. After the merge succeeds, run `merge-policy-check --post-merge`; require `POST_MERGE_VERIFIED` (exit 0). Reconcile source manifests and authority outputs. Report `MERGED_VERIFIED`, `PR_MERGED` if PR-backed, and keep runtime/deployment `NOT_VERIFIED` without separate proof.

## Continuous dispatch and acceptance

Use the [shared dispatcher](references/dispatch-naming.md) for critical-path ordering, role routing and compact packets; no nested subagents. Parent owns state, index, manifests, authority and mutations. Pass workers relevant index rows/read paths, stage and immutable dispatch identity. Use no dummy write paths for `SHARED_READ_ONLY`.
- On worker exit, first revalidate identity and affected inputs, then accept output and advance its stage. Whenever multiple candidates or active workers exist, use `b3 guard check-wave --partition` (`--wave-specs`, `--wave-reads`, `--active-specs`, `--active-reads`, `--verified-dirty-paths`, `--protected-paths`, `--ignore-dirty-paths`, `--check-dirty-scope`); only `admitted_tasks` (`wave|1|`) start. Reevaluate on exit without wave barriers. One ready unit with no peers keeps scope/dirty/commit guards.
- Use least-expensive safe isolation (`SHARED_READ_ONLY` → `SHARED_DISJOINT_WRITES` or `ISOLATED_WRITES` → `SEQUENTIAL`). `WAVE_CONFLICT`/`WAVE_SEQUENTIAL`/`malformed_wave_output` → safe sequential fallback; `WAVE_BASE_MISMATCH` → `BLOCKED`. Record `last_wave:`; continue independent eligible units if a peer fails.
