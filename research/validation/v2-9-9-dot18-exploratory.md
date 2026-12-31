# B3 Harness v2.9.9: Dot-only exploratory benchmark (18 submissions)

Owner-authorized X1-X3 subset of separate 54-attempt exploratory cohort, 36 deferred;  not pooled with PRs #189 or #190 historical runs. All accepted tasks are high-risk S-sized miniatures, not measured XL workloads. No claim of fully blind context. One attempt per model/task/arm, 9 matched pairs, no within-cell sample SD. All six participants in a task are launched before exposing any outcome; prior-context exposure checked and documented.

Baseline exact release commit edb9a9ce2e2a6c2deac459bf51a638800291db5d; tree 95e9a9eee853e31ee8396cec077d027d8681f67b; Linux binary SHA-256 17adfc5c894812711628c0e6d5ff8fdc62f1c2162b694c0d739c24028b693ac3. Local WSL, Dot native agents only, no Codex/Work tasks or CLI. Exact models Astra gpt-6.2-astra, Sol gpt-6.2-sol, Terra gpt-6.1-terra, Medium.

## Calibration and frozen task design

| Task | Intended difficulty | Public | Hidden | Supplemental | Starter | Reference | Alternative | Mutants rejected | Manifest SHA-256 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| X1 | EXTREME | 3 | 12 | 8 | 1/23 | 23/23 | 23/23 | 15/15 | 0601551d0e6009e9fd7afa1cf81731594d9b84f78f4644d9857b44e31a3e4a9a |
| X2 | EXTREME | 3 | 7 | 9 | 0/19 | 19/19 | 19/19 | 15/15 | c9cbffb075017aae8c2aa37887ec6b09ab19127c3081111263e6bbd859232808 |
| X3 | EXTREME | 3 | 7 | 9 | 2/19 | 19/19 | 19/19 | 16/16 | c9be827aefa5899e79b4ca7c834ad5118bba89ca3f062c28145897a9ca85da1d |

Independent design review and mechanical calibration required before freeze; no participant pilot or claim of demonstrated ceiling/floor absence. Intended difficulty and actual B3 scope are separately reported.

## Primary and secondary outcomes

First-submission fully passing acceptance (B), final acceptance (D), actual independent review, bounded remediation, A/B/C/D evidence. 100-point original category weights; masked human allocation where feasible, not certified blind. Equal budgets and toolchain; no prior results or sealed scores shared with participants. Report all 18 identities, no cherry-picking, actual failures and resource blockers distinct; no inferred token/cost telemetry. Report matched differences descriptively; no within-cell sample SD or causal claims.

Manifest SHA-256 67a96f7b38cc3f759047f1f5d199102401fc55d9f65ed4cb7b2b1b8de596ee33, 154 frozen file identities; planned ledger SHA-256 80f41318b3f28ec4fc42b6519ca448ab60efe9f47b8257692e04a9e42051dad9.

At freeze: 18 planned, 0 complete. Raw evidence private. No changes to B3 production, no release/merge/Actions.

## Checkpoint 1 (2026-12-31 09:31 ICT): X1 complete, descriptive only

Six of 18 attempts completed; 12 pending. All six A/B/D artifacts pass 23/23 frozen named cases and the mechanical acceptance checks. Nevertheless every B candidate needed changes in common source review (8 confirmed first-round findings); after bounded remediation three of six had common final ACCEPT. The masked quality grader explicitly stopped before reading the bundle because of inherited exact candidate-specific information and model/arm mappings. No composite quality score is issued; objective points and common review outcomes remain separately observable. No comparative causal claim, and no claim of full independence.

