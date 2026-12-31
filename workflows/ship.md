# Ship lifecycle

```text
Preflight → Plan → continuous Scope/Build/Verify/Review/Commit → Finalize
```

Links: [impl](feature-implementation.md), [resume](references/ship-resume.md), [dispatch](references/dispatch-naming.md), [routing](references/context-routing.md); `b3 guard`.

## Roots & hosts

- **Use:** full run, `resume [<run_id>]`, `status [<run_id>|--all]` (`precedence.md` overrides standalone stops).
- **Roots:** `PRODUCT_ROOT`=git root; `B3_HOME` (`B3_HOME` env, `.b3/home`, host fallback, or this repo; `BLOCKED` if missing); never copy `skills/`.

## State & git policy

`{RUN_DIR}`=`resolve-run` ([tpl](references/ship-templates.md)); `current/<wt-key>`→`{RUN_DIR}/` (`prune` keeps 10 `PASS`).
1. Track `.b3/home`; ignore `.b3/config.toml` (`pr-feedback` state in `<git-common-dir>/b3/pr-feedback/`). Never `git add -A`, `.`, `.b3*`; commit via `b3 guard precommit`.
2. **Thin Parent:** 1L `Approach` post-commit; red/`>35L` logs→`{RUN_DIR}/logs/`.

## Input & Preflight

1. `status [<run_id>|--all]`→`list-runs`/`run-check --include-worktrees` (0 edits); empty+no checkpoint→`BLOCKED`.
2. `resume [<run_id>]` or bare `/b3-ship` (`run_status!=PASS`)→**Scenario C** ([resume](references/ship-resume.md); verify before `--set-current`).
3. `new-run`. Record `initial_dirty_paths`; discover checks 1x. Verify failure: run `run_base_sha` checks (`baseline_status: PASS|FAIL(...)|NOT_RUN(verify_green)`). Reuse/write [master-plan.md](references/ship-templates.md). `>=M`/`>=MEDIUM`: `planning` + `specification-engineering` + `simplest-correct`; read-only `b3-planner` preferred for material gaps. `XS`/`S`+`LOW` can skip spec/planner. [Clarify](references/clarification-gate.md); block dirty overlap/unauthorized ops/unasked breaking changes.

## Execution

