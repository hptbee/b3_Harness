# Ship resume procedure (Scenario C)

Reconcile [`../ship.md`](../ship.md) vs Git (non-proof).

## 1. Checkpoint & Git identity

1. Run `b3 guard run-check [--run-id <id>] --include-worktrees` (read-only: plan, `progress`, `findings`, `approach`, `dispatches`, receipts/ledger, `B3_HOME`, common dir, `branch`, `run_base_sha`, `check-worktree --health`): mismatch/peer→`BLOCKED` (`current/*` untouched; post-removal WT ok iff identity/evidence hold). Add `--resume-packet` (also post-compaction sans `PreCompact`) for bounded recovery (`plan_fp`, `requirements`, `invariants`, `decisions`, `remaining_criteria`, `unproven_work`, workers, `eligible`, `logs_dir`; trims `completed_ids` first; `--include-logs` for excerpts).

## 2. Completed & in-progress tasks

1. `completed` **only** if commit passes `git merge-base --is-ancestor <sha> HEAD`, is unique, descends `task_base`/`run_base_sha`, passes `verify-check`, & matches `plan_version` (non-proof).
2. If `--run-id <id>`, run `resolve-run --run-id <id> --set-current` only after verify passes.
3. Active: `(impl_agent, dispatch_plan_version, dispatch_fingerprint)` (`dispatches/*.dispatch`, ≠`task_spec_fingerprint`) immutable until `run-dispatch --action exit --host-confirmed`; validate via `run-check --host-workers <csv> --accept-result <kv>` (accept iff identity+`plan_version` match; reject stale, **block redispatch via `--active-specs` while old worker writes**, even on `pending`). Check `mode`, `worker_root` (`check-worktree --require-isolated`, `--expected-base-sha`), `task_base` (`mechanical-check --worker-bases`), `scope`, `integration`; fail closed.

## 3. Effective-Contract Reconciliation & Freshness

`run-check` reconciles contracts (`plan-check`/`fingerprint`+`check-freshness`):
- **Unbumped:** match `task_spec_fingerprint`, `HEAD` descending `task_base`, `watched_paths`, `check-freshness`==`FRESH`.
- **`plan_version != version`:** `>` or missing `Plan changes`→`STALE`/`BLOCKED`; `<` reconciles via `run-check --baseline-plan <prev>`+`Plan changes` (invalidated→revoke **task+dependents** `readiness: draft`, `status: pending`, `integration: pending`, & verify/review; isolated+`FRESH`/`VERIFY_VALID`→bump `plan_version = version`, dispatch identity immutable; `Ruling:` keeps version).

## 4. Continue ready work

Use `run-check` `eligible`/`active_specs`/`active_reads` (`depends_on` `output_ready`/`integrated`; keep `blocked`) & `--packet <T00N>`; on ready/active run `check-wave --partition` w/ `--active-specs`, `--active-reads`, `--verified-dirty-paths`, `--check-dirty-scope`.
