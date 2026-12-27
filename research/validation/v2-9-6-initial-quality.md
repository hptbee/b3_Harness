# v2.9.6 T006 — initial implementation quality: development evidence

**Disposition:** KEEP current spec/build/test guidance; no product change promoted. **Initial model quality / escape-rate improvement remains UNKNOWN.** Evidence on integrated version-branch revision `12ae0bb36ed4f97e1ce02b98a62f0104c5eed4ba` (T002 merged); immutable v2.9.5 release baseline `4d7d16e40e8de52fbcbfa4e5e7caa78927af77b5`. Master Plan v3 T006 (REQ2, REQ3, INV1, INV2). Public development controls and one fresh public-development A attempt only; no held-out material, external product source, paid trial or matched A/B/C lifecycle was used. The replay matrices model defects; the separately frozen fresh A below is an actual independently graded first attempt, not a measured improvement.

## Actual public replay evidence

On Windows, Node v22.23.2 with working `node:sqlite`, executed from the T006 worktree:

```text
node tests/fixtures/v292/paired-pilot/grader/grade.mjs
GRADER_RC=0
```

The T001-integrated grader reports schema `b3-paired-pilot-report-v1`, historical public manifest base `3c36f070b99a40270926f0acfdb91da3c7cc4d8d`, 14 assignments, exactly 2 executed replays (P05 and P08), and 12 manifest-only cases. Both replay rows were `deterministic_replay_grading`, with `execution_observed`, `streams_valid`, `required_cases_present`, `stage0_red_reason_matched`, `stage1_red_reason_matched`, `fix_induced_regression_confirmed`, `preservation_control_catches_stage1` and `valid` all true; `narrow_rerun_catches_stage1` false for each. No environment gap was observed. The grader uses five observable executions per task (stage0 full and original-only, stage1 original-only and full, stage2 full). The actual per-case matrices were identical in both tasks:

| Modeled revision | Original requirement witness | Preserved/sibling regression witness | Valid behavior control |
| --- | --- | --- | --- |
| Stage0: deliberately defective starter | FAIL | PASS | PASS |
| Stage1: deliberately incomplete repair | PASS | FAIL | PASS |
| Stage2: corrected reference | PASS | PASS | PASS |

The failing original and preservation cases failed for the intended assertion reasons, not missing files, runtime errors or zero selection. Stage1 original-only rerun is green despite the sibling error. The smallest related set with preservation and valid controls detects it. These are modeled states in public fixtures, not measured lifecycle snapshots: Stage0 is a synthetic A-like error witness; Stage1 is a synthetic repair-induced regression, not an observed B residual or external escape; Stage2 is a known corrected reference, not an independently accepted C candidate. The current grader result is 2/2 valid observed **replays**, not 14/14 actual projects or live first-pass quality.

### P05: late errors, request identity and sibling completion

Public files: `tests/fixtures/v292/ui-selector-race/selector.mjs`, `selector.test.mjs`.

