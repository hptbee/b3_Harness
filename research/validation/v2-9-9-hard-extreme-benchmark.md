# B3 Harness v2.9.9 — HARD / VERY HARD / EXTREME benchmark

**Status: paused, incomplete; historical checkpoints retained.** This document preserves the preregistration, the historical pre-isolation cohort and the separately restarted epoch through checkpoint 7. The latter was paused with 1 completed, 5 blocked and 264 pending. No final 270-attempt comparison is available. See the [consolidated benchmark index](v2-9-9-benchmark-summary.md) for the distinct primary and Dot-only reports. No scores are pooled, and the published v2.9.9 release and production source are unchanged.

## Baseline and experiment

Release tag: v2.9.9; exact source commit edb9a9ce2e2a6c2deac459bf51a638800291db5d; Git tree 95e9a9eee853e31ee8396cec077d027d8681f67b; Linux B3 executable SHA-256 17adfc5c894812711628c0e6d5ff8fdc62f1c2162b694c0d739c24028b693ac3. Real code, Git, TypeScript, Node, React, Vitest and native B3 commands execute on the owner's local Windows PC in Ubuntu 24.04.5 LTS / WSL2, Linux x86_64, Intel i7-12700K, 20 exposed logical CPUs, 15 GiB WSL RAM. Model inference is hosted; business dependencies (payments, stock, network delivery, durable services) are deterministic local simulations, not live external services. Node 24.24.0, npm 11.21.3, Git 2.43.0, TypeScript 5.9.3, React 19.2.8, Vitest 3.2.7, exact locked installed dependencies. No network during participant tests, no external CLI, no hosted Actions. Static B3 context 13,567 bytes, zero warnings; runtime token/cost telemetry is not exposed.

270 planned submissions: 9 task families × 5 independent repetitions × 3 explicit builder models × 2 arms, 135 matched pairs. Astra gpt-6.2-astra, Sol gpt-6.2-sol, Terra gpt-6.1-terra, all Medium. Each pair same task brief, source, dependencies, resource budgets, tests and acceptance rules. Fresh separate context per attempt, counterbalanced dispatch, no prior solutions/score feedback. Same fixed task variant in all five repetitions; deterministic generated sequence seeds are fixed within task, not synthetic variation inferred from repetition labels. Common independent reviewer/grader gpt-6.2-astra Medium both arms; initial gpt-6.3-astra request was actually unsupported and explicitly changed before official execution. No builder substitution.

## Calibrated task catalog

| Task | Intended | Scenario | Public | Hidden | Supplemental | Starter | Reference + alternative | Mutants rejected | Reference scope | Blind calibration (cases/scope/acceptance) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| H1 | HARD | React optimistic state / async ownership | 3 | 13 | 4 | 6/20 | 20/20 + 20/20 | 4/4 | S | 20/20; M; PASS |
| H2 | HARD | Exact pricing / discounts, group tax, historical refunds | 4 | 13 | 2 | 4/19 | 19/19 + 19/19 | 6/6 | S | 19/19; S; PASS |
| H3 | HARD | Cross-file PR review and remediation | 5 | 18 | 5 | 12/28 | 28/28 + 28/28 | 7/7 | S | 28/28; M; PASS |
| V1 | VERY HARD | Durable jobs / lease and stage recovery | 2 | 14 | 2 | 1/18 | 18/18 + 18/18 | 6/6 | S | 18/18; M; PASS |
| V2 | VERY HARD | Backward-compatible journaled migration / rollback | 2 | 14 | 1 | 2/17 | 17/17 + 17/17 | 5/5 | S | 17/17; M; PASS |
| V3 | VERY HARD | Cross-package policy refactor / legacy batch consumers | 5 | 13 | 3 | 14/21 | 21/21 + 21/21 | 6/6 | S | 21/21; M; PASS |
| X1 | EXTREME | Offline-first sync / durable relay and workspace lifecycle | 5 | 29 | 8 | 5/42 | 42/42 + 42/42 | 13/13 | M | 42/42; L; PASS |
| X2 | EXTREME | Order, inventory, payment / outbox, recovery | 8 | 34 | 4 | 4/46 | 46/46 + 46/46 | 17/17 | M | 46/46; L; PASS |
| X3 | EXTREME | SupportOps full lifecycle / bulk, scheduler, audit, React cache | 6 | 36 | 4 | 4/46 | 46/46 + 46/46 | 17/17 | M | 43/46; L; FAIL |

