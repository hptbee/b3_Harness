# Ship lifecycle

Verified end-to-end delivery until done or blocked.

```text
Preflight → Plan → continuous Scope/Build/Verify/Review/Commit → Finalize
```

Links: [feature-impl](feature-implementation.md), [review-loop](../review-loop/strategy.md), [templates](references/ship-templates.md), [resume](references/ship-resume.md), [dispatch](references/dispatch-naming.md), [context-routing](references/context-routing.md), [static-analysis](references/static-analysis.md), `b3 guard`.

## Roots & hosts

- **Use:** full run, `resume [<run_id>]`, `status [<run_id>|--all]` (not 1-step); overrides `planning`/`problem-solving` stops (`precedence.md`).
- **Roots:** `PRODUCT_ROOT`=git root; `B3_HOME` per `AGENTS.md` rule 6 (else `BLOCKED`). Skills/rules/agents: `B3_HOME`; state/commits: `PRODUCT_ROOT`; no `skills/` copy.

## State & git policy

In `{PRODUCT_ROOT}/.b3/ship/`: `CURRENT` + `runs/<run_id>/` (`{RUN_DIR}` via `resolve-run`; single canonical owner per [templates](references/ship-templates.md)).
- **Hygiene:** read `CURRENT` → `{RUN_DIR}/`; scan `runs/` only on `status --all` (`list-runs`) or `prune` (keeps 10 `PASS` + `CURRENT`/non-`PASS`).
1. Products ignore `.b3/ship/` (track `.b3/home`); B3 ignores `.b3/`.
2. Never `git add .b3/ship/`, `-A`, `.`; run `b3 guard precommit` pre-commit.
3. **Thin Parent:** post-commit, collapse `progress.md` `Approach` to 1L; read summaries/diffs/contracts; red/`>35L` logs → `{RUN_DIR}/logs/`.

## Input & Preflight

1. `status [<run_id>|--all]` → `b3 guard list-runs`/`resolve-run` + Git report (0 edits).
2. `resume [<run_id>]` or bare `/b3-ship` (`run_status != PASS`) → **Scenario C** ([resume](references/ship-resume.md); set `CURRENT`).
3. Empty + no checkpoint → ask (`BLOCKED`).
4. Input → `b3 guard new-run` (`CURRENT`), then **Scenario B** (plan) or **A** (`debugging`/`refactoring`).

### Scenario A/B (Preflight & Plan)

1. Restate request + current/desired (`reuse:`).
2. **Preflight:** record `initial_dirty_paths` + Parent-once static (`build`/`typecheck`/`lint`/`test`); run `run_base_sha` baseline on `Verify` fail only (`baseline_status`: `PASS`|`FAIL(...)`|`NOT_RUN(verify_green)`).
3. **Plan:** `{RUN_DIR}/master-plan.md` ([templates](references/ship-templates.md), `planning`+`simplest-correct`): 3–5 `Invariants`, `AC1..ACn`, contracts, `T001` hotspots, vertical/contract-first splits (`>~800L`/`>=2` areas heuristic). Scenario B keeps intent, proves `completed` via Git, 1x plan copy.
4. Follow [clarification](references/clarification-gate.md) (Parent-owned, isolate ambiguity); `BLOCKED` on blocking ambiguity, `initial_dirty_paths` overlap, external ops (push/merge/deploy/reset/secrets/prod), unasked breaking; `detailed`=risk-only (§Scope.2, never task count).

## Execution

Init `progress.md` with stable `plan_id` (`run_base_sha` via Git, else `INCOMPLETE`). Continuously evaluate ready tasks (`pending` + `depends_on` `output_ready` in shared WT, `integrated` in Parent on `ISOLATED_WRITES`, [dispatch](references/dispatch-naming.md)); `task_base`=`HEAD`, run **Scope**.

### Scope (Just-in-Time planning + Gate)

