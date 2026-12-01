# Research Ship Resume & Status (Scenario C)

Reconcile [`../research-ship.md`](../research-ship.md) checkpoints with Git, source digests, and branch/PR state.

## 1. Status (`status [<run_id>|--all]`) — Read-Only

1. Run `b3 guard list-runs --namespace research-ship` (`--all`) or `b3 guard resolve-run --namespace research-ship [--run-id <id>]`.
2. Read `{RUN_DIR}/progress.md`; report `run_id`, `mode`, units, blockers, `pr_number`, `merge_status`, `run_status`, and next unit (0 edits).

## 2. Resume (`resume [<run_id>]`)

1. Resolve `{RUN_DIR}` read-only via `b3 guard resolve-run --namespace research-ship [--run-id <id>]`.
2. Load `progress.md`, active `U00N` in `research-plan.md`, `evidence-index.md`, and active findings (`OPEN`/`FIXED`) — skip completed logs.
3. Verify identity (`B3_HOME`, repo common dir, `branch`, and `run_base_sha` ancestry via `git merge-base --is-ancestor`): mismatch→`BLOCKED` (leave `current/<wt-key>` untouched; permits cross-WT resume after WT deletion iff repo, `branch`, ancestry & evidence hold).
4. After verification passes with `--run-id <id>`, adopt `current/<wt-key>` via `b3 guard resolve-run --namespace research-ship --run-id <id> --set-current`.
5. **Source freshness:** `b3 guard evidence-check --manifest-path <path>` (+ `--source-paths` if changed): `EVIDENCE_FRESH` (`exit 0`) keeps verified work; `EVIDENCE_STALE` (`exit 2`) re-runs Phase D/E for stale sources; `EVIDENCE_MISSING` (`exit 1`) stops unit `INCOMPLETE`/`BLOCKED`.
6. **Unit & branch/PR reconciliation:**
   - Keep active `subagent_id` (0 dupes). Verify `exec_mode`, `worker_root` (`check-worktree --require-isolated` on `ISOLATED_WRITES`; `--worker-bases` to `mechanical-check` when lagging `HEAD`), `base_sha`, `scope`, verification, `integration` (`pending|output_ready|integrated`), task SHAs (`git merge-base --is-ancestor`), & `verify-check`.
   - Reconcile dirty edits (`initial_dirty_paths` vs `scope` vs unexpected per `dispatch-naming.md`); isolate stale/failed units while continuing eligible ones (`BLOCKED`/`INCOMPLETE` on missing state).
   - If `pr_number` (or `gh pr list --head <branch>`) shows open PR, inspect PR/CI (0 dupes); else local branch state.
7. With `>=2` ready units or active `subagent_id` workers, re-run `b3 guard check-wave --partition` (`--active-specs`, `--active-reads`, `--verified-dirty-paths`, `--protected-paths`, `--ignore-dirty-paths`, `--check-dirty-scope`); 1 ready unit & 0 active resumes sequentially keeping guards. Reconcile `last_wave:` and resume eligible `in_progress`/`pending` units (keeping `blocked` domain units untouched).