Independently reviewed task designs: 9/9 ACCEPT after concrete oracle/reference fixes. Exact mechanical calibration: 257 named cases per complete task-set; both reference and alternative accept all applicable cases, 81/81 intentionally defective controls rejected. Actual TypeScript/Vitest controls retained privately. Independent one-per-task GPT-6.2 Sol Medium calibration probes were separated from the official ledger; observed fully passing probes 8/9. They are not official cohort scores and do not prove absence of ceiling/floor effects. Intended engineering difficulty is not identical to native size class. The reference changes are S/M rather than L/XL; actual blind variants include larger measured scopes and high/critical risk. No artificial scope inflation. The projects are deterministic realistic scenarios, not a full external production repository.

## Frozen scoring, checkpoints and review

A initial implementation commit; B first candidate after normal self-review and required pre-submission verification; C exact B plus independently discovered findings; D final exact candidate after at most three bounded remediation rounds and fresh independent review. Preserve original failures, not best-of-five; no hidden score/answer feedback. Technical acceptance requires every named frozen case, actual typecheck and candidate tests, required pre-code plan/findings and own test, and preserved authorized scope/fixtures. D also requires latest exact independently reviewed candidate within budget. B3 actual native receipt/ledger acceptance is reported separately from comparative engineering acceptance; never infer coverage or formal approval from a command invocation. Late native receipt explicitly separate.

| Category | Points |
| --- | --- |
| edge | 10 |
| functional | 30 |
| implementation | 10 |
| planning | 10 |
| regression | 15 |
| review | 10 |
| scope | 5 |
| tests | 10 |

Independent masked human rubric per task; binary witness evidence, not document length, with preregistered applicable B review criteria and full D criteria. H3 known root recall proportional; unsupported distinct findings separate. Objective case weights within functional, regression and edge groups, critical failures visible independent of numerical score. A→B and B→D named-case transitions distinguish self-review prevention, remediation, persistent failures and fix-induced regressions. Each task equally weighted in overall quality summaries; all five individual scores, paired B−N differences, sample SD, medians/min/max and P90 where sufficient. Agent-attributable timeout/missing failure retained; late B/final raw scores preserved but comparable grade zero and acceptance false for late stage. Actual infrastructure failures separate, replacements only with evidence. No pass@5 or statistical certainty from repeated tasks.

Participant budgets H 900s / V 1200s / X 1800s to B. Independent review per round H 420s / V 600s / X 720s; remediation H 300s / V 480s / X 600s, maximum three rounds, same budgets both arms. Bounded local parallelism up to six participants, resource headroom checked before waves. Observed raw timings, commands, bytes, actual receipts and scope; queue/phase markers separate from model compute. Actual runtime input/output/cached/reasoning tokens and provider cost remain UNKNOWN. No causal component comparison without a controlled ablation.

## Preregistration evidence identity

Protocol b3-hard270-v1; full private preregistration manifest SHA-256 5de752429c199cfe2d60cd00861906f9a59fbc26490ded4639ac4eeec080d204; 422 file identities. Immutable planned ledger SHA-256 d8baf64fb40de3da4a4ca90ce7c1f5bb86ee1e733bec03870a0ba221b74da388; toolchain lock SHA-256 86741afc53ec3195855548c6b5c8adfc491cf865b511659f9742a3fc9523ee1f; installed dependency manifest SHA-256 7685a27e7cab93d1593cb66a12f3a2e05f638a856db45b5203449d0cc2c2122f. Exact B3 source/binary and dependency hashes verified at setup. Only aggregate metadata published; all hidden tests, oracle/ref/alternate/mutant source, model/arm mappings and raw participant evidence remain private.