Skip `planning`; follow `skills/engineering/problem-solving/SKILL.md`:
1. Inspect targets/callers/contracts/schema/tests (`context-routing.md`/`context-cache` on demand); split **`files`** vs **`read_only_deps`** (`watched_paths`=both); set **`reuse:`**, **`obsoletes:`** (`none`).
2. **Depth:** `inline` (`progress.md`), `notes` (`approach/T00N.md`), `detailed` (risk-only incl. `XS`/`S` `HIGH`/`CRITICAL`: API/contract/schema/auth/migration/concurrency/data-integrity/prod/new layer; `failure_matrix:`, `write_paths:` `>=2` stores+invalidation, `io_budget:` loops).
3. **Refinement & Selective Replanning:** >1 commit or mid-run change → triage `defect` vs `intent-change` (`>50%` objective or root `Invariants` break → new run; `>25%` tasks invalidated → confirm Continue vs New run). `Ruling:` keeps version; else bump `version`+`plan_version` (`plan_id` fixed), log `Plan changes`, split `T00N`, retarget `depends_on`, and reconcile effective contracts per [resume](references/ship-resume.md) §3 (invalidate affected tasks + transitive dependents; **halt/discard & re-dispatch active workers on outdated contracts**; keep unaffected work).
4. **Readiness Gate:** `readiness: draft`→`ready` with `inspected`, `files`/new-file, `watched_paths`, `reuse`, `obsoletes`, `changes`, `verification` + `b3 guard fingerprint` (`task_spec_fingerprint` + `approach_at_sha`=`HEAD`) — required on multi-task, resume/handoff, `notes`/`detailed`, or `>=MEDIUM`-risk (optional only on clear 1-task 1-turn `XS`/`S`+`LOW` `inline`; else `INCOMPLETE`).
5. **Pre-code Review (`detailed`):** concurrent `SHARED_READ_ONLY` `b3-{architecture,security}-reviewer.md` (`design-only`, `dispatch-naming.md`) on auth/untrusted/race/abuse; `CONFIRMED` flaw → `readiness: draft`, re-run Gate.

### Build (Continuous Waves & Modes) & Verify

- **Build:** route via `b3 config get --route` ([dispatch](references/dispatch-naming.md); 1-task `XS`+`LOW`+`inline` inline if `implementation` routes to `auto`/`main`, else `b3-impl-t00N`; 0 nested subagents). On `>=2` ready/active tasks, run `b3 guard check-wave --partition` (`--active-specs`, `--active-reads`, `--verified-dirty-paths`, flags per `dispatch-naming.md`): run `admitted_tasks` (`wave|1|`, `<= available_slots`), queue `deferred_tasks` across `SHARED_READ_ONLY`, `SHARED_DISJOINT_WRITES`, `ISOLATED_WRITES` (`check-worktree --require-isolated`), or `SEQUENTIAL` (malformed→`malformed_wave_output`/`BLOCKED`; never claim `PARALLEL` if sequential; 1-task/0-active keeps guards). Re-evaluate on worker exit (no wave barrier). Save `impl_agent`, `mode`, `worker_root`, `integration`, `last_wave:`; pass `<=25L` read-only `Context Packet` w/ Parent cmd/scope (`static-analysis.md`).
- **Verify (`REUSE|LOCAL|BATCH|FULL`):** minimal edits (`problem-solving`+domain skill), delete `obsoletes`. Workers run `LOCAL` checks (`verify-run` to `{RUN_DIR}/evidence/T00N.verify`, `--relevant-paths`, `--reuse-from` when valid, red/`>35L`→`{RUN_DIR}/logs/`, no pipe masking), return receipts + `pending_shared_checks`, no toolchain rediscovery. Parent runs `BATCH` (`verify-run --reuse-from`/`verify-check`) at integration (unless coupling commits/critical paths) and `FULL` (`--scope full`, `ALL`) only for unproven closure/cross-boundary/`CRITICAL`/CI policy; skip immediate `verify-check` after `verify-run` `0` w/ 0 edits (`verify-check` for resume/unchanged/reuse); fix reds or check `run_base_sha`.

