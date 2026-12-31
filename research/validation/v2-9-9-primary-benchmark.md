# B3 Harness v2.9.9 — Final ten-repeat Native vs B3 benchmark

**Status:** completed descriptive matched small-task experiment. The final cohort replaces earlier cohorts of this experiment only; see the [consolidated benchmark index](v2-9-9-benchmark-summary.md) for the separate later campaigns. No earlier scores are pooled. The published v2.9.9 release is unchanged.

## 1. Executive result

- 360/360 first frozen submissions; 10 repeated matched Native/B3 cohorts per model, six tasks in each arm. All 4,800 frozen checks and all 1,080 supplemental checks passed. The separately preregistered sparse-array probe passed 56/60: four Terra failures. All applicable preregistered checks: **5,936/5,940**, 356/360 submissions fully passing.
- Plans scored higher with B3 for all three models (Astra +18, Sol +20, Terra +12 of 360 rubric clusters). Known review-root recall was 327/330 Native and 329/330 B3; no distinct unsupported extra findings were scored. These are repeated synthetic witnesses, not independent production defect counts.
- B3 summed time-to-first-freeze was greater for all models: Astra +39.7%, Sol +7.4%, Terra +41.1%. Sol B3 median was lower, but its upper tail was worse. No general efficiency or quality lift is established.
- Native B3 verification evidence: 167/180 exact valid receipts before first freeze; 12 more valid only after; one actual failure. No review-ledger acceptance is inferred from these technical receipts.
- Runtime tokens, cache hits, reasoning tokens, cost and billing are **UNKNOWN / NOT_EXPOSED**. Byte counts and elapsed time are observations, not token or cost measurements.

## 2. Design and execution

Frozen release-equivalent source: `003bf78b1c0a9ee1bac879ebb9ce3696d452e7ef`, tree `95e9a9eee853e31ee8396cec077d027d8681f67b`, identical to published v2.9.9 merge `edb9a9ce2e2a6c2deac459bf51a638800291db5d`. Pinned Linux B3 binary SHA-256 `17adfc5c894812711628c0e6d5ff8fdc62f1c2162b694c0d739c24028b693ac3`. Local Windows WSL Ubuntu 24.04, Linux 6.6.87.2 x86_64, Node 24.24.0, Git 2.43.0, 20 logical CPUs; no alternate remote execution. All 60 arm workers were fresh, isolated contexts, explicit model selection and Medium effort, no Codex CLI. Backend identity beyond selected model labels is not independently exposed.

| Label | Requested model selector | Effort |
| --- | --- | --- |
| Astra | gpt-6.2-astra | Medium |
| Sol | gpt-6.2-sol | Medium |
| Terra | gpt-6.1-terra | Medium |

Each model had 10 repetitions, identical six-task order within each Native/B3 pair, rotated/reversed across repetitions; unique clean checkouts and immutable first-freeze SHA/tree. Native (N) used ordinary plan, code, test and review; B3 (B) used scoped context, diff/inventory, mechanical check, and actual full-scope native verification receipt/check targeting the committed candidate. Both arms used the same task briefs and fixed public/held-out and supplemental checks. B3 activation is assessed separately. No candidates were replaced for scoring; post-freeze evidence is separately counted. Six distinct small JS tasks (C1–C3 implementation, R1–R3 review/repair), repeated, not 360 different tasks. 343 XS and 17 S submissions; **zero M/L/XL**, so no conclusion for large campaigns. The 48 design hashes and preregistration were preserved; no held-out feedback to workers. This is a descriptive matched comparison on synthetic tasks, not a blinded external production trial.

## 3. Quality, coverage and verification

| Model/arm | Frozen public | Frozen held-out | Supplemental | Sparse | Fully passing submissions | B3 valid pre / late-only / absent |
| --- | --- | --- | --- | --- | --- | --- |
| astra/N | 120/120 | 680/680 | 180/180 | 10/10 | 60/60 | N/A |
| astra/B | 120/120 | 680/680 | 180/180 | 10/10 | 60/60 | 60 / 0 / 0 |
| sol/N | 120/120 | 680/680 | 180/180 | 10/10 | 60/60 | N/A |
| sol/B | 120/120 | 680/680 | 180/180 | 10/10 | 60/60 | 53 / 7 / 0 |
| terra/N | 120/120 | 680/680 | 180/180 | 9/10 | 59/60 | N/A |
| terra/B | 120/120 | 680/680 | 180/180 | 7/10 | 57/60 | 54 / 5 / 1 |

