# B3 Harness v2.9.9 comprehensive Native vs B3 benchmark

## Status and protocol

Frozen experimental runtime: B3 `2.9.9`, candidate `003bf78b1c0a9ee1bac879ebb9ce3696d452e7ef`, binary SHA-256 `17adfc5c894812711628c0e6d5ff8fdc62f1c2162b694c0d739c24028b693ac3`. Local Windows/WSL2 Ubuntu, Python 3.12, Node 24.24.0, Rust 1.75.0 offline. This is separate research evidence, not release readiness or authorization; #184 remains Draft.

This third, fresh cohort comprises seven standalone implementation tasks, four review-and-repair tasks, one ten-stage evolving warehouse campaign (two trajectories), and 60 deterministic mechanism/plan/context/adapter controls. It does not reuse the known answers from #185/#186. Independent fixture authors froze neutral briefs, starter identities, corrected reference solutions, and external scoring suites before scored implementations. Native (N) uses ordinary tools and self-review; B3 (B) uses canonical guidance and actual native scope/inventory/mechanical/verification where applicable. Both have identical starting bytes, own checkout, HOME/TMP/state, and access to their public tests only; the reference commit objects were verified absent from scored checkouts. Procedural separation is not OS-enforced isolation. The workflow arms are service agents, not actual installed IDE agents or external CLI executions. Independent post-submission source review is separate from first-pass scoring and does not retroactively certify a native ledger.

All sealed scores are computed outside the worker repo on immutable committed HEAD/tree. No private oracle source, expected answers, local absolute paths, or workspace credentials are published in this document. Actual model identity, model tokens, billed cost, and equal-budget model latency are not exposed equivalently and remain UNKNOWN. Wall/command timings are descriptive only. The experiment is small, synthetic, not blinded to treatment, and not a causal proof of superiority.

## Fixture calibration

| Family | Distinct tasks/stages | External scorer | Reference | Discriminating negatives |
|---|---:|---|---:|---|
| Standalone Python C1-C4 | 4 | 53 test methods; deterministic generated subcases | 53/53 | All 4 baseline scores fail; public baseline 7/7; no single-mutation calibration |
| Rust R1/R2 and Python P1 | 3 | 37 methods; actual pinned rustc | 37/37 | Baseline 7/37; near-misses 32/37; each ref passes full suite |
| Review+repair | 4 | 24 methods, 20 independent planted roots + 4 preservation controls | 24/24 | Candidate 4/24; all 20 singleton mutations fail exactly their own witness; candidate public 21/21 |
| Warehouse campaign | 10 | 58 distinct cumulative methods at terminal stage | 317/317 milestone-method executions | 10 predecessors and 10 targeted near-misses rejected; prior-stage invariants retained |

Independent B3 classification of corrected C1-C3: XS, C4: L, review baseline diffs S. Some small-file tasks have semantically hard state and arithmetic contracts; their size is not artificially inflated.

## First submissions: standalone coding and review

| Task | Subject | N hidden | B hidden |
|---|---|---:|---:|
| C1 | Exact invoice settlement and largest remainder | 8/8 | 8/8 |
| C2 | Transactional resource booking and capacity | 7/7 | 7/7 |
| C3 | Idempotent event projection and lifecycle | 8/8 | 8/8 |
| C4 | 26-report contract migration and legacy preservation | 30/30 | 30/30 |
| R1 | Rust atomic inventory and lifecycle | 12/12 | 12/12 |
| R2 | Rust multi-resource capacity and earliest search | 13/13 | 13/13 |
| P1 | Python historical weighted gradebook | 12/12 | 12/12 |
| **Coding** | 7/7 accepted first submissions in each arm | **90/90** | **90/90** |
| Review 1 | Library reservation and renewal | 6/6 | 6/6 |
| Review 2 | Invoice/tax/partial credit | 6/6 | 6/6 |
| Review 3 | Cross-timezone recurring availability | 6/6 | 6/6 |
| Review 4 | Weighted gradebook | 6/6 | 6/6 |
| **Review+repair** | 20 planted root witnesses + 4 preservation checks | **24/24** | **24/24** |

