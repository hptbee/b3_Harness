# Ship lifecycle

```text
Preflight → Plan → continuous Scope/Build/Verify/Review/Commit → Finalize
```

Links: [impl](feature-implementation.md), [loop](../review-loop/strategy.md), [tpl](references/ship-templates.md), [resume](references/ship-resume.md), [dispatch](references/dispatch-naming.md), [routing](references/context-routing.md), [static](references/static-analysis.md), `b3 guard`.

## Roots & hosts

- **Use:** full run, `resume [<run_id>]`, `status [<run_id>|--all]` (`precedence.md` overrides standalone stops).
- **Roots:** `PRODUCT_ROOT`=git root; `B3_HOME` (`B3_HOME` env, `.b3/home`, host fallback, or this repo; `BLOCKED` if missing); never copy `skills/`.

## State & git policy

`{RUN_DIR}`=`resolve-run` ([tpl](references/ship-templates.md)); `current/<wt-key>`→`{RUN_DIR}/` (`prune` keeps 10 `PASS`).
1. Track `.b3/home`; ignore `.b3/config.toml` (`pr-feedback` state lives under `<git-common-dir>/b3/pr-feedback/`). Never `git add -A`, `.`, `.b3*`; commit via `b3 guard precommit`.
2. **Thin Parent:** 1L `Approach` post-commit; red/`>35L` logs→`{RUN_DIR}/logs/`.

## Input & Preflight

1. `status [<run_id>|--all]`→`list-runs`/`run-check --include-worktrees` (0 edits); empty+no checkpoint→`BLOCKED`.
2. `resume [<run_id>]` or bare `/b3-ship` (`run_status!=PASS`)→**Scenario C** ([resume](references/ship-resume.md); verify before `--set-current`).
3. Input→`new-run`. Record `initial_dirty_paths`; discover checks once. Run the `run_base_sha` baseline on verification failure (`baseline_status: PASS|FAIL(...)|NOT_RUN(verify_green)`). Reuse or write [master-plan.md](references/ship-templates.md). Apply `planning` + `specification-engineering` + `simplest-correct` on `>=M`/`>=MEDIUM` risk (prefer read-only `b3-planner` via `planning` route when substantial planning/ambiguity remains; one authoritative plan). Clear `XS`/`S`+`LOW` skips a separate spec/planner. [Clarify](references/clarification-gate.md) material gaps; block owned dirty overlap, unauthorized external ops and unasked breaking changes.

## Execution

- **XS/S Low-Risk Fast Path:** Clear 1-task `XS`/`S`+`LOW`+`inline`, any `review.bugbot`, compatible model and effort, no §Scope.2 promotion. Skip optional clarification, context routing and static analysis. Run Scope → Build → Guard → Verify (full when Verify requires it) → one `b3-reviewer` with the Bugbot gate below → Commit → Finalize.
- **Init:** `progress.md` w/ `plan_id` (`run_base_sha`, else `INCOMPLETE`); `plan-check` (optional `XS`/`S`+`LOW`, [dispatch](references/dispatch-naming.md)); `task_base`=`HEAD`→**Scope**.

### Scope (Just-in-Time planning + Gate)

Choose a method even with a supplied plan. For unknown bugs or regressions, diagnose with [debugging](../skills/engineering/debugging/SKILL.md). For behavior-preserving changes, use [refactoring](../skills/engineering/refactoring/SKILL.md) to characterize behavior and verify consumers before destructive edits. Clear implementation uses [problem-solving](../skills/engineering/problem-solving/SKILL.md). Use these methods within Ship's gates and the [guidance rule](../rules/engineering-principles.md).
1. Establish scope and acceptance evidence. Reuse known targets and current evidence. On `>=M`/`>=MEDIUM` or contract/state/authz work, record ACs, invariants, spec deltas, callers, failure modes, and unchanged-code interactions (`review-quality.md` §2). Record `files` vs `read_only_deps` (`watched_paths`), `reuse:` and `obsoletes:`.
2. **Depth:** `inline` in `progress.md` or `notes`/`detailed` in `approach/T00N.md`. promote even `XS`/`S`+`LOW` to `detailed` on API/contract/schema/auth/migration/concurrency/data-integrity/prod/new layer/subsystem/cache/custom algo or parser. Recheck gates after promotion.
3. **Selective Replanning:** mid-run delta→`defect` vs `intent-change` (replan in place if `Invariants` hold, else new run; `Ruling:` keeps version, else bump `version`+`plan_version` & `run-check --baseline-plan <prev>` per [resume](references/ship-resume.md) §3: revoke `readiness: draft`, `integration: pending`, & stale evidence, history=non-proof; block redispatch via `--active-specs` while old workers write `files`).
4. **Readiness Gate:** `readiness: draft`→`ready` (`inspected`, `files`, `watched_paths`, `reuse`, `obsoletes`, `changes`, `verification`, `task_spec_fingerprint`+`approach_at_sha`=`HEAD`) — required on multi-task, resume/handoff, `notes`/`detailed`, or `>=MEDIUM`-risk (optional 1-task 1-turn `XS`/`S`+`LOW` `inline`; else `INCOMPLETE`).
5. **Pre-code Review (`detailed`, Ship canonical owner):** `SHARED_READ_ONLY` `design-only` (`b3-security-reviewer.md` auth/race/abuse, `b3-architecture-reviewer.md` boundaries/coupling/state ownership/concurrency or disproportionate arch/algo complexity); flaw→`readiness: draft`.

### Build (Continuous Waves & Modes) & Verify

