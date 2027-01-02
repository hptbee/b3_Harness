# v2.9.10 — Quality comparison and experimental boundaries

Read-only comparison under [matched-task pilot protocol](../../docs/evaluation.md#matched-task-pilot). Baseline released source `edb9a9ce2e2a6c2deac459bf51a638800291db5d`; campaign base `28f4f281`. Use the three separate [historical populations](v2-9-9-benchmark-summary.md), not pooled.

## Native vs B3: historical observations (not a new matched trial)

| Population | Native | B3 | Interpretation |
| --- | --- | --- | --- |
| [#189 primary small-task](v2-9-9-primary-benchmark.md), 180 assigned/observed per arm | 179/180 fully passing | 177/180 | 356/360 fully passing; 5,936/5,940 checks (Native 2,969/2,970; B3 2,967/2,970); 177 pairs both pass, 2 Native-only, none B3-only, 1 both fail. Original frozen and supplemental checks reached ceiling in both; sparse probe 1 vs 3 failures on Terra. No general correctness improvement. |
| Same primary: plan rubric | Astra 183, Sol 265, Terra 202 /360 clusters each | 201,285,214 /360 | +18,+20,+12; overall 650/1,080 vs 700/1,080 (+4.63 percentage points); higher plan coverage, not evidence of delivered behavior |
| Same primary: known review roots | 327/330 | 329/330 | +2 repeated synthetic root witnesses, not independent production defects; no distinct unsupported extras scored |
| Same primary: cumulative task-start→first-freeze time | 3,394.551 s | 4,303.024 s | +908.473 s / +26.76%; sum across equal arm counts, not campaign calendar time. Astra +39.7%, Sol +7.4%, Terra +41.1%; Sol median lower, upper tail worse |
| Same primary: native receipt before first freeze | N/A | 167/180 | 12 late-only, one actual failure; distinct from review acceptance |
| [#190 HARD/EXTREME](v2-9-9-hard-extreme-benchmark.md) | Not comparative | Not comparative | Historical epoch 47 artifacts, 1 timeout, 7 blocked, 5 prepared not dispatched, 210 pending (270). Exposure invalidates independent comparison. Restart epoch 1 completed, 5 blocked credits, 264 pending; do not combine. No five-repeat result, no matched final pair in restart. |
| [#191 exploratory](v2-9-9-dot18-exploratory.md), 9 assigned per arm | 9 completed | 7 completed, 2 blocked | 16/18 completed, 17 B observations, 16 D snapshots. B mechanical acceptance 9/9 and 8/8 observed; all 8 matched B pairs ties; D named cases 183/183 Native and 145/145 B3. Combined D observed 3/9 Native vs 5/7 B3; assigned 3/9 vs 5/9. |
| Same #191: seven matched D combined acceptances | 2/7 | 5/7 | Four B3 operational wins, one N win, two ties; two actual independent common-review differences, one artifact location scope rejection, one Native review unavailable. Not four proven quality wins. |
| Same #191: matched D execution | 242 commands, 610.42 s mean | 472 commands, 852.65 s mean | +230 commands (+95.04%), +242.23 s (~39.7%); scheduling/coordination confounds; counts are not a classification of redundancy. |
| Same #191: B mean / median | 119.54 / 102.39 s | 181.13 / 169.45 s | B3 slower all eight observed pairs; not live component attribution |
| Same #191: remediation & formal proof | 1.43 mean rounds | 1.71 mean rounds; 7 exact final receipts, 2 snapshot ledger passes (one late) | Not demonstrated review-round reduction; ledger/receipt/final quality distinct. Composite 100-point score unavailable because masking/independence not established. |

Primary scope 343 XS /17 S, zero M/L/XL. Exploratory observed native scope S/M HIGH, not XL. No model ranking, statistically reliable broad quality gain, causal component attribution or general XL efficiency claim. First-pass and final acceptance use different observed boundaries; blockers not scored as quality zero. Escapes, fix-introduced regression, recurrence, independent reviewer labor and total cost are not uniformly observable across cohorts. Runtime input/output/cached/reasoning tokens and billed cost UNKNOWN/NOT_EXPOSED. Do not infer from bytes, wall or command counts.

## Current B3 vs simplified B3: separate deterministic evidence

[Wave1 receipt reuse](v2-9-10-workflow-overhead.md) compares two exact verification procedures on five synthetic seeds; 10 fresh invocations vs 5 fresh + 5 reused, same 10 obligations; mean paired total wall 969.99 vs 726.72ms. Invalidation controls preserved fresh check/failure. This demonstrates a safe narrow local reuse opportunity with existing behavior, not Native vs B3 quality or live agent speed. No production optimization.

## Fresh follow-up pilot disposition

The roadmap pilot is optional. Current Windows local host is available; WSL inspection reported no registered Linux distributions at this checkpoint. Earlier archived cohorts established context exposure/reviewer unavailability; no newly verified sealed-answer, participant and independent-grader separation has been demonstrated in this host campaign. Do not start new live trials or reinstall a runtime solely to fill the result table. Record fresh pilot as NOT_EXECUTED (isolation/resource feasibility not established), not a model failure. Prior raw historical artifacts are not fully available for fresh independent regrading; use retained public aggregates and current synthetic evidence only. No new WSL result or prior waiver.

For any later authorized pilot: six different tasks (two small fixes, async UI, API unchanged consumer, multi-module refactor, interrupted recovery); freeze seed/tree, public requirement, allowed docs placement, held-out acceptance and reviewer protocol before assignment; identical host/model/effort/tools/budget, fresh contexts with no oracle access; alternate pair order, record actual order. Separate A first candidate, B first verified submission, C independent review, D bounded remediation; capture named cases/independent defects/false positives, regression and recurrence, corrective rounds vs reviewer-only rounds, assigned and observed denominators, time per attempt and verified outcome, actual telemetry only. A comparable simplified-B3 arm changes one procedure while preserving mandatory gates; hold out fresh scenarios. Stop rather than downgrade independence when unavailable.

All recommendations remain descriptive, do not change production or restart the 270-submission campaign.
