# B3 Harness v2.9.9 — primary benchmark report

**Status: descriptive, instrumented comparison; no release or production changes.**
This is the primary report. The four historical reports are retained unchanged as annexes rather than mixed into the new denominators. Native (N) means ordinary model-led engineering with public tests; B means model-led engineering guided by B3, with actual native activation reported separately.

## 1. Executive result

- New paired dataset: 6 previously unused local JavaScript tasks (3 implementation, 3 review-and-fix), 3 model selections, 2 workflow arms, 36 clean first submissions. All 36/36 satisfied the frozen local oracle; **480/480** public + held-out checks (72 public, 408 held-out). A separate independent post-freeze supplement scored **108/108**. No oracle-induced correction, exclusion or score replacement in the actual scored cohort.
- All 18 pre-edit review submissions located all 11 seeded root groups per arm, **66/66** root detections in aggregate, with no independently adjudicated unsupported findings. This is a small controlled fixture result, not a real-world escape-rate measurement.
- B was slower to freeze the first accepted candidate on 15/18 matched pairs. Summed per-task elapsed times across all models were 394.597 s N vs 672.132 s B (1.70x; not total elapsed campaign time). Aggregate plan coverage was N 77/108 vs B 84/108, with strong model-specific variation. All six arms tied at final functional quality; broad quality uplift is not demonstrated.
- Sol achieved 6/6 B3 exact native receipts; Astra 1/6 and Terra 0/6. This is an important workflow activation gap, not a failure of the frozen functional tests. No formal independent ledger approval is asserted.
- Runtime model token counts, cache tokens, reasoning tokens, actual billing and complete host tool telemetry remain UNKNOWN. Static context and measured output bytes are not token usage.

## 2. Experiment design and evidence custody

| Parameter | Frozen specification |
| --- | --- |
| B3 release | v2.9.9, main release merge edb9a9ce2e2a6c2deac459bf51a638800291db5d |
| Tool identity | locally built Linux binary from 003bf78b1c0a9ee1bac879ebb9ce3696d452e7ef, identical source tree 95e9a9eee853e31ee8396cec077d027d8681f67b to released merge |
| Binary SHA-256 | 17adfc5c894812711628c0e6d5ff8fdc62f1c2162b694c0d739c24028b693ac3 |
| Environment | Local Windows WSL2 Ubuntu, Linux 6.6.87.2 x86_64, 20 reported logical CPUs, approximately 16 GB WSL memory, Node 24.24.0, Git 2.43.0; offline fixtures |
| Requested models | GPT-6.2 Astra, GPT-6.2 Sol, GPT-6.1 Terra, Medium on both arms. GPT-6.3 Astra selector was rejected before execution; 6.2 Astra used explicitly instead. Backend/billing identity is not independently exposed. |
| Independence | Six fresh workers with no inherited conversation; each arm used independent Git checkouts and local state; within-model task order matched, order rotated across models. Held-out oracle not given to scored workers; procedural isolation on shared machine, not OS-enforced holdout custody. |
| Scoring | Freeze actual clean commit/tree/hash before grading. Grade fresh Git archive snapshot once, with identical frozen public + held-out tests, check counts/exit status and input hashes. Independent source reviewers adjudicate plans/findings anonymously by record ID; treatment may be inferable from prose. |
| Original preregistration SHA-256 | c4afc5e2166fe8ac8a5e309c333c618455171e23bef53f9c9d54173aaec9401d |
| Dispatch-integrity correction SHA-256 | 1538471f7c4445c498f8f909ca0abea59ec44418d048189e57a6e20b26de2aef |
| Final metric JSON SHA-256 | 9166f1d57c9e846020312a3827286031f2e5f4bfaeb6cc01e6ad564227f04d3d |
| Adjudication JSON SHA-256 | 3cefb8fed33bc79344294e16136e53c2cf7a1776225b2bc3c57316e51ef9aba3 |
| Private evidence archive SHA-256 | 79a5a0e9639b518bbf3bcb7ae57d5ef9e1eacef52eab07e8882d3c8cff7b4451 (1,534,596 bytes; 1,696 non-Git evidence-file manifest entries reverified) |

