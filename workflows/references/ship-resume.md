# Ship resume procedure (Scenario C)

Reconcile [`../ship.md`](../ship.md) vs Git (non-proof).

## 1. Checkpoint & Git identity

1. Run `b3 guard run-check [--run-id <id>] --include-worktrees` (read-only: plan, `progress`, `findings`, `approach`, `dispatches`, receipts/ledger, `B3_HOME`, common dir, `branch`, `run_base_sha`, `check-worktree --health`); mismatch/peer→`BLOCKED` (`current/*` untouched). `--resume-packet` (sans `PreCompact`) for recovery (`plan_fp`, reqs, invariants, decisions, criteria, `unproven_work`, workers, `eligible`, `logs_dir`; trims `log_excerpts→completed_ids→evidence_attention→open_findings`; `--include-logs`).

## 2. Completed & in-progress tasks

1. `completed` **only** if commit passes `git merge-base --is-ancestor <sha> HEAD`, unique, descends `task_base`/`run_base_sha`, passes `verify-check`, & matches `plan_version` (non-proof).
2. If `--run-id <id>`, run `resolve-run --run-id <id> --set-current` only after verify passes.
3. Active: `(impl_agent, dispatch_plan_version, dispatch_fingerprint)` (`dispatches/*.dispatch`, ≠`task_spec_fingerprint`)+`run_id`/`attempt_id`; forward `B3_RUN_ID=<id>`+`--attempt-id <id>`→`verify-run`, `run-check --run-id <id> --host-workers <csv> --accept-result <kv>`, `run-dispatch --run-id <id> --action exit --attempt-id <id> --host-confirmed` (**block redispatch via `--active-specs` while old workers write**, even `pending`). Verify `mode`,`worker_root` (`check-worktree --require-isolated`/`--expected-base-sha`),`task_base` (`mechanical-check --worker-bases`),`scope`,`integration`.

## 3. Effective-Contract Reconciliation & Freshness

`run-check` reconciles contracts (`plan-check`/`fingerprint`+`check-freshness`):
- **Unbumped:** match `task_spec_fingerprint`, `HEAD` descending `task_base`, `watched_paths`, `check-freshness`==`FRESH`.
- **`plan_version != version`:** `>` or missing `Plan changes`→`STALE`/`BLOCKED`; `<` reconciles via `run-check --baseline-plan <prev>`+`Plan changes` (invalidated→revoke **task+dependents** `readiness: draft`, `status: pending`, `integration: pending`, & verify/review; isolated+`FRESH`/`VERIFY_VALID`→bump `plan_version = version`, dispatch identity immutable; `Ruling:` keeps version).

## 4. Continue ready work

Use `run-check` `eligible`/`active_specs`/`active_reads` (`depends_on` `output_ready`/`integrated`; keep `blocked`) & `--packet <T00N>`; on ready/active run `check-wave --partition` w/ `--active-specs`, `--active-reads`, `--verified-dirty-paths`, `--check-dirty-scope`.
