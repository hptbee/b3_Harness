# T013 — Independent review reuse and delta invalidation

**Author result: KEEP existing conservative native behavior; DEFER speculative dependency-closure expansion.** T007/T011/T012 are integrated at the exact current source below. Independent accounting review of this report is pending; this is not a campaign ledger acceptance.

## Historical authority and custody (not current evidence)

Actual public source 6aa7078dd5f93e10559f1d9e9454c71193a3fcd8, tree d4be3af15a693af80c6604f7c4e72bf25e32aed3, clean. Linux cloud pinned Rust/Cargo 1.100.0, one offline locked debug build (49.82s), binary SHA256 4bdc0c48ad3be8c900e458c3d8e5661fff080175f499d018e8a143899bd83184. Exact raw commands, candidate IDs and actual disposable ledger/receipt states packaged in archive SHA256 28021cec59fe55e63e0126b5e8ef7015e2d94fa35e265612b58c66bf980d4a95 (Library libfile_ee944cfce6508191a785d95a286fba08); 24-file separate manifest SHA aadb91544d8dac95ee47de9b77283cc7c7abb2db0b1f3e394d708b956b5f9171 (libfile_3798ab9fcf9481918514d5fe2424d31e). Native log SHA 733477b6a20750648ee7d4a00123325b1f9907965b9f68590c4f9c532896c796; runner RC0, 84 driver commands (Git40 RC0; native36 RC0/8 expected RC2), not independent reviewer counts.

## Characterized native behavior

| Case | Before | Reconciliation/acceptance |
|---|---|---|
| Same-base L MEDIUM 4 units, same-tree descendant | 6/12 PASS | all four approvals reused; receipt refresh U01–U04+LEDGER; minimum 2 new charges |
| Exact receipt identity | old full verify-check RC0, same tree | committed ledger gate RC2 old exact HEAD; only fresh exact receipt and actual fresh cross/final transitions restore gate PASS at 8/12 |
| Material local edit | 8/12 | all four invalidated, receipt stale, minimum 6, remaining 4, deficit 2 |
| XS HIGH shared contract 2 units | 3/5 | all stale; receipt stale; deficit 1 |
| Same-tree review policy drift | 1/5 | U01 invalidated; original charge retained |

Synthetic native review transition fixtures only (not actual independent human/model review); same-tree case saves four synthetic additional review charges compared with redispatching all four units plus cross/final. No measured lifecycle/model/time/cost improvement. No safe material partial reuse demonstrated: current conservative invalidation is correct when dependency closure is unavailable. No production change justified by these observations alone.

## Exact post-T012 current validation

Source commit `c7ffaca4e9ed6918047f3b0f777cee9edc5a2d0d`, tree `9ef321661dcf49f37d903de12e72acca2df3dd53`, clean before validation. Linux x86_64 pinned Rust/Cargo1.100.0. T012 recovered authority built pre-report tree `d922a06901f2b94b5c356172ec1e80f4ac269589` (only evidence-report change to current tree), binary SHA256 `b80f4440aa4734e12eb095c2af1dda5c6b0a13371a2d38d93f60b9a3da728903`; independently confirmed exact source equivalence. Private current-source targeted Cargo build used two jobs and its own target, native binary SHA256 `69496d8001f5fa776069ce1c54176c34500039f60572e7027a6983feb4656c43`.

