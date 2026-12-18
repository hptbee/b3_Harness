# Ship lifecycle

End-to-end verified delivery.

```text
Preflight → Plan → continuous Scope/Build/Verify/Review/Commit → Finalize
```

Links: [impl](feature-implementation.md), [loop](../review-loop/strategy.md), [tpl](references/ship-templates.md), [resume](references/ship-resume.md), [dispatch](references/dispatch-naming.md), [routing](references/context-routing.md), [static](references/static-analysis.md), `b3 guard`.

## Roots & hosts

- **Use:** full run, `resume [<run_id>]`, `status [<run_id>|--all]` (`precedence.md` overrides standalone stops).
- **Roots:** `PRODUCT_ROOT`=git root; `B3_HOME` (`B3_HOME` env, `.b3/home`, host fallback, or this repo; `BLOCKED` if missing); never copy `skills/`.

## State & git policy

`{RUN_DIR}`=`resolve-run` ([tpl](references/ship-templates.md)); `current/<wt-key>`→`{RUN_DIR}/` (`prune` keeps 10 `PASS`).
1. Track `.b3/home`; ignore `.b3/config.toml`, `.b3/pr-feedback/`. Never `git add -A`, `.`, `.b3*`; commit via `b3 guard precommit`.
2. **Thin Parent:** 1L `Approach` post-commit; read diffs/contracts; red/`>35L` logs→`{RUN_DIR}/logs/`.

## Input & Preflight

1. `status [<run_id>|--all]`→`list-runs`/`run-check --include-worktrees` (0 edits); empty+no checkpoint→`BLOCKED`.
2. `resume [<run_id>]` or bare `/b3-ship` (`run_status!=PASS`)→**Scenario C** ([resume](references/ship-resume.md); verify before `--set-current`).
3. Input→`new-run`, then **Scenario B** (plan) or **A** (`debugging`/`refactoring`): restate request (`reuse:`), record `initial_dirty_paths`+Parent-once static checks (`run_base_sha` baseline on `Verify` fail only; `baseline_status`: `PASS|FAIL(...)|NOT_RUN(verify_green)`), write `{RUN_DIR}/master-plan.md` ([tpl](references/ship-templates.md); `planning`+`specification-engineering` on `>=M`/`>=MEDIUM`-risk incl. `XS`/`S` `HIGH`/`CRITICAL`+`simplest-correct`; skip spec on clear `XS`/`S`+`LOW`): 3–5 `Invariants`, `AC1..ACn` (`M:N`), contracts, `T001` hotspots, vertical splits. Apply [clarification](references/clarification-gate.md) on ambiguity; `BLOCKED` on blocking gaps, dirty overlap, external ops, or unasked breaking.

## Execution

- **XS/S Low-Risk Fast Path:** On 1-task clear `XS`/`S`+`LOW`+`inline` (any `review.bugbot`: `off` skips `convergence.md` w/ 0 overhead, `auto`/`required` loads [`convergence.md`](../review-loop/convergence.md) §5 on demand; no §Scope.2 risk promotion), skip `clarification-gate.md`, `dispatch-naming.md`, `context-routing.md`, & `static-analysis.md`; run `Scope → Build → Guard (diff-scope+mechanical-check) → Verify (FULL if recommended_verify_scope=full/unproven closure/manifest/config/contract/CI/cross-boundary independently of XS/S+LOW, else LOCAL scoped) → 1 b3-reviewer.md (+parent-owned native Bugbot per review.bugbot) → Commit → Finalize`.
- **Init:** `progress.md` w/ `plan_id` (`run_base_sha`, else `INCOMPLETE`); `plan-check` (optional `XS`/`S`+`LOW`, [dispatch](references/dispatch-naming.md)); `task_base`=`HEAD`→**Scope**.

### Scope (Just-in-Time planning + Gate)

Skip `planning`; follow `problem-solving/SKILL.md`:
1. Inspect targets/callers/contracts/tests (`routing`/`context-cache` on demand); split `files` vs `read_only_deps` (`watched_paths`); set `reuse:` & `obsoletes:`.
2. **Depth:** `inline` (`progress.md`), `notes` (`approach/T00N.md`), `detailed` (risk/complexity-only; promote even `XS`/`S`+`LOW` on API/contract/schema/auth/migration/concurrency/data-integrity/prod/new layer/subsystem/cache/custom algo or parser; `failure_matrix:`, `write_paths:`, `io_budget:`).
3. **Selective Replanning:** mid-run delta→`defect` vs `intent-change` (replan in place if `Invariants` hold, else new run; `Ruling:` keeps version, else bump `version`+`plan_version` & `run-check --baseline-plan <prev>` per [resume](references/ship-resume.md) §3: revoke `readiness: draft`, `integration: pending`, & stale evidence, history=non-proof; block redispatch via `--active-specs` while old workers write `files`).
4. **Readiness Gate:** `readiness: draft`→`ready` (`inspected`, `files`, `watched_paths`, `reuse`, `obsoletes`, `changes`, `verification`, `task_spec_fingerprint`+`approach_at_sha`=`HEAD`) — required on multi-task, resume/handoff, `notes`/`detailed`, or `>=MEDIUM`-risk (optional 1-task 1-turn `XS`/`S`+`LOW` `inline`; else `INCOMPLETE`).
5. **Pre-code Review (`detailed`, Ship canonical owner):** `SHARED_READ_ONLY` `design-only` (`b3-security-reviewer.md` auth/race/abuse, `b3-architecture-reviewer.md` boundaries/coupling/state ownership/concurrency or disproportionate arch/algo complexity); flaw→`readiness: draft`.