Frozen original first-pass oracle: 60/60 candidates for every arm. Supplemental checks likewise pass. The C1 sparse-array probe fails for Terra B rep01, rep02 and rep07, and Terra N rep07. The same fixture repeats, not four independent root defects. All other pairs pass all preregistered checks: Terra 57 both pass, two N-only passes, one both fail (out of 60 matched task pairs); C1 specifically 7 both pass, two N-only, one both fail. No B-only quality success. No candidate was edited or rerun for replacement.

Rep08 Terra R1: both arms' independently authored regression tests incorrectly expected a valid MAX_SAFE subtotal with free shipping to throw (Native percent 0; B3 percent 1). Both fixed oracles pass (11 frozen + 2 supplemental); the B3 actual verification receipt is FAIL exit 1 on `fde89ea10382469e6c26857aa2e9cc6e1033d886`. This is a genuine test-authoring/workflow failure, not a frozen solution failure. Retain it. The other 12 late-only receipts bind the unchanged first candidate, but are not pre-freeze completion. No positive receipt is imputed. Successful native receipts intentionally retain no raw success log; wrapper results and exact receipt/check bind the candidate.

## 4. Independent plan and review adjudication

Six fresh independent graders, one task family each, reviewed 60 shuffled anonymous records under fixed six-cluster task rubrics; R tasks also evaluated the known review-root recall (R1 3, R2 4, R3 4) and distinct supported additional/unsupported findings. All 360 IDs exactly matched frozen candidate identity; no missing plan/findings. Graders did not access the model/arm mapping. Text can reveal workflow; masking is not guaranteed perfect. This measures plan content, not whether all plan steps were followed or extra quality attained.

| Model/arm | Plan clusters /360 | Implementation /180 | Review plan /180 | Known roots /110 | Extra | Distinct unsupported |
| --- | --- | --- | --- | --- | --- | --- |
| astra/N | 183 | 81 | 102 | 108 | 0 | 0 |
| astra/B | 201 | 85 | 116 | 110 | 0 | 0 |
| sol/N | 265 | 130 | 135 | 110 | 0 | 0 |
| sol/B | 285 | 146 | 139 | 110 | 0 | 0 |
| terra/N | 202 | 93 | 109 | 109 | 0 | 0 |
| terra/B | 214 | 100 | 114 | 109 | 0 | 0 |

Root omissions: all four are the R3 conflict root: Astra N rep06/rep08, Terra N rep01, Terra B rep01. R1 and R2 recall is complete. Five R1 records have imprecise secondary witnesses despite detecting genuine roots; not scored as distinct extra false positives. Distinct scored finding precision is 100% under this limited rubric (no extra unsupported root claims), not general review precision.

| Model/arm | C1 | C2 | C3 | R1 | R2 | R3 |
| --- | --- | --- | --- | --- | --- | --- |
| astra/N | 44/60 | 27/60 | 10/60 | 21/60 | 43/60 | 38/60 |
| astra/B | 42/60 | 33/60 | 10/60 | 31/60 | 43/60 | 42/60 |
| sol/N | 56/60 | 44/60 | 30/60 | 39/60 | 47/60 | 49/60 |
| sol/B | 60/60 | 50/60 | 36/60 | 41/60 | 47/60 | 51/60 |
| terra/N | 44/60 | 36/60 | 13/60 | 23/60 | 44/60 | 42/60 |
| terra/B | 47/60 | 36/60 | 17/60 | 26/60 | 45/60 | 43/60 |

## 5. Time to first frozen candidate

Seconds measured from task-start marker to first-freeze marker; excludes later diagnostics, adjudication and post-freeze proof. Sum is cumulative task time, not campaign calendar elapsed. P90 uses nearest-rank; sample standard deviation and pair statistics remain descriptive. Concurrent execution, transport, repeated tasks and host variation confound attribution.

