# Research Ship Resume & Status

First `worktree-lifecycle --namespace research-ship --action status`; `PREPARED`→BLOCKED.

## 1. Status

Read-only `b3 guard list-runs --namespace research-ship` or `b3 guard run-check --namespace research-ship [--run-id <id>] --include-worktrees` : distinct `research|engineering|editorial|release|merge|runtime|deployment`, units/blockers/worktree health (`check-worktree --health`)/eligible.

## 2. Resume

`VERIFY_RUNNING`/`verification-coordination:RUNNING_OR_ABANDONED`: [ownership](static-analysis.md) before redispatch.

1. Run read-only `b3 guard run-check --namespace research-ship [--run-id <id>] --include-worktrees` (plan, progress, index, manifests, `dispatches/*.dispatch`, findings, receipts/ledger, `B3_HOME`, common dir, branch, `git merge-base --is-ancestor`, `check-worktree`/`mechanical-check --worker-bases`). Mismatch/peer blocks (`current/*` untouched). `--resume-packet` (sans PreCompact) recovery (`plan_fp`, reqs, invariants, decisions, criteria, `unproven_work`, workers, `eligible`, `logs_dir`; trims `log_excerpts→completed_ids→evidence_attention→open_findings`; `--include-logs`).
2. After verification passes, adopt explicit run via `b3 guard resolve-run --namespace research-ship --run-id <id> --set-current`. After ownership confirmed: invalidate, recheck PR/CI (no duplicate publication), admit eligible.

## 3. Reconcile effective contracts and sources

Read-only changes via `run-check --namespace research-ship [--baseline-plan <prev> --baseline-evidence-index <prev> --changed-sources <csv> --changed-claims <csv>]` before adoption; persist after ownership:

1. `run-check` checks each needed manifest once (single SHA-256 cache across `--source-paths`), mapping `EVIDENCE_STALE`, missing, or corrupt groups to source IDs and claims (recheck unlisted members before reuse; verify upstream edition, citations, and old digests before updating manifest).
2. `run-check` uses `plan-check` to traverse claim edges and hard unit dependencies (`depends_on:`) transitively, compute `unaffected`, and flag `CONSERVATIVE_WIDEN` when unmapped. Before use, revoke affected readiness (`draft`), integration (`pending`), and verify/review eligibility; keep history separate. Restart at the earliest invalid stage: C for changed/missing sources, D/E for claim drift, G/H for engineering drift; keep proven unaffected claims, units, and workers (unproven scope blocks reuse).
3. Record changes & bump `version` (clarification keeps it). Keep `(subagent_id, dispatch_plan_version, dispatch_fingerprint)`+`run_id`/`attempt_id` (`run-dispatch --namespace research-ship --action record --stage <A-K>`, `dispatches/*.dispatch`) & scopes until exit, even if readiness revoked. Forward `B3_RUN_ID=<id>`+`--attempt-id <id>`→`verify-run`, `--run-id <id> --host-workers <csv> --accept-result <kv>` (unaffected finish across bumps), `--run-id <id> --action exit --attempt-id <id> --host-confirmed`. Reject stale; keep `--active-specs`/`--active-reads`.
4. Issue packets via `run-check --namespace research-ship --packet <U00N>`; re-admit via `check-wave --partition` on multiple candidates/active workers (`--verified-dirty-paths` for verified shared output; matching-stage `output_ready`/`integrated` only). Start only `admitted_tasks`, queue `deferred_tasks`; follow [dispatch-naming.md](dispatch-naming.md) for capacity, recovery & fresh singleton fallback; record `last_wave:`.
