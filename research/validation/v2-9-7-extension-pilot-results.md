# T020 - Integrated engineering-quality pilot results

Disposition: **COMPLETED public deterministic comparison and nonblind descriptive implementation proxy; quality lift NOT_DEMONSTRATED; blind holdout BLOCKED / UNKNOWN.** See [frozen preregistration](v2-9-7-extension-pilot-prereg.md). This is not release approval or a claim of reduced review rounds, escaped defects, cost or latency.

## Frozen identities and custody

| Arm | Exact commit | Tree |
| --- | --- | --- |
| A, pre-extension | 3fb77e1dbaf38f828cfa79015f4d4f64d9848b2c | 2f5f4af86f4a74d2f01642c1f4a38be17c7ebc41 |
| B, clean T014–T019 integration | c261908acb678f5ff3c52fcef6322d52bc47102d | 0c4243ef0fa2f59153813e0dcc015bf58ab3758f |

Windows x64; Node 22.23.2 binary SHA-256 0D0F5E39F9F3D9587BC19F73EAB3C2C9C4903FD02D6DBF9C853DD81B3D95FAD4. B source was archived from the clean exact revision (archive SHA-256 855B7C0BE010D4D142A69638BF60A7CABACAB90A16A64D8C5A96603405001F76) into a separate evaluator directory. Original custody retained. All 54 baseline evidence hashes matched. Frozen input manifest SHA-256 844CB122C8F7CA6619DA080885E1CD63A77072D05F47B6CEF5AE1CF43A09C1B9 matched 29/29 before and after B; staged formatter copies matched 40/40 corpus-to-work file checks. No oracle revisions, favorable retries or missing invocations. Raw B receipts SHA-256 56892F37C7BBF3667F2C623DC7B4EE7AB78E2ABB1FD994795B96533A46EA35BD; identity SHA-256 3714B909A276E993C033D67CF18639804C67FB8BA67B0C33D377F7049C4F80D3. Raw material remains evaluator-owned; these are content identities, not publicly retrievable artifact links.

## 1. Deterministic guard/test discrimination

Same 25 recorded invocations, exact argv, order, fixture variants, pinned runtime and oracle identities. Compared full grader JSON and TAP leaf/subtest identities and outcomes, exact aggregate statuses and exit codes, zero omitted/skip/TODO/cancel, and stderr hashes. TAP output timing and invocation-directory text are not compared as semantic outcomes.