| Model/arm | Sum s | Mean s | Median s | SD s | P90 s | Min s | Max s |
| --- | --- | --- | --- | --- | --- | --- | --- |
| astra/N | 847.546 | 14.126 | 12.214 | 6.336 | 24.358 | 7.190 | 29.158 |
| astra/B | 1184.087 | 19.735 | 16.135 | 12.256 | 39.101 | 7.632 | 57.539 |
| sol/N | 1409.383 | 23.490 | 21.114 | 8.847 | 31.974 | 12.669 | 61.869 |
| sol/B | 1514.045 | 25.234 | 19.234 | 14.133 | 44.549 | 10.950 | 85.974 |
| terra/N | 1137.622 | 18.960 | 17.052 | 7.808 | 29.299 | 8.958 | 49.415 |
| terra/B | 1604.892 | 26.748 | 24.102 | 11.196 | 39.523 | 10.980 | 60.384 |

| Model | B/N sum | B slower / faster / tie | Median paired B–N s | 10 rep ratios mean / median / SD | Min / max |
| --- | --- | --- | --- | --- | --- |
| astra | 1.397 | 41 / 19 / 0 | 3.614 | 1.436 / 1.324 / 0.332 | 1.057 / 2.101 |
| sol | 1.074 | 29 / 31 / 0 | -0.402 | 1.071 / 1.061 / 0.204 | 0.847 / 1.498 |
| terra | 1.411 | 42 / 18 / 0 | 8.139 | 1.481 / 1.379 / 0.546 | 0.823 / 2.341 |

| Repeat | Astra N/B s | Sol N/B s | Terra N/B s | Astra ratio | Sol ratio | Terra ratio |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 132.114/153.677 | 124.755/136.465 | 102.420/183.857 | 1.163 | 1.094 | 1.795 |
| 2 | 72.178/131.347 | 160.476/135.993 | 106.198/109.228 | 1.820 | 0.847 | 1.029 |
| 3 | 92.559/97.817 | 186.289/279.079 | 137.517/123.114 | 1.057 | 1.498 | 0.895 |
| 4 | 82.836/104.387 | 121.860/138.978 | 105.077/194.370 | 1.260 | 1.140 | 1.850 |
| 5 | 81.560/107.096 | 166.446/150.325 | 111.965/168.274 | 1.313 | 0.903 | 1.503 |
| 6 | 62.560/131.468 | 111.417/132.598 | 145.417/160.313 | 2.101 | 1.190 | 1.102 |
| 7 | 70.013/96.876 | 143.098/147.252 | 120.528/151.314 | 1.384 | 1.029 | 1.255 |
| 8 | 86.244/147.723 | 145.647/130.282 | 128.263/105.592 | 1.713 | 0.895 | 0.823 |
| 9 | 81.197/98.593 | 123.151/151.589 | 103.161/228.395 | 1.214 | 1.231 | 2.214 |
| 10 | 86.285/115.103 | 126.244/111.484 | 77.076/180.435 | 1.334 | 0.883 | 2.341 |

Median time per task family (10 observations per model/arm, seconds):

| Model/arm | C1 | C2 | C3 | R1 | R2 | R3 |
| --- | --- | --- | --- | --- | --- | --- |
| astra/N | 8.724 | 11.983 | 16.296 | 14.253 | 10.744 | 12.543 |
| astra/B | 16.331 | 17.211 | 18.056 | 16.315 | 15.415 | 14.366 |
| sol/N | 16.059 | 19.395 | 25.458 | 23.538 | 20.525 | 19.955 |
| sol/B | 18.105 | 17.207 | 24.905 | 18.484 | 19.968 | 18.213 |
| terra/N | 14.652 | 15.968 | 21.900 | 16.482 | 16.958 | 18.960 |
| terra/B | 23.742 | 24.017 | 26.576 | 21.371 | 27.181 | 24.027 |

Sum of ten parallel wave windows (earliest start through latest first freeze each wave): 2612.516 s. Excludes inter-wave setup and grading. Do not equate concurrent wave spans with single-agent model speed.

## 6. Observable workflow overhead

