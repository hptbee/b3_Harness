# Ship resume procedure (Scenario C)

Reconcile [`../ship.md`](../ship.md) checkpoints against Git (progress != proof).

## 1. Checkpoint & Git identity

1. Resolve `{RUN_DIR}` (`b3 guard resolve-run`, `.b3/ship/CURRENT`) without scanning sibling dirs.
2. Load `master-plan.md`, `progress.md`, active `findings.md`, and `approach/T00N.md` **only** for `in_progress`/next `pending`.
3. Verify `B3_HOME`, `PRODUCT_ROOT`, stable `plan_id`, `branch`: mismatch → `BLOCKED` (`version` bumps keep `plan_id` fixed).

## 2. Completed & in-progress tasks

1. Task is `completed` **only** when its commit descends into `HEAD` (`git merge-base --is-ancestor <sha> HEAD`), is unique, descends from `task_base`/`run_base_sha`, passes `b3 guard verify-check` (`VERIFY_CORRUPT`/`VERIFY_STALE`), and its effective contract wasn't invalidated (`Plan changes` required when `plan_version != version`).
2. For `in_progress` waves: check `impl_agent` (no dupes); verify effective contract currency first (outdated `plan_version`/`task_spec_fingerprint` whose contract changed → **halt/discard stale output**, re-Scope/re-dispatch); check `mode`, `worker_root` (`check-worktree --require-isolated` on `ISOLATED_WRITES`; `--worker-bases` on lag), `task_base`, `scope`, verify, `integration` (`pending|output_ready|integrated`) via `dispatch-naming.md`. Keep valid edits (no `git reset`), isolate failed/stale tasks, fail closed on missing state.

## 3. Effective-Contract Reconciliation & Freshness

**Effective contract** = `b3 guard fingerprint` (`depends_on`, `scope`, ACs) + `reqs:`/`Invariants`/`Shared contracts` + transitive `Produces` + `watched_paths` (never bypass mismatches):
- **`plan_version == version`:** require matching `task_spec_fingerprint`, `HEAD` descending from `task_base`, `watched_paths`, and `b3 guard check-freshness --approach-at-sha {approach_at_sha} --task-base-sha {task_base} --watched-paths <csv> [--owned-files <csv>] [--ignore-dirty-paths <csv>]` == **`FRESH`**.
- **`plan_version != version`:** `plan_version > version` or missing/unbounded `Plan changes` → fail closed (`STALE`/`BLOCKED`); when `plan_version < version`, reconcile via `Plan changes` (contract/transitive/`check-freshness == STALE` delta → invalidate **task + transitive dependents** `readiness: draft`; isolated elsewhere + `FRESH`/`VERIFY_VALID` → advance `plan_version = version`; `Ruling:` needs no invalidation).

## 4. Continue ready work

Re-evaluate ready tasks (`depends_on` `output_ready`/`integrated`; keep `blocked` blocked): on `>=2` ready/active tasks pass `--active-specs`, `--active-reads`, `--verified-dirty-paths`, `--check-dirty-scope` to `Build` `b3 guard check-wave --partition`.