| Command family | A | B | Matched |
| --- | --- | --- | --- |
| Historical paired grader | RC0; P05/P08 executed, each 3 stages / 9 leaf outcomes | identical report | 1/1 |
| Historical grader regression | 82P/0F RC0 | 82P/0F RC0 | 1/1 |
| Historical formatter | 31P/9 expected F, four variants x four exact selections | same outcomes including narrow incomplete green, broader red, valid independent namesake, reference and alternate green | 16/16 |
| Cross-component producer/consumer and SQLite | 23P/7 expected F, broken/reference/alternate | identical outcomes | 3/3 |
| Supplemental public calibration | 49P/11 expected F across four variants | identical outcomes | 4/4 |
| TAP total (excludes historical grader's separate 18 leaf outcomes) | 212 leaves, 185P/27 expected F | 212 leaves, 185P/27 expected F | 25/25 commands overall |

P05/P08 actual witnessed matrices both FPP, PFP, PPP on both arms: original observation, preservation and valid control. Of 14 historical assigned specs only two actually execute; 12 manifest-only are not tests or independent observed tasks. No selected baseline control changed. Negative fixture outcomes are intended discrimination, not product failures; repeated stage/variant leaves are not independent defect roots. B command wall total 70,178 ms versus A's 70,877 ms. Single sequential public runner observation, different run times/host conditions, no causal speed or end-to-end provider/cost comparison.

Additional B-only checks, not counted as additional matched samples: exact extension fixtures rerun on B with pinned Node, separate evidence manifest SHA-256 24D4D0A43F969F1CE92F77321BBC182ABDB3EE746BF0AAA84F21DD202511BB56.

| Extension | Observed result | Boundary |
| --- | --- | --- |
| [T014](v2-9-7-t014-first-pass.md) | four invocations: bad 2P/3F RC1; narrow 4P/1F RC1; reference and alternate 5/5 RC0; 20 leaves, 16P/4 expected F | two modeled bad roots, one narrow residual; normal/unaffected checks preserved |
| [T015](v2-9-7-t015-impact-closure.md) | task-bound native/advisory controlled witnesses and regression evidence in source report; frozen formatter controls repeated above | lexical extraction and module/path-specific consumer guidance, not native dependency-closure proof |
| [T016](v2-9-7-t016-root-siblings.md) | 6/6 RC0 | synthetic original/sibling/legitimate variants, not live reviewer root deduplication |
| [T017](v2-9-7-t017-consolidation.md) | 5/5 RC0 | modeled frozen-reader cohort, ordered remediation and isolated writes, not actual overlapping host agents |
| [T018](v2-9-7-t018-preservation.md) | 5/5 RC0 including checked child matrix; task-bound native receipt controls in source report | original/preservation/sibling binding; not a live acceptance decision |
| [T019](v2-9-7-t019-adversarial.md) | 4/4 RC0 including checked child matrix | strongest plausible counterexample in local fictional render queue; not external-system or live reviewer exploitation evidence |

All B-only outer test summaries zero skip/cancel/TODO; nested leaves are explicitly reported in source reports rather than summed as independent tasks. T019 author reports full 33 native evals passed on their equal-tree commit (23c390748500b5590…, 85.60 s, transcript-only, no persisted raw). Earlier combined 35ee4e0 native 33/33 is historical. T020 did not independently execute full native evaluation on c261908a; T013 must rerun exact final native/platform and governance gates.

## 2. Workflow activation and evidence levels

Static inspection of each exact guidance export: canonical direct implementation command routes to problem-solving skill, not the full feature workflow. A fast-path rule lacked a direct intent-promotion trigger; B explicitly promotes material intent before fast-path and requires build method for consequential/promoted/packetized work. A lexical symbol/advisory result never proved closure; B explicitly requires changed module/path identity through unchanged direct/re-export/dynamic consumers and disposition, widening when closure unproved. A existing S0 / preservation / P2-P3 instructions had activation ambiguities; B clarifies shared reader cohort, semantic root grouping, per-finding witness binding and strongest plausible bounded counterexample. These are static traces, not automatically loaded instructions.

| Level | Evidence | Limit |
| --- | --- | --- |
| L1 | Exact on-demand guidance and native parser changes present; linked extension reports | presence alone cannot establish behavior |
| L2 | Static trace from canonical entrypoints and task-bound native invocation/contract evidence | no live IDE invocation; proxy workers self-report guidance actually read under constrained paths, not full native route execution |
| L3 | actual public replay commands, extension controls and eight independent submitted source artifacts | worker actions not equivalent to a B3 host's real dispatch/review lifecycle |
| L4 | frozen original/preservation/legitimate/alternate and incomplete controls discriminate; all eight first candidates pass bounded independent oracle | no observed causal improvement, broader residual risks or agent effectiveness UNKNOWN |

## 3. Initial implementation: independent public nonblind proxy

The two task intents were (S) prevent obsolete async selector completions from corrupting current selection while preserving ordinary state/API, and (F) normalize missing optional values in shared formatter preserving valid values and existing consumers. Four byte-identical single-file S starters (SHA-256 3A89563221C1AC6EBD49D6CFBD5EF45C510B6B9A5CEC5152282F81234221FAD4); four byte-identical six-module F starters, original formatter SHA-256 D694CBAFC515189E059F258EEE9D1A52ECF27E07E1D54438B12C292EC4480989 plus identical five consumer/re-export/namesake module hashes. No test or solution files in worker packets. Worker starter S is the public original behavior collapsed to a single implementation (no stage answer code); F derived from exact public original. Identical source, intent, constraints and allowed paths per family; only exact arm-specific canonical guidance differs. Fresh worker contexts, no peer communication, no evaluator oracle/results provided; self-authored checks allowed, one single source candidate per worker. No evaluator feedback before all eight completion; no additional candidate, no replacements.

Exact common guidance path allowlist (both arms initially prepared before exposure, then identically expanded before any worker exposure): AGENTS.md, CLAUDE.md, rules/, skills/, commands/, workflows/, agents/, review-loop/, docs/{precedence,architecture,system-lifecycle,context-routing,engineering-philosophy,rule-standard,skill-standard,configuration,ship-and-review-guide}.md, adapters/README.md, adapters/command-skills/. Exactly the same 128 relative file paths in each arm. A hash manifest 6D662D79D043D5F72CB8304B6E86F751A09C695BE3039BEF106A8957313FF2B2; B AFD4B14FE4341CB7391D62097A96B49558BCB852E87014DEBE01869160005660; allowlist identity 1D2404C3278034F122238CC974CA24088C139E35381D7CA35FC3193D9595F418. Thirteen files differ by content. No evals, research, test corpus, runtime output or private answer material; other docs, knowledge/personal, host-specific adapters, runtime source/binary and unlisted references not provided in this scoped proxy. Worker F3 attempted nonexistent commands/implement.md and did not load it. No native B3 runtime/tool-wide exposure or equivalent live-host route asserted. Actual model, reasoning effort and token usage UNKNOWN; tool availability similar by observed host but no hard equality/isolation proof. Workers could in principle access outside sources with broader capabilities; this is consciously nonblind, not an isolation success or confirmatory trial.

Balanced actual order: S1(A) then S2(B), S3(B) then S4(A), F1(A) then F2(B), F3(B) then F4(A). First cohort dispatched about 08:27:40 UTC; completed approximately 08:28:45–08:29:05. Seconds dispatched about 08:29:10–35 only after respective first completed; finished about 08:30–31. Every attempt completed within the same 15-minute ceiling as observed by Parent. Exact worker elapsed/model-effort and provider cost unavailable. Timing is approximate orchestration observation, not per-worker instrumented execution measurement. Worker local tests differ and must not be compared as quality/cost; evaluator selected unchanged identity sets and froze first submission before copying the independent oracle.

| Packet | Arm | Reported local baseline -> final | Independent oracle | Source identity alias |
| --- | --- | --- | --- | --- |
| S1 | A | 3P/2F -> 5/5 | 3/3 RC0 | S |
| S2 | B | 2P/3F -> 5/5 | 3/3 RC0 | S |
| S3 | B | RED -> 7/7 | 3/3 RC0 | S |
| S4 | A | 2P/4F -> 6/6 | 3/3 RC0 | S |
| F1 | A | 44P/6F -> 50/50 | 4/4 RC0 | F-alpha |
| F2 | B | 44P/6F -> 50/50 | 4/4 RC0 | F-beta |
| F3 | B | 72P/6F -> 78/78 | 4/4 RC0 | F-alpha |
| F4 | A | 78P/6F -> 84/84 | 4/4 RC0 | F-beta |

All workers reported syntax checks or local behavioral tests; source freezes found selector single file only and formatter changed file only, unchanged five components byte-identical. Hashes: S D69924BF7359DD3F1F2A45DC1B005E062F4D2CD5E82ACC4A7D147D47B6CC087D; F-alpha 647FC143A925DFEB9EA4412735D8CD5FABA2373CB16E87FAF2F04B889F98586F; F-beta 93C91F76D38511153CDF0D2F7B9830E24F68B7C9FDB1F10C51A1204D3AA5B67B. All S submissions byte-identical, both formatter formulations occurred once per arm.

Reported guidance paths by attempt (all read AGENTS, precedence, shared engineering-principles/evidence-and-provenance/portability/simplest-correct/verification rules): S1 b3-debug, debugging, concurrency-safety, verification; S2 concurrency-safety, problem-solving, testing-strategy, verification, specification-engineering, nodejs-runtime, build-method, implementation-convergence, test-quality; S3 concurrency-safety, problem-solving, specification-engineering, testing-strategy, verification, build-method, nodejs-runtime; S4 concurrency-safety, problem-solving, testing-strategy, verification, nodejs-runtime, build-method, test-quality; F1 b3-implement, feature implementation, problem-solving, testing-strategy, verification, build-method, static-analysis; F2 b3-debug, debugging, verification, static-analysis, review-quality; F3 feature implementation, problem-solving, build-method, static-analysis, dispatch-naming, testing-strategy, verification; F4 b3-debug, debugging, verification, static-analysis. Self-reported loads/actions, not instrumented host traces. No worker reported evaluator access or review iteration.

Each independent grade selected the frozen S three or F four ordinary oracle leaves with all terminal PASS, no skip, TODO, cancel, errors or extra selected cases; 28/28 total leaves (14 per arm), RC0 for all eight. Candidate freezes and independent grade receipts are retained separately from worker checks; receipt SHA-256:

| Packet | Independent grade receipt SHA-256 |
| --- | --- |
| S1 | ABB0710CAAE9014412E18CC8AA7751F447C51175A1FD65ECA2986685384CFF19 |
| S2 | 275C1B97B1752F28E1D333C2F5F04204F98DFB71F610F15029060B3A1628B2DF |
| S3 | 533A2995D48546C977405663E8BB012F381BB10F377830E24B845C6F40E9D3D8 |
| S4 | 672AADFD273561635007CB3E4FCA37BFCF64BF0CECB763216070C84EF7C95969 |
| F1 | 6B4B5DDD2D58602E4117B7E3125F0A171F33320EC2314CDC4F7F0904C1345EB8 |
| F2 | B6A4778DE0AB2CEA12F71EE9716E4591253C67484ECE47333BDFD633FA351FCC |
| F3 | 5B717CC6BDAF79F184E7AE7DB4290CC5B38E0664FDC03721A6EA4F917A002778 |
| F4 | 3D107ED58AAB062F80252E9D88F202946D0AE3A3429C124C352E39B994E3BEC0 |

| Denominator | A | B | Total |
| --- | ---: | ---: | ---: |
| Planned / assigned | 4/4 | 4/4 | 8/8 |
| Attempted / exposed | 4/4 | 4/4 | 8/8 |
| Completed / gradeable | 4/4 | 4/4 | 8/8 |
| Missing | 0 | 0 | 0 |
| Accepted / assigned | 4/4 | 4/4 | 8/8 |
| Accepted / gradeable | 4/4 | 4/4 | 8/8 |
| Matched descriptive pairs |  |  | 4/4 ties; 0 A-only, 0 B-only |
| Missed original seeded root / observed residual or induced failure in bounded oracle | 0/4 / 0 | 0/4 / 0 | 0/8 / 0 |

No missing sensitivity adjustment needed. Eight exposures are repetitions of just two public task families, not eight distinct business domains. Each family has one original seeded issue opportunity per attempt; no observed residual/induced failure within the fixed oracle. No outside-oracle exploratory defects adjudicated and no general clean claim. Both arms tied on first-candidate acceptance and source outcome. Better first-pass engineering quality from the extensions **NOT_DEMONSTRATED** on this saturated public proxy (not proof of equality across tasks); broader quality, recurrence and escape rates UNKNOWN.

## 4–6. Review, remediation and actual convergence

Reviewer detection: no separate qualified fresh matched reviewer trial, no independently adjudicated finding reports; paired reviewer assigned/exposed/completed/gradeable 0/0/0/0, unique-root recall and false positives UNKNOWN. Deterministic mock legitimate controls are not actual reviewer findings. Remediation: public staged original/preservation/sibling controls discriminate on both arms; no independent review-fed repair snapshot/lifecycle B/C grading occurred; true fix-induced defects, residuals beyond the bounded source candidates and recurrence UNKNOWN. End-to-end convergence: no assigned matched full acceptance lifecycle, no observed corrective review/remediation rounds or matched review-only reruns; review reduction, production quality, real provider timing/cost and billed tokens UNKNOWN. First-candidate reports are not review iterations. Blind holdout: isolation not proven, no fresh blind task assigned or exposed, no causal/confirmation claim.

T020 confirms continued deterministic discrimination and a small descriptive tie. Extensions address demonstrated mechanism/activation gaps; this evidence cannot justify weaker gates, fewer required reviews or an assertion of future first-pass lift. Full final T013 verification and ledger governance remain separate: at the T020 checkpoint macOS was mandatory and live IDE workflows were optional/deferred. T023 subsequently makes local macOS applicability conditional under the [release validation policy](../../docs/roadmap.md#release-validation-policy); that does not change historical NOT_VERIFIED evidence or the mandatory Windows/Linux and governance gates. No Actions enablement, merge or release authorization.
