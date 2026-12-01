# Research Ship Resume & Status

Reconcile [Research Ship](../research-ship.md) checkpoints on resume and selective replanning.

## 1. Status

Read-only: `b3 guard list-runs --namespace research-ship` for all, or `b3 guard resolve-run --namespace research-ship [--run-id <id>]`. Report progress identity, units, blockers, PR/merge status, run status and next eligible work.

## 2. Resume

1. Resolve the selected run. Load plan, progress, evidence index, manifests and active findings needed for reconciliation. Skip completed logs.
2. Verify home/root/branch identity and `git merge-base --is-ancestor <run_base_sha> HEAD`. Completed implementation commits must descend their recorded base and be ancestors of current HEAD; validate scoped receipts/ledger before reuse. Preserve commits as history if proof is stale.
3. Reconcile active worker IDs, original read/write paths, mode, base and root; keep admission conflicts against live workers. Check isolated roots via `check-worktree --require-isolated`; use `--worker-bases` for mechanical attribution. Compare current dirty work with recorded dirty paths and ownership.
4. Reconcile contracts/sources below, then continue eligible stages. Where an open PR exists, confirm current branch target, PR/CI state without duplicate publication. Do not advance a blocked unit without cleared prerequisites.

## 3. Reconcile effective contracts and sources

1. Check each distinct needed manifest once with `b3 guard evidence-check --manifest-path <repo-relative-path>`. Pass all cited paths for that manifest in one `--source-paths` coverage check; this still hashes the whole manifest. `EVIDENCE_FRESH` keeps matching source rows; `EVIDENCE_STALE`/missing file maps named paths to source IDs and claim rows. Missing/corrupt manifest or unknown coverage revokes provenance for its group until checked. If a missing file prevents coverage of other group members, keep them unverified until rechecked. Recheck mutable upstream, edition, citation and condition changes as required. Verify drift against the old digest before replacing current references; do not use a new manifest as proof of old claims.
2. Seed affected claims/units from changed source IDs, requirements, effective contracts or invalid Git/verification artifacts. Traverse recorded claim edges and hard unit dependencies transitively from those seeds. Before use, revoke affected readiness (`draft`), integration (`pending`) and verify/review eligibility for affected outputs. Set affected units pending or blocked. Keep historical artifacts and identities. Restart only at the earliest invalid stage: C for missing or changed source snapshots, D/E for affected interpretation/verification, G/H for purely engineering drift. Keep independently justified unaffected claims, completed units and workers. If dependency or provenance coverage is unknown, block reuse within that scope until proven.
3. Parent records effective plan changes and bumps `version`; a clarification that preserves the contract need not bump. Compare per-unit `unit_spec_fingerprint` through changed inputs. Preserve `(subagent_id, dispatch_plan_version, dispatch_fingerprint)` and original admission scopes until exit even when readiness is revoked. Accept handoff only if dispatch identity, stage, and current effective contract match (unaffected workers can finish across plan bumps). Reject stale/late handoffs; use `--active-specs` and `--active-reads` for original scopes until workers stop, including when the unit is pending for redispatch.
4. Re-admit via `check-wave --partition` when multiple candidates or active workers exist, with `--verified-dirty-paths` for verified shared output. Use matching-stage `output_ready`/`integrated` only. Record `last_wave:`.
