# v2.9.9 Draft — Native vs B3-guided paired development pilot (M / L / XL)

**Disposition: quality tie on this cohort; B3 added observable workflow/review overhead, with no demonstrated quality or elapsed-time advantage.** This is a new descriptive experiment, not release-readiness evidence or a substitute for [T025](v2-9-9-t025-benchmark.md).

## Frozen candidate and protocol

- Date: 2026-12-30, local Windows PC / Ubuntu 24.04 WSL2, Node 24.24.0, native Linux filesystem.
- Draft source candidate: 003bf78b1c0a9ee1bac879ebb9ce3696d452e7ef, tree 95e9a9eee853e31ee8396cec077d027d8681f67b. Published main baseline 97b3ad1afb6527fdb4062861bf77936067d4a997. Local B3 2.9.9 binary SHA-256 17adfc5c894812711628c0e6d5ff8fdc62f1c2162b694c0d739c24028b693ac3.
- Six independently authored synthetic tasks; two pairs per reference size. Same starter commit and task brief per pair, independent fresh agent sessions, balanced execution order (one Native-first and one B3-first per size), no cross-arm results or oracle access during implementation. Dedicated per-attempt repositories/HOME/TMP, no remote or new dependencies. Isolation is procedural, not a claim of OS-enforced separation between identities.
- Native = ordinary Dot development without B3-specific instructions or runtime on PATH. B3 = same inherited default service model/reasoning, canonical B3 rules/workflow plus actual native plan, scope, verification and review operations; both could request independent reviewers. Exact model identity, token telemetry and billed cost are UNKNOWN. This is not a live IDE or external CLI comparison.
- Ten-minute ceiling per attempt; no missing/aborted attempt counted as PASS. An independent author and source reviewer validated the frozen evaluator before scoring (reference and alternate implementations pass, baseline and near-miss controls discriminate). Reference diff-scope determined size before observing outputs. The same sealed Node evaluator ran on both first committed snapshots using a separate evaluator environment. No post-score corrections required, so first = final without rerunning any successful grader. Oracle was not changed after first score. Preregistration SHA-256 9e4f7fdb72ab1543e4c4b8db8f3a7dba540ad5997cb99fe1e75d06d5678d3a79.
- Timing is approximate parent-observed dispatch-to-first-commit wall, rounded to ranges because the exact dispatch telemetry was not uniformly collected. It includes tool/agent scheduling and review wait, excludes design/setup/scoring/report preparation; no controlled CPU load, token cost, model-call parity, latency attribution or full lifecycle time. The B3 formal gates were not always complete, so these timings are not equivalent release-ready completion times.

## Workloads and sealed evaluator qualification

| Task | Contract | Frozen reference files / changed lines | Cases | Baseline pass | Reference / alternate pass | Selected near-miss pass |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| M1 | Order field validation, own fields and deterministic errors | 9 / 18 | 44 | 12 | 44 / 44 | 39 |
| M2 | Catalog normalization, stable key and stale asynchronous responses | 10 / 27 | 49 | 22 | 49 / 49 | 38 |
| L1 | Stable ordinal pagination across 24 collection adapters | 26 / 79 | 144 | 24 | 144 / 144 | 142 |
| L2 | Cooperative cancellation and error precedence across 24 adapters | 26 / 123 | 144 | 96 | 144 / 144 | 143 |
| XL1 | Record V2 migration across 60 consumer surfaces in ten domains | 61 / 193 | 130 | 10 | 130 / 130 | 127 |
| XL2 | Monotonic progress migration across 60 surfaces in ten domains | 61 / 195 | 150 | 0 | 150 / 150 | 149 |

M/L references MEDIUM risk; XL references HIGH risk. Additional discriminating controls included M2 null and nonstring-key handling, L1 locale-sort substitution, L2 publisher rejection masking, XL unsafe integer and mutation controls. Case counts are not independent observations; XL includes cases overlapping public tests. These repeated but meaningful contract migrations are deliberately synthetic and do not represent all M/L/XL real-world work.

## Paired results — exact first/final candidate

Each cell is passed/total sealed cases (both actual grader exit 0 and native diff-scope exit 0). Every attempt committed clean before grading; no failed cases or missing results, no hidden feedback and no correction round.

