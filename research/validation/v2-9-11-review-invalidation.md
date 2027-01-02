# v2.9.11 T007 — Bounded incremental review invalidation

Status: **NOT_DEMONSTRATED (conservative invalidation retained)** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## Source audit & closure feasibility
Per REQ3, INV1, INV3, and Master Plan T007 AC1–AC2:
- `src/guard/ledger.rs:5999-6004` intentionally enforces conservative whole-scope invalidation (`if old_snapshot_tree.as_deref() != Some(&snapshot_tree) { dependent_drift = true; }`) because path extensions and module boundaries do not prove consumer isolation (embedded docs/assets, shared test fixtures, index/worktree drift at `ledger.rs:6022-6024`, `6092-6097`).
- `src/guard/inventory.rs:216-277` (`resolve_rel_import_target`, `extract_rel_import_specs`) is a lexical heuristic over quoted relative string literals (`"./..."`, `"../..."`).
- `src/guard/inventory.rs:733-762` inspects only the changed-file subset (`regular`) for review-unit grouping; it does not inspect untouched repository consumers and cannot prove absence of bare/package imports, Rust `use crate::`/`mod`, TypeScript path aliases, barrel re-exports, dynamic imports, `include_str!`, build scripts, or shared fixtures.

## Disposition
Because an independently complete bounded old/new dependency closure cannot be proven from native evidence alone without building a language/dependency graph engine (explicitly excluded by Master Plan Exclusions) or elevating lexical heuristics to proof (prohibited by Shared Contracts and INV1):
- **Retain existing conservative invalidation in `src/guard/ledger.rs`** (zero unsafe reuse).
- **Disposition:** `NOT_DEMONSTRATED` for selective cross-tree unit reuse.
- Same-tree unit reuse with fresh cross/final/behavioral checks remains intact and verified (`v297_reconcile_same_tree_reuse_stale_global_and_receipt_refresh`).

## Discriminating controls
- Baseline & candidate exact native controls: `cargo test --offline --locked --test review_convergence_acceptance v297_reconcile_` (8/8 PASS, verified in authoritative run `20270102-1054-v2911-adaptive-governance-dx`).
- 14-scenario published-native reconciliation matrix (covering all 12 owner scenarios: same-tree, unused/consumed docs, isolated module, direct-only, direct+transitive, shared contract, shared-contract consumer, graph drift, unknown asset, repo policy, personal policy, rename, delete) frozen in [T002 baseline](v2-9-11-ledger-baseline.md): 4/4 retained on same-tree, 0/4 retained on every material/policy/graph/rename/delete/opaque mutation, 0 unsafe reuse, 14/14 archive/charge integrity preserved.