- Native recharacterization of L/MEDIUM same-tree, material change, shared contract, policy drift and receipt controls: RC0, 84 driver commands (Git40 RC0; native36 RC0/8 expected RC2); log SHA256 `88e7039528157e8a7cab3a7041a82e2a4fba351ea8de2e06f372244e285420f6`. Reproduced historical outcomes with exact current authority.
- Six-size actual lifecycle: RC0, 259 driver commands (Git90 RC0; native148 RC0/21 expected RC2), SHA256 `24e926a10de5cb9f7dcc6541f1e71bfe285659d66d4e8dfac39d19825ee1d31b`. Driver command counts are not independent reviewer counts.
- `cargo +1.100.0 test --locked --offline --test review_convergence_acceptance v297_reconcile_ -- --test-threads=1`: RC0, 8 passed, 0 failed/ignored/measured, 67 filtered; build 1m56s; test execution 29.67s. Native integration selectors: active_bugbot_dispatch_preserved, exact_cap_and_exhausted, history_recovery_concurrent_and_invalid_state, l_xl_budget_deficit_and_material_dependency_drift, native_partition_split_and_merge, same_tree_reuse_stale_global_and_receipt_refresh, shared_contract_and_legacy_advance_requires_reconcile, structural_changes_and_blocker_lineage (all prefixed v297_reconcile_).
- Test stdout SHA256 `539050f46fb30fe1bc3e2d12aacad1c6685f9fe36f3a09b2c6a1e593737804b9`, stderr SHA256 `367afae69af64d9995b0e64aff70cd34bbf712e6a313405129ca381b6bf20eb0`, integration test executable SHA256 `6e442ad3c8009f2dba8dceffa79d1875d52b213ef01596f6eff674d5b7d134a4`.
- Durable current archive SHA256 `ae48a333f41af79e3e0d77b5c0b46ca0c09c1aade1c56aeca9506866c40fc129`, Library `libfile_d3f9c6303edc819187a43803b5e17abe`, 82/82 manifest entries verified; contains actual command/raw logs, receipts, ledgers and predecessor evidence from disposable cases. Exact source and binary identities recorded.

### Measured native charge matrix (AC1)

Six separate LOW risk synthetic review lifecycles, each with actual size classification, native initialized default cap, full receipt, unit approvals and applicable global review transitions. All initial and same-tree gates returned native PASS after fresh exact receipt and applicable global review; no synthetic approvals are represented as actual independent human/model review.

| Size | Units | Default cap | Initial completed charges | Review-only same-tree extra charges | Material mandatory lower bound | Deficit | Actual corrective charges/outcome |
|---|---:|---:|---:|---:|---:|---:|---|
| XS | 1 | 5 | 1 | 0 | 1 | 0 | 1 / PASS |
| S | 2 | 5 | 2 | 0 | 2 | 0 | 2 / PASS |
| M | 4 | 5 | 4 | 0 | 4 | 3 | 0 / BLOCKED_DEFICIT |
| L | 4 | 12 | 6 | 2 | 6 | 2 | 0 / BLOCKED_DEFICIT |
| XL | 4 | 12 | 6 | 2 | 6 | 2 | 0 / BLOCKED_DEFICIT |
| XXL | 12 | 32 | 14 | 2 | 14 | 0 | 14 / PASS |

Review-only means an unchanged tree moved to a new committed HEAD; corrective means actual changed file content after that descendant. A blocked row records no corrective dispatch or charges, **not zero required corrective review**. Reconcile preserved historical charge logs and invalidated all units on material edit. All old receipts failed on material change. Same-tree receipt-only refresh consumed no unit charges; mandatory global re-review still charged two in L/XL/XXL. No cap increase/reset or real campaign mutation. Native default caps are constraints, not guarantees that all possible retries fit.

### Negative scope and limits (AC2)

Current exact controls cover same-tree versus shared/material drift, policy drift, scoped/full receipt identity, partition split/merge, stale target/merge-policy rejection, invalid state and concurrent history recovery, exact-cap/exhausted, active Bugbot, and unmappable blocking finding preservation. Shared-contract test requires old specialists cleared on all affected units. Prior T007 fresh independence/behavior/final review obligations and explicit UNKNOWN/SINGLE_AGENT_LIMIT rejection remain unchanged in ledger production source; those T007 targeted tests were independently executed earlier, not rerun as a new current suite claim. Current synthetic acceptance checks require independence INDEPENDENT and actual required behavioral/specialist coverage. The source comparison from 6aa7078 to current confirms only verification production changed, not ledger or native inventory. No semantic dependency closure proof for partial material reuse; conservative invalidation is appropriate. No newly demonstrated production defect; no protocol, default budget, context, command, dependency, migration, or gate policy change.

The existing workflow already explains reconcile, invalidation refresh and restrictions on adaptive transitions. No additional instruction or production edits justified. No lifecycle, model, time, token or cost efficacy conclusion. Final acceptance requires separate independent review; no formal campaign LEDGER_GATE_PASS or merge authorization claimed.