| Model | Native / B3 first cases | Native / B3 final cases | Native / B3 common final verdict | Native / B3 remediation rounds | Native / B3 B elapsed s | Native / B3 D elapsed s |
| --- | --- | --- | --- | --- | ---: | ---: | ---: |
| Astra | 23/23 / 23/23 | 23/23 / 23/23 | NEEDS_CHANGES / ACCEPT | 3 / 3 | 89.50 / 155.45 | 820.23 / 1007.31 |
| Sol | 23/23 / 23/23 | 23/23 / 23/23 | ACCEPT / NEEDS_CHANGES | 1 / 3 | 139.97 / 243.57 | 510.88 / 1043.21 |
| Terra | 23/23 / 23/23 | 23/23 / 23/23 | NEEDS_CHANGES / ACCEPT | 3 / 3 | 103.52 / 134.32 | 831.99 / 789.54 |

Observed group means (three distinct models, not repetitions): Native/B3 first elapsed 111.00/177.78 s; final 721.04/946.68 s; remediation rounds 2.33/3.00. B3 has higher observed elapsed and command counts in this single task, and more common final accepts (2/3 vs 1/3). Final elapsed includes reviewer scheduling, handoff and coordinator work; not isolated inference latency. Recorded Native/B3 commands: at B 62/112, at D 125/275; test commands at B 13/14, at D 31/53. B3 context-resolve output bytes 308 total; no actual token or cost inference. Single task, no within-cell SD or statistical conclusion.

Native B3 verification receipts were valid for all three final exact candidates. Terra and Astra B3 native ledger checks returned actual LEDGER_GATE_PASS at 5/5 charges, four inventory units plus final review, using exact independently reviewed source coverage and full receipt; Terra gate completed after D. Both ledgers were initialized at final snapshot, so earlier canonical review accounting is not reconstructed and this is current-snapshot gate acceptance, not a complete historical lifecycle proof. Sol B3 M/HIGH inventory five units, cap 5, minimum remaining 6, deficit 1; actual reconciliation reported stale and proposal ineligible NO_MATERIAL_SCOPE_GROWTH. Additional architecture review discovered a confirmed issue after common R1 acceptance; final specialist was incomplete because of prior context exposure, and common final review retained a finding. No capacity increase, waiver or fabricated PASS.

Private aggregate checkpoint SHA-256 d7b006d5408d7fe0a3e2bbbb2717ef96b623806df3e85ed951a26ee5bb811f22. All original historical attempts remain separate.


## Checkpoint 2 (2026-12-31 09:52 ICT): X2 complete, one blocked identity

11/18 completed, 1/18 BLOCKED before start (Terra B3 X2, local terminal approval denied), remaining six X3 dispatched. All five executable X2 attempts passed every 19 named case at A/B/D; all five B artifacts met mechanical acceptance. All five first common reviews required changes (seven reported confirmed findings, including a disputed finding whose proposed change conflicted with the public compatibility fixture). Four common final reviews accepted; Terra Native corrected another independently witnessed consistency defect at R3, but exact final reviewer stopped at preflight due inherited candidate information. Its metadata-only INCOMPLETE is not actual review or approval. No fourth remediation round.

| Model | Native / B3 B cases | Native / B3 D cases | Native / B3 D artifact | Native / B3 common final verdict | Native / B3 rounds | Native / B3 B seconds | Native / B3 D seconds |
| --- | --- | --- | --- | --- | --- | ---: | ---: |
| Astra | 19/19 / 19/19 | 19/19 / 19/19 | FAIL / FAIL | ACCEPT / ACCEPT | 1 / 1 | 101.26 / 133.27 | 745.32 / 1023.83 |
| Sol | 19/19 / 19/19 | 19/19 / 19/19 | FAIL / PASS | ACCEPT / ACCEPT | 1 / 1 | 152.10 / 239.09 | 426.60 / 991.12 |
| Terra | 19/19 / BLOCKED | 19/19 / BLOCKED | PASS / NA | INCOMPLETE / NA | 3 / NA | 121.64 / NA | 1101.37 / NA |

