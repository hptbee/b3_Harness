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