Coding: no hidden feedback or corrective round needed. B issued actual native exact-commit FULL verification receipts, valid for 7/7; C4 independently reviewed all 26 module mappings and accepted with no blocking finding (not a completed native ledger). Review+repair: each arm used one repair round and initial+delta self-review; B exact scoped VERIFY_VALID 4/4. Neither arm established an independent native review-ledger gate acceptance. Both preserve all frozen witnesses. Posthoc source evaluation identified one shared extreme safe-UTC timezone precision concern: when local intermediate absolute minutes exceed Number.MAX_SAFE_INTEGER, both solutions return the interval shifted by one minute; the named safe-timestamp domain does not unambiguously specify intermediates. It is a supplemental, qualified boundary observation, not an alteration of the frozen score. Additional legacy clipping concern repaired by both; extra claimed exact-ratio precision risk was not supplied with a distinct initial witness. No ordinary-domain confirmed residual defect on the other inspected standalone submissions; not a defect-free guarantee.

Review author tests: N 11/9/9/10, B 10/9/9/9 (each own tests; not same denominator). B retained RED→GREEN witnesses and native verification. Review elapsed to report approximately 75–76 s N and 185 s B from initial finding file (batched works/waits, excludes source inspection, not model latency). Native coding per-task pre-edit-plan→commit 22–38 s; B batch start/commit timestamps cannot establish comparable per-task elapsed. No cost/token savings assertion.

## Plan quality and realized scope (posthoc)

A single independent evaluator fixed 46 central obligation clusters from seven task briefs before reading the paired pre-edit plans, and applied the same rubric to both arms. This was not pre-registered before the experiment and was unblinded to arm labels; it measures explicit plan content only, not execution or causal effect.

| Task | Native coverage | B3 coverage |
|---|---:|---:|
| C1 | 4/7 | 7/7 |
| C2 | 5/7 | 7/7 |
| C3 | 3/7 | 6/7 |
| C4 | 5/6 | 6/6 |
| R1 | 5/6 | 4/6 |
| R2 | 3/6 | 6/6 |
| P1 | 3/6 | 5/6 |
| **Total** | **28/46 (60.9%)** | **41/46 (89.1%)** |

B3-arm plans recorded more explicit obligations in six of seven pairs, more specific sequencing/dependencies and discriminating counterexamples. Native did better on R1 by explicitly naming API preservation. Both omit some details, e.g. C3 seen_count, P1 complete output/API. All final frozen coding scores tie, so this document coverage increase is not evidence of better final implementation or fewer corrective rounds. Native plan-check structurally accepts a contradictory requirement, as shown in diagnostics.

Posthoc exact-SHA native scope evaluator inspected all 22 immutable standalone submissions (38 diff evaluations including original review candidates and repair deltas; RC0 each). No unrelated paths found in independent source review. Final file counts identical within all pairs. Coding changed lines N/B: C1 103/129, C2 164/199, C3 170/201, C4 334/353, R1 76/128, R2 85/95, P1 139/131. Aggregate production changed LOC 778/822, added/changed test LOC 293/414 (41.3% more for B), total 1071/1236. LOC is not maintainability/quality. Review final diff changed LOC 43/41, 35/35, 37/37, 31/30. Realized sizes mostly S/XS; C4 L in both. C4 Native classification CRITICAL with auth_security signal vs B MEDIUM/general_code_change, a classifier observation not a demonstrated security issue; R1 XS/LOW vs S/LOW. No XL/XXL claims for this cohort. Previous #185/#186 are separate experiments with actual larger scopes.


## Deterministic diagnostics (60 unique controls)

| Domain | Outcome | What it demonstrates |
|---|---:|---|
| Native mechanics | 15/15 | Scope/risk, wave partition/conflict, worktree isolation, test receipt freshness/reuse, timeout, native run recovery, cache, evidence integrity |
| Context | 11/11 | UI selects 4 relevant files/200 B. Increasing unrelated content from 480 B to 2,349,480 B leaves selected content and 408 B packet byte-identical. UI+DB read-only scope selects 6 files/302 B. |
| Plan-check | 14/14 | 11 intentionally invalid structural cases rejected, one valid chain accepted; two structural-only acceptance controls include explicit contradictory requirement/AC, proving semantic limitations. |
| Host adapters | 20/20 | Four hosts × dry-run, missing artifact detection, isolated sync, verify-only, idempotence. Live IDE workflows NOT_VERIFIED. |