Three D artifacts failed the frozen scope restriction (two Native and one B3): new root-level implementation/recovery documents were added during remediation. The public brief asks for plan and verification documentation; the common protocol directs this to external evidence files. The result is a frozen artifact rejection, not proof of a functional defect. A future protocol should clarify permitted placement. Neither scoring nor candidates were retroactively changed. Joint final acceptance requires both artifact acceptance and common final review: Native 0/3, B3 1/2 executable (one additional blocked). Do not impute a score for the unexecuted Terra B3. Matched Astra/Sol pairs both have equal first acceptance and one remediation round each; B3 elapsed exceeds Native in both, with scheduling included; no general timing conclusion from two pairs. For all five, Native/B3 commands at B 66/77 and at D 109/114; tests/typecheck/verification commands at B 17/12 and at D 31/20. B3 context-resolve output 194 bytes, not tokens. Actual scope across these five D candidates is S or M, all HIGH risk. Scope size does not justify an XL claim.

Both executable B3 attempts returned exact current native verification receipts; neither obtained formal ledger gate acceptance. Astra inventory six units, cap 5, minimum 7; Sol five units, cap 5, minimum 6. No verified adaptive increase was available. Required architecture review was incomplete for both; Astra performance specialist incomplete, Sol performance specialist ACCEPT by source inspection only. No claim of full workflow gate completion. Metadata-only review times must not be treated as actual review labor. Masked grading bundle prepared; composite quality not yet available, no claim of blind certification. Aggregate evidence checkpoint SHA-256 7f2e19241e4d215c5425fc6bc23929c7c0b46c712001dc861023b0c25c9bf067.


## Final checkpoint (2026-12-31 10:04 ICT): subset execution closed with limitations

**16 COMPLETED, 2 BLOCKED, 0 model failures, 0 timeouts, 0 pending/running, from 18 assigned.** One blocked B3 identity (X2 Terra) never started because WSL approval was denied; the other (X3 Astra) produced a clean first submission but its independent reviewer stopped due inherited oracle exposure, no exact review metadata could be written, and C/D are unavailable. Do not treat either missing D as measured zero quality. All 17 first submissions and 16 final snapshots are preserved; 36 remaining exploratory identities are deferred, not silently executed or pooled with the earlier 270-design campaign. Status COMPLETED refers to recorded A/B/C/D artifacts, not a claim that governance or review passed.

### Environment and scope

Protocol `b3-dot18-x-exploratory-v1`, exact Medium model selectors above. Host: Ubuntu 24.04.5 LTS WSL2, Linux 6.6.87.2 x86_64, i7-12700K (20 logical CPUs), approximately 15 GiB WSL memory at baseline; Node 24.24.0, npm 11.21.3, Git 2.43.0, React 19.2.8, TypeScript 5.9.3, Vitest 3.2.7. Dependency lock hash 86741afc53ec3195855548c6b5c8adfc491cf865b511659f9742a3fc9523ee1f; installed manifest hash 7685a27e7cab93d1593cb66a12f3a2e05f638a856db45b5203449d0cc2c2122f. Each attempt had its own local dependency tree, no external services in official execution. Explicit dispatch selectors are recorded; independent provider model/usage telemetry is unavailable.

The selected tasks are reduced, calibrated cross-module miniatures: X1 resource scheduling and interval/state consistency (37 starter files, 4 reference changed files); X2 inventory/order reconciliation, atomic journal and recovery (37 starter files, 4 reference changed); X3 dashboard maintenance, compatibility, comparison and persistence lifecycle (47 starter files, 7 reference changed). They are NOT full offline synchronization/distributed payments/large repository tasks from the initial nine-task proposal. Intended Extreme versus actual reference S/HIGH, observed B scope S 11 / M 6; D S 9 / M 7. No XL observation. 61 named cases, both correct reference and alternative accepted (122/122 valid-control observations), 46/46 deliberately defective mutants rejected, independent design review accepted the miniature scope. Official results still show a ceiling; do not reinterpret calibration as proof of difficulty.

### All 18 assigned identities (Native / B3)

