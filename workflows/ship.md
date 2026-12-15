# Ship lifecycle

End-to-end verified delivery.

```text
Preflight → Plan → continuous Scope/Build/Verify/Review/Commit → Finalize
```

Links: [impl](feature-implementation.md), [loop](../review-loop/strategy.md), [tpl](references/ship-templates.md), [resume](references/ship-resume.md), [dispatch](references/dispatch-naming.md), [routing](references/context-routing.md), [static](references/static-analysis.md), `b3 guard`.

## Roots & hosts

- **Use:** full run, `resume [<run_id>]`, `status [<run_id>|--all]` (not 1-step); overrides `planning`/`problem-solving` stops (`precedence.md`).
- **Roots:** `PRODUCT_ROOT`=git root; `B3_HOME` per `AGENTS.md` #6 (`BLOCKED` if missing); state/commits in `PRODUCT_ROOT` (0 `skills/` copy).

## State & git policy

`{RUN_DIR}`=`resolve-run` (`~/.b3/state/<repo-key>/ship/runs/<id>/`|`B3_STATE_DIR`; [tpl](references/ship-templates.md)); `current/<wt-key>`→`{RUN_DIR}/` (`prune` keeps 10 `PASS`).
1. Track `.b3/home`; ignore `.b3/config.toml`, `.b3/pr-feedback/`.
2. Never `git add -A`, `.`, `.b3*`; run `b3 guard precommit`.
3. **Thin Parent:** 1L `Approach` post-commit; read diffs/contracts; red/`>35L` logs→`{RUN_DIR}/logs/`.

## Input & Preflight

1. `status [<run_id>|--all]` → `list-runs` / `run-check --include-worktrees` (0 edits).
2. `resume [<run_id>]` or bare `/b3-ship` (`run_status != PASS`) → **Scenario C** ([resume](references/ship-resume.md); verify before `--set-current`).
3. Empty+no checkpoint → ask (`BLOCKED`).
4. Input → `new-run` (`current/<wt-key>`), then **Scenario B** (plan) or **A** (`debugging`/`refactoring`).

### Scenario A/B (Preflight & Plan)

1. Restate request + current/desired (`reuse:`).
2. **Preflight:** record `initial_dirty_paths`+Parent-once static (`build`/`typecheck`/`lint`/`test`); `run_base_sha` baseline on `Verify` fail only (`baseline_status`: `PASS`|`FAIL(...)`|`NOT_RUN(verify_green)`).
3. **Plan:** `{RUN_DIR}/master-plan.md` ([tpl](references/ship-templates.md); `planning`+`specification-engineering` on `>=M`/`>=MEDIUM`-risk incl. `XS`/`S` `HIGH`/`CRITICAL`+`simplest-correct`; skip spec on clear `XS`/`S`+`LOW`): 3–5 `Invariants`, `AC1..ACn` (`M:N`), contracts, `T001` hotspots, vertical/contract-first splits (`>~800L`/`>=2` areas). Scenario B keeps intent, Git-proves `completed`, 1x plan.
4. [clarification](references/clarification-gate.md) (Parent-only, isolate ambiguity); `BLOCKED` on blocking ambiguity, dirty overlap, external ops (push/merge/deploy/reset/secrets/prod), unasked breaking; `detailed`=§Scope.2.

## Execution

Init `progress.md` w/ `plan_id` (`run_base_sha`, else `INCOMPLETE`). Run `plan-check` (optional `XS`/`S`+`LOW`) for DAG/refs/ready (`depends_on` `output_ready` shared, `integrated` isolated; [dispatch](references/dispatch-naming.md)); `task_base`=`HEAD`, run **Scope**.

### Scope (Just-in-Time planning + Gate)