A preliminary dispatch mistakenly inherited the parent's fixture-design context. All preliminary attempts were stopped and excluded before any scoring; their partial artifacts were preserved. All 36 scored checkouts were regenerated from the unchanged frozen starter before dispatching fresh workers without inherited turns. The original preregistration is preserved, and the corrected model selection and dispatch are recorded separately. No held-out source or private raw-artifact locator is published. Original sole freeze labels were first (24), complete (6), and final (6); all are first candidates, not correction snapshots.

### Task families and baseline

| ID | Domain | Public cases | Held-out cases | Unmodified seed public P/F | Unmodified seed held-out P/F |
| --- | --- | ---: | ---: | ---: | ---: |
| C1 | Calendar interval availability | 2 | 12 | 0/2 | 1/11 |
| C2 | Exact proportional credit allocation | 2 | 13 | 1/1 | 2/11 |
| C3 | Deterministic dependency wave planner | 2 | 14 | 0/2 | 2/12 |
| R1 | Shopping quote review and repair | 2 | 9 | 2/0 | 3/6 |
| R2 | Inventory allocation review and repair | 2 | 9 | 2/0 | 3/6 |
| R3 | Versioned counter and replay review | 2 | 11 | 2/0 | 1/10 |
| Total per arm | | 12 | 68 | 7/5 | 12/56 |

Native diff-scope was evaluated independently on frozen commits: 33 XS, 3 S, **no M/L/XL**. Do not inflate scope to manufacture the planned sizes. The earlier M/L/XL comparison is a separate study retained below. Single attempt per model/workflow/task; no estimate of within-task stochastic variation.

## 3. Functional quality and review

| Model | Arm | First tasks passing | Public | Held-out | Frozen total | Supplemental | Plan clusters | Review roots |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Astra | N | 6/6 | 12/12 | 68/68 | 80/80 | 18/18 | 17/36 (47.2%) | 11/11 |
| Astra | B | 6/6 | 12/12 | 68/68 | 80/80 | 18/18 | 30/36 (83.3%) | 11/11 |
| Sol | N | 6/6 | 12/12 | 68/68 | 80/80 | 18/18 | 31/36 (86.1%) | 11/11 |
| Sol | B | 6/6 | 12/12 | 68/68 | 80/80 | 18/18 | 35/36 (97.2%) | 11/11 |
| Terra | N | 6/6 | 12/12 | 68/68 | 80/80 | 18/18 | 29/36 (80.6%) | 11/11 |
| Terra | B | 6/6 | 12/12 | 68/68 | 80/80 | 18/18 | 19/36 (52.8%) | 11/11 |

Each plan has six adjudication clusters per task, fixed after execution but before the anonymous adjudicators inspected the plans, covering relevant validation, behavior, ordering, arithmetic, preservation, and verification. Reviewers inspected pre-edit text rather than granting hindsight credit. Coding/review portions (each denominator 18): Astra N 8/9, B 14/16; Sol N 16/15, B 17/18; Terra N 15/14, B 8/11. Aggregate B plan coverage +7/108 clusters; Astra improved, Sol improved, Terra deteriorated. Plan coverage is not direct semantic quality. Reviewers used anonymous IDs; plan wording can reveal workflow. Review and implementation rubrics used separate independent assessors.

R1 contains three planted conceptual root groups, R2 four, R3 four. Each review result was documented before repair. Recall 66/66 and precision 66/66 for the frozen root groups (no supported additional distinct root or adjudicated unsupported finding); severity was recorded descriptively, not independently calibrated. The first selected candidates passed all frozen and supplemental tests, so there were zero score-triggered corrective rounds. Self-review occurred once per submission; the independent post-hoc source assessment is not a native ledger-accepted review. Worker-authored test counts and pre-freeze red/green experiments have differing assertion denominators, so they are not pooled as comparable task-quality metrics.

Independent oracle review accepted all expected values but identified discrimination gaps in R1 threshold/exact arithmetic and several validation/aliasing edge cases across the suite. A distinct post-freeze supplement added 18 named checks per arm (including exact arithmetic, mixed-case ordering, malformed inputs, snapshot identity and event conflict dimensions). All 108 checks passed, with original results unchanged. Anonymous source reviewers found no unambiguous ordinary-data contract defect; exotic getter/prototype behavior and signed-zero distinctions remain qualified concerns outside clearly defined ordinary-data semantics. No claim of absence of escaped bugs beyond these fixtures.

