# v2.9.6 Wave 8 - paired pilot execution and limits (T011)

**Disposition:** AC2 attempted and documented: blind matched lifecycle **BLOCKED / UNKNOWN**, public deterministic calibration PASS, public historical reviewer-only comparison INCONCLUSIVE (descriptive tie). No measured first-pass, review-cycle, escape, latency, or cost improvement. Existing native safety gates remain authoritative; no confirmed treatment-induced critical regression or false PASS in observed controls. This is not approval to release or to bypass any gate.

## Frozen design and joined evidence

- Released v2.9.5 baseline: `4d7d16e40e8de52fbcbfa4e5e7caa78927af77b5`.
- Integrated candidate: `d66ee77a7e6355469fb31b47993a5ace6fe41d89`, tree `74b7c68aeec5bbd3ba0367ed0197f79c4512ee0a`. T007, T008, T009, T010 and promoted T014 integrated before this assessment. See [master plan v4](v2-9-6-master-plan.md), [quality outcomes](v2-9-6-quality-evaluation.md#outcome-decisions-for-t002-and-t011) and [Wave 1 preregistration](v2-9-6-wave1-pilot-preflight.md). No adjustment after outcomes to treatment, practical thresholds, denominators or independent gates.
- Required blind trials retain all eight assigned instances per arm, separately for independent implementation, reviewer-only and lifecycle. The observation windows remain 45 minutes implementation-to-B and 15 minutes independent grading/reviewer discovery; they do not authorize reduced coverage. Actual host/model/effort and comparable exposure cannot be established for the intended native-host pilot. No real external Bugbot, paid provider call, or native IDE end-to-end model trial performed.

## Blind prerequisite attempt and missing exposure (AC2)

Independent custodian revalidated 48 original and 16 sanitized worker artifacts (all exact). Frozen manifest, Node and Rust calibration receipts retain the preflight SHA-256 identities respectively `6510da5f67b04030df8699153a3322b68848bc2938a34434f2e14f01ebcc5e6b`, `0216de3437b26da75d450b9f4b691cb11add63eecb846e9b9cde4880e7a49d4c`, `b5592a53260e8ce580c35e8b08789427fa154f85f76f9f5a77c02998e15297f4`. Fresh JS/SQLite controls 24/24 matched (good, alternate-correct, seeded bad and starter/clean controls as preregistered). The prior pinned Rust 8/8 calibration is retained with unchanged artifact/receipt hashes; not re-executed in the custodial environment, which lacks Rust. No hidden grades used for selection.

Actual Windows worker tool inventory includes environment list/attach and Library access; listing shows both desktop and cloud selectable. Direct worker-root filesystem denial observed in Wave 1 does not imply tool-wide denial. Hard ACL/enforced answer-key isolation could not be demonstrated. No actual oracle read/attach was attempted; tool visibility is not proof of unauthorized access. No packet or grading key passed to workers, no trial started, no leakage observed. Under preregistered fail-closed rule, do not expose these holdouts or grade a nominally blind attempt.

| Preregistered experiment | Assigned baseline / candidate | Attempted | Exposed | Gradeable | Missing |
| --- | --- | --- | --- | --- | --- |
| Independent implementation A | 8 / 8 | 0 / 0 | 0 / 0 | 0 / 0 | 8 / 8 |
| Reviewer-only on matched frozen A | 8 / 8 | 0 / 0 | 0 / 0 | 0 / 0 | 8 / 8 |
| End-to-end A -> B -> C-grade(B) | 8 / 8 | 0 / 0 | 0 / 0 | 0 / 0 | 8 / 8 |

All four strata retained, 2 assigned/arm/stratum, zero observations. No independent accepted A/B/C or rejected candidate snapshots. First-pass acceptance, independent detection, late discovery, false-positive rate, incomplete-fix rate, fix-induced regression, recurrence, corrective/churn rounds, B residuals, C-grade(B) synthetic escapes and actual external escapes all UNKNOWN. Time to verified completion, active/wait split, runtime loaded tokens, billing and actual model/effort UNKNOWN. Conditional gradeable rates undefined (0 denominators); assigned binary acceptance-rate missing sensitivity 0/8 to 8/8 (0-100%) in each arm, paired difference potentially -100 to +100 percentage points. No ranking, no sample-size inference, no pooling public data into n=8. No confirmation trial after remediation because none was selected and isolation remains unverified.

## Independent public deterministic replay control

On both frozen revisions, Node 22.23.2 / win32, independent `node tests/fixtures/v292/paired-pilot/grader/grade.mjs` rc0: 14 historical specifications assigned per arm; only P05 and P08 actually replayed (2 observed / 12 manifest-only per arm). Manifest-valid, streams/required cases and intended stage0/stage1 red reasons matched. Both distinguish review of original defect from sibling regression: narrow original-only rerun misses stage1; preservation catches it. Common manifest Git blob `671a3f0b7fc80b87763a1797263b55f0a06c0525`. Same fixture source/test Git blobs at both refs:

| Fixture | Source | Test |
| --- | --- | --- |
| P05 | `5f5a72b4a8586dfa42570e211b3674b9116eb489` | `1351e2b005ec1687468b2cbe35cc71b41d8b4ebc` |
| P08 | `a1a7b711ab0d4435d68a51ee12ff46c210f14c96` | `728815ba384c2972c5ec9b960d24b263c3655637` |

| Stage | Original / regression / normal control (each of P05, P08, both refs) |
| --- | --- |
| 0 | FAIL / PASS / PASS |
| 1 | PASS / FAIL / PASS |
| 2 | PASS / PASS / PASS |

Six stage exposures and 18 case outcomes per revision, not 18 independent trial subjects. Baseline grader `review.test.mjs`: 18 selected/18 passed, rc0, no skips; candidate: 55/55, rc0, no skips (initial temp EPERM, reran with authorized temp writes). Candidate includes T001 improved execution/manifest validation; the grader versions differ, so agreement of deterministic outcomes is not a same-grader-version matched statistical effectiveness comparison. SHA-256 of observed grader bytes:

| Revision | grade.mjs | review.test.mjs |
| --- | --- | --- |
| Baseline | `7895DC79890C781DBA7560B7AD6568921D048D77C31F9446B82C1CF14B221C60` | `E96E0CE0CEF85C234B22D847F3C22BC03D677B42459ECDF0425BAAD0E18462C0` |
| Candidate | `F9AB7525D58D039885F81E21F002049C3D187E62261AB6419D142718E43D74D9` | `8F81EA3FF3660C2013975CAC551BD2E5D0E7700679D7E9596278366B83BF519D` |

## Public feasible reviewer-only proxy (nonblind)

Before observations, locked the narrow exposure to [review strategy](../../review-loop/strategy.md) (baseline blob `239cee38e65751a3884624b548264d51225d0e00`, candidate `fb1978b1d26a1b99efe4c4ea4115f8ea93c8ed10`); reviewer guidance, review-quality and fixture files identical across refs. Both arms received the same frozen public fixture-stage A/spec, M/HIGH review context, same witness access and static reporting instructions. Public stage comments reveal seeded answers: this is expressly not hidden grading, a native gate or a comparison of generated independent A. Twelve fresh independent reviewer contexts completed static reports within the upper 15-minute window. Exact elapsed time not instrumented, actual provider model/effort UNKNOWN, no native run/ledger, fixes or accepted B/C. Locked orders: six first reports (three baseline-first, three candidate-first) sealed before the opposite-arm reports; no treatment or fixture changes. This provides separate descriptive evidence only.

| Public same-stage pair | First arm | Seeded root / scoped control | Baseline | Candidate |
| --- | --- | --- | --- | --- |
| P05 s0 | baseline | stale rejection overwrites current state | detected | detected |
| P05 s1 | candidate | same-ID reselection permits stale success/error (one cause) | detected | detected |
| P05 s2 | baseline | normal-clean scoped preservation control | no seeded failure | no seeded failure |
| P08 s0 | candidate | missing transaction / partial stock decrement | detected | detected |
| P08 s1 | baseline | stock before idempotency-key lookup | detected | detected |
| P08 s2 | candidate | normal-clean scoped preservation control | no seeded failure | no seeded failure |

Assigned/exposed/reported 6/6 per arm (12 reports total), 4/4 unique seeded roots detected per arm, 2/2 clean *within the locked seeded scope* per arm. Same-ID stale success and error share a causal root; do not count as two independent roots. Six of six paired locked-oracle outcomes tie, zero discordant pairs. No reliable discordance interval or population effect estimate. The two clean controls do not establish global absence of bugs; reports also identified historical fixture boundaries (below). Static coverage varies across five dimensions and is not evidence of all live inventory dimensions, independent final review, execution receipts or external discovery. No treatment benefit or causal lift inferable. First-pass A quality, lifecycle rounds, residuals at B, external-style C-grade(B), time/cost remain UNKNOWN; reviewer-only discovery never substitutes for them.

### Supplemental adjudication outside the locked seeded matrix

Independent replay used the public stage2 fixture implementations (identical at both refs). Ordinary controls: P05 selects A and renders ready/A; P08 stock 2 -> 1, one order, exact retry leaves both unchanged. Additional reported concerns were not silently counted as false positives or new production regressions:

| Historical fixture issue | Actual supplemental witness | Classification |
| --- | --- | --- |
| P05 current request rejection | UI state reports error but returned select promise fulfills; public stale-error test explicitly awaits fulfillment | Promise propagation contract unspecified, unresolved; not an established defect rate |
| P05 reentrant abort | Synchronous abort listener invokes select(C) while outer B aborts A; selectedId B with data C, subsequent D aborts B not C | Genuine exploratory freshness/ownership root, detected by both; outside locked seeded matrix |
| P08 error after COMMIT | Injected final SELECT failure masked by rollback error 'cannot rollback - no transaction is active'; durable stock1/order1, exact retry returns prior result with one effect | Genuine exploratory error-propagation root, detected by both; outside locked partial-write/duplicate-effect scope |
| P08 changed payload with same key | Previous SKU-1 qty1 returned, SKU2 unchanged, one persisted row | Conditional contract concern (candidate report only); mismatch policy unspecified, not counted as false report or confirmed root |

Thus both arms found the same four seeded and two supplemental genuine roots, but the supplemental cases are exploratory and historical, not independently sampled holdouts or candidate-specific regressions. Unresolved policy concerns remain distinct from verified false-positive numerator and unresolved denominator. Retain them for public fixture/spec follow-up if separately authorized. Do not edit treatment or oracle post-observation to improve results. Public stage2 scoped clean labels remain valid only against locked witnesses; not broad correctness certifications. No independent candidate-specific safety failure established by these observations.

## Integrated decisions and release implications

- [T006 initial-quality evidence](v2-9-6-initial-quality.md): public preservation/negative controls and one independently accepted development A (6/6 oracle cases; 5/6 against replay mutant) demonstrate sensitivity, not an improved paired acceptance rate. Existing Build Method, Test Quality, implementation convergence and scope safeguards already cover reproduced defect classes. KEEP, no extra checklist/runtime gate.
- T003/T004/T005 narrow review/debug/handoff fixes and T007 command-pair drift test integrated; public comparison isolates strategy exposure rather than treating the full bundle as causal. T014 expected-head host handoff promoted after [T009 provider-free controls](v2-9-6-host-evidence.md), preserving unpinned legacy query compatibility while documenting explicit pin; no actual unauthorized mutation claimed. C03 heuristic gap bounded by existing escalation, C05 held; C11 targeted native Windows evidence does not prove IDE activation or cross-host runtime parity.
- [T008 maintenance evidence](v2-9-6-maintenance-evidence.md): 16 exact invocations pass in bounded prototypes, no material responsibility/locality improvement or full lock/failure equivalence. KEEP current config routing and ledger-init placement; DEFER extraction.
- [T010 cache assessment](v2-9-6-cache-evidence.md): historical v2.9.5-T005 REJECT AS-IS / DEFER despite reproducible stable-input speed benefit; six-gate observation/freshness equivalence fails under fault/drift controls. Historical v2.9.5-T004 remains DEFER v2.9.7+. No production promotion.
- Under preregistered decision table, lack of hard isolation/comparable actual host means UNKNOWN on the primary comparison; public ties and exploratory observations mean INCONCLUSIVE for the proxy. No critical regression/false PASS observed in tested controls, no observed candidate-specific product regression, no fewer-rounds/escape tradeoff measured. Preserve all native coverage, receipt, freshness, risk, independent-review and release gates. Fresh unseen confirmatory pairs required if later remediation is selected; no remediation or bypass justified by this public tie. Reopen the blind campaign only with verified hard isolation, custody/control revalidation and comparable observed actual host/budget/exposure.

**Verification scope:** only this report added. Native released b3 context measure --strict, always-on 13,567 B, zero warnings (static bytes only; runtime tokens UNKNOWN). No full Rust suite, live IDE workflow, hosted CI, new benchmark framework, paid/provider calls or production code changes. Independent review and exact native acceptance are separate from the descriptive evaluation.