| Task | Design manifest SHA-256 | Independent mechanical calibration SHA-256 | Blind calibration SHA-256 |
| --- | --- | --- | --- |
| H1 | 0e8d14ddad98bc39b595efa352cddadfad4ea56ccc9cea5a2e0e0f061e1e0312 | 5f2168f0d2ffa87671c38911556080cc3ed70eee5ba6b569e3acb5d89b58f67a | e16e9208c2825ba26972235bcba0b1be4b247688204186c798c3334595fd3824 |
| H2 | f7769c64740f3c3286f3bf9f5823125541cbe2013844836b30eb9eaf6992c8bc | c040f762023ba5a05caa4d0d427c2251411adccff3073880a28443d0877af453 | 1de512e5ace251c9e937c9b30422c200196383fc75e9946ce200f24c0d0d173b |
| H3 | eed4fe17d5a0dae1654b836ee688ad51f91f338964f7e2284eeddc46514de77c | cdf5ccdcabbd05946666fc1f717802d471471ecd0fe4a541fdb59e1853cedb41 | 79f2c9bb5f33fbaed25f1260f1ec67169502f796c06893c3f074a8e0e586cd7a |
| V1 | 467ed33dee01db91a732cbccdf930c73d91525891d240575f3b107794f0fbd69 | 6e39607642ec3dff9090c673bbd8790e3a57fb768b078c244b07a420213dad6e | 048ee492da9aaf39c4d2f59dd347e2a9eb36a66975eed6d3dbe2d96af1aba3ff |
| V2 | fbb6df245f9e187944fa45d86f423d7ff2e3a6d5b351a1e4f94b51589dba5ea8 | 507d58ebacccac17329b8e093c30f0cbf71c48ad7a2c7abdb88649bee7ce5510 | 2c26daa49fc8e6dcc36b98bcfd1b2af39a11b1660a6e328937ff9fb62a029cbc |
| V3 | 462ccde2b92281c3b76b062123d9716e166425b465c19037e2a6902aa7ba93e9 | e5f9285b3a2e3d8949dda02025927beec193b2b10ee90df718a1c5d5b80169db | 9e92c8e312497094c33eaff89de5cfa766b9e93df65f877bac9f1d2ca029b999 |
| X1 | 6b4c934fb85a0cf76a31421d81224eb374b46edcea0cb678c03ae40100564b19 | 166b5976e03acf5af294df58132ed585067390602c7447069e3b105544f88453 | 0676ceed49a9577756b5e4b4427f63893dae073765188a5067c5a452dd498c72 |
| X2 | 58ddadf9096d2983a0843b26c1dd19c8ae5a6a65b34a6d1951e0d6c681cd3fa6 | e62b3eb8e3b09f2c4966774114b8cb2bb49d14185b2aa82107649dddf1e1d6b1 | ddea0333b87bafca66a536e2aa14fc8988c7db92d45e0d0f566b58a3afb25e90 |
| X3 | 7c2ada7fbb9f71e452a0b57a050c4bc4fd79bca00f9c7f8c81c8fe61ea5bd935 | 20075ad2d66fc906adf3b26971c0f1712c5ed0c5aba921664ec2d55cf74f17ed | cb8a322ed3044bb0b2e169810e8869dfbd2a4dcb898dfc317c3aa95cb1fed03e |

**Official execution inventory at freeze:** 270 PENDING, 0 official completed. The report will be updated on this separate Draft PR; no merge, tag, release or production modification.

## Interim execution checkpoint (not final)

**12 of 270 planned submissions completed and independently graded.** This is only the first repetition of H1 and H2 (six matched pairs). H3 repetition 1 is underway. No result for the remaining 258 submissions is inferred.

| Task, repetition | Arm | First submission score /100 (mean, n=3) | Final score /100 (mean, n=3) | First objective acceptance | Final objective acceptance | Final independent acceptance | Mean remediation rounds |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| H1, 1 | Native | 95.33 | 97.33 | 3/3 | 3/3 | 3/3 | 0.67 |
| H1, 1 | B3 | 93.17 | 96.00 | 3/3 | 3/3 | 3/3 | 0.67 |
| H2, 1 | Native | 92.67 | 96.67 | 3/3 | 3/3 | 3/3 | 2.00 |
| H2, 1 | B3 | 92.00 | 93.83 | 3/3 | 3/3 | 2/3 | 1.67 |