## 4. End-to-end latency, paired timings and tail behavior

Elapsed time is first task start marker to immutable first-candidate receipt, including model scheduling, tool approval, local command execution and self-review. Because all first candidates passed the independent frozen oracle, these are times to candidates subsequently accepted by that oracle. External grading time, cohort setup and post-hoc adjudication are excluded. Six workers ran concurrently, so summed task time is not calendar wall time. The observed first-start to last-freeze window was 409.14 s (6 min 49 s).

| Model | Arm | Sum (s) | Median (s) | P90 / worst (s) | Ratio of summed B/N |
| --- | --- | ---: | ---: | ---: | ---: |
| Astra | N | 122.410 | 15.777 | 47.311 | |
| Astra | B | 207.053 | 27.960 | 59.531 | 1.69x |
| Sol | N | 137.321 | 21.321 | 30.792 | |
| Sol | B | 268.075 | 24.792 | 140.704 | 1.95x |
| Terra | N | 134.866 | 18.500 | 45.738 | |
| Terra | B | 197.004 | 31.480 | 58.578 | 1.46x |

P90 uses nearest rank; with n=6 it equals the observed maximum. Individual pairs (N/B seconds):

| Task | Astra | Sol | Terra |
| --- | ---: | ---: | ---: |
| C1 | 47.311 / 59.531 | 18.582 / 19.356 | 11.369 / 12.719 |
| C2 | 12.400 / 19.402 | 30.792 / 140.704 | 23.523 / 46.968 |
| C3 | 14.463 / 46.278 | 24.060 / 27.699 | 45.738 / 58.578 |
| R1 | 19.098 / 27.935 | 28.808 / 21.885 | 17.367 / 15.992 |
| R2 | 12.046 / 27.985 | 17.463 / 18.662 | 17.237 / 48.801 |
| R3 | 17.092 / 25.922 | 17.616 / 39.769 | 19.632 / 13.946 |

The largest observed B tail was Sol C2, with command discovery and native receipt-path errors before the supported run-state workflow succeeded. Native receipt-path guidance was supplied to still-running B workers; no retroactive gate certification or timing revision was made. This is an intent-to-treat comparison with incomplete and variable execution fidelity, not a fixed causal B3 overhead or model-speed ranking.

### Coarse worker-defined phase markers (summed seconds)

| Model/arm | Start/setup | Plan | Implement | Test | Self-review | Finish |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Astra N | 5.633 | 63.455 | 0.121 | 0.779 | 37.117 | 15.304 |
| Astra B | 134.098 | 29.188 | 0.115 | 0.620 | 42.529 | 0.503 |
| Sol N | 0.104 | 124.854 | 0.123 | 0.932 | 0.992 | 10.317 |
| Sol B | 5.260 | 145.046 | 0.393 | 44.281 | 72.948 | 0.146 |
| Terra N | 4.025 | 106.364 | 0.123 | 15.545 | 0.732 | 8.073 |
| Terra B | 4.423 | 182.049 | 0.124 | 0.656 | 0.364 | 9.390 |

These are marker-to-marker intervals, not stage-exclusive model compute. Writing code in a tool argument before an implement marker can be attributed to the preceding interval; model reasoning, tool approvals and queueing cannot be separated reliably. Use end-to-end totals and instrumented subprocess timings for comparison; phase numbers are diagnostic only.

## 5. Observable efficiency and native activation

The subprocess wrapper records command argv, wall-clock start/end, monotonic duration, exit code, output sizes and hashes; direct file reads/edits and some shell commands are uninstrumented. Counts below are **observed** wrapper commands, not full host tool-call counts. Repeat means identical argv within an attempt, not proven waste; a repeat against changed input can be required. Nonzero exit codes include expected red controls, invalid invocation and other errors; not a test-failure count.

| Model/arm | Commands | Nonzero RC | Identical argv repeats | Test command invocations | Test subprocess ms | All command ms | Stdout+stderr bytes | Plan bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Astra N | 48 | 0 | 0 | 12 | 402.795 | 521.921 | 15,896 | 687 |
| Astra B | 86 | 18 | 0 | 13 | 311.951 | 544.282 | 13,926 | 1,208 |
| Sol N | 66 | 1 | 0 | 15 | 623.486 | 742.183 | 26,428 | 1,525 |
| Sol B | 140 | 17 | 10 | 27 | 1,500.988 | 1,815.312 | 49,786 | 4,111 |
| Terra N | 44 | 0 | 1 | 12 | 254.026 | 337.962 | 7,955 | 1,705 |
| Terra B | 34 | 3 | 0 | 12 | 264.376 | 319.424 | 6,566 | 709 |