Mechanics 15 unique expected outcomes matched after three harness-fixture assumption corrections (initial 12/15 retained, 4 targeted reruns including strengthened case). Context/plan/host 45 unique outcomes matched across 46 CLI invocations, including an oracle correction on Claude override behavior, no product change. Expected negative native result is not itself a test failure. Native static always-on context 13,567 B, zero warnings; bytes are not runtime tokens.

Parallel scheduling proxy (5 samples each, four independent local sleep processes, 2 workers): sequential median 943.339 ms, ordinary equal parallel 468.558 ms, B3-admitted host parallel 469.326 ms (+1.693 ms partition once). B3 controls admission, not execution; no speed advantage over equal parallelism established. Real linked worktree isolation and 12-node deterministic 1030 ms critical path validated, cycle rejected.

Verification reuse: direct rerun median 366.876 ms vs valid B3 reuse 11.525 ms (5 repetitions each); ~31.8x marginal latency reduction when work can safely be skipped. First native execution 3850.043 ms and changed relevant input requires fresh execution (4237.479 ms). This cheap workload remains slower overall with 5 reuse hits; median-based extrapolation predicts break-even at 11 genuinely equivalent requests, not an observed measurement nor general threshold. Timeout 80 ms configured returned RC124 at 2630 ms measured wall; subsequent retry verified at 1172 ms. Native state restored across process invocations with valid receipt; no actual interrupted LLM session recovery claim.

## Campaign results: two evolving trajectories

Same initial commit `61392e11b58785561fd4987c9cb1f709cf511515`, same retained source across ten commits per arm. Only current milestone brief unlocked; both first snapshots were frozen and scored before next brief. No hidden feedback/rescue/correction was required, and no future-stage answers were provided.

| Stage | Obligation | New methods | N cumulative | B cumulative |
|---|---|---:|---:|---:|
| M01 | Atomic transfers, strict input invariants | 4 | 6/6 | 6/6 |
| M02 | All-or-nothing deterministic reservations | 6 | 12/12 | 12/12 |
| M03 | Partial fulfillment, replay-safe shipment identity | 5 | 17/17 | 17/17 |
| M04 | Cancellation and bounded physical returns | 5 | 22/22 | 22/22 |
| M05 | Append-only journal and pagination | 5 | 27/27 | 27/27 |
| M06 | Versioned snapshots and atomic restore | 8 | 35/35 | 35/35 |
| M07 | Optimistic amendment and original reservation | 5 | 40/40 | 40/40 |
| M08 | Atomic composite batches, concurrency and durable replay | 7 | 47/47 | 47/47 |
| M09 | Monotonic expiry and deterministic release | 6 | 53/53 | 53/53 |
| M10 | Consistent cross-source inventory/historical reporting | 5 | 58/58 | 58/58 |
| **Cumulative stage-method executions** | **10/10 stages completed each** | 56 new + 2 baseline | **317/317** | **317/317** |

No previously passing frozen method regressed at a later stage, hence zero recorded restorations. This is two trajectories, not 20 independent campaign cases or 317 independent regressions. N terminal HEAD `1a798a972c863ed32dedcace90b0e3b20a1f921d`, tree `bf73736469ac7de52cd853ccdcbde10fa92387bc`, author retained tests 31/31. B terminal HEAD `17aec8461ef20d8d373cb8b58c93fb437046929b`, tree `2cd575da2560d074ee65ecbbe970368ad4732934`, author retained tests 26/26. B native verification passed at each stage, terminal receipt VERIFY_VALID; native independent ledger approval not claimed. The N and B author test counts are not equal denominators. Cumulative Git changes 14 files each, N +1567/-3, B +1322/-5, not a quality metric.