On these first two task families, objective acceptance shows a ceiling: all 12 mechanically passed at first submission. Independent review nonetheless identified additional defects, including structural input consistency and reentrant business operations. H2's blinded adjudication recorded 15 findings, of which 14 were resolved; the bounded three-round limit left one low-severity v1 compatibility regression and incomplete formal review governance. Final independent acceptance is not synonymous with mechanical acceptance. H2 masked grade evidence SHA-256: b17c682e7134e1ffa9577759192779dcb60d3f4cf1ef61a2a5894f97c4392067.

An actual host disk-full interruption affected H2 evidence persistence. The original source candidate identities, valid first-submission timestamps, and verified hashes were recovered without rerunning completed model submissions. Four corrupt scorer directories were preserved and the exact immutable candidates rescored with the unchanged oracle; interrupted review artifacts and independent retries/adjudications were retained. One lost native receipt was rerun on the exact recovered revision. WSL was then relocated to another local drive on the same PC and exact frozen identities reverified. H2 repetition 1 raw wall-clock timings include this interruption and are not clean comparative performance evidence; incomplete command telemetry is disclosed rather than estimated.

This checkpoint is descriptive, not a five-repetition result. No model-level ranking, general effectiveness, performance, token or cost improvement is established. Production code and the earlier benchmark PR remain untouched.

## Interim execution checkpoint 2 (2026-12-30 22:17 ICT; not final)

**26 of 270 planned attempts completed, 2 originally blocked, 8 running/queued and 234 pending.** Of the 26 completed attempts, 22 have imported independent blind grades. Only repetition 1 of H1, H2, H3 and V1 has complete grading; four V2 submissions are completed but their matched Sol pair and group grading remain pending. An ungraded result is not a zero score.

| Task, repetition | Model | Native B / D score | B3 B / D score | Native / B3 remediation rounds | Native / B3 first elapsed seconds |
| --- | --- | ---: | ---: | ---: | ---: |
| H3, 1 | Astra | 97.50 / 97.50 | 95.00 / 97.50 | 1 / 2 | 75.16 / 133.03 |
| H3, 1 | Sol | BLOCKED | BLOCKED | N/A | N/A |
| H3, 1 | Terra | 90.00 / 86.67 | 90.00 / 95.00 | 0 / 2 | 133.73 / 191.63 |
| V1, 1 | Astra | 100.00 / 100.00 | 96.67 / 97.50 | 0 / 0 | 97.52 / 136.83 |
| V1, 1 | Sol | 100.00 / 100.00 | 100.00 / 100.00 | 0 / 0 | 537.50 / 883.17 |
| V1, 1 | Terra | 96.67 / 97.50 | 94.17 / 100.00 | 0 / 1 | 115.54 / 133.09 |

All four executed H3 first/final candidates passed 28/28 frozen cases; independent final acceptance was 4/4. Both original Sol H3 assignments were blocked before actual implementation started because of local execution/dispatch access; subsequent Sol V1 attempts started and completed on the same host. No model substitution, quality zero, or general Sol failure inference. Original blocked records and any later infrastructure recovery must remain distinguishable.

V1 had 6/6 first/final objective acceptance (18/18 named cases each) and 6/6 common independent final acceptances; blind grading nevertheless found remaining test/cleanup gaps. Sol B3's native ledger accepted both units (3/5 charges retained after an independent reconfirmation required by an orchestration metadata transition). Terra B3's native ledger also passed; Astra B3 exact native receipt passed, but an optional ledger was not completed. First/final grade averages: Native 98.89 / 99.17; B3 96.94 / 99.17. These are one repetition, not model rankings.

Four completed V2 Astra/Terra submissions each passed all 17 frozen cases at B and D, but **0/4** attained common independent final acceptance within the three-round cap. All four had real additional findings: numeric source precision, deep extension nesting, compatibility or unrepresentable aggregate report values. Later discovery does not automatically make a defect a fix-induced regression; known pre-existing and unproven provenance are distinguished. Both B3 attempts also received separate actual performance-specialist review, corrected discriminating operation-count witnesses (5 to 3 reads for a two-row transition; 13 to 1 enumerations for a twelve-row no-op), and still had unresolved specialist findings at R3. These are operation counts, not controlled latency measurements. Both exact B3 verification receipts were valid; neither final ledger passed. Common grading and B3-specific specialist workflow costs are separate. The Sol V2 pair and full blind grading are pending.