| Pair | Native first = final | B3 first = final | Native actual files / lines / risk | B3 actual files / lines / risk | Approx Native wall | Approx B3 wall |
| --- | ---: | ---: | --- | --- | --- | --- |
| M1 (N→B) | 44/44 | 44/44 | 10 / 107 / MEDIUM | 10 / 72 / MEDIUM | ~1 min | ~3 min |
| M2 (B→N) | 49/49 | 49/49 | 11 / 142 / MEDIUM | 11 / 170 / MEDIUM | ~1–2 min | ~3–4 min |
| L1 (B→N) | 144/144 | 144/144 | 26 / 182 / MEDIUM | 26 / 158 / MEDIUM | ~2 min | ~4–5 min |
| L2 (N→B) | 144/144 | 144/144 | 25 / 254 / MEDIUM | 25 / 235 / MEDIUM | ~1–2 min | ~3–4 min |
| XL1 (N→B) | 130/130 | 130/130 | 61 / 482 / MEDIUM | 62 / 674 / MEDIUM | ~1–2 min | ~3–4 min |
| XL2 (B→N) | 150/150 | 150/150 | 62 / 561 / HIGH | 62 / 547 / HIGH | ~2 min | ~3–4 min |
| **All** | **661/661** | **661/661** | **6/6 accepted** | **6/6 accepted** | | |

All realized scopes remain in their preregistered reference size. XL1 realized risk was MEDIUM in both arms, not a post-hoc size change. Totals by size: M 93/93 per arm, L 288/288 per arm, XL 280/280 per arm. Six paired ties, zero observed escaped cases within the evaluator, zero post-score correction rounds for either arm. No claim of absence of defects beyond the bounded oracle.

## Public tests, reviews and actual B3 activation

Public and added tests are arm-authored and have different denominators; do not use their counts to compare quality or cost. N = Native; B = B3.

| Pair | Native final public/authored evidence | B3 final public/authored evidence | B3 review/governance disposition |
| --- | --- | --- | --- |
| M1 | 4/4 | 4/4 | Independent source ACCEPT; plan, scope, mechanical, precommit and fresh exact postcommit verify PASS; no formal ledger required by inventory. |
| M2 | 5/5 | 6/6 | Independent design and source ACCEPT; plan, mechanical, precommit and exact verify valid. Native run dispatch lineage absent; lifecycle INCOMPLETE, no formal ledger required. |
| L1 | 28/28 | 26/26 | Independent source/test/cross and committed source ACCEPT; precommit task ledger 4/12 PASS, exact committed verify valid, separate cumulative ledger PENDING/INCOMPLETE. |
| L2 | 170/170 | 146/146 | Independent design and U01/U02/cross ACCEPT; plan, context, mechanical, precommit, working-tree and exact committed full verify PASS. Task ledger 3/12 with behavioral coverage verified and cross reviewed; final PENDING, native LEDGER_INCOMPLETE RC2. |
| XL1 | 60/60 + 920 supplemental assertions | 60/60 + 40/40 supplemental tests | Independent inspection of all wrappers/helper/tests ACCEPT; plan, mechanical, precommit, full and exact postcommit verify valid. Final review required; LEDGER_MISSING, governance INCOMPLETE. |
| XL2 | 60/60 + 30/30 supplemental tests | 60/60 + 970 supplemental assertions | Independent design, unit, static performance and cumulative source ACCEPT; no blockers, two nonblocking additional test suggestions. Native verification valid, precommit/plan/mechanical PASS, formal ledger INCOMPLETE. Static performance review is not an empirical performance result. |

All six Native agents used self-review and authored tests; none elected independent review despite equal opportunity. All six B3 agents obtained independent source review, with additional design/specialist/cross coverage where performed. No blocking source findings in these reviews; independent reviewers were not uniformly blinded to treatment because B3 requested scoped unit reviews. Initial expected RED tests, stale precommit receipts, rejected narrowed verification and incomplete native dispatch/ledger controls remain historical evidence; these were not silently converted into formal approvals. The benchmark scored correctness independently from gate status. Existing real campaign ledger, release policy and Draft PR #184 are untouched. This experiment does not mark any incomplete B3 lifecycle PASS.

## Interpretation and next experiment

- Quality: six qualified ties on first/final submission, 661/661 each; first-pass improvement and review-round reduction NOT_DEMONSTRATED. This ceiling-effect cohort is useful for equivalence of tested contract outcomes, not for proving that review prevents bugs in harder workloads.
- Wall: Native first commits were earlier on all six approximate observations; B3 took additional route planning, native checks, exact postcommit verification and independent review. The different work content, uncontrolled queue and approximate timing cannot support a causal slowdown factor, median savings or general speed target.
- Governance: B3 did produce more explicit review/verification provenance, while formal L/XL gates were incomplete. Native output acceptance is not a governance pass. Keep mandatory correctness safeguards; address workflow activation/friction and avoid redundant checks only when freshness is proven.
- Next study: increase sample size and task hardness (multi-step integration and subtle regressions), freeze a truly independent holdout with stronger negative mutants, compare equivalent completion criteria, capture monotonic task and command durations, exact review iterations, and actual token/cost telemetry if available. Include real representative host workflows only with the same model/effort budget and authorization. No conclusion about general token savings, host performance, full-suite speed, publication readiness or escaped production defects.

