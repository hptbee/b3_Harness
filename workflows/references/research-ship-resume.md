# Research Ship Resume & Status

Reconcile [Research Ship](../research-ship.md) checkpoints on resume and selective replanning.

## 1. Status

Read-only: `b3 guard list-runs --namespace research-ship` for all, or `b3 guard run-check --namespace research-ship [--run-id <id>] --include-worktrees` for distinct `research|engineering|editorial|release|merge|runtime|deployment` states, units, blockers, worktree health (`check-worktree --health`), and next eligible work.

## 2. Resume

1. Run read-only `b3 guard run-check --namespace research-ship [--run-id <id>] --include-worktrees` (loads plan, progress, index, manifests, `dispatches/*.dispatch`, findings, receipts/ledger, `B3_HOME`, common dir, branch, `git merge-base --is-ancestor` ancestry, and worker roots/bases via `check-worktree --require-isolated`/`--expected-base-sha`, `mechanical-check --worker-bases`). Mismatch or peer ownership blocks resume (`current/*` untouched); a replacement worktree may resume iff identity/evidence hold. Add `--resume-packet` for bounded state (`requirements`, `invariants`, `blockers`, active workers, `eligible`, `available_slots`, `verified_dirty_paths`, `next_action`; skips completed logs/approach bodies).
2. After verification passes, adopt an explicit run via `b3 guard resolve-run --namespace research-ship --run-id <id> --set-current`. With ownership confirmed, apply invalidations, recheck PR/CI without duplicate publication, and admit eligible stages.

## 3. Reconcile effective contracts and sources

Compute changes read-only via `run-check --namespace research-ship [--baseline-plan <prev> --baseline-evidence-index <prev> --changed-sources <csv> --changed-claims <csv>]` before adoption; persist only after ownership is confirmed:

1. `run-check` checks each needed manifest once (single SHA-256 cache across `--source-paths`), mapping `EVIDENCE_STALE`, missing, or corrupt groups to source IDs and claims (recheck unlisted members before reuse; verify upstream edition, citations, and old digests before updating manifest).
2. `run-check` uses `plan-check` to traverse claim edges and hard unit dependencies (`Depends_on`) transitively, compute `unaffected`, and flag `CONSERVATIVE_WIDEN` when unmapped. Before use, revoke affected readiness (`draft`), integration (`pending`), and verify/review eligibility; keep history separate. Restart at the earliest invalid stage: C for changed/missing sources, D/E for claim drift, G/H for engineering drift; keep proven unaffected claims, units, and workers (unproven scope blocks reuse).
3. Parent records effective plan changes and bumps `version` (contract-preserving clarification keeps version). Preserve `(subagent_id, dispatch_plan_version, dispatch_fingerprint)` in `dispatches/*.dispatch` (`run-dispatch --namespace research-ship --action record`) and original admission scopes until `run-dispatch --action exit --host-confirmed`, even when readiness is revoked. Validate handoffs via `run-check --namespace research-ship --host-workers <csv> --accept-result <kv>` (accept only if dispatch identity, stage, and current `unit_spec_fingerprint` match; unaffected workers finish across bumps). Reject stale/late handoffs; use `--active-specs` and `--active-reads` for original scopes until workers stop, including when pending redispatch.
4. Fetch packets via `run-check --namespace research-ship --packet <U00N>`, and re-admit via `check-wave --partition` when multiple candidates or active workers exist (with `--verified-dirty-paths` for verified shared output; matching-stage `output_ready`/`integrated` only; record `last_wave:`).