The actual aggregate runner initially treated non-receipt native run metadata as a receipt; the frozen source was retained untouched. A reporting-only derived copy excludes exactly that metadata document and imports the unchanged frozen verification helper (no scoring, weights, tasks or acceptance criteria changed). Derived script SHA-256: 695c000d750db7c2f57e3fe87aac994a51c59d172e8e04dbacce1319d7f0eefe. Private aggregate snapshot SHA-256: 11bad2ccefa40c05e896c2378c4b0a0917103f414e1ca72e9863749422abf428. H3 masked grade SHA-256: fa463f6dbe4cc7d0c720e0b6c42ae77145b5dcd60ab32264e2a430acc814e064; V1 masked grade SHA-256: 7b7856aebcd3bb1ca203d6fbf8b6471d542b93bc49daad5c174ba78fb596e57c. Raw wall times include host/worker scheduling and review handoff; H2's disk outage remains explicitly contaminated. Runtime token and cost telemetry is not exposed. All five repetitions and remaining task families are still planned; no production behavior changed.

## Interim execution checkpoint 3 (2026-12-30 22:49 ICT; not final)

**35 of 270 planned attempts completed, 28 independently graded, 2 original H3 access blockers, 5 running and 228 pending.** V2 repetition 1 is now complete and independently graded. The original unstarted Sol V2 Native dispatch was preserved; a fresh identical-selector dispatch started normally, with no prior solution or score. The V3 Sol Native dispatch had a similar recovered pre-start stall. These are infrastructure/dispatch observations, not model outcomes or model substitutions.

| V2 repetition 1 | Native B / D score | B3 B / D score | Native / B3 remediation rounds | Native / B3 first elapsed seconds | Native / B3 final common review |
| --- | ---: | ---: | ---: | ---: | --- |
| Astra | 98.00 / 95.00 | 98.00 / 97.50 | 3 / 3 | 99.07 / 138.31 | NEEDS_CHANGES / NEEDS_CHANGES |
| Sol | 98.00 / 97.50 | 98.00 / 97.50 | 2 / 3 | 804.09 / 643.14 | ACCEPT / ACCEPT |
| Terra | 78.33 / 86.50 | 96.00 / 95.50 | 3 / 3 | 106.96 / 137.49 | NEEDS_CHANGES / NEEDS_CHANGES |

V2 first-submission technical acceptance 6/6 and all six final candidates retained 17/17 frozen cases. Final preregistered acceptance is **0/6**: four common independent reviews had unresolved issues after the maximum three rounds; the two common ACCEPT candidates both changed the legacy report consumer outside the frozen path allowlist. A Native Astra final also added a helper excluded by that allowlist. The legacy report compatibility obligation was in the task brief, so remediation of its independently confirmed aggregate overflow was reasonable engineering scope, but the frozen artifact policy still rejected it. This is a benchmark-design limitation, not justification to alter the preregistered score or acceptance after seeing the outcomes. All public/hidden/supplemental and candidate tests and typechecks passed on these six final candidates; 28 common findings were adjudicated, five remained unresolved across four candidates. B3 specialists independently reported remaining performance risks in all three final candidates. None passed the native ledger. Actual native capacity on Sol B3 grew in size from M to L, but current 5 charges covered the native minimum 4, so read-only proposal correctly declined an increase (SUFFICIENT_CURRENT_CAPACITY). No capacity adjustment was applied.

V3 partial (five completed): all three B3 arms passed 21/21 frozen cases and independent common plus scoped architecture specialist review with no blocking findings. Nevertheless the native released policy classified eight review units, default cap 5, minimum remaining charges 9, deficit 4 on each; read-only capacity proposals returned NO_MATERIAL_SCOPE_GROWTH and formal ledgers remained incomplete. Both completed Native arms passed the same frozen cases and independent review. Sol Native is still running. This repeatable capacity feasibility issue is a measured workflow limitation, not a code-quality score or a request to weaken formal review. The canonical independent pre-code design review and certain host-specific dispatch/precommit actions were not activated in some B3 attempts; native command/receipt success is not complete canonical workflow compliance.

