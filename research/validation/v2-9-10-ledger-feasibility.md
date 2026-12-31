# v2.9.10 Wave 1 — Ledger feasibility

**Boundary:** exact released v2.9.9 executable (Windows 2.9.9), report-only branch base `28f4f281`, audit source `e8ed2e3`; synthetic disposable repositories, not a historical benchmark replay. No real campaign ledger was changed.

## Source audit

[Manual capacity planning](../../review-loop/hierarchical.md#manual-capacity-planning) already instructs forecasting before init, including XS/S/M required ledgers via [strategy](../../review-loop/strategy.md). [Charge accounting](../../review-loop/spec.md#ledger-charge-accounting) charges terminal unit, required cross-unit and final stages separately. Bundled specialist reviews do not automatically add a charge; unbundled obligations and Bugbot may add charges. Cap preference observed `b3 config get --key review.max_iterations` = 5. Init defaults S/M to configured preference, L/XL to 12, XXL to scaled capacity ([ledger.rs](../../src/guard/ledger.rs), lines 429–442, 6563–6580, 6690–6829). Init records pending work without comparing minimum outstanding obligations against the initial cap. Existing proposal requires reconciled material scope growth; unchanged shortfall is not an eligible adaptive increase (lines 4952–5003, 5232–5278).

## Native reconstruction

Source: fresh isolated Git repositories with one README base, then small Rust files in distinct module directories, first module under contracts. Native commands: `b3 guard review-inventory --base-sha <fixture-base> --target-ref <fixture-head>`; `b3 config get --key review.max_iterations`; `b3 guard new-run --namespace ship --slug ledger-case-N`; `b3 guard resolve-run --namespace ship`; `b3 guard review-ledger --action init --ledger-path <fixture-ledger> --base-sha <base> --target-ref <head> --review-independence INDEPENDENT`. No actual review completion was recorded. Proposal and gate used the same ledger/base/target, `--action capacity-proposal` and `--action check`. These command templates substitute the frozen synthetic fixture identities recorded privately.

| Case | Native scope/risk | Units | Final required | Init cap/spent | Lower-bound fresh charges | Slack | Actual init / proposal / gate RC |
| --- | --- | ---: | --- | --- | ---: | ---: | --- |
| docs control | XS LOW | 1 | false | not initialized | ledger-free eligible | N/A | inventory 0 |
| U4 | S HIGH | 4 | true | 5/0 | 5 | 0 | 0 / 2 / 2 |
| U5 | S HIGH | 5 | true | 5/0 | 6 | -1 | 0 / 2 / 2 |
| U6 | S HIGH | 6 | true | 5/0 | 7 | -2 | 0 / 2 / 2 |
| U8 | S HIGH | 8 | true | 5/0 | 9 | -4 | 0 / 2 / 2 |

All five inventory calls and cap lookups returned 0. All four S/HIGH ledgers initially report budget OK, cross-unit N_A and final PENDING, including three infeasible lower bounds. All four proposals failed closed with no reconciled scope-growth history and left the ledger hash unchanged. All four gates returned incomplete (pending unit). The architecture specialist was recommended; no discretionary reserve or unbundled additional charge is included in the lower bound. Zero slack does not provide remediation headroom.

Positive growth control: four 450-line synthetic modules classified L/MEDIUM, 4 units, cap12/spent0. After eight 600-line additions and a retained-anchor edit: XXL/MEDIUM, 12 units, cross and final required. Native reconciliation RC2: remaining12, minimum14, deficit2. Read-only capacity proposal RC2 and ELIGIBLE: proposed cap32, additional20, slack18. Native disposable adaptation RC0, cap12→32, spent0 preserved, gate acceptance NOT_EVALUATED. Final cross/final remain STALE, actual gate RC2 (unit U01 stale). This proves applicable growth behavior, not review completion. No actual historical charges were simulated as authentic reviews.

Resume arithmetic for the specified one-stale-unit scenario is cap7, spent5, stale unit1 plus outstanding final1 = remaining2/minimum2/slack0. Native reconstruction used five S/HIGH units at explicit cap7, independently reviewed each exact fixture unit and recorded five REVIEWED charges (five RC0) without claiming specialist or final PASS. After editing only group04 and reconciling, native RC2 preserved 5/7 charges but invalidated all five units, final STALE, remaining2/minimum6/deficit4. The absence of per-unit receipts is a separate evidence limitation, not the cause of this approval invalidation: ledger.rs intentionally sets dependent_drift for any material whole-tree delta until complete dependency closure is proven. Read-only proposal RC2 EXPLICIT_CAP_RESTRICTION, cap7 unchanged and hash preserved. Thus the actual observed invalidation was stronger than the proposed one-stale scenario; the exact one-stale state remains unproven and must not be manufactured. Raw resume and proposal SHA-256 cb7fcb3e53141cd4b7b29d3c337bc37b1e127b192b67963812ab52fbcd25c5d0 and e8250bb48da693c5c4eb8b26e7e69c32e15711cb232c072a7af4ebb1829d3be0. The existing historical source tests include `v297_capacity_proposal_preserves_ledger_and_adapt_requires_verified_growth`, `v297_adaptive_capacity_rejects_deficit_without_growth_and_growth_without_deficit`, and `v299_t007_fresh_required_review_obligations_fail_closed`. They were inspected, not executed. The native replay preserves genuine synthetic charges; the exact single-stale-unit control remains a gap. Separate verification-without-review control on frozen U4: full-scope verify-run RC0, 199 ms, receipt SHA-256 6ed1b2ac09ab13f32b4113639e079186389e2c1a87418ddba19551869f6c75c5; command checked all four synthetic files for the expected function. Ledger check with the receipt returned RC2, unit U01 PENDING. A valid verification result is not formal review acceptance.

Raw private result SHA-256: five-case matrix `3c2b8c9b1731703d5b5b1bee1eab884dce0961f9a15c36857c71df2f0e0c452e`; growth `a6993f481bbaf18ba72f0134490db9c4cc5e45c94c406323b194cce6ac4c4164`.

## Ranked recommendations

1. **KEEP/APPLY NOW.** Before any required ledger, reuse current inventory and calculate the effective local lower bound, reserve and cap source. Owner-approved initial cap or legitimate split only under the existing contract. No reset and no silent growth.
2. **INVESTIGATE** a read-only native initial feasibility diagnostic before init, displaying effective triggers, cap source, pending minimum, deficit, reserve and shared-budget uncertainty. Test all cases above plus explicit hard cap and genuine growth. Do not promote without owner approval.
3. **KEEP** adaptive growth fail-closed, not an answer to unchanged initial shortfall. Keep mandatory independent reviews and receipt coverage distinct.

The historical benchmark chronology is partial; the observed shortfall could reflect missed manual steps, unclear operational guidance or authorization constraints. This audit does not establish which occurred in each historical attempt. The current plan-only candidate S/LOW, one unit, final false was ledger-free. Re-evaluate cumulative real candidate before final review.

Native scoped report receipt under Master Plan v3 checked whitespace in the scoped staged Markdown diff; that command alone cannot prove that a change was staged or that the expected path changed. The separate native precommit guard checked staged scope and receipt binding at delivery. Substantive evidence and independent review above remain separate obligations. No prior fixture result is reclassified as a fresh production check.
