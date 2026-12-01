# Ship resume procedure (Scenario C)

Reconcile [`../ship.md`](../ship.md) vs Git (progress!=proof).

## 1. Checkpoint & Git identity

1. Resolve `{RUN_DIR}` read-only (`resolve-run [--run-id <id>]`, no scan); load `master-plan.md`, `progress.md`, active `findings.md`, `approach/T00N.md` (`in_progress`/next `pending`).
2. Verify `B3_HOME`, repo common dir, `plan_id`, `branch`, `run_base_sha` (`git merge-base --is-ancestor`): mismatch→`BLOCKED` (`current/<wt-key>` untouched; cross-WT after WT removal ok iff repo/branch/ancestry/evidence hold).
3. If `--run-id <id>`, run `resolve-run --run-id <id> --set-current` only after verify passes.

## 2. Completed & in-progress tasks

1. `completed` **only** if commit is ancestor of `HEAD` (`git merge-base --is-ancestor <sha> HEAD`), unique, descends `task_base`/`run_base_sha`, passes `verify-check` (`VERIFY_CORRUPT`/`VERIFY_STALE`), & matches `plan_version` (history!=proof).
2. `in_progress`/active: `(impl_agent, dispatch_plan_version, dispatch_fingerprint)` in `progress.md` (≠ `task_spec_fingerprint`) immutable until exit (0 dupes); accept **only** if identity & `plan_version` hold (unaffected pass; reject stale, **block redispatch via `--active-specs` while old worker writes `files`**, even on `pending`). Verify `mode`, `worker_root` (`check-worktree --require-isolated`, `--worker-bases`), `task_base`, `scope`, `integration` (`pending|output_ready|integrated`); keep valid edits, isolate stale, fail closed.

## 3. Effective-Contract Reconciliation & Freshness

**Effective contract** = `b3 guard fingerprint` (`depends_on`, `scope`, ACs) + `reqs:`/`Invariants`/`Shared contracts` + `Produces` + `watched_paths`:
- **`plan_version == version`:** match `task_spec_fingerprint`, `HEAD` descending `task_base`, `watched_paths`, & `b3 guard check-freshness --approach-at-sha {approach_at_sha} --task-base-sha {task_base} --watched-paths <csv> [--owned-files <csv>] [--ignore-dirty-paths <csv>]`==`FRESH`.
- **`plan_version != version`:** `plan_version > version` or missing `Plan changes`→`STALE`/`BLOCKED`; `< version` reconciles via `Plan changes` (invalidated/`STALE` → revoke **task+dependents** `readiness: draft`, `status: pending`, `integration: pending`, & verify/review before downstream use (`history=non-proof`); isolated+`FRESH`/`VERIFY_VALID` → bump `plan_version = version`, keeping dispatch identity immutable; `Ruling:` keeps version).

## 4. Continue ready work

Re-evaluate ready tasks (`depends_on` `output_ready`/`integrated`; keep `blocked`): on `>=2` ready/active pass `--active-specs`, `--active-reads`, `--verified-dirty-paths`, `--check-dirty-scope` to `check-wave --partition`.