## Evidence identities

All 12 snapshot manifests verified locally (12 entries each: commit/tree/base, diff, status, grader outputs and exits, scope outputs and exits, evaluator hash); 144/144 file hash checks. Actual archive of synthetic fixture designs, protocol, clean snapshots, submission patches, grader outputs and native evidence retained locally, SHA-256 0b384c676226f9f97fc173a20180d0b5efac0df950bfd55f3f15245bfdc2b8dd. Full raw artifacts are not published in this report; reproducibility from the public repo alone is therefore limited. No private project data, absolute machine paths or unrelated artifacts published.

| Attempt | Pair / arm | Commit | Snapshot manifest SHA-256 |
| --- | --- | --- | --- |
| a01 | M1 N | 9c23d63303f8fd819aa810f3c8ad5c9636e4d285 | 7ccd7eaeda47d31fe78ea8ff560a3ec82917e5c33c63ce55e550ee400c58cef9 |
| a02 | M2 B | 9e4bd357669fa39ba87343db4234600bc8d9c7e4 | e8c3aa90d3edeb612c14ea94f0587a34a17b06f07cd397ed332120f43b617625 |
| a03 | L1 B | 62ce0a5f0d1f4f1f9eda489770718fd4a04dad24 | 58502b3dca5ebd99efdd2e214216d5d5d54aa61f06196611ca83995d63abd130 |
| a04 | L2 N | feac1460a1101746942f785582752b57f432e437 | a8b9dbe5bccf6d396a2efd9e4f7ea8c66c005154fc599afec2e515135a4aca36 |
| a05 | XL1 N | 1441933a1ba63e005fde1a8eb93f7ec347226f2d | 096219d9e9f6f90b1d51cb857499e393e949000febb72bc9ba76c4df3b6213b2 |
| a06 | XL2 B | b7a2d72f3744ca88384d19c8403a3600e896315f | 241f76f188500c73c2ec0900574385008092069965bf91bb7b847f6a90249c9d |
| a07 | M1 B | fba047209df555384a156cf2794d50432dbedff6 | e4b38a94ead8e16936fa6cb2f669be6d2ce6b94a358e8504c8696d8db51730f1 |
| a08 | M2 N | a56787aa6d55004f8a5c8cdbc819365c5a4f644b | 8082188adbf3e6d7a037ab3ca10403e5264acbb857c5663b23aee217b4a41894 |
| a09 | L1 N | 0d2ee669d2270ed79c59f52c8a25e1f6e009d376 | 9006afb1e5d80485acc6088d485ebd90de46f7a0c53a9e6b62080c6c0e0bd91b |
| a10 | L2 B | 83bb43e49804f2b3b3b35b800b4d9a80a4203435 | 8a9281d6598196250e58c3618410d8025b9e7e9c23e2801fe27879075dc12136 |
| a11 | XL1 B | d5652c5285c2d4b7430c0d9cda505ab0e91d657e | a61d0142916040b8ece174e5984918e76ec043ff042dc3a4cc7328093ff8261a |
| a12 | XL2 N | 069bf20fef01188572674814d1ddf1ce2bc79b70 | d4868b04f8453d4161473fc6be66c0d0c0e10cb2618975b7153f9bdd2e300081 |

| Task | Shared starter SHA | Sealed evaluator SHA-256 |
| --- | --- | --- |
| M1 | bd6e8c8cb7c00696908ee4f904c287c4dc7b1c1c | 81f4a38b4d33ce12b6b67d37f5a0831ba18f279742ffb0583709a3e8ab2fd685 |
| M2 | 64f91f8d04a1502323d4a00b07b92645a65a061a | 3620216ee16db259793abb04fb0f02e8a41886ac3bd365c07ddec6575f03d54c |
| L1 | 007697ccb15c5bcb40396744f8ae6250de0ab379 | 29cb58cdfa4006411eae91dae0dac34f7c8f4cc79ade1746ac478cc83a0badc3 |
| L2 | 3591c5a786b9471c4057947b46b2e14a115638b7 | ea3636a3318abc3a4885479a376837d5df7f59f913ec3d3f6feb5a34881fb252 |
| XL1 | 6ce66f9c0457d4561c21ffecf1b74f3722c84f94 | b3145927167cea3891c2d1876a21b6896a30e81a6fdba924be469c89fefded07 |
| XL2 | 07e43a52f96fa2b21c597eef1ab07b4d4f8040e3 | 12d8e59cee583911c9db55b5f0c021b8cb72acaa04e5972417a98a047d9420c2 |

Report-only change; no production source, dependencies, default context, release, tag, merge, hosted CI or global installation change. Keep Draft PR [#184](https://github.com/hptbee/b3_Harness/pull/184) frozen.