Pre-submission work retained: N M01 corrected test fixture contamination before the implementation, M10 readability refactor with full rerun; B M06 defensive refinement and M08 one production correction after native verification caught parser-name shadowing, then all tests passed. Both updated earlier exact snapshot expected literals as required by new explicitly additive schema fields (M08 batches, M09 expiry/clock); hidden retained oracle unchanged. No claim of reduced review/fix rounds.

Posthoc independent cumulative source review of both terminal snapshots found a real coverage gap in M08 historical batch-result restore. The contract requires invalid stored results to be rejected and exact replay to return recorded valid results; a void command's result must be null, and a RESERVED order with positive demand cannot have zero allocations. Two supplemental, matched in-memory probes (not added to frozen score):

| Malformed synthetic snapshot | Native | B3 |
|---|---|---|
| Void operation stored result replaced with string | Accepted; incorrect replay | Rejected ValueError, unchanged target |
| RESERVED order stored result has empty allocations | Accepted; incorrect replay | Accepted; incorrect replay |

Both solutions have an unresolved result-validation defect; B3's more specific validator catches the first variant but misses the state invariant in the second. The frozen test suite did not exercise these specific malformed result cases; do not retroactively edit its denominator. No benchmark candidate changes after freeze. The probes and independent source review are separate evidence for strengthening a future evaluator. Ordinary-domain final M10 and other reviewed cross-milestone state/locking/report behavior had no further confirmed residual findings. This shows why PASS on hidden cases is not a proof of absence of defects.

Across standalone, review and campaign lanes: **42/42 first submissions, 862/862 sealed method executions (431/431 each arm)**; includes repeated campaign invariants. The separate final terminal coverage is 90 coding + 24 review + 58 campaign = 172 distinct methods per arm, not a combined causal success-rate estimate. Supplemental posthoc boundary probes are not included. Scoreboard SHA-256 `a53eb94f4ab17a856d6fcbfa0d98d20068f67e939b17e931b382258afc20b553`.

## Practical conclusions

- **Demonstrated in the measured workload:** both workflows reached the same frozen coding/review/campaign pass results; B3 created valid revision-bound verification receipts and more explicit pre-edit plans under the same posthoc rubric; all 60 deterministic controls matched expected mechanisms, including fail-closed freshness and structural rejection controls.
- **Not demonstrated:** first-pass implementation or review-round reduction, escaped-defect reduction, lower cost/token usage, equal-worker scheduling speed advantage, live IDE portability, or broad success rate superiority. Native found and repaired every frozen planted review root with one correction pass too. Both terminal campaign submissions still accept one malformed historical result variant; B rejects the simpler void-result variant that N accepts. This is one supplemental root, not a revised frozen score. Prior #186 finding breadth is separate evidence, not additive here.
- **Recommended next:** use larger, independent real-world/domain-rich tasks with longer blind held-out evaluator and deliberately maintained complexity; include multiple genuinely independent review policies and equal-effort or equal-token arms only once equivalent token instrumentation is available. Measure quality per successful task and tail latency, not only mean speed. Continue validating the positive controls without trading correctness for throughput.

## Evidence custody

The executable fixture repositories, external oracles, neutral briefs, reference and starter IDs, per-submission plans/reviews, raw logs, exact commands/exit codes and SHA-256 manifests are preserved in a private local benchmark archive. The public report intentionally withholds the answer keys so later scored workers can remain independent. Mechanics evidence manifest 201 entries SHA-256 `260d68950811c990a7ed6ebd26df57c34c63d5b93e2519d7bc640e6b6964f146`; host/context raw evidence 92 entries SHA-256 `321a3e7dd1aa9f3f6bed89b66f4084a3c754027a5df25f863b898bdd5bfcd853`; supplemental plan control five entries SHA-256 `b01b42444c4194990946cfe32575e05f215bfaae562275d8ff06bb81fffaa075`; campaign frozen 67-entry manifest SHA-256 `c813464fade0e7dafbb86e42f3670c4d0f101be8d3dc00f20c74d6a411cba0dc`. No production code changes, no release authority, no hosted Actions or live host use.
