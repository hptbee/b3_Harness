# v2.9.11 T009 — Proven bounded verification selection

Status: **ALREADY_SUFFICIENT** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## Source audit & evidence
Inspected `src/guard/scope.rs:1155-1310` and `1715-1756` (`recommend_verify_scope_with_delta`) alongside the frozen T003 55-probe scope classification matrix and 30-run Node/TS + React/Vitest producer-consumer cohorts:
- Every `full` escalation in `scope.rs:1248-1310` maps directly to a mandatory safety boundary:
  - `CRITICAL` risk (`scope.rs:1256`)
  - Dependency/config manifest (`scope.rs:1259-1267`, checked via `verify.rs:430-455`)
  - Shared contract (`scope.rs:1268-1273`)
  - Behavioral instruction path (`scope.rs:1274-1279`)
  - Broad size `L|XL|XXL` (`scope.rs:1290-1292`)
  - `>= 3` distinct non-test/non-doc code module groups (`scope.rs:1293-1304`)
- Localized changes (`noise_or_clean_only`, `docs_or_tests_only`, `localized_scope`) already receive `scoped`.
- T003's seeded producer mutant (`Math.round` → `Math.floor`) proved that direct-file-only selection escapes unchanged consumers (`2/2` PASS direct vs `2` FAIL in unchanged consumer and FULL). Therefore, no automatic downgrade of mandatory `FULL` or unproven closure is justified.

## Disposition & verification
- **Disposition:** `ALREADY_SUFFICIENT` — no production edits to `src/guard/scope.rs`; mandatory `FULL` triggers unchanged.
- **Verification selector:** `cargo test --offline --locked --test guard_security_and_behavior f13_delta_manifest_lockfile_and_contract_changes_preserve_full_verify_scope` (executed in Wave 3 verification).