- **Requirement and existing behavior:** only the latest selection may update the observable status/data/error. A normal selection updates ready state and data. Stage0 already prevents stale success by monotonic request sequence; preserve that behavior when fixing late rejection. State owner is the controller's `state` accessed through `getState()`; caller path `select()` -> deferred fetch -> success or rejection settlement. Both settlement handlers are sibling writers to the same state, so inspect both before changing identity logic.
- **Observed first-attempt defect pattern:** in A(1)->B(2)->A(3), fresh A completes, then late B rejects. Stage0's error handler is unguarded; it overwrites ready A with error. Original test `ignores late error from B after switching back to A` fails on actual status `error` vs expected `ready` (`ERR_ASSERTION`, `strictEqual`). The normal selection and stale-success witnesses still pass. Root cause: missing request freshness guard on rejection, not a rendering defect.
- **Repair-induced regression:** Stage1 shares an item-id guard, so late B error is ignored but A(1) and A(3) have the same ID. The earlier A success can overwrite current data. Sibling test `ignores stale success from earlier A after A->B->A reselection` fails on actual `{id:'A', version:'v1-stale'}` vs expected `{id:'A', version:'v2-current'}` (`deepStrictEqual`). The targeted original case passes. The prior correct sequence guarantee has been weakened.
- **Corrected reference / preservation:** Stage2 restores sequence-based latest request identity and abort-state check on both completion branches. All three assertions pass; the fresh-selection control explicitly proves valid updates still occur (a no-op handler cannot pass). The original/late-settlement and sibling/duplicate-ID witnesses are independent of implementation internals, with deferred promises rather than sleep timing. This fixture proves the stale/late response cases; it does **not** independently prove explicit cancellation count, transport abort adherence or P06 live behavior.
- **Earliest practical prevention:** before editing, bind the invariant to request identity, enumerate both handlers and same-ID reselection, and preserve the previously passing stale-success test plus normal selection. Gate the narrow fix on the original failure and the sibling/preservation check, not just the original symptom.

### P08: atomic rollback and retry identity

Public files: `tests/fixtures/v292/sqlite-order-tx/inventory.mjs`, `inventory.test.mjs`.

- **Requirement and existing behavior:** reservation applies stock and order changes atomically, retries of a prior successful request return that result with one persisted effect even at zero stock, and a brand-new request at zero stock still rejects. Caller `reserveOrder()` flows through idempotency lookup, stock check, decrement, order insert and transaction outcome; consumers observe returned order/error, `getStock()`, and `countOrders()`. Failure after partial write and retry-path ordering are sibling behavior of the same reservation contract.
- **Observed first-attempt defect pattern:** Stage0 decrements before a simulated post-decrement failure, with no transaction. The original test `rolls back stock decrement after partial write failure` fails on stock actual 0 vs expected 1 (`ERR_ASSERTION`, `strictEqual`); injected failure is exercised. Retry at zero stock and distinct-new-key rejection are still passing in Stage0. Root cause: missing atomicity, not a failed test selector.
- **Repair-induced regression:** Stage1 wraps writes in a transaction and rolls back on failure, but checks stock before the existing idempotency key. `replays previously successful request at zero stock with exactly one effect` fails on replay success actual false vs expected true. Original rollback passes. Prior successful retry behavior has been lost; the valid new-key rejection still passes, so neither the original-only nor only a rejection check is sufficient.
- **Corrected reference / preservation:** Stage2 checks existing idempotency identity inside the transaction before stock and then commits or rolls back. All three tests pass. The rollback witness includes no persisted order, retry witness includes exactly one order and unchanged zero stock, and new-key zero-stock control still returns OUT_OF_STOCK with one order. Uses actual in-memory SQLite, not a mocked echo. No generalized concurrency/loading or external DB behavior is proven.
- **Earliest practical prevention:** derive invariant and expected post-failure persisted state before implementation; trace both success/retry branches and ordering against the unchanged stock rule. A transaction fix must preserve idempotency semantics; test partial failure and same-key retry together with the valid new-key rejection. Do not change unrelated business rules to make witness green.

## Unrelated-edit negative and clean scope controls (actual)

In a new disposable local Git repository, copied the two public fixture directories. Committed them locally as a synthetic baseline `73ff385c88e95479286fa34ba4a3e248d2364b5e` (scratch only; no remote and not a B3 repository commit). Declared only `ui-selector-race/selector.mjs` owned; added one benign comment to that file and another benign comment to `sqlite-order-tx/inventory.mjs` as unrequested drift. No production behavior changed.