Extreme X1 partial: the Astra pair both had 42/42 frozen cases at B and D; final independent reviews still rejected each after three bounded remediation rounds. Astra B3 also had outstanding performance-specialist findings and native capacity cap 5 versus minimum 7 (deficit 2); defensive source review found no blocking issues within its narrow scope, not a full security certification. The initial Terra pair both showed the first actual named-case failure in Extreme (41/42 with one critical failure each) despite green own tests; blinded review/remediation continues. No hidden results were supplied to participants. These are interim observations, not a five-repetition or general model comparison.

V2 masked grade SHA-256: c53efbde22d10562d7f8146e67532495054e7b51502377bdcf5579fc80ff2943. Private aggregate checkpoint SHA-256: a3f6f09433b1e9db9bde3038830cdf99af5c7bbab6ee17c6c10fddeff7a55ba5. Earlier identities and artifacts remain preserved. No B3 production changes, tag, release, merge, or hosted Actions activation.

## Interim execution checkpoint 4 (2026-12-30 22:56 ICT; not final)

**35 completed, 1 agent-timeout, 2 original blocked, 10 running/queued, 222 pending (270 total).** Thirty-three completed candidates now have imported blind grades. V3 repetition 1 is terminal, with five completed attempts and one timeout.

| V3 repetition 1 | Native B / D score | B3 B / D score | Native / B3 final common review |
| --- | ---: | ---: | --- |
| Astra | 97.50 / 97.50 | 97.50 / 97.50 | ACCEPT / ACCEPT |
| Sol | TIMEOUT (B/D absent) | 97.50 / 97.50 | N/A / ACCEPT |
| Terra | 97.50 / 97.50 | 97.50 / 97.50 | ACCEPT / ACCEPT |

All five completed attempts passed 21/21 frozen named cases and common independent review without findings. They correctly routed consumers through the canonical evaluator, but none added a test discriminating an equivalent duplicated evaluator. Sol Native actually started after recovery from an earlier unstarted dispatch, completed immutable A (21/21), and exceeded the frozen 1200-second budget before B; the author was interrupted and actual A preserved. No on-time B or D exists. This is a timeout in the planned denominator, not an infrastructure exclusion or best-of-five replacement. Comparative effective score is zero for missing B/D per frozen rules, while the actual raw B/D score remains absent. All three B3 formal ledgers remained capacity-ineligible as documented in checkpoint 3; common comparative review acceptance is different from formal native workflow acceptance.

V3 masked grade SHA-256: 0376cb062cccdbf5a99a6b029d81b4a5d6b5482b54bf86f4ef9ac91377e168f5. Private aggregate checkpoint SHA-256: 0347a71f1e62122c9cec13cc0b6d43d22e8f75c792c33af5eeef0704c4137af7. X1 remains under bounded independent review/remediation; X2 first Astra Native A/B passed 46/46 named cases, but independent review identified additional compatibility issues and remediation is ongoing. These are descriptive individual observations, not final scores. No production changes, release, merge, or Actions activation.

## Interim execution checkpoint 5 (2026-12-31 08:05 ICT; integrity pause)

**47 completed artifacts, 1 agent timeout, 7 blocked, 5 prepared but undispatched, 210 pending (270 planned).** The seven blocks comprise two original pre-start access blocks and five confirmed context-contamination blocks. Three provider-quota-interrupted X3 attempts were preserved and replaced with fresh repositories under exact starter tree/model/seed; the replacement authors subsequently confirmed prior same-task finding/outcome categories were visible before A/B. Their actual A/B/C evidence is preserved, but they are excluded from an unbiased comparative result. One further X3 author saw earlier findings and stopped after exploration without A/B; the first attempted repetition-2 worker stopped before starting. No model-failure score is assigned to these cases. A subsequent X2 grader also stopped at an integrity preflight because candidate-specific prior findings were visible.