Test invocations include direct Node commands and successful actual native verification executions, not help or non-executed native invocation errors. This measures subprocess time, not full test-phase latency. Across arms: N 158 instrumented commands vs B 260, N 39 vs B 52 observed test commands, N 1 vs B 10 identical-argv repeats. These denominators are incomplete, and B work includes extra native gates.

| B arm | B3 command invocations | Context resolve attempts | Successful resolve stdout bytes | Exact verify-run + verify-check |
| --- | ---: | ---: | ---: | ---: |
| Astra | 48 | 7 | 486 | 1/6 |
| Sol | 75 | 7 | 486 | 6/6 |
| Terra | 22 | 4 | 243 | 0/6 |

Astra used actual diff/inventory/mechanical gates but failed five verification paths before freeze. Terra performed the native gates on only two of six tasks after discovering the wrapper-specific PATH, and no exact verification receipt was established; help returning zero does not count as verification. Sol ran six exact native receipts and mechanical/other relevant gates. Use of native B3 did not uniformly imply complete activation; this is an observed usability finding. Each actual native receipt was generated against a disposable candidate, and no formal native ledger PASS, independent approval or merge authority is claimed. Cache reuse/hit rate, complete host command count, actual number of distinct files read, and real cost are not observed in this new workflow cohort.

### Context and tokens

Strict native context measurement on the release-equivalent tree returned 13,567 always-on bytes, zero warnings, and the tool's coarse ~3,392-token static estimate. Native telemetry explicitly states static file bytes only, runtime tokens UNKNOWN. Context resolver stdout and plan file bytes above are directly measured but may omit instruction loads, host wrappers, cached content and internal messages. They are not model token counts. Input/output/cache/reasoning tokens, API billing cost, token per accepted task and cost per found bug remain NOT_MEASURED; do not convert byte ratios to claimed token savings.

## 6. Consolidated historical evidence (separate denominators)

These reports are carried as byte-identical Git blobs from the four original Draft PRs. They are supporting annexes, not additional runs of this new cohort and not randomized independent datasets. Do not pool overlapping tasks or combine legacy default-model runs with explicit-model results.

