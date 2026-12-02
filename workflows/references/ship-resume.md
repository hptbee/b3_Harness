# Ship resume procedure (Scenario C)

Reconcile [`../ship.md`](../ship.md) vs Git (progress!=proof).

## 1. Checkpoint & Git identity

1. Run read-only `b3 guard run-check [--run-id <id>] --include-worktrees` (checks plan, `progress`, `findings`, active `approach/T00N`, `dispatches/*.dispatch`, receipts/ledger, `B3_HOME`, common dir, `branch`, `run_base_sha` via `git merge-base --is-ancestor`, & `check-worktree --health`): mismatch/peer-owned→`BLOCKED` (`current/<wt-key>` untouched; cross-WT ok post-removal iff identity/evidence hold).
2. If `--run-id <id>`, run `resolve-run --run-id <id> --set-current` only after verify passes.

## 2. Completed & in-progress tasks

1. `completed` **only** if commit is ancestor of `HEAD` (`git merge-base --is-ancestor <sha> HEAD`), unique, descends `task_base`/`run_base_sha`, passes `verify-check`, & matches `plan_version` (history=non-proof).
2. `in_progress`/active: `(impl_agent, dispatch_plan_version, dispatch_fingerprint)` (`dispatches/*.dispatch`, ≠`task_spec_fingerprint`) immutable until `run-dispatch --action exit --host-confirmed`; validate via `run-check --host-workers <csv> --accept-result <kv>` (accept iff identity+`plan_version` hold; reject stale, **block redispatch via `--active-specs` while old worker writes `files`**, even on `pending`). Verify `mode`, `worker_root` (`check-worktree --require-isolated`, `--worker-bases`), `task_base`, `scope`, `integration` (`pending|output_ready|integrated`); isolate stale, fail closed.

## 3. Effective-Contract Reconciliation & Freshness

`run-check` reconciles effective contracts (`plan-check`/`fingerprint`+`check-freshness`):
- **Unbumped:** match `task_spec_fingerprint`, `HEAD` descending `task_base`, `watched_paths`, & `check-freshness`==`FRESH`.
- **`plan_version != version`:** `>` or missing `Plan changes`→`STALE`/`BLOCKED`; `<` reconciles via `run-check --baseline-plan <prev>`+`Plan changes` (invalidated/`STALE` → revoke **task+dependents** `readiness: draft`, `status: pending`, `integration: pending`, & verify/review before downstream use (`history=non-proof`); isolated+`FRESH`/`VERIFY_VALID` → bump `plan_version = version`, dispatch identity immutable; `Ruling:` keeps version).

## 4. Continue ready work

Use `run-check` `eligible`/`active_specs`/`active_reads` (`depends_on` `output_ready`/`integrated`; keep `blocked`) & `--packet <T00N>`; on `>=2` ready/active run `check-wave --partition` w/ `--active-specs`, `--active-reads`, `--verified-dirty-paths`, `--check-dirty-scope`.