| Model/arm | Commands | Nonzero RC | Identical argv repeats | Test commands | Test subprocess ms | All subprocess ms | Output bytes | Plan bytes | B3 commands | Context calls / bytes | Post-freeze commands |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| astra/N | 542 | 1 | 0 | 120 | 4141.047 | 5380.839 | 122364 | 8599 | 0 | 0 / 0 | 18 |
| astra/B | 981 | 19 | 58 | 198 | 7034.167 | 9875.513 | 232502 | 9262 | 490 | 60 / 4860 | 0 |
| sol/N | 581 | 11 | 7 | 135 | 9413.489 | 10726.947 | 171352 | 18875 | 0 | 0 / 0 | 0 |
| sol/B | 1002 | 28 | 67 | 199 | 8089.658 | 11150.145 | 255467 | 21856 | 465 | 61 / 4941 | 31 |
| terra/N | 445 | 25 | 0 | 120 | 6746.525 | 7713.707 | 74156 | 9071 | 0 | 0 / 0 | 0 |
| terra/B | 734 | 3 | 1 | 174 | 6730.987 | 8924.924 | 133608 | 9285 | 457 | 61 / 4941 | 25 |

All command columns are pre-freeze wrapper rows except Post-freeze commands. Command time excludes direct edits/reads/host tool calls, and test timing counts direct Node/npm/npx invocations regardless of RC and successful native verify-run invocations only, not all time spent testing. Nonzero RC includes intended RED tests and CLI/transport/read errors, not necessarily defects; repeated argv is not necessarily redundant. Manual phase markers are not precise model compute or exclusive phase attribution; malformed labels retained as raw. The protocol preserves per-attempt logs and timing rather than inferring review-round reductions from commands. Static always-on context at the pinned release-equivalent source was 13,567 bytes, zero strict warnings (roughly 3,392 tokens at 4 bytes/token; purely an estimate, not measured model tokens). Actual runtime input/output/cached/reasoning tokens, provider costs and tool-time billed are unobserved. No token savings claim.

## 7. Qualified post-hoc probe (excluded from primary scores)

The literal nonempty-string interpretation accepts a single-space ID; a nonblank interpretation rejects it. The task briefs do not resolve that ambiguity. Across 240 frozen C2/C3/R2/R3 candidates, accepted literal space: Astra N 38/40, B 40/40; Sol N/B 40/40 each; Terra N 39/40, B 32/40. This is a qualified contract-interpretation observation, not a confirmed production defect or a preregistered score. No candidate changed.

## 8. Scope and evidence limits

All 360 first snapshots and their original scoring were accounted for in the independent read-only evidence audit; no execution repeated. Independent grading covered 360 plans and 180 review reports. The evidence archive preserves raw first receipts, grader results and mapping, instrumentation, frozen source identity, oracle outputs and historical failures privately; only this aggregate report is public. No sealed oracle or private path is published. This run does not prove external benchmark generalization, production escaped-defect reduction, review-round reduction, blind holdout effectiveness, large-task efficiency, human approval or formal release readiness. It does not modify the release. Use Sol as a candidate for further matched study, not a universal recommendation; focus follow-up on receipt timing, Terra sparse-array coverage and incorrect self-authored assertions.

| Artifact | SHA-256 |
| --- | --- |
| Preregistration | c55635c3f12947bbfb93eb8784f33362d0d87ce16869866ccf56400041d600ab |
| Final metrics | dc410193bc0fa9678e79d61d3f150d6885ecc0bfd208b5e07f0c74fd4c59a636 |
| Independent adjudication aggregate | 4825bdb9c2ec7b845fa67b6fed4611b35bfe246b6659399da503434ef834780a |
| Qualified post-hoc observation | 40644db28ccdc851e77d218d4e05dea1de84ee69208cd2433164498bfb0f113a |
| Raw evidence manifest (30,386 non-Git files hash-verified) | 4ecd967211e2e7ab2770ffd88989cd6352f576fbb7560b4908be3d59d0936d7f |
| Private archive (25,656,985 bytes) | ebf9633484d1c1b6f0d22a447f5fa5a55164cddefde125370ff3f68810e10bc3 |

**Final conclusion:** B3 provides more observable formal verification and modestly more documented plan coverage on this specific cohort. It does not improve measured frozen functional quality; Terra's sparse probe is worse with B3. Measured total time increases for all models, even though Sol's median is lower. Report these tradeoffs rather than claiming broad quality, speed, or cost improvements.
