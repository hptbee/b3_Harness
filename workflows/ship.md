# Ship lifecycle

End-to-end verified delivery.

```text
Preflight → Plan → continuous Scope/Build/Verify/Review/Commit → Finalize
```

Links: [impl](feature-implementation.md), [loop](../review-loop/strategy.md), [tpl](references/ship-templates.md), [resume](references/ship-resume.md), [dispatch](references/dispatch-naming.md), [routing](references/context-routing.md), [static](references/static-analysis.md), `b3 guard`.

## Roots & hosts

- **Use:** full run, `resume [<run_id>]`, `status [<run_id>|--all]` (not 1-step); overrides `planning`/`problem-solving` stops (`precedence.md`).
- **Roots:** `PRODUCT_ROOT`=git root; `B3_HOME` per `AGENTS.md` rule 6 (`BLOCKED` if missing); state/commits in `PRODUCT_ROOT` (0 `skills/` copy).

## State & git policy

`{RUN_DIR}` via `resolve-run` (`~/.b3/state/<repo-key>/ship/runs/<id>/`, `state.dir`/`B3_STATE_DIR`; [tpl](references/ship-templates.md)). `current/<wt-key>`→`{RUN_DIR}/` (`prune` keeps 10 `PASS`).
1. Track `.b3/home`; ignore `.b3/config.toml` & legacy `.b3/{ship,research-ship}/`.
2. Never `git add -A`, `.`, `.b3*`; run `b3 guard precommit`.
3. **Thin Parent:** 1L `Approach` post-commit; read diffs/contracts; red/`>35L` logs→`{RUN_DIR}/logs/`.

## Input & Preflight

1. `status [<run_id>|--all]` → `b3 guard list-runs`/`resolve-run` + Git report (0 edits).
2. `resume [<run_id>]` or bare `/b3-ship` (`run_status != PASS`) → **Scenario C** ([resume](references/ship-resume.md); `--set-current`).
3. Empty + no checkpoint → ask (`BLOCKED`).
4. Input → `b3 guard new-run` (`current/<wt-key>`), then **Scenario B** (plan) or **A** (`debugging`/`refactoring`).

### Scenario A/B (Preflight & Plan)

1. Restate request + current/desired (`reuse:`).
2. **Preflight:** record `initial_dirty_paths` + Parent-once static (`build`/`typecheck`/`lint`/`test`); run `run_base_sha` baseline on `Verify` fail only (`baseline_status`: `PASS`|`FAIL(...)`|`NOT_RUN(verify_green)`).
3. **Plan:** `{RUN_DIR}/master-plan.md` ([tpl](references/ship-templates.md), `planning`+`specification-engineering` for `>=M`/`>=MEDIUM`-risk incl. `XS`/`S` `HIGH`/`CRITICAL`+`simplest-correct`; skip spec on clear `XS`/`S`+`LOW`): 3–5 `Invariants`, `AC1..ACn` (`M:N`), contracts, `T001` hotspots, vertical/contract-first splits (`>~800L`/`>=2` areas). Scenario B keeps intent, Git-proves `completed`, 1x plan copy.
4. [clarification](references/clarification-gate.md) (Parent-owned, isolate ambiguity); `BLOCKED` on blocking ambiguity, `initial_dirty_paths` overlap, external ops (push/merge/deploy/reset/secrets/prod), unasked breaking; `detailed`=risk-only (§Scope.2, never task count).

## Execution

Init `progress.md` w/ stable `plan_id` (`run_base_sha` via Git, else `INCOMPLETE`). Evaluate ready tasks (`pending` + `depends_on` `output_ready` in shared WT, `integrated` in Parent on `ISOLATED_WRITES`, [dispatch](references/dispatch-naming.md)); `task_base`=`HEAD`, run **Scope**.

### Scope (Just-in-Time planning + Gate)

