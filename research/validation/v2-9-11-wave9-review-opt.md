# v2.9.11 Wave 9 — Review Loop Optimization (T024–T028)

Status: **IMPLEMENTED & VERIFIED** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## Deliverables
- **T024 (Incremental review affected-scope resolution, `src/guard/scope.rs`):** Added `derive_delta_affected_modules` to `b3 guard diff-scope --prev-sha`, emitting `delta_affected_modules=<csv|none>` and `delta_unchanged_modules=<csv|none>` using existing `get_raw_module_group` while leaving mandatory `FULL` triggers untouched.
- **T025 (Review finding deduplication & reopen, `src/guard/ledger.rs`):** Added `normalize_and_dedup_findings(prev, incoming)` to deduplicate structured `<ID>:<STATUS>` finding entries by normalized key (preserving distinct keys and provenance) and automatically transition previously `FIXED`/`VERIFIED_FIXED` keys to `REOPENED` when reported again as `OPEN`/`CONFIRMED`/`NEW` (automatically blocked by `contains_unresolved_finding_word`). Unstructured plain-text findings pass through unchanged.
- **T026–T027 (Delta-only re-review & adaptive termination, `review-loop/convergence.md`):** Codified delta-only re-review routing using `diff-scope --prev-sha` `delta_affected_modules` (widening on contract/boundary/shared/unknown impact) and clean termination once confirmed blockers are resolved and verified without opening loops for optional preferences or dropping blockers on cap.
- **T028 (Review Ledger consumption optimization, `src/guard/ledger.rs`, `src/cli.rs`, `src/lib.rs`):** Added opt-in `--idempotent` flag to `b3 guard review-ledger --action update` so replaying an identical `REVIEWED` update on the exact same `unit_tree_hash`, `findings`, `specialists`, `rationale`, and `verify_receipt` incurs `0` additional pass charge (`idempotent_noop=true`), while preserving default behavior and all historical charges.

## Verification
- `cargo test --offline --locked --lib --test review_convergence_acceptance v2911_` (R01 headroom, R02 distinct local IDs, **R07** ambiguous-prefix & order-independent bare-ID protection, `FIXED→REOPENED` blocking `REVIEWED`, and `--idempotent` zero extra pass charge)
- `cargo test --offline --locked --lib --test guard_security_and_behavior -- v2911_r04_ v2911_w9_w10_` (`src/guard/scope.rs` advisory `delta_affected_modules` + `delta_review_hint`)
- `cargo test --offline --locked --test eval_contracts`
- `b3 context measure --strict`: `13,567 B`, 0 warnings.
