# B3 Harness v2.9.9 — explicit Terra vs Sol benchmark replication

## Model and treatment identity

Two explicitly requested model configurations: `gpt-6.1-terra` Medium and `gpt-6.2-sol` Medium. Each model's Native and B3 arms used the same requested tool-model override and reasoning effort, with separate fresh worker contexts and local Windows/WSL2 checkouts. Exact backend routing, runtime model token counts, billing, and equal-effort model latency are not independently observable. The earlier #185–#187 cohorts used the default inherited Dot model with exact model ID UNKNOWN; do not retroactively label them.

B3 candidate frozen at `003bf78b1c0a9ee1bac879ebb9ce3696d452e7ef`, binary SHA256 `17adfc5c894812711628c0e6d5ff8fdc62f1c2162b694c0d739c24028b693ac3`. Same neutral briefs and unchanged external frozen oracles from #187, 48 fresh checkouts, reference commits verified absent. Tasks are replications, not new independent hidden benchmark cases; agents procedurally scoped to own repo and public tests, not permitted previous reports, hidden evaluator, reference or competing arms. No OS-level proof of oracle isolation. No live IDE/Codex CLI, no external network/deps. 60 deterministic model-independent controls retained from #187 rather than rerun.

N ordinary agent workflow, B canonical B3 guidance with actual native guards when supported. Both can plan, test and self-review. Sol B achieved exact native verification receipts for all 11 standalone candidates; Terra B native receipt attempt received a safety-review denial, which was respected, so standalone receipt/verify-check missing. Scope/inventory/mechanical actual within respective reports; some gates were not refreshed after final change. No fake independent ledger/approval; C4 L required independent final review; actual independent posthoc source review is recorded below, not native ledger acceptance. This is an imperfect treatment activation, not a controlled full B3-versus-Native lifecycle experiment.

## Frozen standalone benchmark results

| Family | Terra Native | Terra B3 | Sol Native | Sol B3 |
|---|---:|---:|---:|---:|
| Coding (7 tasks; 90 methods) | 90/90 | 90/90 | 90/90 | 90/90 |
| Review+fix (4 tasks; 24 methods), first submission | 23/24 | 23/24 | 23/24 | 23/24 |
| Review+fix, after one bounded feedback repair | 24/24 | 24/24 | 24/24 | 24/24 |

All 44 initial standalone submissions were frozen before feedback. All four failed the same unchanged Node review test R2.5 (credit ID mismatches): candidate solutions threw different conflict-error text, while frozen oracle additionally expected the particular error-message substring not required by the brief. The task brief requires rejection but not that exact string; this is a restrictive evaluator expectation, not proof of a behavioral defect for these first candidates. Preserve the frozen 23/24 score as recorded, do not silently alter denominator. Identical minimal failed-method identifier sent to all four arms, one bounded correction each. All corrected snapshots pass 6/6; workers also strengthened mismatch validation precedence and added discriminating replay/no-consumption controls. Prior frozen commits retained. No hidden answer/expected output supplied.

Sol Native own public+regression suites: 34 public +36 own across 11 submissions; all 15 review regressions RED against the original candidate and GREEN after repair. Sol B 61 public+own PASS, exact native verification 11/11; one post-fix self-review correction in library. Terra N/B own suites differ from each other, no equal-denominator comparison or exact full work timing; Terra B receipt gap clearly retained. Standalone first-pass acceptance 10/11 each by frozen oracle; corrected 11/11 each. No model advantage or review-round reduction demonstrated by these outcomes.

## Campaign trajectories (ten sequential milestones per arm)

Each model's two arms used the same baseline and only current brief unlocked. Each first committed snapshot was frozen before either arm advanced. Both Terra trajectories and Sol B completed every frozen stage without external hidden feedback; Sol N required one bounded repair at M08.

