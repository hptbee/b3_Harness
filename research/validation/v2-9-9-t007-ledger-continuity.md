# v2.9.9 T007 — Review ledger revision continuity

## Baseline and disposition

- Campaign baseline `97b3ad1afb6527fdb4062861bf77936067d4a997`; plan v3 worktree base `98837b5b9bf77a2e2c6c16be89c06029e492ef30`. Published Windows v2.9.8 executable SHA-256 `4775632A29A0EAAEF2D5AEC6A38C91289F968FFE0354FE8DFE7B89E7D32EBE6C` (`b3 2.9.8`). All characterization used isolated disposable Git repositories and state; no prior real ledger was changed.
- **Normal same-base continuity: existing capability sufficient.** Explicit local branch ref stays stable while the committed snapshot advances. Small XS/LOW fixture: initial unit approval 1/5, descendant reconciliation invalidates U01, explicit fresh independent review and valid full fixture receipt restore native ledger PASS and exact-target local `PR_READY: auto_merge=disabled`, charges 2/5. A literal predecessor target refuses retargeting and exact new target merge-policy rejects the mismatch.
- Four-unit L/MEDIUM fixture (1800 lines): initial reviewed U01–U04 + cross-unit + final=6/12. One descendant edit invalidated all four units and original full receipt; reconciliation preserved 6/12, remaining minimum=6. Fresh receipt and actual fixture review statements restored native `LEDGER_GATE_PASS` and local `PR_READY` with exact cap 12/12, chronological pass log retained (bundled cross/final cost two). Native ledger acceptance is not merge authority.
- Historical v2.9.7-like scope/capacity/base control: advancing the independent integration base failed closed without changing ledger bytes; same-base L→XL scope growth after exact-cap completion preserved 12/12, remaining 0/minimum 6/deficit 6. Native proposal rejected growth as ineligible (same standard cap 12/4 units). Moving integration bases (T014), Bugbot budget (T015), and early capacity forecast (T016) remain separate.
- **Fresh mandatory review defect: confirmed.** A fresh XS/CRITICAL ledger with unit review and full fixture receipt, but no required behavioral/final-review fields, incorrectly returned both standalone `LEDGER_GATE_PASS` and target-aware local `PR_READY` on baseline. Reconciled path correctly required both; standalone checker tested absence only on reconciled lineage. The formerly accepted evidence was insufficient, not an authority waiver.

## Minimal implementation

Use existing explicit `refs/heads/<authorized-branch>` for evolving committed campaigns; keep exact reviewed `snapshot_sha` in approval updates, immutable committed SHA for final target and fresh receipt. No new retarget operation, no automatic approval, no migration/reset. Canonical specification, hierarchical init example and research-ship reference describe this distinction.

Fresh applicable init writes outstanding required behavioral dimensions as UNVERIFIED and required final review PENDING using existing native inventory guidance when no explicit values are provided. Current shared ledger checker rejects absence of mandatory fields regardless of reconciliation history. Existing validation of explicit statuses, receipt freshness, independence, specialist coverage, charging, archive identity, ancestry, reconciliation and exact-target merge-policy remains unchanged. The merge-policy consumer already uses the same ledger gate; no divergent new implementation was added. Historical complete legitimate evidence remains usable unchanged; an incomplete historical record cannot certify current readiness merely because fields are absent.

## Controlled verification

New native regressions use disposable real Git/CLI entry points and real small fixture receipts; no live provider, actual campaign ledger or merge mutation. Baseline RED against unchanged production: exact `v299_t007_fresh_required_review_obligations_fail_closed`, RC101, 0/1 passed, 74 filtered, actual assertion expected RC2 but received RC0 `LEDGER_GATE_PASS`. Raw SHA-256 `4426D24877EC19064A3505AA219A442109D7A8FEE24346C3D5DE79382090D1E9`. Two earlier setup attempts failed before compilation because Professional vcvars64 pointed at absent vcvarsall; corrected by using installed BuildTools, no product change. Corrected-source selector prefix `v299_t007_`: RC0, 2/2 (73 filtered), 27.41 s, raw hash `F25A4ECDB05B73456FFBD0D3CCB75BC00BDC58B42FD6B611330199E7A6EDAE07`. Direct native coverage includes missing mandatory fields, insufficient final approval despite complete coverage, committed merge-policy parity, legacy missing fields byte preservation, explicit branch exact-cap continuity, literal mismatch, stale approvals/receipts, complete history preservation.

Characterization artifact digests (disposable, not project ledgers): low predecessor archive `D68457C3B6BF569D0C11A46BF0FE40CDA7E4AA7FEF8F1D925EE18FB5A8DB9E29`; CRITICAL incomplete control ledger `0F7B4970AD6CA127EDC694CC47686678DC867AF6D9C96A7B1BA59338979A89C1`; four-unit initial 6/12 archive `EA5DED4589568D934D615D4CED8CEBFF34686DBFD654E37730ACD4FDD9B0286B`; later 12/12 archive `7C9F49A349519BB13CB64A28D3FF09CF8862770C45242612CE12C9707640C4D2`. Native old/new fixture receipt identities `713FD45E04EF0B2DAFE342EB7361E6E4EAA85870024A0DF908F1FBBC51CDD976` and `6DF355EF4DB0A082A8B36550EA8F76C1E1778A692BE7E9814D7502CA7103A774`.