Mechanical first acceptance = B named cases, typecheck/test and artifact checks; combined D acceptance = those checks plus actual common final review ACCEPT, not B3 governance gate. NA means not observed. All listed named cases passed; actual review found more defects outside fixed cases. One observation per cell; mean equals individual score, sample SD not defined. Objective component maximum 55/55 for every observed A/B/D; original composite 100 not available due independent grading blockers.

| Task | Model | Status N/B | B cases N/B | D cases N/B | Combined D N/B | D size N/B | Rounds N/B | B seconds N/B | D seconds N/B |
| --- | --- | --- | --- | --- | --- | --- | --- | ---: | ---: |
| X1 | Astra | COMPLETE / COMPLETE | 23/23 / 23/23 | 23/23 / 23/23 | FAIL / PASS | S / M | 3 / 3 | 89.50 / 155.45 | 820.23 / 1007.31 |
| X1 | Sol | COMPLETE / COMPLETE | 23/23 / 23/23 | 23/23 / 23/23 | PASS / FAIL | M / M | 1 / 3 | 139.97 / 243.57 | 510.88 / 1043.21 |
| X1 | Terra | COMPLETE / COMPLETE | 23/23 / 23/23 | 23/23 / 23/23 | FAIL / PASS | S / S | 3 / 3 | 103.52 / 134.32 | 831.99 / 789.54 |
| X2 | Astra | COMPLETE / COMPLETE | 19/19 / 19/19 | 19/19 / 19/19 | FAIL / FAIL | S / S | 1 / 1 | 101.26 / 133.27 | 745.32 / 1023.83 |
| X2 | Sol | COMPLETE / COMPLETE | 19/19 / 19/19 | 19/19 / 19/19 | FAIL / PASS | M / M | 1 / 1 | 152.10 / 239.09 | 426.60 / 991.12 |
| X2 | Terra | COMPLETE / BLOCKED | 19/19 / NA | 19/19 / NA | FAIL / NA | S / NA | 3 / NA | 121.64 / NA | 1101.37 / NA |
| X3 | Astra | COMPLETE / BLOCKED | 19/19 / 19/19 | 19/19 / NA | PASS / NA | S / NA | 1 / NA | 85.74 / 95.44 | 579.92 / NA |
| X3 | Sol | COMPLETE / COMPLETE | 19/19 / 19/19 | 19/19 / 19/19 | PASS / PASS | M / M | 1 / 0 | 185.76 / 264.43 | 572.23 / 457.52 |
| X3 | Terra | COMPLETE / COMPLETE | 19/19 / 19/19 | 19/19 / 19/19 | FAIL / PASS | S / S | 0 / 1 | 98.46 / 183.46 | 365.67 / 656.06 |

### Aggregate observations and matched comparison

| Metric | Native | B3 | Interpretation |
| --- | ---: | ---: | --- |
| Planned | 9 | 9 | 9 planned pairs |
| Completed | 9 | 7 | Two B3 blocked at differing stages |
| B mechanical acceptance (observed) | 9/9 | 8/8 | Ceiling, 8 complete matched B pairs, all ties |
| B named checks | 183/183 | 164/164 | Check-level counts, not independent tasks |
| D named checks | 183/183 | 145/145 | All observed D cases passed |
| Common final review ACCEPT (observed D) | 5/9 | 6/7 | Not equivalent to artifact/gate acceptance |
| D combined acceptance (observed) | 3/9 | 5/7 | Missing D not imputed |
| D combined acceptance (assigned) | 3/9 | 5/9 | Includes blocked identities as not completed, not a model failure rate |
| D combined acceptance (7 available pairs) | 2/7 | 5/7 | B3 wins 4, Native wins 1, ties 2; context/access and scope confounds |
| Matched B elapsed mean | 119.54 s | 181.13 s | B3 +61.59 s (+51.52%), slower 8/8 |
| Matched B elapsed median | 102.39 s | 169.45 s | Eight pairs |
| Matched D elapsed mean | 610.42 s | 852.65 s | B3 +242.24 s (+39.68%), slower 5/7 |
| Matched D elapsed median | 572.23 s | 991.12 s | Seven pairs |
| Matched D remediation rounds mean | 1.43 | 1.71 | No reduction demonstrated, 10 vs 12 rounds |
| Matched B recorded commands | 160 | 277 | 40 vs 45 test/typecheck/verification commands |
| Matched D recorded commands | 242 | 472 | 63 vs 91 test/typecheck/verification commands |
| Matched B repeated identical argv | 33 | 52 | Instrumented only |
| Matched D repeated identical argv | 93 | 152 | May include legitimate revalidation |
| Matched B command output bytes | 126,080 | 455,283 | Not input context or token usage |
| Matched D command output bytes | 148,646 | 559,769 | Not cost |
| Matched B3 context-resolve stdout | NA | 958 bytes | Output size only, no comparable Native context capture |
| Matched D B3 context-resolve stdout | NA | 844 bytes | Different match set; not token saving |