| Milestone | Cumulative methods | Terra N first | Terra B first | Sol N first | Sol B first |
|---|---:|---:|---:|---:|---:|
| M01 Transfer | 6 | 6 | 6 | 6 | 6 |
| M02 Reservation | 12 | 12 | 12 | 12 | 12 |
| M03 Fulfillment | 17 | 17 | 17 | 17 | 17 |
| M04 Cancellation/return | 22 | 22 | 22 | 22 | 22 |
| M05 Journal | 27 | 27 | 27 | 27 | 27 |
| M06 Snapshot restore | 35 | 35 | 35 | 35 | 35 |
| M07 Optimistic amendment | 40 | 40 | 40 | 40 | 40 |
| M08 Atomic batches | 47 | 47 | 47 | **46** | 47 |
| M09 Expiry | 53 | 53 | 53 | 53 | 53 |
| M10 Reconciled reporting | 58 | 58 | 58 | 58 | 58 |
| **First cumulative** | **317** | **317** | **317** | **316** | **317** |
| **After bounded M08 correction** | **317** | **317** | **317** | **317** | **317** |

M08 original brief: "Extend v2 snapshots with sorted batches rows" and older v1/v2 without batches still load. Sol N omitted empty batches to preserve its own older exact-shape test; frozen oracle method legacy/bad batch-metadata case failed because the expected additive key was missing. Sol B asked before its first freeze whether it could change its own prior exact shape assertion; coordinator permitted only the explicitly required additive key, retaining all original supplied and behavior tests. Native received identical scope clarification only after its first frozen failure, plus minimal failed method ID. Corrected Native 47/47, first 46/47 retained. This is a real frozen evaluator miss and an observed clarification-elicitation difference, not an equally controlled attribution to B3 alone. No prior-stage frozen invariant regressed; subsequent 53/53 and 58/58 both.

Terminal identities and learner own tests (different denominators):

| Model/arm | HEAD | Tree | Own final tests |
|---|---|---|---:|
| Terra N | d747019c0b3eb63a266083c5cfd0dc6e82ce3633 | aecbaf6828198ea9918d7889874e6351be8b60c1 | 41/41 |
| Terra B | 29b2203ab8ee248cd3e5a7b37d30adaa9f542293 | 6248bda2726bae1c530ad1fd8b4372a674929795 | 30/30 |
| Sol N | 4e92f1aaa76776d4a686b7b0aa164ca9ef2c858d | 71e3302908b8a5f0dd330f8f8c6a6a55d07d9c40 | 52/52 |
| Sol B | 5d81463f159d7e3bdd4f2a58aa3f57a22d21847d | 0022dd8757a29b837ecc1394bc0c42cda9ef7c5c | 32/32 |

Terra B ten actual native verification successes, final VERIFY_VALID; Sol B ten exact committed VERIFY_VALID. Terra N recorded no post-test correction; Terra B M08 pre-test decorator self-application corrected on self-review. Sol N M08 internal validation refinement plus one external correction; Sol B M06 self-review refinement and M08/M09 own prior schema expectation failures preserved and explicitly evolved; no independent campaign ledger approval. Own local test counts are not a common quality denominator. Cumulative Git changes N/B: Terra 15 files +1543/-5 vs 12 +1164/-4; Sol 16 +1962/-5 vs 15 +1608/-3. These are descriptive, not maintainability scores.

Known private #187 posthoc batch-result probes rerun without changing frozen candidates:
- All four arms reject malformed stored string result of a void operation (ValueError; restore target unchanged).
- All four accept malformed stored RESERVED positive-demand order with empty allocations and return that impossible historical replay result. Same unresolved invariant gap, not four independent root causes. No frozen score reweighting or post-score correction beyond the preregistered one. These are known reused supplemental controls, not independent new discovery.

## Plan/scope and qualified supplemental checks

Independent evaluator judged 28 pre-edit plans using the same 46 central obligation clusters as #187. Labels visible; conservative binary "explicitly named" rubric, not inferred implementation completeness; no source/outcome/oracle read. This is a document metric, not causal proof.

| Task | Max | Terra N | Terra B | Sol N | Sol B |
|---|---:|---:|---:|---:|---:|
| C1 | 7 | 1 | 2 | 4 | 7 |
| C2 | 7 | 3 | 4 | 3 | 4 |
| C3 | 7 | 2 | 2 | 3 | 4 |
| C4 | 6 | 1 | 4 | 2 | 3 |
| R1 | 6 | 2 | 4 | 4 | 4 |
| R2 | 6 | 2 | 3 | 2 | 3 |
| P1 | 6 | 2 | 4 | 1 | 3 |
| **Total** | **46** | **13 (28.3%)** | **23 (50.0%)** | **19 (41.3%)** | **28 (60.9%)** |

