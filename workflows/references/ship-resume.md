# Ship resume procedure (Scenario C)

Reconcile [`../ship.md`](../ship.md) vs Git (progress!=proof).

## 1. Checkpoint & Git identity

1. Resolve `{RUN_DIR}` (`resolve-run`, `CURRENT`, no scan); load `master-plan.md`, `progress.md`, active `findings.md`, `approach/T00N.md` (`in_progress`/next `pending`).
2. Verify `B3_HOME`, `PRODUCT_ROOT`, stable `plan_id`, `branch`: mismatch→`BLOCKED` (`version` bumps keep `plan_id`).

## 2. Completed & in-progress tasks

1. `completed` **only** if commit is ancestor of `HEAD` (`git merge-base --is-ancestor <sha> HEAD`), is unique, descends `task_base`/`run_base_sha`, passes `verify-check` (`VERIFY_CORRUPT`/`VERIFY_STALE`), & holds under `plan_version` (revokes downstream proof; history!=proof).
2. `in_progress`/active workers: `(impl_agent, dispatch_plan_version, dispatch_fingerprint)` in `progress.md` (distinct from approach `task_spec_fingerprint`) immutable until exit (0 dupes); accept result **only** if immutable identity matches & contract holds under reconciled `plan_version` (unaffected pass across bumps; reject late/stale results, **block redispatch via `--active-specs` while old worker writes `files`**, even on `status: pending`). Verify `mode`, `worker_root` (`check-worktree --require-isolated`, `--worker-bases`), `task_base`, `scope`, `integration` (`pending|output_ready|integrated`); keep valid edits, isolate stale, fail closed.

## 3. Effective-Contract Reconciliation & Freshness

**Effective contract** = `b3 guard fingerprint` (`depends_on`, `scope`, ACs) + `reqs:`/`Invariants`/`Shared contracts` + transitive `Produces` + `watched_paths`:
- **`plan_version == version`:** match `task_spec_fingerprint`, `HEAD` descending `task_base`, `watched_paths`, & `b3 guard check-freshness --approach-at-sha {approach_at_sha} --task-base-sha {task_base} --watched-paths <csv> [--owned-files <csv>] [--ignore-dirty-paths <csv>]`==`FRESH`.
- **`plan_version != version`:** `plan_version > version` or missing `Plan changes`→`STALE`/`BLOCKED`; `plan_version < version` reconciles via `Plan changes` (invalidated/transitive/`STALE` → revoke **task+dependents** `readiness: draft`, `status: pending`, `integration: pending`, & verify/review before downstream use (`history=non-proof`); isolated+`FRESH`/`VERIFY_VALID` → bump reconciled `plan_version = version`, `dispatch_plan_version` & `dispatch_fingerprint` stay immutable until exit; `Ruling:` keeps version).

## 4. Continue ready work

Re-evaluate ready tasks (`depends_on` `output_ready`/`integrated`; keep `blocked`): on `>=2` ready/active pass `--active-specs`, `--active-reads`, `--verified-dirty-paths`, `--check-dirty-scope` to `check-wave --partition`.