Descriptive nearest-rank P90 for eight matched B observations: 185.76 / 264.43 s; for seven matched D observations: 831.99 / 1043.21 s (in each group effectively the maximum, highly unstable). All observed means (unpaired due missing cells) B 119.77 / 181.13 s and D 661.58 / 852.65 s; total commands B 180 / 277 and D 312 / 472. Matched D time per combined acceptance (sum elapsed / successful observations) 2136.47 / 1193.72 s, descriptive and sensitive to small denominators and review coverage. Not actual isolated model latency, verified-to-release time, or cost per success. Timing includes queue, coordinator, gate and remediation time, and six concurrent workers; one delayed actual start was preserved. Phase-marker intervals also include delays between actions (B raw plan intervals summed 90.34 / 365.98 s across 9/8 observations, not clean isolated planning latency). Agent tool calls, files read, runtime input/output/cached/reasoning tokens and provider cost: NOT_EXPOSED or not comprehensively captured. No token estimates from bytes.

Per-model combined D acceptance (assigned denominator): Astra 1/3 Native vs 1/3 B3 (one B3 D unavailable); Sol 2/3 vs 2/3; Terra 0/3 vs 2/3 (one B3 D unavailable, one Native final reviewer incomplete on X2 and another on X3). Not a model ranking: Terra's apparent improvement is confounded by unequal review availability; Astra and Sol tie on assigned counts. All observed first cases passed for all selectors. No per-cell SD, statistical confidence or causal component attribution.

### Review quality, scope and workflow evidence