Skip `planning`; follow `skills/engineering/problem-solving/SKILL.md`:
1. Inspect targets/callers/contracts/schema/tests (`routing`/`context-cache` on demand); split **`files`** vs **`read_only_deps`** (`watched_paths`=both); set **`reuse:`**, **`obsoletes:`** (`none`).
2. **Depth:** `inline` (`progress.md`), `notes` (`approach/T00N.md`), `detailed` (risk-only incl. `XS`/`S` `HIGH`/`CRITICAL`: API/contract/schema/auth/migration/concurrency/data-integrity/prod/new layer; `failure_matrix:`, `write_paths:` `>=2` stores+invalidation, `io_budget:` loops).
3. **Refinement & Selective Replanning:** >1 commit/mid-run delta → triage `defect` vs `intent-change` (replan in place if intent/root `Invariants` hold & unaffected receipts stay fresh; new run if material intent/`Invariants` break, deps invalidate most work, or rework > clean run; ask **only** on genuine material choices). `Ruling:` keeps version; else bump `version`+`plan_version` (`plan_id` fixed), log `Plan changes`, split `T00N`, retarget `depends_on`, & reconcile per [resume](references/ship-resume.md) §3 (revoke `readiness: draft`, `integration: pending`, & stale verify/review before downstream use, keeping commits/evidence as non-proof; keep `(impl_agent, dispatch_plan_version, dispatch_fingerprint)` immutable until exit, reject late results, block redispatch via `--active-specs` while old workers write `files`, accept valid unaffected workers across bumps).
4. **Readiness Gate:** `readiness: draft`→`ready` (`inspected`, `files`/new-file, `watched_paths`, `reuse`, `obsoletes`, `changes`, `verification` + `b3 guard fingerprint`: `task_spec_fingerprint`+`approach_at_sha`=`HEAD`) — required on multi-task, resume/handoff, `notes`/`detailed`, or `>=MEDIUM`-risk (optional only on 1-task 1-turn `XS`/`S`+`LOW` `inline`; else `INCOMPLETE`).
5. **Pre-code Review (`detailed`):** concurrent `SHARED_READ_ONLY` `b3-{architecture,security}-reviewer.md` (`design-only`, `dispatch-naming.md`) on auth/untrusted/race/abuse; `CONFIRMED` flaw → `readiness: draft`, re-run Gate.

### Build (Continuous Waves & Modes) & Verify

- **Build:** route via `b3 config get --route` ([dispatch](references/dispatch-naming.md); 1-task `XS`+`LOW`+`inline` inline if `implementation`=`auto`/`main`, else `b3-impl-t00N`; 0 nested subagents). On `>=2` ready/active run `b3 guard check-wave --partition` (`--active-specs`, `--active-reads`, `--verified-dirty-paths`): run `admitted_tasks` (`<= available_slots`), queue `deferred_tasks` (`SHARED_READ_ONLY`, `SHARED_DISJOINT_WRITES`, `ISOLATED_WRITES` w/ `check-worktree --require-isolated`, or `SEQUENTIAL`; malformed→`malformed_wave_output`/`BLOCKED`; 1-task keeps guards). Re-evaluate on exit. Save `impl_agent`, `dispatch_plan_version`, `dispatch_fingerprint`, `mode`, `worker_root`, `integration`, `last_wave:`; `Context Packet` sends `task_spec_fingerprint` (reconciled `plan_version` ≠ dispatch); keep `(impl_agent, dispatch_plan_version, dispatch_fingerprint)` immutable until exit; accept valid matches.
- **Verify (`REUSE|LOCAL|BATCH|FULL`):** minimal edits (`problem-solving`+domain skill), delete `obsoletes`. Workers run `LOCAL` (`verify-run`→`{RUN_DIR}/evidence/T00N.verify`, `--relevant-paths`, `--reuse-from`, red/`>35L`→`{RUN_DIR}/logs/`, no pipe masking), return receipts+`pending_shared_checks`. Parent runs `BATCH` (`verify-run --reuse-from`/`verify-check`) at integration (unless coupling commits/critical path) & `FULL` (`--scope full`, `ALL`) only for unproven closure/cross-boundary/`CRITICAL`/CI; skip immediate `verify-check` after `verify-run` `0` w/ 0 edits (`verify-check` on resume/unchanged/reuse); fix reds or check `run_base_sha`.

