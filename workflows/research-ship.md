# Research Ship Autonomous Workflow

Research-first delivery with optional implementation via [Ship](ship.md). Product profiles supply domain policy.

## Invariants & modes

- `RESEARCHED != VERIFIED != IMPLEMENTED != RELEASED`; `PR_MERGED != RUNTIME_SERVED != DEPLOYED`; `TASK_VERIFIED != DEPENDENCY_OUTPUT_AVAILABLE`. Keep `research|engineering|editorial|release|merge|runtime|deployment` states distinct (`run-check --namespace research-ship`).
- Missing/stale evidence, Owner decision, tool fail, or unmet gate → `INCOMPLETE`/`FAIL`/`BLOCKED`, never `PASS`/`PR_READY`. Never invent sources, witnesses, approvals, or checks. Follow product policy literally, incl. authorized AI editorial review.
- `status [<run_id>|--all]`: read-only `b3 guard list-runs --namespace research-ship` / `run-check --namespace research-ship --include-worktrees`. `resume [<run_id>]`: [reconcile](references/research-ship-resume.md) and continue eligible units.
- `research-only`|`research+implement`|`research+governed-release`|`existing-plan`: initialize `{RUN_DIR}`. Local non-PR `research-only` stops after H and skips G/I–K.

## A. Preflight

Resolve `B3_HOME` (env → `.b3/home` → host fallback → repo), product root, Git common dir, branch/base, optional open PR & `.b3/{research-profile.md,policy.toml}`. Record initial dirty/protected paths & existing plans/evidence; preserve research, decisions, evidence. Run `b3 guard new-run --namespace research-ship --slug <slug>` + `resolve-run` (`~/.b3/state/<repo-key>/research-ship/runs/<id>/` or `B3_STATE_DIR`). Load [templates](references/research-ship-templates.md).
- Discover applicable native checks once by Parent ([static-analysis](references/static-analysis.md)). [Context routing](references/context-routing.md) is optional, for `repo-evidence` only.
- Missing home or owned dirty overlap blocks affected work. Require `check-worktree --expected-root <root> --require-isolated` for `ISOLATED_WRITES`; fall back sequential only if safe. Readers need no isolated WT.

## B. Plan by claim and output

Reuse valid plan & evidence (adaptive `b3-planner` when planning remains). Group claims with shared sources, rules, and output; split for ownership, evidence verification, or parallel progress. Map reqs → claims → units, source editions, & hard claim/unit edges w/ output stage. Validate cycles, refs, contracts, and stage prereqs via `b3 guard plan-check --plan-path {RUN_DIR}/research-plan.md --evidence-index {RUN_DIR}/evidence-index.md` before dispatch. Independent work/shared source creates no unit dep. Record owned/read paths, ACs and checks. Use the [guidance rule](../rules/engineering-principles.md) for brief depth and the shared dispatcher for inline eligibility. Parent owns shared artifacts & [isolates ambiguity](references/clarification-gate.md); continue eligible units.

## C–H. Advance each eligible unit