Skip `planning`; use `problem-solving/SKILL.md`:
1. Inspect targets/callers/contracts/schema/tests (`routing`/`context-cache` on demand); split `files` vs `read_only_deps` (`watched_paths`=both); set `reuse:` (`existing→stdlib→native→custom`), `obsoletes:` (`none`; delete-first).
2. **Depth:** `inline` (`progress.md`), `notes` (`approach/T00N.md`), `detailed` (risk/complexity-only; promote even `XS`/`S`+`LOW` on API/contract/schema/auth/migration/concurrency/data-integrity/prod/new layer/subsystem/cache/custom algo or parser; `failure_matrix:`, `write_paths:` `>=2` stores+inv, `io_budget:` loops).
3. **Refinement & Selective Replanning:** >1 commit/mid-run delta → `defect` vs `intent-change` (replan in place if intent/`Invariants` hold; new run if material break/most deps invalidated/rework > clean run; ask genuine choices). `Ruling:` keeps version; else bump `version`+`plan_version` (`plan_id` fixed), log `Plan changes`, split `T00N`, retarget `depends_on`, & run `b3 guard run-check --baseline-plan <prev>` ([resume](references/ship-resume.md) §3: revoke `readiness: draft`, `integration: pending`, & stale verify/review before use, history=non-proof; reject late results, block redispatch via `--active-specs` while old workers write `files`, accept unaffected workers).
4. **Readiness Gate:** `readiness: draft`→`ready` (`inspected`, `files`/new-file, `watched_paths`, `reuse`, `obsoletes`, `changes`, `verification`, `b3 guard fingerprint`→`task_spec_fingerprint`+`approach_at_sha`=`HEAD`) — required on multi-task, resume/handoff, `notes`/`detailed`, or `>=MEDIUM`-risk (optional 1-task 1-turn `XS`/`S`+`LOW` `inline`; else `INCOMPLETE`).
5. **Pre-code Review (`detailed`, Ship canonical owner):** `SHARED_READ_ONLY` `design-only` (`dispatch-naming.md`): `b3-security-reviewer.md` (auth/untrusted/race/abuse), `b3-architecture-reviewer.md` (boundaries/coupling/state ownership/concurrency or disproportionate arch/algo complexity: layers/caches/custom algos); `CONFIRMED` flaw → `readiness: draft`, re-run Gate.

### Build (Continuous Waves & Modes) & Verify

- **Build:** route via `b3 config get --route` ([dispatch](references/dispatch-naming.md); 1-task `XS`+`LOW`+`inline` follows the shared fast-path for model and effort; 0 nested agents). On `>=2` ready/active run `check-wave --partition` (`--active-specs`, `--active-reads`, `--verified-dirty-paths` via `run-check`): run `admitted_tasks` (`<=slots`), queue `deferred_tasks` (`SHARED_READ_ONLY`|`SHARED_DISJOINT_WRITES`|`ISOLATED_WRITES`+`check-worktree --require-isolated`|`SEQUENTIAL`; malformed→`malformed_wave_output`/`BLOCKED`; 1-task keeps guards). Save `impl_agent`, `dispatch_plan_version`, `dispatch_fingerprint`, `mode`, `worker_root`, `integration`, `last_wave:` + `run-dispatch --action record`; pass `run-check --packet <T00N>` (`Context Packet` sends `task_spec_fingerprint`; reconciled `plan_version`≠dispatch); keep `(impl_agent, dispatch_plan_version, dispatch_fingerprint)` immutable until `run-check --accept-result`, then close via `run-dispatch --action exit --host-confirmed`; re-check on exit.
- **Verify (`REUSE|LOCAL|BATCH|FULL`):** minimal edits (`problem-solving`+domain skill), delete `obsoletes`. Workers run `LOCAL` (`verify-run`→`{RUN_DIR}/evidence/T00N.verify`, `--relevant-paths`, `--reuse-from auto|<csv>`, red/`>35L`→`logs/`, no pipe mask), return receipts+`pending_shared_checks`. Parent runs `BATCH` (`verify-run --reuse-from auto|<csv>`/`verify-check`) safely without delaying commits & `FULL` (`--scope full`, `ALL`) on `recommended_verify_scope=full`/unproven closure/cross-boundary/`CRITICAL`/CI; skip immediate `verify-check` after `verify-run` `0` w/ 0 edits (`verify-check` on resume/unchanged/reuse); fix reds or check `run_base_sha`.