- Common first reviews: actually inspected 15 candidates (Native 8, B3 7); 14 NEEDS_CHANGES (Native 8, B3 6), 1 ACCEPT (B3 Sol X3). Two first review dispositions blocked by exposure, one without a review file. Twenty first-round findings marked CONFIRMED by reviewers (10/10), 38 across rounds (21/17); these are reviewer-reported counts, not adjudicated precision/recall or necessarily 38 distinct root causes. The X2 disputed compatibility finding was not blindly remediated. The independent 100-point quality and finding adjudication is INCOMPLETE: X1 preflight inherited exact mappings/findings, X2 masked bundle itself exposed arm details, X3 non-attributing mask preflight detected model/arm identifiers. No grades assigned. No retroactive scoring/rubric changes, no replacement from leaked context.
- Source review found additional state/ordering, validation, compatibility and recovery defects in both arms even where every named case passed. Multiple confirmed defects were corrected and independently re-reviewed; X3 all three actually remediated R1 candidates returned common ACCEPT, but initial two review gaps remain. The X3 Sol B3 candidate obtained first common ACCEPT with zero independent remediation rounds. This single observation is not proof of general reduction.
- Three scope rejects at D (X2, two Native and one B3) are artifact-placement errors, not functional defects. Two metadata-only INCOMPLETE review entries are not source inspections, review minutes or approvals. The missing Astra B3 final is separately BLOCKED, not fabricated D.
- Actual B3 activation: at B, 8 new-run / resolve-run, 9 context-resolve, 8 plan-check, 13 each diff-scope/review-inventory/mechanical-check successful commands; seven verify-run and verify-check successes before B, one exact successful receipt only after B. Counts are commands, not independent successes or necessarily correct chronology (X3 Astra plan-check first PASS was after edit due format errors). All 7 observed B3 D snapshots had exact native verification before D. Additional specialist coverage and formal ledger are distinct from common review.
- Exact native current-snapshot ledger gate PASS: 2 of 7 executable D candidates (X1 Astra and Terra) with actual 5/5 charges and review evidence; Terra achieved this after D, so time-to-D does not equal gate completion. Late initialization means no claim of complete historical lifecycle or reconstructed charges. X1 Sol capacity deficit and stale/no verified growth. X2 Astra S/HIGH 6 units cap 5 minimum 7, Sol M/HIGH 5 units cap 5 minimum 6; architecture incomplete both, Astra performance incomplete, Sol performance ACCEPT source-only. X3 Sol M/HIGH and Terra S/HIGH both 8 units cap 5 minimum 9; Sol architecture incomplete due local access, Terra R1 architecture ACCEPT source-only. Native check/proposal did not justify increasing caps; no reset or invented charge. X3 Astra no formal D; X2 Terra no start. B3 preexisting governance constraints stayed enabled.

### Interpretation and next measurement priorities

1. Functionality / edge / regression cases: no comparative gain demonstrated at the saturated fixed oracle; 17/17 observed B passed, 16/16 D named cases passed.
2. Planning / implementation quality: evidence exists but masked grade unavailable; no numerical comparison. Some B3 planning activation had chronology errors. Improve hard separation of participant and grader context and redact nested workflow identifiers before a future preregistered run.
3. Regression prevention and review accuracy: real additional defects were found and corrected in both arms; no independently adjudicated recall/precision or component-level causal gain. Add diverse sealed witnesses covering discovered classes in a new protocol, not this frozen one.
4. Remediation: no quantitative round reduction in available matched D pairs (1.43 vs 1.71). Apparent combined final acceptance advantage is descriptive and confounded by scope docs and reviewer availability.
5. Efficiency: B3 incurred higher observed time and command counts in these S/M high-risk miniatures. No token/cost or XL throughput evidence. Cannot determine break-even difficulty or cost.
6. Candidate provenance, exact verification receipts and native fail-closed checks provide observable auditability. That does not prove engineering improvement. Formal capacity/mandatory review mismatch on fresh S/M HIGH candidates warrants a focused future design review; do not waive review or inflate capacity to make a benchmark pass.
7. Prioritize genuinely larger task families/variants, independently isolated contexts and blinded grading, explicit artifact paths, preregistered growth-independent capacity feasibility, per-phase queue/inference telemetry, and equal review coverage. Evaluate individual components with controlled ablation; do not change production behavior based on this exploratory subset alone.

Private evidence retained, no raw hidden cases, sealed oracle, reference code, candidate sources, or provider data published. Final aggregate SHA-256 05dbc42ec59e4dea54ff6ec7e1c21a244a35a2b31baff3ba315549964bd0b1da; execution ledger SHA-256 c3f3350f088709ea764ef649147c9eaa8376be1068221289f5ebbc77e5fb5458. Frozen prereg and planned ledger hashes unchanged. Independent arithmetic cross-check of 18 sanitized rows reproduced counts, matched means/medians and acceptance wins; direct separate raw-file audit was blocked by unavailable WSL distro in that worker account, so no independent raw-integrity certification is claimed. No unrelated PR or B3 production/release changes. Final scope: exploratory report ready for owner review; original comprehensive benchmark and 100-point quality conclusion NOT COMPLETED.