Windows pinned Rust 1.100.0, locked/offline, two build jobs, separate target and state; raw logs are external. Strict context recheck after reducing redundant workflow wording RC0 (13,567 B always-on; 0 warnings). No causal throughput or billed-token improvement claimed by T007.


Additional final witness and unchanged regression coverage (all RC0, 0 failed/ignored):

| Selector | Outcome | Raw SHA-256 |
|---|---|---|
| `v299_t007_` after adding independence and incompatible-target controls | 2/2; 73 filtered; 26.25 s | `51829090F70B2B65767C8AB12EAFFBE3B029B05FB541F43EC3BD4564FC3A520E` |
| `v297_reconcile_` | 8/8; 67 filtered; 126.30 s | `855D9BB9C6029666E3BD19D6B3C6BE91692C06303CE8D50CCB2BD34B5EF2C886` |
| `v29_guidance_behavioral_coverage_and_final_review_gates` exact | 1/1; 74 filtered; 16.13 s | `E6D81F4DFF47156DC86429EFF2C37ECE3D1E401EAD77EB8492823B7CF2AAFD9E` |
| `v297_capacity_proposal_preserves_ledger_and_adapt_requires_verified_growth` exact | 1/1; 74 filtered; 74.58 s | `3E86A6C735A54F63BB2FC59DCE21655BA7C83ECE88CE3703EF3DB3D4CDE7CA6B` |

Existing selected preservation suites exercise same tree, stale receipt/global evidence, L→XL deficits, structural add/remove/rename/blocker lineage, interrupted/concurrent reconciliation, incompatible base/divergence, exact-cap and exhausted ledgers, partition split/merge, shared contract drift and active Bugbot preservation (not a new Bugbot mechanism). New controls additionally reject UNKNOWN or SINGLE_AGENT_LIMIT after otherwise complete fresh evidence and verify that direct merge-policy rejects both a literal old SHA and incomplete current coverage. Historical evidence remains separate.


The complete affected `merge_policy_security` suite was executed once (30 identities): RC101, 29 passed, 1 failed, zero ignored/filtered, 350.20 s, hash `11DD5639A5D962E15C14F5074AE925F969293AB398C0408EF03C94FE53956DEE`. The existing risk-ceiling fixture relied on the corrected omission, so it could not reach its intended policy assertion. Only its two HIGH-risk fixture setups now record native required coverage and final review; the original risk-ceiling assertions are unchanged. Exact repaired selector `policy_toml_risk_ceilings_dual_conflict_invalid_and_tamper_guards`: RC0, 1/1, 29 filtered, 54.23 s, hash `8A4C3508875F44229021EE1B0047E6D2D8D02D929600EA905718D8E902A3A14D`. This is 29 unchanged passing cases plus one separately corrected passing case, not a fresh 30/30 run on the final test tree. No repeated full suite.

Cumulative follow-up: source inspection found two analogous old fixture assumptions outside T007's initial allowed paths (`review_ledger_security_tamper_and_independence` and `f06_lifecycle_selective_replanning_and_decomposition_scenarios`). They are disclosed to Parent for narrow plan amendment, native characterization and fixture-only remediation; not silently modified or certified by task-local checks.

## Rollback and ownership

One T007-only source/test/docs/report change; revert scoped commit with renewed affected verification. Native existing reconciliation and historic accounting remain unchanged. Prior v2.9.7 and v2.9.8 owner exceptions expire; no policy bypass or release authority. Independent review and integrated release gates remain separate.

## Wave 1 cumulative sibling fixture remediation (plan v5)

Cumulative clean base `3028cbbc1b8f75b306a74f7a5eca74090616efb6` incorporates T005/T006/T007. Both originally suspected sibling fixture failures were independently reproduced on this exact corrected production source before changing either fixture. The new native gate correctly rejected the missing mandatory review evidence. The first setup repairs exposed two further prerequisites within those same selectors: H08 negative controls needed other mandatory review fields completed to reach the intended UNKNOWN/SINGLE_AGENT_LIMIT diagnostics, and f06 needed six charged reviews (four units, existing voluntary cross review, required final review) rather than the default cap five.

Changes are limited to native setup of these two disposable tests: derive required dimensions from native initialized ledger, record actual fixture INSPECTED and final-review states through supported update; H08 preserves the original independence failures and irreversible SINGLE_AGENT_LIMIT controls; f06 initializes the exact six-charge budget and asserts 6/6. No post-initialization cap raise/reset, real ledger modifications, production source changes, receipt weakening or original substantive assertion removal. The actual default-five budget rejection is retained as positive fail-closed evidence.

