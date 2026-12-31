# v2.9.10 — OBS-01/02 investigation

Historical [observations](v2-9-9-review-observations.md) remain LOW/non-blocking. Read-only source audit plus disposable experiments on local Windows Node v22.23.2. No changes to historical grader, manifest, fixture, production behavior or default instructions.

## OBS-01: structural order validity is not counterbalance

[v1 grader](../../tests/fixtures/v292/paired-pilot/grader/grade.mjs) lines 182–198, 222–249, 280–283: exact 14-task schema, A/B/C permutation, each arm appears in each position. No distribution criterion or actual execution proof. Existing order/permutation controls in [review.test.mjs](../../tests/fixtures/v292/paired-pilot/grader/review.test.mjs) lines 652–680.

Actual reconstruction in a copied public fixture: 12 ABC, one BCA, one CAB (each arm occupies all positions with counts 12/1/1 in permutations). Ran `node tests/fixtures/v292/paired-pilot/grader/grade.mjs` in the disposable copy. RC0, manifest_valid true; P05 and P08 actual deterministic replays valid and execution_observed true. The other 12 tasks are manifest-only, not live arms. Raw SHA-256 `7ea0779382642d0af3fe6cbcfa13b86419e53ed175cd787aa7e9775001bb11b2`. This demonstrates legitimate v1 acceptance of a skewed assignment, not a failure under its contract.

**KEEP v1. INVESTIGATE** separate preregistered stricter experiment protocol (versioned if promoted): report intended and observed counts per arm/position and permutation, missing/interrupted assignments, actual order, task/model/host and order effects separately. For 14 assignments, position counts of 4 or 5 are near-even; if choosing all six permutations, each can occur 2 or 3 times, subject to simultaneously meeting position bounds. These are proposed design constraints, not proof of statistical adequacy. Controls: balanced design, skewed v1 accepted but v2 flagged, malformed permutations rejected, small sample labelled limited, execution order drift/absent UNKNOWN. Do not present balanced allocation as evidence of absence of order effects. Revert only a future experimental version if valid alternatives fail.

## OBS-02: selector precision

[Grader source](../../tests/fixtures/v292/paired-pilot/grader/grade.mjs) lines 176–180, 441–460, 522–538, 553–585, 628–689, 703–721. Narrow selector escapes metacharacters but does not anchor; event identity includes source, suite and name; actual unique required identity, stream consistency and expected failure checked. Unexpected failing matched tests invalidate v1; additional passing leaves remain compatible. P05/P08 have no known current collision. Do not equate stricter selection with better quality.

Disposable Node six-leaf fixture: top-level target `case [a+b]`, suffix/prefix collisions, suite target and suffix, other suite duplicate. Regex treats metacharacters literally. Actual selected leaf counts from Node TAP summary (suite summaries not leaves):

| Selector / state | RC | Pass / fail | Observation |
| --- | ---: | --- | --- |
| escaped unanchored | 0 | 6 / 0 | includes substring and nested duplicates |
| anchored leaf | 0 | 3 / 0 | excludes substring collisions but still matches duplicate leaf names under both suites |
| suite-qualified anchored | 0 | 1 / 0 | selects intended nested identity in this runner/fixture |
| escaped unanchored, suffix failing | 1 | 5 / 1 | unexpected failure visible |
| anchor leaf, suffix failing | 0 | 3 / 0 | excludes suffix; cannot alone prove whole suite correctness |

Executed commands: `node --test --test-name-pattern=<pattern> selector-controls.test.mjs` with literal escaped pattern, anchored leaf and anchored suite-qualified full name; environment toggle only for negative suffix test. Raw hashes: fixture `b8ecc4a01a654e88814b0ebd2b24f0c873e12dfa23be613eb05d6d9faaad1444`, escaped `4043d0197bb81f6a29272852c14a33dd52e3ff10038f5e44e2a9b05b7054d97c`, anchored `358edd7b701cd6880bfb2c7b5a5c5640f5ae569609b4781bef760145005b1ff1`, qualified `70c8369ee5a425ed2a94eb838860c5042f565d39b7d5d52efd6dce7c44d6ed9e`, failing escaped `208d0f8c8fbd149a9a753c51066d70dcc1d802eed4ccbc48148cfae5956040c7`, failing excluded `77a4bc1de73a6c4ab14f928bb74af2eb4984082d595d96b60afef0ba0883f13a`.

Three exact targeted historical selectors (one combined invocation) passed 3/3, no fail/skip: `v296_final F02 requires position variation consistent with alternating order`, `v296_final arm prose and alternate rotating designs remain compatible`, `v296_final F03 requires clean narrow evidence independently of full replay`. Node `--test --test-name-pattern` applied the alternation of these names to public review.test.mjs. RC0, 3,936.1894ms, raw SHA-256 `b1d433cd180194aed2907210016d70c8be49b28080b26bfee52f12c17fc50286`. No full grader regression suite or Node24 run; Node24 behavior NOT_VERIFIED here.

**KEEP historical replay. INVESTIGATE** a separately versioned strict selection contract using declared source/suite/case/qualifier identities compared with actual emitted pass/fail leaves, not only regex or suite summaries. Distinguish skipped/unselected/todo, no selected or duplicate ambiguity, valid preregistered alternate cases, metacharacters, nested names, wrong source, hooks and inconsistent streams. Validate across supported Node versions, preserve full replay checks and exact stage boundaries. If exact identity cannot be expressed reliably, block the narrow measurement or use a scoped fixture; do not silently loosen proof. No production change or implementation recommendation based solely on this one runner.