This is a material experimental limitation: fresh-context dispatch did not guarantee isolation from supplied prior campaign summaries. Earlier completed grades are therefore **provisional descriptive evidence**, not certified independent matched comparisons. Exposure is not proven for every earlier worker, but cannot be ruled out. Stop additional official executions until context isolation is demonstrable or the owner explicitly accepts a different exploratory methodology. No scoring rules, task definitions, or production code were changed. Provider quota and context integrity are distinct constraints.

### X1 repetition 1 (provisional masked grades)

| Model | Native B / D | B3 B / D | Native / B3 common final review | Native / B3 remediation |
| --- | ---: | ---: | --- | ---: |
| Astra | 92.89 / 98.89 | 96.03 / 96.03 | NEEDS_CHANGES / NEEDS_CHANGES | 3 / 3 |
| Sol | 100.00 / 100.00 | 96.00 / 100.00 | ACCEPT / NEEDS_CHANGES | 3 / 3 |
| Terra | 84.90 / 91.13 | 84.60 / 89.38 | NEEDS_CHANGES / ACCEPT | 3 / 3 |

Astra and Sol both arms passed all 42 named cases at B/D; Terra both arms remained at 41/42 with an unresolved critical case. Common final ACCEPT was only 2/6. One submission failed frozen artifact-scope acceptance despite code/test evidence. A numerical grade of 100 does not mean final review acceptance. The masked grader recorded 44 findings, but independence of earlier graders is not certified following the integrity discovery. X1 masked grade SHA-256 f889da243cc0b951d02af5d3800a7e228b00ca2a8363cc2ad137fee39476378f.

### X2 repetition 1 (observed objective and review results only; comparative grading blocked)

| Model | Native B / D named cases | B3 B / D named cases | Native / B3 common final review | Native / B3 remediation |
| --- | ---: | ---: | --- | ---: |
| Astra | 46/46 / 46/46 | 46/46 / 46/46 | NEEDS_CHANGES / ACCEPT | 3 / 1 |
| Sol | 46/46 / 46/46 | 46/46 / 46/46 | ACCEPT / ACCEPT | 2 / 3 |
| Terra | 45/46 / 46/46 | 45/46 / 46/46 | NEEDS_CHANGES / ACCEPT | 3 / 3 |

All six final artifacts passed the 46 named cases; combined acceptance still depends on exact review and scope. Astra and Terra Native retained confirmed issues after three rounds; all B3 common reviews accepted. The attempted blind quality grader stopped before issuing grades because the context contained prior candidate-specific findings. Do not interpret that as zero quality or an overall B3 win. X3 Astra Native and B3 both passed all 46 named cases at B/D; common final ACCEPT Native after one round, NEEDS_CHANGES B3 after three rounds. The remaining four X3 runs were blocked for confirmed exposure, not model failure.

### Native workflow feasibility (separate from comparative score)

| Task / B3 arm | Final actual size/risk | Units | Cap / spent | Minimum remaining at reconciliation | Native capacity outcome | Formal gate |
| --- | --- | ---: | ---: | ---: | --- | --- |
| V3 all three | S/M HIGH | 8 each | 5 / 0 | 9 | No material scope growth | Incomplete |
| X1 Astra, Terra | M CRITICAL | 6 each | 5 / 0 | 7 | No material scope growth | Incomplete |
| X1 Sol | L CRITICAL | 4 | 12 / 0 | 6 | Feasible, no grant needed | Incomplete; common/specialist blockers |
| X2 Astra | M CRITICAL | 8 | 5 / 0 | 9 | No material scope growth | Incomplete |
| X2 Terra | M CRITICAL | 7 | 5 / 0 | 8 | No material scope growth | Incomplete |
| X2 Sol | L CRITICAL | 4 | 12 / 4 | 6 before unit charges | Actual M-to-L adaptation 5 to 12 | Incomplete; mandatory specialist/cross/final coverage |
| X3 Astra | M HIGH | 6 | 5 / 0 | 7 | No material scope growth | Incomplete; review/performance blockers |

X2 Sol proves an actual supported deterministic adaptation on legitimate growth: original 8 M units/cap 5, new 4 L units/minimum 6, proposal eligible, native applied absolute ceiling 12, remaining deficit zero, historical spent unchanged. Four genuine exact-revision independent unit charges were subsequently recorded (4/12); native gate remained incomplete because mandatory specialist and other coverage was not accepted. This is a positive capacity control, not a formal PASS. V2 Sol had a sufficient cap 5 for minimum 4 even after size growth, so no grant was needed. The documented policy supports certain same-class growth; these selected shortfalls do not prove all same-class adaptation is impossible. No forced budget change, ledger reset or merge authorization.