| Annex | Scope and selected historical result | Limitation |
| --- | --- | --- |
| [M/L/XL Native vs B3](v2-9-9-draft-native-b3-benchmark.md) (original #185) | 6 pairs, 12 attempts, both 661/661 frozen checks, 6/6 first pass; Native about 1-2 min vs B3 about 3-5 min to first commit; B requested independent review 6/6 vs N 0/6. | Uncontrolled timing, default model/effort unknown, imperfect full workflow activation. |
| [Deep review](v2-9-9-deep-review-benchmark.md) (original #186) | 10 tasks; N, N+independent reviewer, B all 20/20 known roots; novel supported groups 5, 7, 10; 25/25, 27/27, 30/31 precision; one unsupported B high claim. | Descriptive synthetic review exercise, additional findings adjudicated after dispatch, not causal escape-rate proof. |
| [Comprehensive benchmark](v2-9-9-comprehensive-benchmark.md) (original #187) | 21 tasks/milestones, 42 first snapshots, 862/862 sealed method executions; plan clusters N 28/46 vs B 41/46; 60 deterministic diagnostic controls. Local warm reuse 11.525 ms vs direct 366.876 ms; first native call 3850 ms; ~11-call break-even extrapolated, not measured. Parallel N 468.558 ms vs B 469.326 ms, same workload. | Exact default model and tokens unknown, isolated mechanics are not end-to-end speedup. Independent supplementary probes found shared residual defects. |
| [Explicit Terra/Sol comparison](v2-9-9-model-comparison.md) (original #188) | 84 first snapshots, 1719/1724 first frozen checks, 1724/1724 final selected after five bounded corrections; plan coverage Terra 13/46 to 23/46; Sol 19/46 to 28/46. | Replication of same earlier oracle, one correction was specification clarification; actual model usage and comparable end-to-end time unknown. |

The historical native controls address mechanics, context, plan/recovery and static host behavior. They remain useful evidence of local correctness and deterministic controls, but do not establish live IDE reliability, causal time savings, fewer escaped defects or lower token use. Historical raw evidence remains separate.

## 7. Direction and next measurement priorities

1. Improve native invocation discoverability: expose usable command syntax and run/receipt-path lifecycle, fix wrapper/host PATH integration, and capture actual gate activation before spending more model time. Preserve failed invocation evidence; do not weaken verification.
2. Use scope/risk-aware routing. On these XS/S tasks, ordinary Native was faster and achieved identical acceptance. B3 should justify additional process via measurable reduced defects or stronger evidence, not enforce expensive gates universally.
3. For a follow-up, freeze a larger truly M/L/XL benchmark with representative multi-module maintenance, more difficult holdouts, repeated independent seeds, equal task orders and identical gate instructions. Record first pass, escaped root recall/precision, correction rounds, true tail latency, successful gate activation, and independently classified duplicate work.
4. Use host-provided usage records if and when available; otherwise keep token and billing claims UNKNOWN. Improve phase instrumentation with host-side timestamps instead of self-markers, record read-set and execution identity, count only genuine cache hits and unnecessary reruns.
5. Preserve native prerequisites, parallel isolation, test freshness and independent review. The present data supports improved plan coverage for Astra and Sol under this run, inconsistent Terra plan coverage, and a real usability problem completing native gates. It does not support a generalized time, token, quality or cost improvement claim.

**Conclusion:** New cohort completed; quality ceiling on small fixtures, higher observed total latency for B3, model-dependent plan quality and gate activation. Existing historical annexes are retained. This is a report-only change for owner review.

## 8. Terra follow-up: protocol-corrected independent replication (2026-12-30)

The owner requested a repeat because Terra's original B3 arm had incomplete native activation. This is a separate replication of the **same six frozen tasks and same supplemental suite**, not a new holdout dataset or a replacement of the original observations. Both fresh workers used the explicit GPT-6.1 Terra Medium selection; the original task order C3, R3, C1, R1, C2, R2 was retained. All 48 original design-file hashes matched, and 12 new isolated checkouts were created without inherited conversation, previous solutions or scoring results. The B arm was given the documented wrapper PATH and supported native run/receipt lifecycle upfront; this is a deliberately corrected treatment, not a perfectly identical rerun. The Native arm retained the original instructions. All 12 changes were natively classified XS.

### Outcome by arm (preserve first cohort)

| Metric | Original N | Original B | Repeat N | Repeat B |
| --- | ---: | ---: | ---: | ---: |
| First frozen tasks passing | 6/6 | 6/6 | 6/6 | 6/6 |
| Public + held-out checks | 80/80 | 80/80 | 80/80 | 80/80 |
| Supplemental checks | 18/18 | 18/18 | 18/18 | 18/18 |
| Known review roots | 11/11 | 11/11 | 11/11 | 11/11 |
| Adjudicated distinct unsupported findings | 0 | 0 | 0 | 0 |
| Written plan coverage | 29/36 (80.6%) | 19/36 (52.8%) | 21/36 (58.3%) | 19/36 (52.8%) |
| Native verification receipts (B only) | N/A | 0/6 | N/A | 6/6 |
| Sum of task start-to-freeze time (s) | 134.866 | 197.004 | 113.280 | 177.063 |
| Median (s) | 18.500 | 31.480 | 13.627 | 17.921 |
| P90 / worst (s) | 45.738 | 58.578 | 46.157 | 78.824 |
| Wrapper commands | 44 | 34 | 39 | 61 |
| Wrapper nonzero RC | 0 | 3 | 0 | 0 |
| Identical-argv repeats | 1 | 0 | 0 | 0 |
| Observed test commands | 12 | 12 | 12 | 18 |
| Test subprocess time (ms) | 254.026 | 264.376 | 402.852 | 625.291 |
| All subprocess time (ms) | 337.962 | 319.424 | 485.888 | 796.309 |
| Wrapper stdout+stderr bytes | 7,955 | 6,566 | 7,570 | 11,228 |
| Pre-edit plan bytes | 1,705 | 709 | 829 | 604 |
| B3 command invocations | 0 | 22 | 0 | 49 |
| Context resolve attempts | 0 | 4 | 0 | 7 |
| Successful resolve stdout bytes | 0 | 243 | 0 | 567 |

Repeat: 160/160 frozen checks (24 public, 136 held-out), 36/36 same supplemental, 22/22 known review-root detections. Zero score-triggered corrections. The Native worker recorded one initial finish-label wrapper error; the B worker recorded a shell quoting error and initial missing finish label. These direct/uninstrumented errors are not included in the wrapper nonzero RC row. All B candidates actually obtained successful exact native verify-run and verify-check receipts after commit, plus diff/inventory/mechanical checks. No formal independent ledger acceptance is claimed. Original B native activation was incomplete; the change in instructions addressed the observed activation gap without a change to product code.

Independent anonymous graders used the same six-cluster rubric per task, fixed before inspection. Repeat coding/review plan clusters N 9/18 and 12/18, B 8/18 and 11/18. Review-root findings were complete in both arms; minor technical wording imprecision in R1 was not a distinct unsupported finding. The written plan gap narrowed from -10 to -2 clusters, but Terra B's absolute 19/36 repeated; the Native arm's written coverage fell. This does not establish a stable model-specific plan effect: new graders and stochastic execution contribute uncertainty, and brevity of visible plan does not directly measure cognition or quality.

### Repeat per-task timing

| Task | Native (s) | B3 (s) |
| --- | ---: | ---: |
| C1 | 10.531 | 16.773 |
| C2 | 12.150 | 19.069 |
| C3 | 46.157 | 78.824 |
| R1 | 15.103 | 15.842 |
| R2 | 11.375 | 15.746 |
| R3 | 17.964 | 30.809 |

B3 was slower in each repeat pair; summed B/N ratio 1.563x versus 1.461x in the original. The repeat concurrent window was 185.312 seconds, excluding setup and grading. Worker phase sums (N/B seconds): start 7.427/86.955, plan 88.260/44.575, implement 0.121/0.119, test 0.787/0.639, self-review 0.595/28.557, finish 16.090/16.220. As above, manually placed markers cannot isolate model computation; test and command subprocess durations are directly observed. Cross-run total times include scheduling/tool approval differences. Runtime input/output/cached/reasoning tokens and billing cost remain UNKNOWN.

### Additional post-freeze source finding and discriminating probe

The independent source reviewer and Native worker independently noticed that the repeat C1 Native solution skips holes when validating an ordinary sparse reservations array. The contract requires rejecting malformed arrays. A **separate** probe on the four exact frozen Terra C1 candidates confirmed that original Native, original B3 and repeat B3 rejected that malformed input; repeat Native accepted it and returned an availability window. This is one concrete residual input-validation defect in the repeat Native candidate, not a B3 production defect. It was not covered by the frozen or supplemental oracle, and the original 80/80 and 18/18 figures for every arm remain unchanged. The post-hoc witness is intentionally not pooled into those denominators or used to revise historical scores. No frozen candidate was modified. This isolated difference does not establish a broad B3 causal quality advantage.

### Replication evidence

- Replication preregistration SHA-256: d09feff0d012fdcf48c551425da73d01041b1b397b176e62707541252491ba48.
- Final metric JSON SHA-256: 79c4a83bc3fa633edfaf4e24be510b1531cde04220b858386a2d98807dfb6124.
- Independent adjudication JSON SHA-256: ba0b1cca2b5fbf00beb23db3b05aa7937b98e5552c4ce99033b351a1e3376d3a.
- Separate post-hoc probe result SHA-256: 59b1c36de87b250e212fdb42375f24c5d211ec9e223e4a646e4868ebad756bea.
- Private replication archive SHA-256: 4570ea7b93d8e6ea1fd49726273d4a7e6d277e6453a77374624c6699ae15f7ff (376,299 bytes, 490 non-Git manifest entries reverified). No held-out source or private artifact locator published.

**Interpretation:** Terra's earlier missing verification receipts were not evidence that Terra could not operate B3. Correct invocation guidance produced 6/6 real receipts in the repeat, with frozen functional quality tied and one separately demonstrated residual defect in the Native solution. However, the repeat still shows a small deficit in written plan coverage for B3 and slower observed latency. Neither run is enough to generalize model performance or B3 causal benefit. Keep the two cohorts separate and retain the original results.