Stages are unit gates, not campaign barriers. Parent runs `b3 guard run-check --namespace research-ship` ([selective reconciliation](references/research-ship-resume.md#3-reconcile-effective-contracts-and-sources)) whenever inputs/sources change. A stage starts when its own predecessors and declared prerequisite outputs are current.

### C. Source discovery and provenance

Parent owns `evidence-index.md` & SHA-256 manifests. Check index first; assign unclaimed retrievals by source, reusing fresh exact edition/snapshot & citations. Register each source once (retrieval ref, local snapshot, digest, freshness). Parent writes `{RUN_DIR}/evidence/<group>.manifest` via `evidence-check --write-manifest` (allowed run/repo paths). Batch only matching refresh/failure/consumer boundaries; reuse 1 fresh manifest check across dependent units. Recheck changed/unproven inputs (local digest ≠ mutable upstream freshness).
- Classify `primary`|`secondary-scholarly`|`repo-evidence`|`prior-verified`|`unverified`|`conflicting`. `EVIDENCE_MISSING` → affected unit incomplete/blocked. Source availability unlocks D, never claims or unit integration.

### D. Claim analysis

Read exact sections & compare evidence (agreement, polarity, exceptions, school differences, conditions, terminology). Share source facts while analyzing claims independently. Keep contradictions/uncertainty visible (`UNRESOLVED`/`DISPUTED`); unsupported predicates cannot formalize.

### E. Independent evidence verification

Use fresh `SHARED_READ_ONLY` verifiers (`researcher != verifier`) per [gates §1](references/research-ship-gates.md#1-independent-source-verification-phase-e). Accept `VERIFIED`/`DISPUTED`/`INCOMPLETE` by claim and unit. Publish `output_ready` only for the verified artifact and declared stage; isolate disputed, stale or blocked output. `SINGLE_AGENT_LIMIT` blocks `PASS`/`VERIFIED`/`MERGE_AUTHORIZED` on `HIGH`/`CRITICAL` and auto-merge.

### F. Formalization and knowledge readiness

Choose `research-doc`|`structured-knowledge`|`executable-predicate`|`witness-fixture`|`internal-only`|`impl-spec`|`release-candidate`|`WITHHELD`|`BLOCKED`. Required authority pins and Owner decisions gate use. Keep `WITHHELD`/`internal-only` private.

### G. Implementation (skip in research-only)

Apply [Ship's execution gates](ship.md#execution) (incl. pre-review convergence) once F & required impl outputs are ready (incl. pre-review convergence; `review: N_A` for docs-only C/D per [gates §2](references/research-ship-gates.md#2-independent-gates-phase-h); apply `review-quality.md` to engineering diffs). Reuse discovery and receipts per Ship. Batch compatible verification without delaying commits. Commit each verified, reviewed unit at the earliest safe opportunity. Pass Parent's `{RUN_DIR}` to isolated verify workers (`in_progress`+`worker_root`, `--task-id <unit-id>`, `<unit-id>.` prefix). Use `output_ready`+`--verified-dirty-paths` for shared writes (never commit while peer shared writers run). Integrate isolated writes (`integrated`) before dependents w/o mutating peer WTs; run `mechanical-check --worker-bases`/`--worker-roots` when Parent HEAD advanced (`UNVERIFIED_COMBINED_ONLY`/`CALLER_ATTRIBUTED`≠strict worker proof).

### H. Technical verification and independent review / editorial gates

Apply separate [Research, Engineering, and Editorial/Authority gates](references/research-ship-gates.md#2-independent-gates-phase-h) to ready output and required integrated scope via `run-check --namespace research-ship --include-worktrees`. Reuse fresh Phase G checks & review (focus cumulative review on cross-cutting issues/deltas; never re-review unchanged verified units; optional `review.bugbot` & cross-stage reuse per [`convergence.md`](../review-loop/convergence.md) §5); run missing closure & fixes. Unmet required gates block aggregate promotion without stopping other units.

## I–K. Aggregate branch, publication, and merge gates

- **I. Branch/PR readiness:** verify clean/integrated state via `run-check --namespace research-ship --include-worktrees` and [reconcile target](references/research-ship-gates.md#3-branch-readiness--optional-pr-lifecycle-phase-i); require green checks & 0 blockers, render `{RUN_DIR}/pr-body.md`. When authorized, reuse/open one GitHub PR & route feedback via `pr-feedback/SKILL.md` (thread resolution grants no editorial/release authority). Local/non-GitHub repos continue to J.
- **J. Merge eligibility:** [`b3 guard merge-policy-check`](references/research-ship-gates.md#4-provider-neutral-merge-eligibility--post-merge-phases-jk) uses canonical trunk policy. Disabled → `PR_READY`; unverified provider/local-only → `LOCAL_ELIGIBLE_ONLY`; outage → `PROVIDER_UNAVAILABLE` (exit 2). Unmet policy/CI/freshness/clean-tree/independence → `MERGE_BLOCKED` (exit 1); only `MERGE_AUTHORIZED` (exit 0) advances.
- **K. Authorized merge:** on Phase J `MERGE_AUTHORIZED`, merge the authorized HEAD into the approved target. After the merge succeeds, run `merge-policy-check --post-merge`; require `POST_MERGE_VERIFIED` (exit 0). Reconcile source manifests and authority outputs. Report `MERGED_VERIFIED`, `PR_MERGED` if PR-backed, and keep runtime/deployment `NOT_VERIFIED` without separate proof.

## Continuous dispatch and acceptance

Use [dispatch-naming.md](references/dispatch-naming.md) for ordering, routing, capacity/recovery and packets; no nested agents. Parent owns state, index, manifests, authority and mutations. Record via `run-dispatch --namespace research-ship --action record --stage <A-K>` (`dispatches/*.dispatch`) before active; issue packets via `run-check --namespace research-ship --packet <U00N>` (stage, identity, reads; no dummy `SHARED_READ_ONLY` writes).
- On exit, run `run-check --namespace research-ship --accept-result <kv>` first, then `run-dispatch --namespace research-ship --action exit --host-confirmed` before advancing stage. On multiple candidates or active workers, run `check-wave --partition` (`--active-specs`, `--active-reads`, `--verified-dirty-paths`, `--check-dirty-scope`); only `admitted_tasks` start, `deferred_tasks` stay queued. Reevaluate on exit (no barriers); 1 unit keeps scope/dirty/commit guards.
- Least-expensive safe mode (`SHARED_READ_ONLY` → `SHARED_DISJOINT_WRITES`/`ISOLATED_WRITES` → `SEQUENTIAL`). Conflict-only exit 2: fresh singleton fallback (`sequential_fallback_task`) per [dispatch-naming.md](references/dispatch-naming.md); `DISPATCH_CAPACITY_EXHAUSTED` waits, `DISPATCH_RECOVERY_REQUIRED` reconciles, other errors (incl. `WAVE_BASE_MISMATCH`) block. Record `last_wave:`; continue independent units on peer failure.