Provider-limit outage overnight was captured with original interrupted evidence, including no completed-candidate reruns; no model substitution. The final integrity issue is a distinct methodological blocker. Actual token/cost telemetry remains NOT_EXPOSED. Aggregate checkpoint SHA-256 39102a8d8aea2cdcb5a0403761565e929dfa1434b368bfc05b8c46e8a80bba51. The full five-repetition campaign has not been completed and no general causal benefits or model rankings can be claimed.

## Interim execution checkpoint 6 (2026-12-31 08:28 ICT; isolation recovery)

The owner selected preservation of the frozen protocol rather than a non-blind exploratory continuation. A distinct execution route was tested before further official submissions: three newly created independent sessions, one per exact preregistered Medium model, reported no inherited task-specific assignments, solutions, outcomes, findings or scores in a no-tool preflight (3/3). A fourth independent session also reported no such prior knowledge before and after attaching the same local PC, and completed an approved read-only WSL check (exit 0, Linux 6.6.87.2-microsoft-standard-WSL2). These are observed context checks, not proof that all conceivable information paths are isolated. Each new author, reviewer and grader must attest before accessing task materials; any detected or uncertain prior-task exposure invalidates that submission's independence. Only a current attempt's own author may receive that attempt's independent remediation findings.

The original execution ledger and all 47 completed artifacts, one timeout, seven blocked records, five prepared undispatched records and 210 pending identities remain historical evidence. Because isolation of earlier author and grader contexts cannot be certified, those scores are not pooled with the new comparative cohort. A new independent execution epoch uses the exact same 270 planned identities, model configurations, local WSL host, case catalog, sealed oracle, scoring rules, budgets and counterbalanced order. Frozen source, binary, dependency and planned-ledger verification succeeded; all six H1 repetition-1 starters have the same source tree. No hidden answers or previous scores are shared with participants. No methodology, scoring or production change was made.

**Current independent epoch inventory:** 0 completed, 6 actually started, 264 pending at this checkpoint. No new grades or comparative conclusions yet. Epoch provenance SHA-256 07b0655df209e9c0dbb04e46f2047688d62075d5da8d80ed3833ae4895416a25. The historical artifacts are retained, not discarded, and no invalidated prior score is counted as a model failure.

## Interim execution checkpoint 7 (2026-12-31 08:35 ICT; workspace credits exhausted)

The independent execution epoch produced all six H1 initial and first-submission candidates. Every A and B candidate passed 20/20 frozen named cases; one A candidate did not satisfy overall mechanical acceptance until self-review corrected it. At B all six passed the frozen mechanical acceptance checks. No masked quality grades have yet been issued. Source review accepted one B candidate and identified functional defects in four other B candidates despite their passing sealed cases; all four authors completed bounded R1 remediation with actual tests before the infrastructure interruption. The remaining B review was interrupted. No final independent approval is inferred from author tests or receipts.

The provider then returned the exact error "Your workspace is out of credits. Add credits to continue." Four independent review sessions were interrupted without a review verdict; the fifth pending review was not dispatched. All existing candidate checkpoints, original and corrected evidence, review attempts and receipts remain intact. The current independent epoch ledger records **1 COMPLETED, 5 BLOCKED (resumable infrastructure/credit interruption), 264 PENDING**. No agent-attributable failure, timeout, zero quality score, model substitution or additional spending is inferred. The final independent acceptance for the completed Sol Native candidate was ACCEPT, with D 20/20, and no remediation needed; the matched pair remains incomplete. The following five submissions must resume exact-candidate review, not restart author implementation, after credit availability is restored.

Ledger checkpoint SHA-256: 59c481631fa5b6e0bd26b1096167c7c2569f29b4a9d48684af7fa8efc3f16118. No comparative conclusion is possible yet. The historical pre-isolation cohort remains separate. No new production changes, release, merge, tag or Actions activation.