### Review (Guard → Reviewer → Fix) & Commit

1. **Guard (0 tok):** `diff-scope` (`--base-sha {task_base}`; fallback diff/untracked)+`mechanical-check` (`--base-sha`, `--allowed-paths`, `--worker-bases`, `--protected-paths`, `--obsoletes`, `dispatch-naming.md`)+`symbol-check` on refactors (never `HEAD~1`) → `strategy.md` Iter 1. Block `exit 2` (`MECHANICAL_FINDINGS`/`SYMBOL_FINDINGS` `dangling_refs`; `safety_hits`→`BLOCKED`; note proven FP; `UNVERIFIED_COMBINED_ONLY`≠proof); pass `exit 0` `MECHANICAL_ADVISORY`/`SYMBOL_ADVISORY`+lint to Reviewer.
2. **Reviewer & Fix:** 1L `context_hint:` (`context-routing.md`): `inline`+`XS`/`S`+`LOW` → 1 fresh `b3-reviewer.md` (escalate blocker); else [`../review-loop/strategy.md`](../review-loop/strategy.md) (`L`/`XL`/`XXL`+`hierarchical.md`; skip Iter-1 guards if unchanged; pre-Fix `snapshot`). `SINGLE_AGENT_LIMIT` blocks `PASS` on `HIGH`/`CRITICAL` (`INCOMPLETE`, no `auto_merge`).
3. **Commit:** commit each verified, reviewed unit at earliest safe opportunity (never wait for unrelated tasks; prefer `ISOLATED_WRITES` when independent commits boost throughput; no quotas/extra WTs/auto-push/merge). Needs ACs, 0 blockers, clean diff/residue + `precommit --require-verify-receipt {RUN_DIR}/evidence/<T00N|batch>.verify --expected-cmd <cmd> --relevant-paths <files+deps>`. **Never `git commit` in shared WT while peer `SHARED_DISJOINT_WRITES` workers run** (`output_ready`+`--verified-dirty-paths` until idle); in `ISOLATED_WRITES`, set `integrated` first w/o editing peer WTs. Commit 1x (no `--no-verify`/amend/reset), record SHA+`completed`, collapse `T00N`, run `check-freshness`; parallel waves run post-integration verify+cross-unit review.

## Finalize & Outcomes

All required tasks `completed`:
1. **Spec & coherence:** verify `Original requirements`+`Invariants`+`AC1..ACn` (`M:N`)->tasks/checks (0 drift) via `run-check --include-worktrees` (`check-worktree --health`); full checks vs `baseline_status` (`REUSE`: `verify-check --relevant-paths ALL --expected-scope full` or `verify-run --scope full --reuse-from <csv>`; `PASS`→`NOT_RUN(verify_green)`), `git log --oneline {run_base_sha}..HEAD`.
2. Cumulative `review-loop` on `{run_base_sha}..HEAD` (excl. `initial_dirty_paths`): **only** on `>=2` completed tasks/edits; reuse fresh receipts+`review-ledger` & scope to **Cross-Cutting** (`git diff --stat`, contracts, dupes, residue)+deltas (skip unchanged verified work); fixes require `verify-run`+`precommit --require-verify-receipt --expected-cmd <cmd> --relevant-paths <csv>`→1 `final` commit.
3. Unignored run-dirty files block `PASS` (`INCOMPLETE`). Set `run_status` (`PASS`|`FAIL`|`INCOMPLETE`|`BLOCKED`); report `last_wave:`, ACs, SHAs, checks, review, gaps, `{RUN_DIR}/pr-body.md` ([pr-template](references/pr-template.md)); PR: `pr-feedback/SKILL.md`.
