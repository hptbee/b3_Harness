# v2.9.11 T008 — Review reuse behavioral and accounting audit

Status: **VERIFIED (conservative baseline preserved, zero unsafe reuse)** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## Accounting & snapshot-binding verification
Because T007 retained conservative material-tree invalidation (`NOT_DEMONSTRATED` for heuristic dependency-closure reuse), the candidate preserves 100% of v2.9.10 native accounting, blocker lineage, archive integrity, and exact snapshot binding:
- **Snapshot binding control:** `cargo test --offline --locked --test review_convergence_acceptance v299_f07_findings_are_bound_to_review_snapshot` — executed in Wave 2 verification.
- **Reconciliation controls:** `cargo test --offline --locked --test review_convergence_acceptance v297_reconcile_` (8/8 PASS): same-tree unit retention with mandatory cross/final staleness, L→XL budget deficit (`7/12` preserved, `5` remaining vs `6` required), blocker lineage preservation across repartition, immutable archive/history recovery, exact cap and exhaustion, split/merge without reusing unit IDs or altering `passes_used`, shared contract drift, and active Bugbot dispatch preservation.
- **50% invalidation hypothesis:** Not met on material-tree changes because selective cross-tree reuse without a complete dependency witness would violate INV1 (`zero unsafe reuse`). Honest disposition: `0%` reduction on material-tree deltas, `0` unsafe reuse, `100%` backward compatibility with existing ledgers and explicit-cap constraints.
