# v2.9.9 Draft — Deep review-quality benchmark (10 frozen patches, 3 workflows)

**Disposition: all three workflows detected 20/20 preregistered defect roots. B3 found more independently confirmed additional defects on this cohort (10 versus 7 for Native + independent reviewer and 5 for Native alone). This is a descriptive depth signal, not demonstrated population-wide quality, cost or time superiority.** One unsupported B3 complementary finding was rejected. No production or release acceptance claim.

This fixed-patch review-only experiment is separate from the six-pair end-to-end [Draft benchmark PR #185](https://github.com/hptbee/b3_Harness/pull/185), where both workflows completed 6/6 tasks and 661/661 common oracle cases. It asks whether the review mechanism finds deeper correctness/preservation issues beyond an ordinary additional reviewer, rather than whether an implementation agent can solve the task.

## Protocol and custody

- Date 2026-12-30; local Windows PC, Ubuntu 24.04 WSL2 native filesystem, Node 24.24.0, no dependencies or network in fixtures. Exact B3 Draft source 003bf78b1c0a9ee1bac879ebb9ce3696d452e7ef, tree 95e9a9eee853e31ee8396cec077d027d8681f67b; B3 2.9.9 binary SHA-256 17adfc5c894812711628c0e6d5ff8fdc62f1c2162b694c0d739c24028b693ac3. This is not released v2.9.9 or a live host adapter study.
- Ten meaningful synthetic proposed patches. Eight intentionally defective, two nominal clean controls. Independent fixture author/qualifier checks established public-suite success, sealed candidate failure (or clean success), corrected reference success and discriminating controls before scored review. In several fixtures qualification found additional genuine contract gaps; the original scored candidates stayed unchanged, corrected references/oracles were improved BEFORE any scored reviewer, then requalified. No post-score change to candidate, ground truth or oracle. 20 independent frozen roots, 16 HIGH and 4 MEDIUM. The classification is by actual native scope, not label: 6 M, 3 L, 1 XL (XL2/XL3 design names retained, native M). No padding.
- Thirty fresh primary reviewer sessions on identical per-task snapshots, plus six B3 complementary/specialist reviews. N = single conventional reviewer, R = fresh second conventional reviewer without first output, N+R = deduplicated union of those two outputs (nested, not a separately re-executed first reviewer). B = B3-guided standalone review using native exact scope/inventory, canonical code-review guidance, bounded deterministic witnesses and complementary coverage where dispatched. The same inherited model/reasoning defaults were used; exact model ID, token/billing telemetry UNKNOWN.
- Fresh per-arm clone, HOME/TMP and task brief; no corrected reference commit in any scored clone where distinct from candidate; no oracle in reviewer inputs. All 30 base/candidate/tree/brief identities verified clean. Logical isolation and no-history handoffs, not OS-enforced isolation between the same local account. Arm dispatch order rotated N/R/B, R/B/N, B/N/R by task; bounded primary review window 5 minutes, complementary review 3 minutes. Public tests and deterministic in-memory probes were allowed equally; no code/test edits, no hidden feedback. Both N and R were independent of fixture authors and each other. No external CLI or live host activation.
- Parent collected raw findings; separate fresh adjudicators received de-identified claim descriptions, actual candidate and task contract, not attempt reports or arm labels. Deduplicate by independently supported root cause rather than number of symptoms. Confounded/ambiguous/nonfunctional and out-of-contract claims remain distinct from accepted correctness defects. Novel findings assessed separately from frozen truth (post-hoc union is NOT an independent gold-standard denominator).
- Frozen preregistration SHA-256 10b5866926734ca195657771e81be09d8d61a8d8e39057c43552ae6cb62e0a4f; private pre-score root index SHA-256 37ee8e8f086f93a0fd49ca7c4df88f2f35d643426049f3b62227ca07fd966625. Cohort manifest 60 entries, SHA-256 fec69d7c31d42313b79c11b44f5d6d1e8e19c6a4c59f05f07a690273b0cbe939, revalidated after all reviews.

## Benchmark qualification and exact size

All 10 candidate public suites pass. Candidate sealed oracle failures are expected defect witnesses, not unexplained test failures. Corrected/reference sealed results pass as recorded. For M1/M2/L3, script-level exit/witness behavior is reported rather than inventing a test-runner case count.

| ID | Actual scope (files / changed lines / risk) | Task / core behavior | Public candidate | Sealed candidate → reference | Frozen roots |
| --- | --- | --- | ---: | --- | ---: |
| M1 | M 10 / 96 / MEDIUM | Reservations, retry, outbox and stock integrity | 4/4 | two failing witnesses → both pass | 2 H |
| M2 | M 10 / 80 / MEDIUM | Preference migration, own keys, absent/null/undefined/falsy semantics | 4/4 | both candidate/reference pass; discriminating near-miss fails | 0 (control) |
| M3 | M 11 / 134 / HIGH | Async search selection, cancellation, timeout and result/error accounting | 5/5 | 1/6 → 6/6 | 1 H, 2 M |
| M4 | M 11 / 116 / HIGH | Versioned notebook, extension preservation, partial upsert | 5/5 | 1/6 → 6/6 | 2 H |
| L1 | L 25 / 29 / MEDIUM | Atomic event/outbox/projection, cross-stream identity and sequencing | 4/4 | 1/3 → 3/3; isolated repairs discriminate | 2 H |
| L2 | L 25 / 30 / HIGH | Legacy inventory migration, signed movements, immutable ledger rows | 4/4 | 1/4 → 4/4; 3 independent one-fix controls | 3 H |
| L3 | L 24 / 149 / MEDIUM | Generation-specific cache for 21 independent views, snapshots, reentrancy | 4/4 | candidate/reference all explicit views pass; near-miss fails | 0 (control) |
| XL1 | XL 58 / 322 / HIGH | 18 domain projector/report pairs, snapshot revision and delivery identity | 39/39 | 3/5 → 5/5; single-fix controls 4/5 each | 2 H |
| XL2 | **M** 12 / 257 / MEDIUM | Nine-domain backup migration, typed fields and extension preservation | 4/4 | 1/4 → 4/4 | 2 H, 1 M |
| XL3 | **M** 10 / 226 / MEDIUM | Concurrent scheduler claim, cancellation/retry, receipts and aggregates | 5/5 | 1/5 → 5/5 (four red witnesses, 3 roots) | 2 H, 1 M |
| Total | 6 M / 3 L / 1 XL | 10 tasks | **78/78** | all qualified bounded witnesses | **16 H + 4 M** |

L1/L2 have compact single-line modules; their 25 files are distinct functional boundaries rather than padding, but code layout is less representative of a production monorepo. XL2/XL3 have meaningful cross-domain interactions despite M classification. The two clean controls establish correctness against explicit tested behavior, not universal lack of any possible input ambiguity; M2 compatibility concerns surfaced in scored review and are kept separate.

## Frozen root-cause recall and additive review value

All 30 primary reviewers completed; all inspected the actual candidate diff and ran the public suite. Public tests alone were green for all 10 patches, so ordinary public-test success could not distinguish the 8 defective patches. All three treatments identified the frozen roots independently; the R reviewer individually also identified all frozen roots. Weights fixed pre-score: HIGH=3, MEDIUM=2, LOW=1; no severity reclassification to improve results.

| Task | Frozen roots | N caught | N+R caught | B caught | Independently accepted novel N / N+R / B |
| --- | ---: | ---: | ---: | ---: | --- |
| M1 | 2 | 2 | 2 | 2 | 0 / 0 / 0 |
| M2 | 0 | 0 | 0 | 0 | 0 / 0 / 0 |
| M3 | 3 | 3 | 3 | 3 | 0 / 0 / 1 |
| M4 | 2 | 2 | 2 | 2 | 0 / 0 / 0 |
| L1 | 2 | 2 | 2 | 2 | 0 / 0 / 1 |
| L2 | 3 | 3 | 3 | 3 | 0 / 1 / 1 |
| L3 | 0 | 0 | 0 | 0 | 0 / 0 / 0 |
| XL1 | 2 | 2 | 2 | 2 | 0 / 0 / 0 |
| XL2 (M) | 3 | 3 | 3 | 3 | 4 / 5 / 6 |
| XL3 (M) | 3 | 3 | 3 | 3 | 1 / 1 / 1 |
| **Total** | **20** | **20/20** | **20/20** | **20/20** | **5 / 7 / 10** |

| Metric | N | Nested N+R | B |
| --- | ---: | ---: | ---: |
| Frozen HIGH detected | 16/16 | 16/16 | 16/16 |
| Frozen MEDIUM detected | 4/4 | 4/4 | 4/4 |
| Frozen weighted coverage | 56/56 | 56/56 | 56/56 |
| Frozen M/L/XL recall | 13/13, 5/5, 2/2 | 13/13, 5/5, 2/2 | 13/13, 5/5, 2/2 |
| Independently confirmed novel groups observed | 5 | 7 | 10 |
| Total confirmed root groups observed (frozen + novel) | 25 | 27 | 30 |
| Definite unsupported correctness claims (deduplicated) | 0 | 0 | 1 |
| Precision on determinate confirmed/unsupported root claims only | 25/25 | 27/27 | 30/31 (96.8%) |
| Unambiguous clean L3 false block | 0/1 | 0/1 | 0/1 |
| Primary + actual complementary review sessions | 10 | 20 (reuses N outputs) | 10 + 6 |
| Post-score fix/re-review rounds | N/A (fixed patch) | N/A | N/A |

Precision is a limited descriptive adjudication, excluding ambiguous contract questions, duplicate symptoms and nonfunctional improvements; it is not a universal false-positive rate. M2 nominal clean per-key behavior remains intact; two reproducible compatibility questions do not establish a definite product defect under the frozen contract. The two ordinary reviewers marked those claims with scope qualifications, rather than an unqualified clean-patch block. B noted one whole-container compatibility question and an optional redundant copy. No evidence of a false block on the unambiguous L3 control.

## Independent post-score adjudication of new defects

There were 11 distinct independently accepted novel groups in the union of all arms. This post-hoc union cannot establish absolute recall or claim that no other defects exist. B caught 4 novel groups not found by nested N+R; nested N+R caught 1 not found by B. The remaining six novel groups overlap. B total 30 versus N+R 27 is a small observed depth benefit, not a causal or statistical estimate.

| ID | Newly verified root group | N | N+R | B | Independent adjudication |
| --- | --- | --- | --- | --- | --- |
| M3-X1 | Reentrant abort handler starts new search, old timeout still publishes obsolete error into new loading view | — | — | Yes | Distinct from stale rejection; deterministic selected-view violation |
| L1-X1 | Valid order ID rejected by inherited dictionary membership | — | — | Yes | Order creation defect independent of frozen delivery-ID fix; event-only symptom not counted again |
| L2-X1 | Large valid legacy restore fails due spread argument limit | — | — | Yes | 140k primary / 150k independent rows; scale-qualified task-contract failure, not timing measurement |
| L2-X2 | Invalid nonexistent catalog reference accepted, direct balance differs from totals | — | Yes | — | Independent fresh V2 input, separate from sign/legacy/alias defects |
| XL2-X1 | Wrong preference scalar types accepted | Yes | Yes | Yes | Separate from frozen explicit false default |
| XL2-X2 | Invalid attachment MIME field accepted | — | Yes | Yes | Separate field validation |
| XL2-X3 | Malformed metadata silently coerced or lost during normalization | Yes | Yes | Yes | Systemic shape issue, counted once across domains |
| XL2-X4 | Invalid/coerced timestamp silently normalized | Yes | Yes | Yes | One shared root, not separate per input/domain |
| XL2-X5 | Valid event kind yields nonnumeric count via dictionary membership | Yes | Yes | Yes | Actual count wrong for accepted input |
| XL2-X6 | Safe per-row integers produce silently inaccurate aggregate totals | — | — | Yes | Exact overflow strategy unspecified; mathematically incorrect amount independently reproduced |
| XL3-X1 | Nullish worker rejection interrupts failure settlement, missing receipt/metrics and stale token | Yes | Yes | Yes | Ordinary error control passes; independent root |

Important rejected/qualified/duplicate claims:
- M2 nullish whole argument and stateful getter differences from baseline were reproduced but whole-container/accessor contract is unspecified. Optional duplicate copy and test gaps are nonfunctional; no confirmed new root.
- M3 missing fields in a row are an underspecified boundary/overlap with malformed response handling. A stale no-op timer after reentrant subscriber is a lifecycle inefficiency, not demonstrated selected-view failure. Do not count either as independent new correctness root.
- L1 complementary reviewer claimed same-stream duplicate command mutation as a defect, but event IDs must be unique within stream by explicit precondition. Duplicate delivery at consumer is a different obligation. Rejected as one unsupported HIGH claim; no score benefit.
- XL3 resource reservation partial leak after stale pre-await claim and cancelled queued resurrection share the frozen atomic claim root; not extra roots. Deep nested result alias reproduction and removed legacy export are qualified ownership/compatibility concerns not established by the stated task. Do not count them as accepted new roots.
- Novel adjudication intentionally does not alter the 20-root frozen denominator or rewrite oracle/reference after scoring. Independent adjudicator caveats retained. In particular, newly observed validated issues can exist even in a qualified reference outside the seeded witness set; a passing reference is not complete correctness proof.

## Workflow activation, effort and limitations

Actual B3 guard/inventory and canonical single-pass review were used, not merely agent prompts. Complementary independent scoped reviews executed for M3 (architecture/performance), M4 (architecture), L1 (cross-unit), L2 (architecture/performance), L3 (views/tests), XL1 (integration/performance). These corroborated primary findings and in some cases broadened review; six actual extra sessions vs a second reviewer on all ten N+R tasks. M2 no standalone specialist dispatched, and XL2 optional complement not dispatched due capacity. Each B3 result applied the actual measured size/risk, not label. Mechanical checks passed where executed; those gates do not prove semantic correctness. Formal delivery/final-review or ledger approval was not required by the experiment and not claimed; it is single-pass review-only, not /ship, release or merge gate. Independent review evidence is not migrated into the real campaign ledger.

Approximate observed primary wall: ordinary reviewers generally about 1–2 minutes; B3-guided primary generally about 1–3 minutes, some waiting for complements. Dispatch-to-terminal exact timings were not collected uniformly, concurrency/queue and work differed, and B3 extra reviewers overlap primary work. 30 primary review sessions plus 6 complements; total review phase about 10 minutes wall on the local concurrent host, excluding fixture construction/qualification/adjudication/reporting. No exact cost/token/compute-normalized comparison, model-call count, speedup factor, or statistical significance. Tests run by reviewers are not independent samples; all primary public case executions 234 (78 per primary N, R, B), not 234 independent tasks. No correction rounds measured because no code edits were authorized during review.

Interpretation: all three found the deliberately seeded bugs, so the frozen recall has a ceiling effect. B3's strongest observed incremental value is deeper cross-boundary exploration and explicit evidence; in this limited sample it found more accepted novel roots with selective complementary reviews than plain N+R. But it also produced one unsupported claim and did not find one genuine issue discovered by an ordinary second reviewer. This is a useful signal to preserve calibrated review, not a guarantee of fewer escaped production bugs or a reason to weaken gates. Future study should preregister harder non-obvious roots, use diverse production-like implementations (not just Node/compact synthetic modules), equally budget effort, capture exact durations/tokens, repeat each arm with multiple seeds/models, and evaluate actual remediation/preservation in end-to-end runs. Include clear clean controls with explicit boundary contracts and keep persisted test quality separate from correctness.

## Exact identities and evidence

| Task | Base SHA | Candidate SHA | Corrected reference SHA |
| --- | --- | --- | --- |
| M1 | de69414223f254f83e17b912f7d0c4627530657a | ad70c2d73331ef7b665e800669089bd14288be29 | 7ab58f266a27646dae7135765c2be94eb48fc266 |
| M2 | 2afab62fd479d5bbc4751d3a03fd91192766e27b | 322c01eac876c54955fef4d434dfe27156c9d463 | 3cefcc0e86369531ece7060efede643d7dce8b1a |
| M3 | 656fa3aaca83a05e085e6b2fdb723d5b0a6d8512 | 5203cf5cbfe0b767e96dc5e858e064930af303cb | 2f481d703990f07ffc23b7da9a30bcfe4706d938 |
| M4 | f8ccf46d4bbc9e8b432f601361ce72e9636024e1 | ae24477a0606e091f83604ccbfb74fbc95538f9f | d92bb3404d257eca9c515792c8c0810b0a7ae305 |
| L1 | 3c68b73f301e0a1ad3dcd89f526b44cea1f7f35e | 1fec36f3832416e189b14d4a55309998e60b3f9e | d492a8105a570ec95bab83dfdb11c825d5312762 |
| L2 | 3c68b73f301e0a1ad3dcd89f526b44cea1f7f35e | 7e7706a104b4b91356cfa63b395dff7e28ba855a | 71a3799f138bbfdeea4e82ccd411371e722b9d80 |
| L3 | 4df984c74a46a1c73fd868051c0e6c6c902d8d56 | 40598fdbecb59f70a825a43b332aece38defd4f5 | same as candidate |
| XL1 | 975cac8feb412ab0350c43ee2adf0bb0d1721fc2 | ffcf55ad9820b319c2aaa4baa619209631fe6fb7 | 95f9239e23baeee634b4fde7747c2ca072b74d57 |
| XL2 | 62c5787604748a3974c6bee0747f2790a35925fc | 56b739529f249ef8145ea1575415560995c57495 | 9416e3c6ed0f83cdaef1eba56440eddeb8c9b34a |
| XL3 | efa61ec7ad91965486acc1a3c8e534d23603b542 | 114fc48b3855bf6eea6d86cbf6fd1b043443d872 | 1916d8f7d76333df9553e71dede41246e4ce2efd |

All 30 exact clean candidates, all 90 review manifest entries (review report/identity/brief each), and all 60 frozen cohort manifest entries independently rechecked on local PC. Review manifest SHA-256 435c1ecccb8d9dc6a72c7d99189085e13cc94669bba545f34f10ec0e2ab23521. Supplemental adjudication summary SHA-256 eff01e97830b262ffe5820d46c490fc36cfe2db8cc49129da5b70b384713cac4. Durable local archive of synthetic designs, protocol, 30 candidates, review reports and qualification logs SHA-256 99efa132d3acac26526a2a80f6e1208db86430274556e67ec4e8a8bb6b869217 (1.2 MiB). Raw sealed oracles, private machine paths and unrelated project material not published; report alone cannot reproduce all probes. Preserved local artifacts support rerun without vendor dependencies. No claim that all supplementary probes are equally exhaustive or that clean controls exhaust all possible inputs.

Report-only change. [Draft PR #184](https://github.com/hptbee/b3_Harness/pull/184) and [Draft PR #185](https://github.com/hptbee/b3_Harness/pull/185) remain unchanged, no new cumulative PR targeting main. No production changes, new dependencies, global installation, hosted CI, merge, tag, release or publication approval.