### Build (Continuous Waves & Modes) & Verify

- **Build:** `b3 config get --route` ([dispatch](references/dispatch-naming.md); 1-task `XS`+`LOW`+`inline` uses the shared fast-path for model and effort; 0 nested agents). On `>=2` ready/active run `check-wave --partition` (`--active-specs`, `--active-reads`, `--verified-dirty-paths` via `run-check`) to dispatch `admitted_tasks` (`SHARED_READ_ONLY`|`SHARED_DISJOINT_WRITES`|`ISOLATED_WRITES`|`SEQUENTIAL`) & queue `deferred_tasks`. Save `impl_agent`, `dispatch_plan_version`, `dispatch_fingerprint`, `mode`, `worker_root`, `integration`, `last_wave:` + `run-dispatch --action record`; pass `run-check --packet <T00N>`; keep `(impl_agent, dispatch_plan_version, dispatch_fingerprint)` immutable until `--accept-result` + `--action exit --host-confirmed`.
- **Verify (`REUSE|LOCAL|BATCH|FULL`):** run `diff-scope` before accepting verification receipts (`--expected-scope full` on `recommended_verify_scope=full` independently of size/risk). Workers run `LOCAL` (`verify-run`→`{RUN_DIR}/evidence/T00N.verify`, `--relevant-paths`, `--reuse-from auto|<csv>`), returning receipts+`pending_shared_checks`. Parent runs `BATCH` without delaying commits & `FULL` (`--scope full`, `ALL`—or `--relevant-paths .,.b3/config.toml` when `.b3/config.toml`-dependent) on `recommended_verify_scope=full`/unproven closure/cross-boundary/`CRITICAL`/manifest/config/contract/CI; skip immediate `verify-check` after `verify-run` `0` w/ 0 edits.

### Review (Guard → Reviewer → Fix) & Commit

1. **Guard (0 tok):** `diff-scope --base-sha {task_base}` + `mechanical-check` (`--allowed-paths`, `--worker-bases`, `--protected-paths`, `--obsoletes`) + `symbol-check` (refactors). `exit 2` blocks; pass `exit 0` `MECHANICAL_ADVISORY`/`SYMBOL_ADVISORY`+lint to Reviewer.
2. **Reviewer & Fix:** 1L `context_hint:`: `inline`+`XS`/`S`+`LOW`→1 fresh `b3-reviewer.md` (+optional parent-owned native Bugbot via `convergence.md` §5 on `auto`/`required`; pre-commit Bugbot stales on commit→reconcile on clean `HEAD` in Finalize; escalate blocker); else [`../review-loop/strategy.md`](../review-loop/strategy.md) (`convergence.md` for `S0`/Bugbot). `SINGLE_AGENT_LIMIT` blocks `PASS` on `HIGH`/`CRITICAL`.
3. **Commit:** commit each verified, reviewed unit at earliest safe opportunity (`ISOLATED_WRITES` when independent commits boost throughput; wait in shared WT while peer writers run via `output_ready`+`--verified-dirty-paths`; set `integrated` first in isolated WTs). Needs ACs, 0 blockers, & `precommit --require-verify-receipt ... --expected-cmd <cmd> --relevant-paths <csv>`. Commit 1x (no `--no-verify`/amend/reset), record SHA+`completed`, collapse `T00N`, run `check-freshness`; parallel waves run post-integration verify+cross-unit review.

## Finalize & Outcomes

All required tasks `completed`:
1. Verify `AC1..ACn` (`M:N`) via `run-check --include-worktrees`, full checks vs `baseline_status` (`REUSE`: `verify-check --relevant-paths ALL --expected-scope full` or `verify-run --scope full --reuse-from <csv>`, passing `--relevant-paths .,.b3/config.toml` when `.b3/config.toml`-dependent), and `git log --oneline {run_base_sha}..HEAD`.
2. Cumulative `review-loop` (`{run_base_sha}..HEAD`, excl. `initial_dirty_paths`): **only** on `>=2` tasks/edits; reuse compatible receipts+`review-ledger` (`convergence.md` §5 across Finalize/pre-push/PR) & scope to **Cross-Cutting** + deltas (skip unchanged verified work); fixes need `verify-run`+`precommit`→1 `final` commit.
3. Unignored run-dirty files block `PASS` (`INCOMPLETE`). Set `run_status` (`PASS`|`FAIL`|`INCOMPLETE`|`BLOCKED`); report `last_wave:`, ACs, SHAs, checks, review, gaps, `{RUN_DIR}/pr-body.md` ([pr-template](references/pr-template.md)); PR: `pr-feedback/SKILL.md`.