- **Build:** `b3 config get --route` ([dispatch](references/dispatch-naming.md); inline work uses the shared fast-path for model and effort; 0 nested agents). On `>=2` ready/active, use `run-check` state and `check-wave --partition` (`--active-specs`, `--active-reads`, `--verified-dirty-paths`). Dispatch only `admitted_tasks` (`SHARED_READ_ONLY`|`SHARED_DISJOINT_WRITES`|`ISOLATED_WRITES`|`SEQUENTIAL`) and reconsider `deferred_tasks` after relevant state changes. Use `run-dispatch --action record` before marking work active. Save `impl_agent`, `dispatch_plan_version`, `dispatch_fingerprint`, `mode`, `worker_root`, `integration`, `last_wave:`; pass `run-check --packet <T00N>`; keep `(impl_agent, dispatch_plan_version, dispatch_fingerprint)` immutable until `--accept-result` + `--action exit --host-confirmed`.
- **Verify (`REUSE|LOCAL|BATCH|FULL`):** check matching `review-inventory` or `diff-scope` before accepting verification receipts (`--prev-sha` for deltas; `--expected-scope full` on `recommended_verify_scope=full` independently of size/risk). Build/verify incrementally per behavior (`LOCAL`: `verify-run`→`{RUN_DIR}/evidence/T00N.verify`, `--relevant-paths`, `--reuse-from auto|<csv>`), returning receipts+`pending_shared_checks`. On `>=M`/`>=MEDIUM`, run pre-review convergence (`problem-solving/references/implementation-convergence.md`: `MISSING|PARTIAL|CONTRADICTS|UNREQUESTED|UNVERIFIED`, incl. cross-task wiring) before Review. Parent runs `BATCH` without delaying commits & `FULL` (`--scope full`, `ALL`—or `--relevant-paths .,.b3/config.toml` when `.b3/config.toml`-dependent) on `recommended_verify_scope=full`/unproven closure/cross-boundary/`CRITICAL`/manifest/config/contract/CI; skip immediate `verify-check` after `verify-run` `0` w/ 0 edits.

### Review (Guard → Reviewer → Fix) & Commit

1. **Guard:** Reuse `diff-scope` or `review-inventory` for matching base, tree, scope and options. Otherwise run `diff-scope --base-sha {task_base}`. Require `mechanical-check` (`--allowed-paths`, `--worker-bases`, `--protected-paths`, `--obsoletes`) + `symbol-check` (refactors). `exit 2` blocks; pass `exit 0` `MECHANICAL_ADVISORY`/`SYMBOL_ADVISORY`+lint to Reviewer.
2. **Reviewer & Fix:** 1L `context_hint:`. `inline`+`XS`/`S`+`LOW` gets one fresh `b3-reviewer.md`; escalate confirmed blockers. Otherwise use [review-loop](../review-loop/strategy.md). `off` skips all Bugbot work. On `auto`/`required` the parent applies [convergence §5](../review-loop/convergence.md#5-optional-bugbot-integration-dispatch--cross-stage-reuse). `SINGLE_AGENT_LIMIT` blocks `PASS` on `HIGH`/`CRITICAL`.
3. **Commit:** commit each verified, reviewed unit at earliest safe opportunity (`ISOLATED_WRITES` when independent commits boost throughput; wait in shared WT while peer writers run via `output_ready`+`--verified-dirty-paths`; set `integrated` first in isolated WTs). Needs ACs, 0 blockers, & `precommit --require-verify-receipt ... --expected-cmd <cmd> --relevant-paths <csv>`. Commit 1x (no `--no-verify`/amend/reset), record SHA+`completed`, collapse `T00N`, run `check-freshness`; parallel waves run post-integration verify+cross-unit review.

## Finalize & Outcomes

All required tasks `completed`:
1. Cumulative `review-loop` (`{run_base_sha}..HEAD`, excl. `initial_dirty_paths`) with fresh anti-anchored final review (`review-quality.md` §7) when `final_review_required=true` (incl. 1-task `HIGH`/`CRITICAL`), `>=2` tasks/edits, repeated classes, fix-induced edits, or late defects. Require `{RUN_DIR}/review-loop/final/ledger.md` on effective `HIGH`/`CRITICAL`, `L+`, `final_review_required=true`, `bugbot=required`, or existing ledger; require `--behavioral-coverage` (plus `--final-review-status REVIEWED`+`INDEPENDENT` when `final_review_required=true`) on effective `HIGH`/`CRITICAL`, `L+`, or `final_review_required=true`. Keep `<=M` `LOW`/`MEDIUM` (`final_review_required=false`, `bugbot!=required`) ledger-free; reuse fresh `INDEPENDENT` coverage; skip unchanged verified work. Fixes need `verify-run`+`precommit`.
2. After all commits, on `auto`/`required` reconcile stale Bugbot evidence on clean `HEAD` per `convergence.md` §5, even for one task. Reuse fresh results. `required` blocks delivery without a fresh full-target result.
3. Verify `AC1..ACn` (`M:N`) via `run-check --include-worktrees`, full checks vs `baseline_status` (`REUSE`: `verify-check --relevant-paths ALL --expected-scope full` or `verify-run --scope full --reuse-from <csv>`, passing `--relevant-paths .,.b3/config.toml` when `.b3/config.toml`-dependent), and `git log --oneline {run_base_sha}..HEAD`.
4. Unignored run-dirty files block `PASS` (`INCOMPLETE`). Set `run_status` (`PASS`|`FAIL`|`INCOMPLETE`|`BLOCKED`); report `last_wave:`, ACs, SHAs, checks, review, gaps, `{RUN_DIR}/pr-body.md` ([pr-template](references/pr-template.md)); PR: `pr-feedback/SKILL.md`.