B3-arm plans recorded 10/46 (+21.7 pp) more explicit clusters within Terra, and 9/46 (+19.6 pp) within Sol. Both model cohorts show the same direction on this small plan sample; final hidden quality remains tied. Exact rubric/evidence hash `b1a16646dadad0682f703496aae477e119f72a5257e19a72d87c3b349ccbdbab`.

Git diff metrics across seven coding submissions, additions+deletions, sum of per-task file counts and name-based test-path classification (not native semantic size or quality):

| Model/arm | Changed files summed | Changed LOC | Test LOC |
|---|---:|---:|---:|
| Terra N | 41 | 640 | 120 |
| Terra B | 39 | 694 | 74 |
| Sol N | 46 | 1,361 | 345 |
| Sol B | 47 | 1,216 | 201 |

More/less LOC is not a maintainability score. B3 test LOC differs direction from #187; do not extrapolate. Scope evidence SHA `f36604e88a66ed0ba2a62d33cb0fb01797e04ea7908a910d14df43ca3c7b0133`.

Known posthoc #187 precision probe: safe integer UTC query but local intermediate outside Number.MAX_SAFE_INTEGER. Both Terra arms produced the same shifted one-minute interval as the earlier default-model cohort; both Sol arms correctly returned the exact interval using BigInt intermediate arithmetic. The safe-domain wording remains qualified, and this is a reused supplemental witness outside the frozen scoring denominator. No broad claim that Sol or B3 is more accurate from a single edge case.

Independent C4 source review traversed all 26 required mappings and verified v1 report preservation in both B3 arms; no blocking finding. Sol changed the pre-existing common.rate helper from fractional ratio to basis points; no specified helper-output guarantee or existing caller, so this is a qualified compatibility concern, not a proven task failure. Terra preserves helper. Sol exact native verification valid, Terra receipt missing; no native ledger acceptance. Review evidence SHA c2e1fd9e0188bd3c94eafab705cc218473d415ee156d785cd9b589cd2c861614.

## Evidence and outcome

| Metric | Terra N | Terra B | Sol N | Sol B |
|---|---:|---:|---:|---:|
| First submissions accepted | 20/21 | 20/21 | 19/21 | 20/21 |
| First sealed method executions | 430/431 | 430/431 | 429/431 | 430/431 |
| Selected final after bounded corrections | 431/431 | 431/431 | 431/431 | 431/431 |
| External bounded repair rounds | 1 | 1 | 2 | 1 |

84 first snapshots, 1,719/1,724 first method executions pass; five failed methods (four R2.5 wording expectations, one Sol N M08 additive schema). Five corrected score bundles add 71/71 actual method executions (four × 6 and one × 47), yielding 1,790/1,795 actual method executions across first plus correction runs. The final selected 1,724/1,724 matrix replaces only the corrected snapshots; repeated campaign methods are not independent tasks. All 89 score bundles rehashed, original frozen manifests unchanged. Terra scoreboard SHA `1eb48e241afb9a1412b938c3ad1467cb46fe23e216e2f1764bafaa8632d7e736`; Sol `6affe815cfb511859761baad299583488b954af86ec8a9fbd9a1e805f4ea9b9f`. Scoreboard files contain first scores; failed Python stage marked RC1, method count independently read from actual log (46/47). Correction bundles retained separately.

**Observed:** B3-arm plans more explicit within both model cohorts; native rev-bound evidence actually activated for Sol B, partially interrupted for Terra B standalone. Sol models handled the qualified extreme timestamp precision witness, Terra did not. Sol Native one additional campaign correction, with unequal timing of the clarification explicitly documented. All four final frozen outcomes tie; all four still have malformed RESERVED batch-result replay gap. No general claim of model superiority, better task quality, reduced review rounds, reduced token cost, or end-to-end speed. Several agents did not instrument comparable full wall time; native command timing alone cannot substitute. Static 60 model-independent diagnostics from #187 retained, not rerun. Live IDE NOT_VERIFIED, token/billing UNKNOWN.

Private reproducible source/evidence and hashes retained locally; public report intentionally omits private paths and answer keys. Independent source review C4 is separate from native ledger acceptance. Report only; no B3 production source, workflow, governance policy or release gate changes. The exact frozen B3 candidate was later merged into main separately under owner-directed release decision; the benchmark evidence is still against the original immutable candidate, not a release authorization.