### Review (Guard → Reviewer → Fix) & Commit

1. **Guard (0 tok):** `b3 guard diff-scope` (`--base-sha {task_base}`; fallback diff/untracked) + `b3 guard mechanical-check` (`--base-sha`, `--allowed-paths`, `--worker-bases`, `--protected-paths`, `--obsoletes`, `dispatch-naming.md`) + `b3 guard symbol-check` on refactors (never `HEAD~1`) → `strategy.md` Iter 1. Block `exit 2` (`MECHANICAL_FINDINGS`/`SYMBOL_FINDINGS` `dangling_refs`; `safety_hits`→`BLOCKED`; note proven FP; no proof from `UNVERIFIED_COMBINED_ONLY`). Pass `exit 0` `MECHANICAL_ADVISORY`/`SYMBOL_ADVISORY`+lint to Reviewer.
2. **Reviewer & Fix:** 1L `context_hint:` (`context-routing.md`): `inline`+`XS`/`S`+`LOW` → 1 fresh `b3-reviewer.md` (escalate blocker); else [`../review-loop/strategy.md`](../review-loop/strategy.md) (`L`/`XL`/`XXL`+`hierarchical.md`; skip Iter-1 guards if unchanged; pre-Fix `b3 guard snapshot`). `SINGLE_AGENT_LIMIT` blocks `PASS` on `HIGH`/`CRITICAL` (`INCOMPLETE`, no `auto_merge`).
3. **Commit:** single-writer commits require ACs, 0 blockers, in-scope diff, 0 residue, + `b3 guard precommit --require-verify-receipt {RUN_DIR}/evidence/<T00N|batch>.verify --expected-cmd <cmd> --relevant-paths <files+deps>`. **Never `git commit` (`HEAD` advance) in shared WT while peer `SHARED_DISJOINT_WRITES` workers run** — set `integration=output_ready`, pass `--verified-dirty-paths` to unblock dependents, commit when quiescent; in `ISOLATED_WRITES`, integrate (`integration=integrated`) before dependents w/o mutating peer WTs. Commit 1x (no `--no-verify`/amend/reset/push/merge/deploy), record SHA+`completed`, collapse `T00N`, recompute deps (`check-freshness`); parallel waves add post-integration `verify-run`+cross-unit review.

## Finalize & Outcomes

All required tasks `completed`:
1. **Spec completeness & coherence:** confirm `Original requirements`+`Invariants`+`AC1..ACn` map to completed tasks/checks (0 unmet/unflagged drift); full checks vs `baseline_status` (`REUSE` via `verify-check --relevant-paths ALL --expected-scope full` or `verify-run --scope full --reuse-from <receipts>` when fresh; `PASS`→`NOT_RUN(verify_green)`), `git log --oneline {run_base_sha}..HEAD`.
2. Cumulative `review-loop` on `{run_base_sha}..HEAD` (excl. `initial_dirty_paths`): **only** on `>=2` completed tasks/post-task edits; if task receipts+`review-ledger` `FRESH`, reuse receipts, cap to **Cross-Cutting** (`git diff --stat`, contracts, dupes, residue) + post-task deltas (else full diff); fixes need `verify-run`+`precommit --require-verify-receipt --expected-cmd <cmd> --relevant-paths <csv>`→1 `final` commit.
3. Unignored run-dirty files block `PASS` (`INCOMPLETE`). Set `run_status` (`PASS`|`FAIL`|`INCOMPLETE`|`BLOCKED`); report `last_wave:`, ACs, SHAs, checks, review, gaps, `{RUN_DIR}/pr-body.md` ([pr-template.md](references/pr-template.md)); PR feedback: `pr-feedback/SKILL.md`.