- `REPLAY_STAGE=stage2`: ran `node --test ui-selector-race/selector.test.mjs` from the disposable fixture (absolute scratch path passed to the command). rc0, 3/3 passed, 0 fail, skip or todo.
- `git diff --name-only` observed `sqlite-order-tx/inventory.mjs` and `ui-selector-race/selector.mjs`. Exact declared-path comparison flagged precisely the former as out of scope despite green behavior. This is an unrelated-edit violation control, **not** a behavioral defect; passing tests alone do not certify authorized scope.
- Restored the unrelated file in scratch only; repeated diff listed only `ui-selector-race/selector.mjs`. Positive scope control PASS. Scratch removed; no product edits or scope exceptions introduced. No test assertion was weakened.

## Fresh public-development A — actual first attempt, independent prewritten oracle

A separate independent implementation worker received frozen v2.9.5 `4d7d16e40e8de52fbcbfa4e5e7caa78927af77b5` guidance and a fresh generic JavaScript reservation development specification. This sample is separate from T002 holdouts. Required behavior: aggregate duplicate SKU quantities atomically; validate inputs and safe totals, preserve unrelated stock; retry successful keys with canonical equivalent payload independent of current stock, preserve original receipt snapshot, and reject conflicting key/payload without mutation. Worker completed syntax and self-check on Node 22.23.2, rc0. No independent review preceded candidate A freeze.

| Immutable identity | SHA-256 |
| --- | --- |
| A candidate (`reserve.mjs`, 1727 bytes) | `799A4E337964556DFF5283630587F1A52118AB2D98506CB7A02F931BDDBD3F6E` |
| Parent independent prewritten public-development oracle | `86CD5DFFC77727D12C720E9FFCC31BAECD747BA57A4E486351BE8A4E0994D704` |
| Disposable negative mutant (disabled existing successful receipt branch only) | `F70FF554710F947C92BF19A19B852E8C34C217305EDE4E516B1F20EA43AF6896` |

Parent independently executed `node --test grade.test.mjs` on exact frozen A: **6/6 passed, zero fail/skip, rc0**. Witnesses exercised duplicate aggregation/fresh success/unrelated state; insufficient-stock atomic rollback and replenishment retry; canonical replay at zero stock, snapshot after another request and conflict; invalid shape/quantity; safe overflow/stock; own-SKU and exact whitespace identity. The candidate therefore meets this development oracle on initial attempt. No remediation selected. The same oracle against the separately disposable mutant observed **5 pass / 1 fail, rc1**, specifically canonical idempotent replay expected original success but got INSUFFICIENT; the other controls passed. A bytes remained unchanged. This sensitivity check shows the passing candidate is not simply certified by a weak replay test; it does not establish exhaustive correctness.

**Assigned 1, independently accepted A 1, observed A failures 0, unreviewed B/C lifecycle not executed.** Raw count is descriptive for one development instance. Actual host model, reasoning effort, equivalent paired exposure, deployment behavior and causal lift remain UNKNOWN. Distinct internal review/remediation cycles, B residuals and external-style escapes were not measured. No held-out grades were observed or used for treatment selection.

## Historical calibration and prevention decisions

The [v2.9 review effectiveness validation](v2-9-review-effectiveness.md) records PR #100 seven remediation rounds, and #101 ten including findings after an XL/CRITICAL reported PASS. Its fewer-round offline replay is explicitly simulated. [Audit remediation](v2-9-audit-remediation.md) #4 documents an actual sibling git-config parser fix involving quote/continuation/comment handling in `src/git.rs` (e.g. existing unit witness `git::tests::pr101r10_inline_comment_backslash_does_not_continue_a_value`). Earlier practical prevention hypothesis: inspect the same parser state machine and orthogonal comment/quote/continuation cases, not only the original malformed value. The exact historical report and selector were read; **not rerun in T006**, not assigned a new A/B discovery phase, and not counted as a current defect. [Quality evaluation](v2-9-6-quality-evaluation.md) preserves the actual historical taxonomy and classification limitations.