### Review (Guard → Reviewer → Fix) & Commit

1. **Guard (0 tok):** `b3 guard diff-scope` (`--base-sha {task_base}`; fallback diff/untracked) + `b3 guard mechanical-check` (`--base-sha`, `--allowed-paths`, `--worker-bases`, `--protected-paths`, `--obsoletes`, `dispatch-naming.md`) + `b3 guard symbol-check` on refactors (never `HEAD~1`) → `strategy.md` Iter 1. Block `exit 2` (`MECHANICAL_FINDINGS`/`SYMBOL_FINDINGS` `dangling_refs`; `safety_hits`→`BLOCKED`; note proven FP; no proof from `UNVERIFIED_COMBINED_ONLY`). Pass `exit 0` `MECHANICAL_ADVISORY`/`SYMBOL_ADVISORY`+lint to Reviewer.
2. **Reviewer & Fix:** 1L `context_hint:` (`context-routing.md`): `inline`+`XS`/`S`+`LOW` → 1 fresh `b3-reviewer.md` (escalate blocker); else [`../review-loop/strategy.md`](../review-loop/strategy.md) (`L`/`XL`/`XXL`+`hierarchical.md`; skip Iter-1 guards if unchanged; pre-Fix `b3 guard snapshot`). `SINGLE_AGENT_LIMIT` blocks `PASS` on `HIGH`/`CRITICAL` (`INCOMPLETE`, no `auto_merge`).
3. **Commit:** single-writer commits require ACs, 0 blockers, in-scope diff, 0 residue, + `b3 guard precommit --require-verify-receipt {RUN_DIR}/evidence/<T00N|batch>.verify --expected-cmd <cmd> --relevant-paths <files+deps>`. **Never `git commit` (`HEAD` advance) in shared WT while peer `SHARED_DISJOINT_WRITES` workers run** — set `integration=output_ready`, pass `--verified-dirty-paths` to unblock dependents, commit once quiescent; in `ISOLATED_WRITES`, integrate (`integration=integrated`) before dependents w/o mutating peer WTs. Commit 1x (no `--no-verify`/amend/reset/push/merge/deploy), record SHA+`completed`, collapse `T00N`, recompute deps (`check-freshness`); parallel waves run post-integration verify+cross-unit review.

## Finalize & Outcomes

All required tasks `completed`:
1. **Spec & coherence:** verify `Original requirements`+`Invariants`+`AC1..ACn` map (`M:N`) to completed tasks/checks (0 unmet drift); full checks vs `baseline_status` (`REUSE` via `verify-check --relevant-paths ALL --expected-scope full` or `verify-run --scope full --reuse-from <csv>` when fresh; `PASS`→`NOT_RUN(verify_green)`), `git log --oneline {run_base_sha}..HEAD`.
2. Cumulative `review-loop` on `{run_base_sha}..HEAD` (excl. `initial_dirty_paths`): **only** on `>=2` completed tasks/edits; if receipts+`review-ledger` `FRESH`, reuse receipts & cap to **Cross-Cutting** (`git diff --stat`, contracts, dupes, residue) + deltas; fixes need `verify-run`+`precommit --require-verify-receipt --expected-cmd <cmd> --relevant-paths <csv>`→1 `final` commit.
3. Unignored run-dirty files block `PASS` (`INCOMPLETE`). Set `run_status` (`PASS`|`FAIL`|`INCOMPLETE`|`BLOCKED`); report `last_wave:`, ACs, SHAs, checks, review, gaps, `{RUN_DIR}/pr-body.md` ([pr-template](references/pr-template.md)); PR feedback: `pr-feedback/SKILL.md`.
