# Research Ship Resume & Status

Reconcile [Research Ship](../research-ship.md) checkpoints on resume and selective replanning.

## 1. Status

Read-only: `b3 guard list-runs --namespace research-ship` for all, or `b3 guard resolve-run --namespace research-ship [--run-id <id>]`. Report progress identity, units, blockers, PR/merge status, run status and next eligible work.

## 2. Resume

1. Resolve `{RUN_DIR}` read-only via `b3 guard resolve-run --namespace research-ship [--run-id <id>]`. Load plan, progress, index, needed manifests and active findings.
2. Verify `B3_HOME`, Git common dir, branch and `git merge-base --is-ancestor <run_base_sha> HEAD`. Mismatch blocks resume and leaves the pointer untouched. A replacement worktree may resume if identity and evidence hold.
3. Reconcile original worker scopes, mode, base, root and dirty paths. Use `check-worktree --require-isolated` and `--worker-bases` for isolated attribution. Keep live-worker conflicts. Validate ancestry from recorded base through task commit to HEAD and scoped receipts/ledger before reuse.
4. Check sources and contracts read-only and compute required invalidations. After verification, adopt an explicit run via `b3 guard resolve-run --namespace research-ship --run-id <id> --set-current`. With ownership confirmed, apply invalidations, recheck existing PR/CI without duplicate publication and admit eligible stages.

## 3. Reconcile effective contracts and sources

On resume, compute these changes before adoption and persist them only after ownership is confirmed.

1. Check each needed manifest once via `b3 guard evidence-check --manifest-path <absolute-path>`, passing all cited `--source-paths` together. The guard hashes the whole manifest. Map `EVIDENCE_STALE` or missing paths to their source IDs and claims. A missing member can mask drift elsewhere in the group. Recheck unlisted members before reusing them. Treat corrupt or unproven groups as stale. Check upstream edition, citations and conditions where relevant. Compare old digests before updating the manifest.
2. Seed affected claims/units via `b3 guard plan-check --plan-path {RUN_DIR}/research-plan.md --evidence-index {RUN_DIR}/evidence-index.md [--baseline-plan <prev> --changed-sources <csv> --changed-claims <csv>]`. It traverses recorded claim edges and hard unit dependencies transitively (`Depends_on`), computes `unaffected`, and flags `CONSERVATIVE_WIDEN` when unmapped. Before use, revoke affected readiness (`draft`), integration (`pending`) and verify/review eligibility for affected outputs. Set affected units pending or blocked. Keep history separate. Restart at the earliest invalid stage: C for changed/missing sources, D/E for claim drift, G/H for engineering drift. Keep proven unaffected claims, units and workers. Unproven scope blocks reuse.
3. Parent records effective plan changes and bumps `version`; a clarification that preserves the contract need not bump. Compare per-unit `unit_spec_fingerprint` through changed inputs. Preserve `(subagent_id, dispatch_plan_version, dispatch_fingerprint)` and original admission scopes until exit even when readiness is revoked. Accept handoff only if dispatch identity, stage, and current effective contract match (unaffected workers can finish across plan bumps). Reject stale/late handoffs; use `--active-specs` and `--active-reads` for original scopes until workers stop, including when the unit is pending for redispatch.
4. Re-admit via `check-wave --partition` when multiple candidates or active workers exist, with `--verified-dirty-paths` for verified shared output. Use matching-stage `output_ready`/`integrated` only. Record `last_wave:`.