| Exact selector / phase | Actual result | Raw SHA-256 |
|---|---|---|
| `review_ledger_security_tamper_and_independence` clean base RED | RC101; 0/1; 72 filtered; 9.64 s; UNVERIFIED | `009BE8A4C50C2C28D446557457FF5B63204F13C491442346EC0C65B0AD8ED3AF` |
| `f06_lifecycle_selective_replanning_and_decomposition_scenarios` clean base RED | RC101; 0/1; 33 filtered; 18.27 s; UNVERIFIED | `B9825637D16AA3F37D3ADEB6DE2E4CF38E072F278B41FE59E21D0EE4374DEDBB` |
| Guard first fixture repair | RC101; 0/1; 28.27 s; H08 unrelated mandatory prerequisites | `3C7A5A616210ACE96E6689D50C2FC4C5E915491F4069A621FEE01683E97BD0EF` |
| f06 first fixture repair | RC101; 0/1; 17.06 s; actual budget exhausted (6/5) | `DFE80402A79C36C61884D1D6A479911A20D89A56B73707B72D3DBB8901B79D80` |
| Guard final fixture repair | RC0; 1/1; 72 filtered; 37.31 s | `05903CAC1838329DD586A6167BBC3510A320F97AFC7ABE59EEC1B499774A63B0` |
| f06 final fixture repair | RC0; 1/1; 33 filtered; 18.13 s; exact 6/6 assertion | `8DF67FCEE40B04D73DA83D4EC2F5803C66F8202C058D55FC3D39256BA11CAD6C` |
| Cumulative T006 tier selector | RC0; 1/1; 33 filtered; 8.34 s | `1D48EB66C7ED32E68B0A1148ABE7A55CF8BDDBA2D98AB832FDE5B27CFEE88F9B` |
| Cumulative T007 new selector prefix | RC0; 2/2; 73 filtered; 19.05 s | `C3131A8A5EF9710CC69F2BDAC1A80644473DFF7E152DC631304D9BDC997B7500` |
| Cumulative T005 ownership barrier selector | RC101; 0/1; 72 filtered; 58.87 s | `2379F7DF81FFC42285AC18354F2FF39632FBB320AE6435181C3CD508CF24BED5` |

The T005 failure is preserved and remains a separate fixture follow-up, not certified by these two sibling fixes. Actual native distinct-scope child returned VERIFY_PASS after 25.289 s while test marker-start assertion was false; source inspection by T005 author identifies its 25 s silent self-release and sequential 10 s marker observations as a concrete fragile barrier, with another compile active. Parent directed a deterministic barrier repair by the T005 author rather than rerunning a known fragile test solely for PASS. T005 production correctness is not adjudicated by this failure alone. No T005 selector edit here, no idle rerun initiated, no cumulative full native PASS claim.

Windows actual Rust 1.100.0 locked/offline, private target, max two build jobs; each RED/GREEN invocation used exact selector (`-- --exact --nocapture`) except T007 prefix selected exactly two with two test threads. Raw logs held external. `git diff --exit-code HEAD -- src Cargo.toml Cargo.lock` RC0 proves production identity retained; T006/T007 actual selector sources unchanged. No full suite rerun.


## Final native sibling fixture correction (plan v8)

The first actual full Linux proof at frozen `887f02f57f56fa6656d6a8823783d9b32e67efd4` / tree `00b23f29a5eaa9510e0f5c3a3cff71e4973e2c38` returned child RC101/native RC1: 891 passed, 7 failed of 898, 16 suites, review_convergence_acceptance 68/75, zero ignored/measured/filtered. Raw native receipt/log SHA-256 `d3269b9935cd0718a97a8ab4ecbc60cd85588dc78585122883d967206ab1cd74` / `bfca0d91c1317cc989be0f3c0c97cd0f2629595cedbc375eb2b7992f638912cb`. Independent source/raw reviewers confirmed all seven initial positive setups lacked T007's newly mandatory coverage; no demonstrated production defect. Historical FAIL retained.

The patch changes only seven existing fixtures in review_convergence_acceptance.rs: use the actual scope-derived coverage and final review prerequisites in the initial fixture setup; strengthen six specialist-negative diagnostics while preserving every original outcome, receipt, cross-unit/stale and budget assertion, both R7 cases and required Bugbot case. No production change, cap increase, shared fixture initializer broadening, gate weakening or real ledger mutation. Independent final patch review ACCEPT (patch SHA-256 `ac8a2447ea83c1ae449963ead14c605f0c2174510dcc3c12c48e52603bab1b60`).

Targeted native Linux exact local corrective candidate `b2ff9142873f6d270a584009e4a5ffb969355ecc` / tree `5144c2469a617f90e28c44b4f070d82044b4c247`: Rust/Cargo 1.100.0, locked/offline, one native test-harness invocation with ten exact selectors, RC0 10/10 passed, 65 filtered, zero failed/ignored/measured, 5.97 s test time, 17.4 s including compile. Seven formerly failing selectors plus both v299_t007_ cases and v29_guidance_behavioral_coverage_and_final_review_gates. Clean tree and identity checked before/after. No combined historical full-suite PASS; fresh exact full proof remains required after final tracked refreeze.