- **XS/S Low-Risk Fast Path:** Clear 1-task `XS`/`S`+`LOW`+`inline`, any `review.bugbot`, model/effort match, no §Scope.2 promotion, `final_review_required=false`. Skip optional clarify/routing/static-analysis; Scope→Build→Guard→Verify (`FULL` if needed) → [task ledger](../review-loop/spec.md#ledger-charge-accounting) preflight if needed → 1 `b3-reviewer` + Bugbot → Commit → Finalize.
- **Init:** `progress.md` w/ `plan_id` (`run_base_sha`, else `INCOMPLETE`); `plan-check` (optional `XS`/`S`+`LOW`, [dispatch](references/dispatch-naming.md)); `task_base`=`HEAD`→**Scope**.

### Scope (Just-in-Time planning + Gate)

Even with plan: [debugging](../skills/engineering/debugging/SKILL.md) for regressions, [refactoring](../skills/engineering/refactoring/SKILL.md) for equivalent behavior, [problem-solving](../skills/engineering/problem-solving/SKILL.md) for clear fixes. [Guidance rule](../rules/engineering-principles.md).
1. Establish scope/acceptance; reuse current targets/evidence. On `>=M`/`>=MEDIUM` or contract/state/authz work, record ACs, invariants, spec deltas, callers, failure modes, and unchanged-code interactions (`review-quality.md` §2). Record `files` vs `read_only_deps` (`watched_paths`), `reuse:` and `obsoletes:`.
2. **Depth:** `inline` in `progress.md` or `notes`/`detailed` in `approach/T00N.md`. promote even `XS`/`S`+`LOW` to `detailed` on API/contract/schema/auth/migration/concurrency/data-integrity/prod/new layer/subsystem/cache/custom algo or parser. Recheck gates after promotion.
3. **Selective Replanning:** mid-run delta→`defect` vs `intent-change` (replan in place if `Invariants` hold, else new run; `Ruling:` keeps version, else bump `version`+`plan_version` & `run-check --baseline-plan <prev>` per [resume](references/ship-resume.md) §3: revoke `readiness: draft`, `integration: pending`, & stale evidence, history=non-proof; block redispatch via `--active-specs` while old workers write `files`).
4. **Readiness:** `readiness: draft`→`ready` (`inspected`, `files`, `watched_paths`, `reuse`, `obsoletes`, `changes`, `verification`, `task_spec_fingerprint`+`approach_at_sha`=`HEAD`) — required on multi-task, resume/handoff, `notes`/`detailed`, or `>=MEDIUM`-risk (optional 1-task 1-turn `XS`/`S`+`LOW` `inline`; else `INCOMPLETE`).
5. **Pre-code Review (`detailed`, Ship canonical owner):** `SHARED_READ_ONLY` `design-only` (`b3-security-reviewer.md` auth/race/abuse, `b3-architecture-reviewer.md` boundaries/coupling/state ownership/concurrency or disproportionate arch/algo complexity); flaw→`readiness: draft`.

### Build (Waves & Modes) & Verify

- **Build:** Apply `problem-solving` Build (`build-method.md` on consequential work) inline & in admitted workers. Parent routes ([dispatch](references/dispatch-naming.md)); workers reuse brief, report drift; inline uses shared fast-path for model and effort; 0 nested agents. On `>=2` ready/active: `run-check` + `check-wave --partition` (`--active-specs`,`--active-reads`,`--verified-dirty-paths`). Dispatch `admitted_tasks` (`SHARED_READ_ONLY`|`SHARED_DISJOINT_WRITES`|`ISOLATED_WRITES`|`SEQUENTIAL`); recheck `deferred_tasks`. `run-dispatch --action record` before active; Save `impl_agent`, `dispatch_plan_version`, `dispatch_fingerprint`, `run_id`, `attempt_id`, `mode`, `worker_root`, `integration`, `last_wave:`; `--packet <T00N>`. Keep `(impl_agent, dispatch_plan_version, dispatch_fingerprint)` immutable; forward `B3_RUN_ID=<id>`+`--attempt-id <id>`→`verify-run`, `--run-id <id> --accept-result <kv>`, `--run-id <id> --action exit --attempt-id <id> --host-confirmed`.
- **Verify (`REUSE|LOCAL|BATCH|FULL`, [L1-L5](references/static-analysis.md)):** check `review-inventory`/`diff-scope` before accepting (`--prev-sha` deltas; `--expected-scope full` on `recommended_verify_scope=full` independently of size/risk). Verify incrementally (`LOCAL`: `verify-run`→`{RUN_DIR}/evidence/T00N.verify`, `--relevant-paths`, `--reuse-from auto|<csv>`; pass `--required-case` + `--test-results-format`/`--test-results-file` or `B3_VERIFY_RESULTS_PATH` if `required_cases:` set) + `pending_shared_checks`. On `>=M`/`>=MEDIUM`, run `problem-solving/references/implementation-convergence.md` before Review. Parent runs `BATCH` without delaying commits & `FULL` (`--scope full`, `ALL`—or `.,.b3/config.toml` if config-dependent) on `recommended_verify_scope=full`/unproven closure/cross-boundary/`CRITICAL`/manifest/config/contract/CI; skip immediate `verify-check` after `verify-run` `0` w/ 0 edits.

### Review (Guard → Reviewer → Fix) & Commit

1. **Guard:** Reuse guard per static-analysis §6 input proof; else review-inventory known L+/req ledger, diff-scope otherwise (--base-sha {task_base}). Require `mechanical-check` (`--allowed-paths`, `--worker-bases`, `--protected-paths`, `--obsoletes`) + `symbol-check` (refactors). `exit 2` blocks; pass `exit 0` `MECHANICAL_ADVISORY`/`SYMBOL_ADVISORY`+lint to Reviewer.
2. **Reviewer & Fix:** [Task ledger](../review-loop/spec.md#ledger-charge-accounting) if needed: preflight; 1L `context_hint:`. `inline`+`XS`/`S`+`LOW` gets one fresh `b3-reviewer.md`; escalate confirmed blockers. Else use [review-loop](../review-loop/strategy.md). `off` skips all Bugbot work. Parent `auto`/`required`: [convergence §5](../review-loop/convergence.md#5-optional-bugbot-integration-dispatch--cross-stage-reuse). `SINGLE_AGENT_LIMIT` blocks `PASS` on `HIGH`/`CRITICAL`.
3. **Commit:** commit verified, reviewed units at earliest safe opportunity (`ISOLATED_WRITES` when independent commits boost throughput; wait in shared WT while peer writers run via `output_ready`+`--verified-dirty-paths`; set `integrated` first in isolated WTs). Needs ACs, 0 blockers, & `precommit --require-verify-receipt ... --expected-cmd <cmd> --relevant-paths <csv>` (+ `--required-case` when set). Commit 1x (no `--no-verify`/amend/reset), record SHA+`completed`, collapse `T00N`, run `check-freshness`; parallel waves run post-integration verify+cross-unit review.

## Finalize & Outcomes

All required tasks `completed`:
1. Cumulative `review-loop` (`{run_base_sha}..HEAD`, excl. `initial_dirty_paths`) with fresh anti-anchored final review (`review-quality.md` §7) on `final_review_required=true`, `>=2` tasks/edits, repeated classes, fix edits, or late defects. Require [committed ledger](../review-loop/spec.md#ledger-charge-accounting) (`{RUN_DIR}/review-loop/final/ledger.md`) on effective `HIGH`/`CRITICAL`, `L+`, `final_review_required=true`, `bugbot=required`, or existing ledger; require `--behavioral-coverage` (+ `--final-review-status REVIEWED`+`INDEPENDENT` on `final_review_required=true`) on effective `HIGH`/`CRITICAL`, `L+`, or `final_review_required=true`. 1-task required cumulative ledger: fresh `INDEPENDENT` evidence; reuse only proven unchanged `HEAD`. Keep `<=M` `LOW`/`MEDIUM` (`final_review_required=false`, `bugbot!=required`) ledger-free; skip unchanged verified work. Fixes need `verify-run`+`precommit`.
2. Post-commit, on `auto`/`required` reconcile stale Bugbot on clean `HEAD` (`convergence.md` §5), even 1 task; `required` blocks without fresh full-target evidence.
3. Verify `AC1..ACn` (`M:N`) via `run-check --include-worktrees`, full checks vs `baseline_status` (`verify-check --relevant-paths ALL --expected-scope full` or `verify-run --scope full --reuse-from <csv>`, `.,.b3/config.toml` if needed), + `git log --oneline {run_base_sha}..HEAD`.
4. Unignored run-dirty files block `PASS` (`INCOMPLETE`). Set `run_status` (`PASS`|`FAIL`|`INCOMPLETE`|`BLOCKED`); report `last_wave:`, ACs, SHAs, checks, review, gaps, `{RUN_DIR}/pr-body.md` ([pr-template](references/pr-template.md), summary≠authority); PR: `pr-feedback/SKILL.md`.