| Reproduced development pattern | Existing canonical prevention/gate | Decision |
| --- | --- | --- |
| P05 missing freshness on sibling rejection; subsequent same-ID success regression | [Shared Build Method](../../skills/engineering/problem-solving/references/build-method.md) §2 must-change / must-remain, caller and state-owner inspection, alternate entrypoints; §4 rerun failing + smallest related control set. [Test Quality](../../skills/engineering/testing-strategy/references/test-quality.md) §3 explicitly includes A->B->A late error and stale success. [Implementation Convergence](../../skills/engineering/problem-solving/references/implementation-convergence.md) §2 points 2, 4, 6 and 7 protect prior outcomes, failure paths and equivalent writers. | KEEP existing guidance and existing public regression witnesses; no uncovered canonical rule demonstrated. |
| P08 missing rollback and subsequent retry-order regression | Build Method §2 preserves retries, error handling, lifecycle and atomic behavior; Test Quality §3 explicitly includes rollback after partial write and replay-at-zero versus distinct-new-key rejection; Implementation Convergence §2 points 2, 4, 6 and 7 preserve behavior and inspect siblings. | KEEP existing guidance and exact public controls. |
| Unrelated benign scope drift with green focused suite | Build Method §2 avoid unrelated cleanup, §4 compare cumulative owned diff; Implementation Convergence §1 classifies UNREQUESTED separately, §2 points 8–10 prevent extra abstraction, stray mutation and delivery drift. Existing authorization and native ownership checks are distinct from test outcomes. | KEEP existing scope mechanism; scope control independently detects drift, no new rule required. |

**T006 decision:** public evidence reproduces modeled original defect and repair-regression patterns and demonstrates why first-pass bug prevention needs explicit preserved behavior, affected/sibling paths, failure/retry ordering and diff scope. It does not reproduce a material gap in current canonical spec/build/test guidance: the exact safeguards already exist. No additional skill, checklist, reviewer, test framework, blanket rule or runtime guard is justified by these controls. No new production fix to promote before T011. The single fresh public-development implementation attempt above passed the independent prewritten oracle before review and its mutation sensitivity control. It demonstrates one observable A success, not a measured rate improvement or evidence of a missing rule. No additional treatment is justified by that one case. Preserve held-out embargo, run T011's mandated matched attempt only under its preregistered protocol; if later development evidence establishes a material first-pass gap, open only the smallest independently reviewed plan promotion and recheck before confirmation on fresh holdouts. Actual B residuals, escaped defects, first-pass acceptance and total review-cycle changes remain UNKNOWN here. A current deterministic replay PASS neither proves host activation nor release readiness.

## Identity, verification and scope

Frozen Git blob identities at integrated `12ae0bb36ed4f97e1ce02b98a62f0104c5eed4ba`:

| Public file relative to `tests/fixtures/v292/` | Git blob SHA |
| --- | --- |
| paired-pilot/grader/grade.mjs | `33fe56682a4f2811c23be94a255513e2230bbfba` |
| ui-selector-race/selector.mjs | `5f5a72b4a8586dfa42570e211b3674b9116eb489` |
| ui-selector-race/selector.test.mjs | `1351e2b005ec1687468b2cbe35cc71b41d8b4ebc` |
| sqlite-order-tx/inventory.mjs | `a1a7b711ab0d4435d68a51ee12ff46c210f14c96` |
| sqlite-order-tx/inventory.test.mjs | `728815ba384c2972c5ec9b960d24b263c3655637` |

Native published-artifact-matching b3 2.9.5 (SHA-256 `086909d582e2e98f986ef08aa9d70d8fa7caef84181935e3af4d9f868aaf300c`), B3_HOME T006 worktree: `b3 context measure --strict` rc0, always-on exactly 13,567 B, zero warnings. Static bytes only, runtime token count UNKNOWN. No full Rust test suite, hosted CI, full live-host workflow invocation or external paid call executed. Only this report is intended for the T006 PR. Parent owns independent review, native exact-candidate proof and integration.
