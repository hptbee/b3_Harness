# v2.9.7 master plan — Root Cause & Recurrence Prevention
- plan_id: v297-daily-workflows
- version: 17
- source: [Roadmap #155](https://github.com/hptbee/b3_Harness/pull/155) at `ba01640f920a6105a583ca28a331fd591fb74796`

## Scope

Start on `release/v2.9.7`. The [v2.9.6 tag](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.6) points to `ed2bd43cf9afd6362ae8137a12b6cb692a9c6b78`. Use the post-roadmap commit above as the development baseline. Pin the actual revision for every comparison.

The first field check asks whether a fix that looks correct in the edited module breaks an unchanged consumer. See the [worked example](#public-control-for-unchanged-consumers) below. Its outcome is public calibration data. The [v2.9.6 pilot](v2-9-6-pilot-results.md) left real first-pass quality, review rounds and cost unresolved.

| Work | Tasks | Decision |
| --- | --- | --- |
| Baseline | T001 | Freeze inputs, test selection and the expected results before changing behavior. |
| Five daily priorities | T002–T006 | Find code, identify affected tests, isolate unrelated edits, review fixes and explain failures. |
| Focused checks | T007–T008 | Evaluate Vitest evidence and reproduce the Windows resume-packet issue. |
| Recurrence and integration | T009–T011 | Replay confirmed defects, audit shared boundaries and exercise the integrated workflow. |
| Candidate | T012–T013 | Prepare the version, verify the frozen candidate and leave one cumulative PR for review. |

## Original requirements
- REQ1: P0 Code Navigation. Trace a symbol to its definition, callers and tests with uncertainty visible.
- REQ2: P0 Change Impact & Test Selection. Include affected consumers outside the diff and explain test choices.
- REQ3: P0 Diff Hygiene. Identify incidental changes without discarding work.
- REQ4: P0 Delta Review. Identify what a fix invalidates while retaining mandatory review.
- REQ5: P0 Verification Diagnostics. Explain prior evidence, runner failures and required reruns.
- REQ6: P1 Regression Replay. Reproduce, fix and retest confirmed causes across related entry points.
- REQ7: Complete the [integrated audit](../../docs/roadmap.md#full-audit-and-real-world-validation) and prepare a revision-bound candidate, including maintenance equivalence and cross-component integration.
- REQ8: Exercise authorization freshness for material changes, exact operation/revision and governance/editorial boundaries while preserving harmless-change reuse.

- REQ9: P0 First-pass defect prevention; intent-first activation and bounded counterexamples before consequential Build.
- REQ10: P0 Impact closure; actual consumer identity, re-exports/dynamic uncertainty, native advisory symbol recognition and test widening.
- REQ11: P0 Semantic sibling remediation; root/invariant, valid lookalikes, unowned escalation.
- REQ12: P0 Frozen independent discovery and root-deduplicated dependency-ordered remediation.
- REQ13: P0 Original, applicable preservation and sibling witnesses before accepting consequential fixes.
- REQ14: P1 Risk-triggered strongest realistic counterexample through existing reviewer/specialists; preserve low-risk fast paths.
- REQ15: P0 Preregister and compare exact pre-extension/integrated evidence; L1 presence, L2 activation, L3 execution, L4 effectiveness separately.
- REQ16: P0 Adaptive Review Budget for Verified Scope Growth: deterministic, explicit native recalculation of the absolute standard review ceiling for eligible material scope growth; preserve historical accounting, lineage, findings, blockers, receipt obligations, independence, exhaustion and all unrelated authorization gates.
- REQ17: P0 Platform-aware release validation; Windows/Linux native mandatory, macOS required on applicable distribution, material platform impact or stronger contract, unresolved applicability blocks and optional NOT_VERIFIED never means PASS.

## Exclusions

Keep the 14 existing slash commands, existing roles, thin adapters, zero new Cargo dependencies and current default context budget. Avoid automatic cleanup, mandatory external installations, persistent telemetry and a separate finding database. Leave readiness aggregation and profiling to v2.9.8, [OBS-01/02](v2-9-9-review-observations.md) and instruction audits to v2.9.9, and migration qualification to v3.0. Preserve the historical replay contract. GitHub Actions remain DEFERRED_BY_OWNER; do not install or invoke prohibited host CLIs. No merge to main, release, tag or publication follows from this plan.

## Invariants
- INV1: Keep ownership, permissions, worktree isolation, exact-head checks, review independence, evidence freshness and existing verification requirements intact.
- INV2: Record missing, inconclusive or stale evidence explicitly. Never infer success from a zero exit alone, a skipped case or an unavailable host.
- INV3: Prefer project and host capabilities. Prove any gap before extending a guard. Preserve default context and existing CLI and receipt compatibility.

## Technical context
- canonical_checks: b3 context measure --strict

Run `b3 guard plan-check --plan-path research/validation/v2-9-7-master-plan.md` on the integrated revision before dispatch and after each plan revision. Validate eligibility against actual integrated task and verified-output evidence; use baseline-plan contract comparison and targeted invalidation on revisions. Use the exact released v2.9.6 binary while source is unchanged, then candidate-built binaries. Pin Rust 1.100.0 and locked offline checks; MSRV 1.75 for its gates. The first task on a fresh run is T001. Each primary command below is one check. The behavioral cases in the acceptance criteria also require evidence. For Rust filters, require nonzero selection of the intended test. Run `git diff --check`, native strict context and applicable guards at each integration; independently require always_on_total <= 13,567 B and zero warnings, not just the wider strict threshold.

## Size and split check
- estimate: L
- risk: HIGH
- warning: split

## Extension scope and execution decisions (owner amendment)

Original draft 9e59d8fa287fbee0d84125ec76a697a397a460bb and main ba01640f920a6105a583ca28a331fd591fb74796 remain historical. Freeze actual clean pre-extension commit/tree after previous ledger and live IDE policy increment, before T014-T019 changes. Distinguish released v2.9.6 ed2bd43cf9afd6362ae8137a12b6cb692a9c6b78, original draft, pre-extension, each intermediate and final candidate/main/merge preview. T021 is T020-A preregistration; T020 is T020-B integrated comparison; both native tasks. Reopen T013 only after extensions. Preserve T001–T012 evidence and existing INV1–INV3; no private product access.

Require separate L1 presence, L2 activation (source vs observed), L3 execution (actual selected action vs fixture), L4 effectiveness (what discrimination or matched behavior proves). Dispositions IMPLEMENTED, KEEP_VERIFIED, KEEP_WITH_LIMITATIONS, ACTIVATION_GAP, EXECUTION_GAP, EFFECTIVENESS_UNKNOWN, BEHAVIOR_UNVERIFIED, DEFER_WITH_EVIDENCE, BLOCKED. Presence, static contracts and known-answer controls alone do not establish causal quality or review-round gains. Do not force changes to avoid KEEP; preserve correct/alternate/legitimate controls, missing attempts and denominators by task and unique root.

One writer per path. After T021, parallel T014/T015/T016 disjoint; T017 follows T014/T016 for shared eval/semantic handoff; T018 follows T017, T019 follows T018/T015 to serialize review-quality. Parent verifies exact scope, integrates eligible intermediate PRs only into release/v2.9.7, independently cross-reviews each increment and uses only scoped rollback (never user work or ledger history). Keep 14 commands, zero dependencies, Rust1.75, 13,567 B always-on, per-file caps; no new roles/global schemas/telemetry/parser or universal extra review turns. Live IDE OPTIONAL/DEFERRED_BY_OWNER/NOT_VERIFIED, no live runs; macOS mandatory, Actions deferred. No final merge/tag/release/publication.


## Governance and platform extension (owner amendment, v16)

Owner authorizes T022/T023 and reopens T013 against the exact final candidate. Freeze actual pre-v16 state; previously reviewed HEAD f2601fd31d390322fee367b9de7db64341f0dc98 and main ba01640f920a6105a583ca28a331fd591fb74796 remain historical until reverified. Preserve accepted T001-T012 and T014-T021 task contracts, outcomes, prior pilot limitations and historical evidence. This section extends scope and ownership without changing their global requirement/invariant contracts. T022 is P0 HIGH/CRITICAL governance-sensitive; T023 is P0 HIGH release-policy-sensitive. Both can investigate independently after T012/T020; Parent serializes shared edits, integration, real ledger changes and immutable final evidence. Each task records exact source/behavior assessment, RED/GREEN where applicable, independent review, actual counts, hashes, limitations, and rollback by scoped revert only; no ledger reset or unrelated user work. Recheck native plan graph and strict context before dispatch, after plan revisions and after integration.

Historical v16 decision: T022 implemented only a read-only proposal and considered separate trusted human authorization necessary for application. Its report, previous partial disposition, historical ledger identities and test outcomes remain evidence of that revision. T023 policy acceptance remains unchanged: Windows/Linux mandatory, macOS conditional on distribution, material platform impact, or stronger applicable contract; unresolved applicability blocks. Representative IDE and hosted Actions remain deferred. The earlier unconditional macOS and fixed-cap provisions (v9-v15, including T013 AC5-AC7) are historical.

## Adaptive Review Budget revision (explicit owner amendment, v17)

On 2026-12-29 the owner explicitly superseded the per-amendment authenticated-human requirement with deterministic native eligibility for verified material scope growth. No owner signing, enrollment, external approval service, comment/token-based authorization, general authorization framework, or self-declared approval flag. All unrelated authorization, ownership, review independence, merge, publication and verification gates remain. Keep T022, T023, T013 and the other twenty existing task identities. Freeze actual current candidate, upstream base, merge base, tree and effective preview; historical proposal at 919cbed against ba01640 is not current authority, and latest main includes maintenance PR #179. Preserve historical ledger and accepted task evidence. Reopen T022 and dependent T013 only; T023's accepted policy is unchanged. Parent owns integration and actual native ledger transition, workers do not mutate campaign capacity. One writer per shared path; use disposable native controls and independent accounting, architecture and workflow cross-review first. Scope-only rollback of code/docs is allowed; never reset or regress accounting or discard archived transitions. Plan-check with baseline fingerprints and actual integrated evidence before dispatch, after revisions and integration. Preserve zero dependencies, Rust1.75, 14 commands, 13,567 B always-on and per-file budgets, no second main-targeted PR, merge, tag, publication, release, hosted Actions or v2.9.8 work.

Owner decision specific to v2.9.7 local readiness: MACOS_NATIVE=NOT_VERIFIED; MACOS_EXECUTION=DEFERRED_BY_OWNER; EXCEPTION_SCOPE=v2.9.7 ONLY. The owner has no macOS device. Preserve material common filesystem applicability and any stronger independently enforced publication requirement; do not infer risk absence or native PASS, remove CI matrix coverage, or modify future/general T023 policy. Local missing macOS execution alone is not an active owner-readiness blocker for this version. Final T013 reassesses platform effects and records these distinct statuses. This exception and revised T022 transition supersede only the conflicting historical T013 AC3/AC5-AC7 and v16 AC12 provisions, never the other evidence, security or verification requirements.


## Tasks

### T001
- depends_on: []
- scope: research/validation/v2-9-7-baseline.md
- read_only_deps: docs/roadmap.md, research/validation/v2-9-7-master-plan.md, research/validation/v2-9-6-pilot-results.md, scripts/README.md
- reqs: REQ1, REQ2, REQ3, REQ4, REQ5, REQ6, REQ7, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Freeze the comparison. Record the clean base, tools, host capabilities, context bytes, existing guard output and independently specified expectations for each P0 case. Run the four variants below and preserve actual selected cases and exit codes. Before implementation freeze P0 control matrices for navigation, hygiene (legitimate/incidental/pre-existing dirty/API/generated/lock/line-ending), delta (initial/fix/sibling/base/unrelated), and diagnostics (matched failure, environmental drift, unknown); expected selection, guard code/reason and valid alternatives. Separate observed baseline from independent expectations and record unavailable tools.
  - AC2: Record the baseline test selection before exposing the expected set to the selector. Add an unrelated same-name function and a dynamic import as separate controls. Measure missed consumers and unnecessary checks separately. Keep public cases outside any blind evaluation.
- verification: b3 context measure --strict

### T002
- depends_on: [T001@integrated]
- scope: workflows/references/context-routing.md, docs/context-routing.md, tests/eval_contracts.rs, research/validation/v2-9-7-t002-navigation.md
- read_only_deps: src/guard/symbol.rs, scripts/README.md, skills/engineering/planning/SKILL.md, skills/engineering/context-engineering/SKILL.md
- reqs: REQ1, INV2, INV3
- acceptance_criteria:
  - AC1: Code Navigation. Use host definition and reference search when available. Trace the shared formatter through the re-export to both consumers and tests. Reject the unrelated namesake using file and symbol identity.
  - AC2: Repeat with only text search. Return compact path and line references, mark unconfirmed matches and distinguish tool unavailability from zero references. Exercise canonical on-demand routing (<=3000 LF bytes); preserve direct-known short circuit, no repeated absent-tool probes or duplicated tables. Extend only a demonstrated routing gap.
- verification: cargo test --locked --test eval_contracts v2_4_adaptive_context_intelligence_contracts -- --exact

### T003
- depends_on: [T002@integrated, T004@integrated]
- scope: src/guard/scope.rs, src/guard/symbol.rs, src/guard/inventory.rs, workflows/references/static-analysis.md, research/validation/v2-9-7-t003-impact.md
- read_only_deps: src/guard/test_proof.rs, docs/context-routing.md, workflows/references/context-routing.md
- reqs: REQ1, REQ2, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Change Impact & Test Selection. Observe actual diff-scope scope/reason, symbol-check dangling/orphan signals and inventory changed-path outputs; these are not semantic selectors. Use host/project runner and registry for selection; record commands/files/cases, uncertainty and actual native signals. Extend only a demonstrated existing-mechanism gap; no general language graph or runner. Show why the unchanged print path and invoice test belong in the selection and the unrelated namesake does not. Run the broken and both valid variants. Also use a matched parseable parenthesized arrow/function declaration positive control: current symbol heuristics may not recognize the frozen unparenthesized arrow; distinguish declaration recognition from dependency coverage.
  - AC2: Exercise shared contracts, dynamic paths and a config edit. Widen uncertain selections or report incomplete coverage; distinguish missing advisory recommendations from false PASS. Keep inventory and diff-scope consistent. Never narrow mandatory full verification or treat a recommendation as execution.
- verification: cargo test --locked --lib guard::inventory::tests::f11_inventory_and_diff_scope_verify_scope_parity_matrix -- --exact

### T004
- depends_on: [T001@integrated]
- scope: src/guard/mechanical.rs, skills/engineering/code-review/references/review-quality.md, research/validation/v2-9-7-t004-hygiene.md
- read_only_deps: src/guard/scope.rs, workflows/references/static-analysis.md
- reqs: REQ3, INV1, INV3
- acceptance_criteria:
  - AC1: Diff Hygiene. In disposable copies compare an intentional edit with mixed formatting, LF/CRLF drift, generated output, unexpected API edits and lockfile churn. Identify affected paths and the reason for each warning.
  - AC2: Include legitimate lockfile and generated changes and pre-existing dirty work. Compare index and worktree before and after inspection. Preserve user bytes and existing blocking checks. A heuristic alone cannot authorize a revert or new blocker. Git whitespace comparisons are diagnostic, not semantic proof; preserve MECHANICAL_OK/ADVISORY/FINDINGS and allowed/protected-path intent.
- verification: cargo test --locked --lib guard::mechanical::tests::batch_matches_git_pathspec_for_case_rename_dir_transition_and_submodule -- --exact

### T005
- depends_on: [T003@integrated]
- scope: src/guard/ledger.rs, tests/review_convergence_acceptance.rs, review-loop/convergence.md, research/validation/v2-9-7-t005-delta.md
- read_only_deps: src/guard/inventory.rs, src/guard/scope.rs, review-loop/strategy.md
- reqs: REQ2, REQ4, INV1, INV2
- acceptance_criteria:
  - AC1: Delta Review. Compare the full initial review with a fix, a changed base and an unrelated edit. Reconcile open findings, affected callers, stale units and required rechecks using the previous SHA and current ledger.
  - AC2: Demonstrate the sibling regression and a clean correction. Preserve cumulative coverage, independent specialist and final checks, stale evidence rejection and charge accounting. No cap reset or blanket approval reuse.
- verification: cargo test --locked --test review_convergence_acceptance v295_ledger_full_scope_hash_parity_and_stale_controls -- --exact

### T006
- depends_on: [T001@integrated]
- scope: src/guard/verify.rs, skills/engineering/verification/SKILL.md, research/validation/v2-9-7-t006-diagnostics.md
- read_only_deps: src/guard/test_proof.rs, src/guard/runs.rs
- reqs: REQ5, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Verification Diagnostics. Compare base and candidate with the same command, scope and environment. Distinguish new failures, existing failures, environment differences and unresolved causes. Reproduce each classification and retain raw evidence outside the tree.
  - AC2: Change one input at a time across command, source, manifest and environment. Explain reuse rejection and the affected rerun. Check an unchanged valid receipt. Keep sensitive values out of summaries and preserve exit and receipt contracts. Use structured native reasons first; no automated cause classifier without a proven gap.
- verification: cargo test --locked --lib guard::verify::tests::ia11_reused_read_paths_freshness_enforced_across_consumers -- --exact

### T007
- depends_on: [T006@integrated]
- scope: research/validation/v2-9-7-vitest-evidence.md
- read_only_deps: src/guard/test_proof.rs, src/guard/verify.rs, skills/engineering/verification/SKILL.md
- reqs: REQ2, REQ5, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Test an optional project-side conversion of actual Vitest JSON to b3-test-results-v1 in isolation. Compare file, suite, test, status and run provenance. Preserve existing Node support. Record runner version and input and output identity.
  - AC2: Use equal names across suites, duplicate identities, stale and malformed reports, skipped, TODO, zero-selected and failed cases. Require a valid alternate pass. With no real runner, report the gap. Promote an adapter only after proving a gap and adding a scoped implementation task.
- verification: cargo test --locked --lib guard::test_proof::tests::node_test_events_rejects_all_negative_controls_and_allows_unrelated_skip -- --exact

### T008
- depends_on: [T006@integrated]
- scope: research/validation/v2-9-7-packet-portability.md, tests/run_intelligence.rs
- read_only_deps: src/guard/packets.rs, src/guard/runs.rs
- reqs: REQ5, REQ6, INV1, INV2
- acceptance_criteria:
  - AC1: Locate the exact failing Windows resume-packet assertion from PR #148 by test identity and diagnostic. Run the exact s41 integration selector below at short, ordinary and long temporary roots on frozen baseline/current candidate. Supplement with exact lib helper `guard::runs::tests::packet_helpers_dedup_trim_and_measure_fixed_point`; helper alone cannot prove reproduction. Use process-local TEMP/TMP for unique roots and record canonical actual path lengths (not assumed input lengths), packet bytes, trimming order and exit codes.
  - AC2: Separate expected optional excerpt trimming from lost required fields. Do not raise the budget, hide the failure with a shorter root or assume a fixture fix changes runtime behavior. The exact historical fixture assertion was reproduced at ordinary and long Windows roots after a short-root pass: the adaptive packet explicitly trimmed the optional T002 log excerpt while retaining required failed/unproven evidence. A separate raw-log witness confirmed the original shell command uses `&&`, rejected by Windows PowerShell 5 before executing the intended marker. Authorize only the s41 fixture correction in tests/run_intelligence.rs: make both s41 marker/padding failure commands portable and require the exact emitted marker line (not its presence in a parser error), a deterministic bounded optional-log trimming witness, actual marker in untrimmed collection, and adaptive marker or explicit omission metadata bound to retained source-log and required failure evidence; preserve budget, order, all earlier assertions and native runtime bytes. Rerun exact original failing case and short/ordinary/long valid controls before closure. Any runtime gap requires separate reproduced evidence and plan scope review.
- verification: cargo test --locked --test run_intelligence s41_v27_resume_recovery_trimming_priority_decisions_unindexed_findings_and_parity -- --exact

### T009
- depends_on: [T005@integrated, T007@integrated, T008@integrated]
- scope: skills/engineering/debugging/SKILL.md, research/validation/v2-9-7-regression-replay.md
- read_only_deps: review-loop/convergence.md, research/validation/v2-9-7-packet-portability.md, research/validation/v2-9-7-vitest-evidence.md, docs/system-lifecycle.md
- reqs: REQ4, REQ5, REQ6, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Regression Replay. Match confirmed findings by violated invariant, trigger and cause. Distinguish duplicate reports, incomplete fixes and regressions after a verified fix. Check sibling paths immediately for severe defects or at the second independent occurrence. Prefer an authoritative implementation or observable existing guard; product fixes stay scoped and generalized lesson promotion requires owner approval under the existing lifecycle.
  - AC2: Link the original failing revision, repaired revision and valid alternative to actual results. Reject a failure from the wrong assertion. Report counts only when comparable opportunities are unknown. Use scoped mutation probes only for disputed test sensitivity.
- verification: node --test tests/fixtures/v292/paired-pilot/grader/review.test.mjs

### T010
- depends_on: [T009@integrated]
- scope: research/validation/v2-9-7-integrated-audit.md
- read_only_deps: src/guard, src/config.rs, review-loop, workflows/references, tests/reliability, tests/run_intelligence.rs, tests/merge_policy_security.rs, tests/eval_contracts.rs, docs/roadmap.md, research/validation/v2-9-6-maintenance-evidence.md, research/validation/v2-9-6-cache-evidence.md, research/validation/v2-9-6-release-readiness.md
- reqs: REQ2, REQ4, REQ5, REQ6, REQ7, REQ8, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Audit the integrated changes since v2.9.1. Cover parsing and serialization, state transitions, stale identities, ledger recovery, retry and concurrency, worktree ownership, partial failures, changed PR head and merge policy. Exercise an interrupted resume and a harmless metadata change.
  - AC2: Exercise a bounded matrix across APIs, FE/BE, services, shared libraries, events and data: serialization/nullability/DTO, error/status drift, misleading mocks, missing wiring, unchanged consumers, incompatible concurrent contract revisions, stale/incomplete shared evidence and rollback. Include valid alternatives, trace actual outcomes and reuse Build convergence and cross-unit review.
  - AC3: Inventory actual completed v2.9.6 maintenance; compare relevant behavioral equivalence, cross-module integration, state/serialization, concurrency/recovery, evidence freshness, authorization/review and regression/performance risk. Preserve C06/C07 KEEP/DEFER and rejected cache prototypes; no refactor quota or reruns of rejected prototypes.
  - AC4: Authorization freshness: exercise material replan/scope expansion, newly destructive actions, wrong operation/revision, changed PR head, interrupted governance, revised research/editorial content in disposable provider-free fixtures. Distinguish user authorization, human approval, independent review, verification evidence, PR mutation, merge and editorial authority; reject stale decisions and preserve harmless-change reuse. Reuse native run/merge/research gates; no new subsystem without reproduction. Resolve release blockers and rerun affected checks on integrated head.
- verification: cargo test --locked --test merge_policy_security post_merge_integrity_github_and_local -- --exact

### T011
- depends_on: [T010@integrated]
- scope: research/validation/v2-9-7-field-results.md
- read_only_deps: docs/evaluation.md, docs/roadmap.md, research/validation/v2-9-7-baseline.md, research/validation/v2-9-7-integrated-audit.md
- reqs: REQ1, REQ2, REQ3, REQ4, REQ5, REQ6, REQ7, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Repeat the frozen controls and exercise representative multi-module UI, API and recovery work. Compare selections, missed consumers, escaped defects, corrective reviews and redundant checks. Record host/platform coverage separately for Cursor, Codex, Claude Code and Antigravity, including required/optional/unavailable for documented support scope and actual version. No private repository or unauthorized CLI.
  - AC2: Distinguish live execution, local replay and adapter checks. For a blind comparison first prove isolation across all worker tools. Leave unavailable data UNKNOWN/NOT_VERIFIED; exclude public controls from blind estimates. Missing required live/platform evidence for documented support blocks readiness; final PR draft, not PASS. Optional roadmap hypotheses (first-pass >=85%; pre-review defects -50%, high/critical -70%, missed requirements -70%, missed edges -60%, review/fix tokens -40%, total tokens -30%, small LOW elapsed overhead <5%) are not gates or results: report paired denominators and uncertainty/UNKNOWN per docs/evaluation.md. Record KEEP/revert decisions.
- verification: cargo test --locked --test eval_contracts commands_and_command_skills_canonical_contracts -- --exact

### T012
- depends_on: [T011@integrated]
- scope: Cargo.toml, Cargo.lock, CHANGELOG.md
- read_only_deps: research/validation/v2-9-7-field-results.md, docs/roadmap.md
- reqs: REQ7, INV1, INV3
- acceptance_criteria:
  - AC1: Prepare version 2.9.7 and an undated Unreleased entry covering only integrated changes. Preserve dependency count, MSRV, prior history and packaging contracts.
  - AC2: Confirm locked metadata and the built binary version. List missing platform evidence. Leave published release links and artifacts untouched.
- verification: cargo metadata --locked --no-deps --format-version 1

### T021
- depends_on: [T012@integrated]
- scope: research/validation/v2-9-7-extension-pilot-prereg.md
- read_only_deps: research/validation/v2-9-7-master-plan.md, research/validation/v2-9-7-baseline.md, research/validation/v2-9-7-t003-impact.md, research/validation/v2-9-7-t005-delta.md, research/validation/v2-9-7-field-results.md, research/validation/v2-9-6-pilot-results.md, tests/fixtures/v292/paired-pilot/README.md
- reqs: REQ15, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Before implementation freeze clean pre-extension commit/tree including previous ledger/policy, environment, exact inputs and 12 categories: async race, stale, zero/missing, transaction, retry, authorization, wire contract, unchanged consumer, shared utility, cache, incomplete fix, duplicate finding roots. Preregister comparable scope/budgets/order/pairs/denominators, bad/reference/alternate/legitimate controls, staged preservation/siblings where applicable, missing attempts. Run actual baseline grader/P05/P08; manifest-only distinct.
  - AC2: Separate deterministic discrimination, workflow activation, implementation quality, independent reviewer detection, remediation and full convergence. Verify isolation across all tools before any blind exposure; otherwise blind BLOCKED/UNKNOWN and strongest feasible public/nonblind independent control. No answer disclosure to treatment, paid calls or fake metrics.
- verification: node tests/fixtures/v292/paired-pilot/grader/grade.mjs

### T014
- depends_on: [T021@integrated]
- scope: skills/engineering/problem-solving/SKILL.md, skills/engineering/problem-solving/references/build-method.md, workflows/feature-implementation.md, tests/eval_contracts.rs, tests/fixtures/v297/first-pass-cache.test.mjs, research/validation/v2-9-7-t014-first-pass.md
- read_only_deps: workflows/ship.md, skills/engineering/planning/SKILL.md, skills/engineering/testing-strategy/SKILL.md, commands/b3-implement.md
- reqs: REQ9, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Trace actual planning/decomposition/testing and Build activation on standalone/delegated/packetized paths, intent/risk promotion. Repair demonstrated route/handoff gaps using existing references. Consequential or packetized work identifies bounded 1–3 realistic counterexamples before edit to influence implementation/test choice; no reasoning transcript/universal checklist. Preserve genuine XS/S LOW, per-file/default budgets.
  - AC2: Actual public deferred-promise cache witness: narrow/known-bad stale in-flight or failed-refresh retry, reference and alternate legitimate pass, unaffected scope and normal control, no sleeps. Exact Node counts/negative sensitivity, native structural selector, L1–L4; do not infer model quality lift.
- verification: cargo test --offline --locked --test eval_contracts v297_first_pass_intent_promotion_and_counterexample_binding -- --exact

### T015
- depends_on: [T021@integrated]
- scope: src/guard/symbol.rs, tests/guard_security_and_behavior.rs, workflows/references/static-analysis.md, research/validation/v2-9-7-t015-impact-closure.md
- read_only_deps: research/validation/v2-9-7-t002-navigation.md, research/validation/v2-9-7-t003-impact.md, workflows/references/context-routing.md, src/guard/scope.rs, src/guard/inventory.rs
- reqs: REQ10, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Reproduce JS/TS native form observations: exported/local parenthesized/plain, single-letter/_/$, async modifier/parameter/no-space, multiline, typed/generic, non-arrow, comments/strings, namesake, re-export and dynamic. If proven, extend bounded existing lexical parser for plain/async supported single-line declarations; preserve existing supported forms, reject obvious inline false matches, document unsupported multiline/TS and preexisting block-comment/template ambiguity, no general parser or semantic claim.
  - AC2: Reproduce historical formatter narrow-only green but unchanged invoice/re-export/direct/dynamic consumer broken and unrelated same-name SYMBOL_OK false closure. Strengthen existing on-demand module/path identity and affected behavior VERIFIED, UNAFFECTED_WITH_REASON, UNRESOLVED; full if closure unproved, localized LOW remains narrow. New exact selector and existing no-lint, quoted/Unicode/special paths; report actual L1–L4.
- verification: cargo test --offline --locked --test guard_security_and_behavior t015_symbol_arrow_forms_preserve_advisory_consumer_scope -- --exact

### T016
- depends_on: [T021@integrated]
- scope: skills/engineering/code-review/references/review-quality.md, agents/b3-fixer.md, skills/engineering/debugging/SKILL.md, tests/fixtures/v297/root-cause-siblings.test.mjs, research/validation/v2-9-7-t016-root-siblings.md
- read_only_deps: review-loop/convergence.md, review-loop/strategy.md, skills/engineering/pr-feedback/SKILL.md, workflows/research-ship.md, workflows/ship.md
- reqs: REQ11, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Trace named remediation entrypoints and actual #149/#151/#152/#153 merged history; distinguish related invariants vs independent/new mechanisms; no hindsight agent claims. Keep nine-surface guidance; if gap proven strengthen semantic sibling disposition with invariant/root/trigger, confirmed in-scope, proven valid lookalike, unresolved/unowned to Parent; no blanket replace by spelling or uncontrolled scope. Preserve reviewer read-only and budgets.
  - AC2: Public zero/falsy witness baseline, root-only residual, blanket replacement breaks legitimately prohibited zero, semantic correction and alternate pass; valid controls plus unowned escalation. Execute Node controls and structural route assertions, L1–L4 not causal.
- verification: node --test tests/fixtures/v297/root-cause-siblings.test.mjs

### T017
- depends_on: [T021@integrated, T014@integrated, T016@integrated]
- scope: review-loop/convergence.md, review-loop/hierarchical.md, review-loop/strategy.md, tests/eval_contracts.rs, tests/fixtures/v297/review-consolidation.test.mjs, research/validation/v2-9-7-t017-consolidation.md
- read_only_deps: agents/b3-reviewer.md, agents/b3-fixer.md, skills/engineering/code-review/references/review-quality.md, src/guard/ledger.rs, src/guard/wave.rs
- reqs: REQ12, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Prove shared mutable candidate danger when one L2 fixes before cohort SHARED_READ_ONLY finishes. Disjoint writers do not prove stable reader refs. Require frozen exact cohort complete applicable discovery before shared edit, critical immediate report/abort unfinished scope INCOMPLETE; isolated immutable work only with proof. Existing dedup retains IDs/evidence/locations, same symptoms/different roots, siblings, independent/prerequisite-ordered batches and optional/legitimate cases. Preserve risk specialists/low-risk single review/budgets, link native explicit reconcile. Strategy ≤5200 B.
  - AC2: Public multi-defect/duplicate/sibling/dependent/legitimate/optional control, frozen cohort and actual consolidation preserve locations and root count, reject premature shared writes/lost facts/conflicts. Actual Node plus static contract; L1–L4, no review-round claim.
- verification: node --test tests/fixtures/v297/review-consolidation.test.mjs

### T018
- depends_on: [T017@integrated]
- scope: skills/engineering/code-review/references/review-quality.md, skills/engineering/verification/SKILL.md, agents/b3-fixer.md, tests/fixtures/v297/preservation-witness.test.mjs, research/validation/v2-9-7-t018-preservation.md
- read_only_deps: review-loop/convergence.md, review-loop/strategy.md, research/validation/v2-9-7-t005-delta.md, research/validation/v2-9-7-regression-replay.md
- reqs: REQ13, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Close demonstrated acceptance activation gap with original/preservation/sibling applicable witness binding via canonical review-quality and verification, exact candidate evidence per finding; missing required witness FIXED/UNVERIFIED, not VERIFIED; no universal three tests, preserve existing receipts/independence and caps. Fixer producer must honor the same witness/status rule even when explicit verify_cmd or reuse skips the verification skill; no generic green upgrade.
  - AC2: Actual stage0 original fails/preservation yes, stage1 original-only green but prior valid/sibling red, stage2 all pass plus alternate. Existing native required-case receipt controls where feasible reject declared all when narrow original only. Node actual case identities, RED/GREEN, structural source and L1–L4; preserve historical replay.
- verification: node --test tests/fixtures/v297/preservation-witness.test.mjs

### T019
- depends_on: [T018@integrated, T015@integrated]
- scope: agents/b3-reviewer.md, skills/engineering/code-review/SKILL.md, skills/engineering/code-review/references/review-quality.md, tests/fixtures/v297/adversarial-review.test.mjs, research/validation/v2-9-7-t019-adversarial.md
- read_only_deps: src/guard/scope.rs, review-loop/strategy.md, review-loop/convergence.md, agents/b3-security-reviewer.md
- reqs: REQ14, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Trace standalone/dispatched review activation and native risk guidance, repair proven material/triggered strongest plausible counterexample gap via existing role/shared P2/P3, bounded evidence and speculation separate. Preserve required specialists/full review, genuine low-risk fast path; no universal role/round/cost.
  - AC2: Synthetic state change after initial admission control (no actual provider/target) snapshot-only happy path pass but counterexample red, correct current-state and epoch-bound alternates pass; benign low-risk control. Exact public outcomes and activation L1–L4, no runtime-security or causal claims. Fresh independent reviewer designs extra control beyond author.
- verification: node --test tests/fixtures/v297/adversarial-review.test.mjs

### T020
- depends_on: [T021@integrated, T014@integrated, T015@integrated, T016@integrated, T017@integrated, T018@integrated, T019@integrated]
- scope: research/validation/v2-9-7-extension-pilot-results.md
- read_only_deps: research/validation/v2-9-7-extension-pilot-prereg.md, research/validation/v2-9-7-t014-first-pass.md, research/validation/v2-9-7-t015-impact-closure.md, research/validation/v2-9-7-t016-root-siblings.md, research/validation/v2-9-7-t017-consolidation.md, research/validation/v2-9-7-t018-preservation.md, research/validation/v2-9-7-t019-adversarial.md
- reqs: REQ15, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Replay preregistered public corpus on exact frozen arms, comparable budgets/order, missing/incomplete, correct/alternate/legitimate controls, selected/passed/failed/skipped, unique roots/residuals. Repeat affected after remediation, retain historical attempts. Actual historical grader and P05/P08 vs manifest-only.
  - AC2: Feasible fresh independent nonblind paired worker proxy with comparable tasks, pre-review artifacts and independent grader, no answer exposure; blind only if tool-wide isolation proven otherwise UNKNOWN. Distinguish six experiment types and L1–L4, first-pass/review rounds/quality/recurrence/false positives/regressions/cost/duration per comparable denominator or UNKNOWN. No causal claim from static or known-answer, no paid calls.
- verification: node tests/fixtures/v292/paired-pilot/grader/grade.mjs


### T022
- depends_on: [T012@integrated, T020@integrated]
- scope: src/guard/ledger.rs, src/cli.rs, tests/review_convergence_acceptance.rs, review-loop/spec.md, review-loop/convergence.md, review-loop/hierarchical.md, scripts/README.md, docs/configuration.md, docs/ship-and-review-guide.md, skills/engineering/code-review/references/review-quality.md, CHANGELOG.md, research/validation/v2-9-7-t022-capacity-amendment.md
- read_only_deps: src/guard/inventory.rs, src/guard/merge_policy.rs, src/guard/freshness.rs, workflows/ship.md, workflows/research-ship.md, research/validation/v2-9-7-release-readiness.md
- reqs: REQ16, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Establish exact current candidate, repository/campaign/target/base and effective authoritative native inventory (including current main and clean integration preview), comparable historical committed scope/policy, full lineage, charge arithmetic and minimum outstanding unit/cross/final and specialist obligations; verify shared/Bugbot accounting. Reuse native default calculation as single source: XS/S/M resolved preference; L/XL=12; XXL=max(24,ceil(2.5*max(unit_count,1))+2). Require valid digest-linked historical ledger, current reconciliation and freshness, comparable native inventory under unchanged authoritative classification, genuine increased size or material mandatory-unit growth, higher normal default and insufficient current capacity. Reject ambiguity, policy/base-only/noise changes, consumption, findings, retries, artificial partition, shrink/restoration, exhausted history, explicit reduction, incompatible hard or ambiguous legacy ceilings, and unresolved shared accounting. Compare against prior accepted inventory/ceiling so repeat or restoration cannot compound; only new verified material growth beyond accepted scope with higher default is eligible. Use checked absolute max(current cap,current default), never an additive grant; preserve higher valid cap and disclose any residual deficit. No hardcoded campaign or numeric approvals. Derive cross/final obligations from authoritative effective guidance and validated historical obligations despite N_A metadata, preserving F01 and siblings.
  - AC2: Preserve a read-only proposal with precise candidate/base/history/policy binding and no writes. Implement a distinct explicit native adaptive transition under existing review-ledger lifecycle, no caller-selected cap and no silent increase via update/reconcile/ordinary review. Revalidate eligibility and exact prior bytes under existing lock order immediately before application. Persist atomically with immutable predecessor archive and independently verifiable evidence of comparable scope growth, calculated deterministic ceiling, exact previous/current identity, charge/accounting continuity and actual applied cap. Historical verification must recompute or validate complete transition evidence, narrowly allowing only supported adaptive increases; fail closed on all unsupported lineage/cap changes. No arbitrary cap, reset, direct edit, force, trust in caller assertion or agent approval flag. Parent alone invokes apply after independent implementation review and native disposable validation; no separately authenticated human credential required under the explicit revised policy. Record exact diagnostics for success, unchanged, ineligible, stale and blocked transitions; no partial grant and no rollback to stale accounting.
  - AC3: Preserve byte-identifiable predecessors/archives, passes_used and complete chronological pass log, unresolved findings/blockers, receipt obligations, coverage, unit/specialist/cross/final statuses, required independence, SINGLE_AGENT_LIMIT, shared/Bugbot accounting and sticky EXHAUSTED. Only capacity and related audit evidence change; no implicit refresh, permission/substantive review approval, risk reduction, stale receipt validity, blocker removal, release waiver or gate PASS. Exercise actual native CLI and emitted state, historical validation and check/reconcile/merge-policy, including legacy compatibility, idempotency, concurrent lock ownership and interrupted-operation recovery. Positive controls: legitimate L-to-XXL, XL-to-XXL, same-class XXL material unit growth; exact cap computation; historical charges, unresolved findings, blockers and archives preserved; higher legitimate cap unchanged; actual subsequent review charges and exact-cap completion with real required evidence; unchanged repeated adjustment and recovery. Negative controls: unchanged low budget, repeated failed review, shrink and shrink-restore, artificial partition, unrelated churn, incompatible repo/base/campaign, stale HEAD, policy/classification drift, invalid/missing archive or historical inventory, reduced charges, altered/missing pass-log entry, removed blocker or receipt obligation, prior exhaustion or explicit cap reduction, hard ceiling and ambiguous legacy cap, arbitrary update increase, unsupported descendant increase, invalid numeric/overflow boundary, concurrent/repeated additive adjustment, unresolved shared accounting. Distinguish expected rejection/no-write from genuine failure; retain all old reconciliation/convergence/independence, merge-policy and lifecycle tests, do not weaken assertions or claim unexecuted matrix cases.
  - AC4: Reuse cohesive native eligibility/history/accounting/persistence helpers. Document initialization vs reconciliation vs read-only proposal vs adaptive application vs actual review acceptance; common standalone, review loop, hierarchical, ship, research-ship, resume, recovery and long-running campaign workflow, Parent/worker boundary, eligibility and prohibition, formula/deficit, exhaustion and diagnostics. Avoid duplicate policy implementations and large restructure. Record exact baseline/candidate, native RED/GREEN and counts, hashes, independent correctness/accounting/persistence/concurrency/workflow reviews, resolved findings and limitations in the existing T022 report. Roll back only scoped code/docs before application; after application never regress history/capacity accounting or erase charges. Full reusable implementation acceptance requires all applicable matrix outcomes and independent review; actual campaign application is distinct and deferred to final T013 after synchronization, effective reconciliation and equivalent disposable-copy verification. If actual eligibility fails report exact blocker and continue independent checks; proposal alone is never acceptance or permission to merge.
- verification: cargo test --offline --locked --test review_convergence_acceptance v297_capacity

### T023
- depends_on: [T012@integrated, T020@integrated]
- scope: docs/roadmap.md, docs/ci-architecture.md, docs/system-lifecycle.md, docs/evaluation.md, docs/ship-and-review-guide.md, adapters/README.md, CHANGELOG.md, tests/eval_contracts.rs, research/validation/v2-9-7-field-results.md, research/validation/v2-9-7-integrated-audit.md, research/validation/v2-9-7-extension-pilot-results.md, research/validation/v2-9-7-t023-platform-policy.md
- read_only_deps: docs/configuration.md, research/validation/v2-9-7-release-readiness.md, src/guard/ledger.rs, src/guard/symbol.rs, src/fs.rs, tests/run_intelligence.rs, tests/common/mod.rs, tests/adapters_and_hosts.rs, review-loop/spec.md, .github/workflows, workflows/ship.md, workflows/research-ship.md
- reqs: REQ17, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Perform independent source/behavior-based cumulative platform impact audit against actual main, distinguishing production, tests, documentation, common portable, platform-specific and unsupported/uncertain behavior. Inspect ledger/reconciliation/proposal, atomic operations/locking/persistence, symbol, path/case/executable/temp behavior, S22/S41/S28d, bootstrap/install/rollback and adapters including test-only fixes; audit stronger applicable release contracts and actual distribution/assets. Triggers: macOS binary/package, macOS runtime/filesystem/permissions/path/install/rollback/adapter, material case-sensitivity or executable resolution, confirmed macOS regression, material unproved platform-dependent behavior or explicit stronger contract. Filename/keyword is not proof; material uncertainty unresolved blocks. Reassess at final T013 when actual integrated cumulative diff changes.
  - AC2: Align canonical release policy/consumers: Windows/Linux native always mandatory; macOS conditional with source-backed applicable triggers and stronger contract preserved; optional live IDE remains DEFERRED_BY_OWNER/NOT_VERIFIED; Actions DEFERRED_BY_OWNER. Inspect configured static workflow contracts separately from local readiness; retain useful CI matrices, no hosted activation/trigger/billing inquiry, preserve MSRV, packaging, review, exact evidence, independence and safety gates. Update active documentation/contracts without rewriting historical evidence; no large policy framework for guidance alone.
  - AC3: Independently verify deterministic policy controls for Windows-only prebuilt and portable change, Linux portable source, macOS prebuilt, macOS-specific source, shared platform-sensitive filesystem, material case-sensitivity, macOS installation, confirmed macOS regression, docs-only, test-only, missing Windows, missing Linux, missing optional IDE, missing required macOS, uncertain applicability and contradictory platform claim/assets. Record exact evidence/rationale, matched valid controls and negatives; optional evidence never PASS. If no trigger and resolved, MACOS_REQUIRED=false, MACOS_NATIVE=NOT_VERIFIED, MACOS_DISPOSITION=DEFERRED_WITH_RATIONALE; if required run actual native macOS or retain blocker, and if unresolved retain blocker. T023 policy acceptance does not certify native compatibility. No inference of macOS PASS from Linux/cross-compilation/source audit.
- verification: cargo test --offline --locked --test eval_contracts v297_live_ide_optional_release_policy_preserves_mandatory_gates -- --exact


### T013
- depends_on: [T012@integrated, T014@integrated, T015@integrated, T016@integrated, T017@integrated, T018@integrated, T019@integrated, T020@integrated, T022@integrated, T023@integrated]
- scope: research/validation/v2-9-7-release-readiness.md, docs/ship-and-review-guide.md, research/validation/v2-9-7-integrated-audit.md, research/validation/README.md, adapters/README.md, adapters/codex/README.md, adapters/antigravity/README.md, tests/adapters_and_hosts.rs, tests/run_intelligence.rs, tests/common/mod.rs, tests/fixtures/v292/paired-pilot/grader/review.test.mjs, research/validation/v2-9-7-t004-hygiene.md, tests/guard_security_and_behavior.rs, tests/merge_policy_security.rs, src/guard/symbol.rs, research/validation/v2-9-7-t015-impact-closure.md, src/guard/ledger.rs, src/cli.rs, tests/review_convergence_acceptance.rs, tests/eval_contracts.rs, review-loop/spec.md, review-loop/convergence.md, review-loop/hierarchical.md, scripts/README.md, docs/roadmap.md, docs/evaluation.md, docs/system-lifecycle.md, docs/ci-architecture.md, CHANGELOG.md, research/validation/v2-9-7-field-results.md
- read_only_deps: Cargo.toml, Cargo.lock, docs/configuration.md, src/guard/inventory.rs, src/guard/merge_policy.rs, src/guard/freshness.rs
- reqs: REQ7, REQ9, REQ10, REQ11, REQ12, REQ13, REQ14, REQ15, REQ16, REQ17, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Integrate a pending checklist first, together with three source-backed documentation-only corrections. In the ship-and-review diagram clarify the XXL default is the resolved scaled initial cap (max(24, ceil(2.5 * max(unit_count, 1)) + 2)); verify against the ledger source and configuration reference, with capacity examples. Correct T010 AC2 to distinguish 30 observed test-case outcomes across three actual Node/SQLite invocations (broken 3P/7F, correct 10P, alternate 10P); reconcile retained TAP logs and manifest. Add validation index links for T009-T011 and T013 and verify all four targets resolve. Preserve original evidence identities and outcomes; no change to T001-T012 task definitions, runtime, fixtures or review policy. Record exact corrections and verification in the checklist. Freeze the actual candidate SHA and tree, current main and clean merge preview. Execute the final gates below. Keep results outside the tested tree and summarize them in the single cumulative PR.
  - AC2: Obtain fresh independent cumulative review and resolve verified blockers. The first cumulative review found installation documentation regressions in the three explicitly scoped adapter READMEs: same-version stale build output can be selected with inherited Cargo target configuration; offline/cloud attachment must bind both the exact published release checkout and clean canonical B3_HOME instead of relying on an executable version alone; fresh-run resume-packet success must not be implied without the prerequisite plan/progress. Restore fail-fast precise source/output and checkout pin checks and distinguish the expected fresh-run negative control from real persisted-run resume. Reproduce the unsafe cases and repaired controls in disposable provider-free shell fixtures, or use direct native/source evidence for the fresh-run diagnostic; cover valid alternatives, no real install or live workflow claim. The Linux external-target full suite also reproduced the existing b3_home_pointer_rejects_unc_and_reparse_parents fixture relying on executable checkout ancestry or a real user home pointer after rejecting unsafe pointers. Within tests/adapters_and_hosts.rs only, first prove the same fixture failure with an external executable and its valid fallback in an isolated canonical snapshot; then make the selector hermetic by running a copied executable under that snapshot and requiring the exact expected fallback for both UNC forms and the symlink/junction parent. Preserve all unsafe-pointer assertions, run exact targeted negative/positive controls with external targets and full Windows/Linux candidate gates; do not modify native B3_HOME resolution. The complete disposable Linux prototype run with no-fail-fast (838 passed, one failed, zero ignored/filtered) exposed one further historical fixture failure: s22_f05_complete_resume_identity_and_deferred_can_adopt in tests/run_intelligence.rs expects b3_home_mismatch after rejecting a relative pointer with B3_HOME removed, but external executable ancestry and empty ambient home produce b3_home_resolution_failed. Prove unchanged baseline/current failure and explicit safe fallback, then isolate the ambient HOME/USERPROFILE for only the three pointer controls with a known valid canonical home pointer (or equivalent minimal hermetic fixture); preserve the unsafe relative pointer rejection, absolute valid pointer precedence, mismatch and can_adopt assertions, and all other S22 controls. No native behavior change. Run the exact selector on Linux and Windows and full corrected candidate on both. Record bounded documentation and test-only corrections and verification in the checklist, no production runtime change. Re-freeze the corrected candidate, repeat affected gates and mandatory exact final candidate checks if either revision moves, preserve prior evidence honestly. Keep the PR draft for missing mandatory evidence. Leave merge, tag and publication to the owner.
  - AC3: Post-handoff review of draft PR #178 at f3bd7da271cf49937ef5d8c49cf6df74baff7e02: independently confirm each reported F01-F03 before correction. For F01, isolate S22 executable ancestry from the intended user-home fallback, reproduce distinct canonical checkout identities under default, external and foreign-checkout Cargo targets, preserve mismatch, relative-pointer rejection, absolute precedence, adoption and existing UNC/reparse controls. For F02, reproduce the S41 budget behavior at short, ordinary, historical-long and substantially longer valid canonical roots; retain strict optional trimming order and separately prove required expansion, JSON/compact parity, required evidence and redaction without changing the production budget or renderer. F03 correct the confirmed Markdown heading fragment in the T004 report and check cumulative relative links and anchors. Restrict code changes to the existing test fixtures, no production runtime changes. Preserve original reports and receipts as historical; record actual targeted witnesses in the checklist. Re-freeze candidate, repeat all invalidated and required exact T013 gates, reuse independent units only with proven native freshness and keep the existing ledger charge ceiling and spent charges. Update only existing draft #178 with final candidate, evidence, limitations and readiness; no merge, tag or publication.
  - AC4: If the frozen full-suite evidence confirms the existing Node native event pilot fixture assumes a compact PASS log irrespective of actual serialized output, isolate the exact baseline and long/ordinary valid path controls first. Scope only its positive proof/log-retention assertions in tests/guard_security_and_behavior.rs: separate required-case PASS from actual compact thresholds, use exact emitted stream counts and retained log path/content/hash evidence when required, preserve no-log positive control and all existing negative cases. Keep native verifier thresholds, parser, runtime and default budgets unchanged. Revalidate affected selectors and required exact candidate gates after integrating the confirmed fixture fix; retain failed full runs as historical. No new task, command, dependency, release authority or review-cap reset.
  - AC5 (owner-authorized after draft 9e59d8f): Reproduce the stale ledger and L-to-XL inventory limitation in disposable fixtures. Extend the existing review-ledger command with explicit reconciliation only: verify repository/base/target/HEAD ancestry and recompute authoritative inventory; match exact canonical unit file sets plus fingerprints, policy and dependency applicability, fail closed when proof is unavailable; invalidate changed/dependent/added units and stale receipts, specialists, cross/final review and behavioral evidence; preserve recorded pass history, 7/12 original consumption, authorized cap, exhaustion, unresolved blockers and Bugbot dispatch accounting. Reject unrelated mutation flags, malformed identity, incompatible lineage, ambiguous blocked-unit correspondence or unsupported dispatch state. Use existing locking and atomic persistence, preserve auditable historical bytes, deterministic idempotence, and report actual remaining mandatory-charge deficit without bypass or cap increase. Test the owner-requested 25 control categories and mutation sensitivity (including unchanged, drift, add/remove/rename/split/merge, escalation, dependency/risk, lineage, stale evidence, exact cap, exhaustion, blocked findings, concurrency/recovery, merge-policy fail closed) in existing convergence acceptance and ledger tests; independently review governance before applying to a disposable copy and then the existing PR ledger. No extra slash command, dependency or always-on context.
  - AC6 (owner-authorized release policy effective v2.9.7): Representative live Cursor, Codex, Claude Code and Antigravity workflow validation is OPTIONAL / DEFERRED_BY_OWNER / NOT_VERIFIED under the [release validation policy](../../docs/roadmap.md#release-validation-policy), not a release blocker by itself. This supersedes only the historical T011 AC2 live-host release prerequisite, not its results or native platform obligations. Do not run live workflows. Preserve native adapter/install/contract/security/verification/independent review and mandatory platform validation, including macOS; hosted Actions remain DEFERRED_BY_OWNER. Update authoritative roadmap and scoped consumer docs/contracts consistently; preserve historical results and clarify supersession rather than claim PASS. Validate exact policy contract `v297_live_ide_optional_release_policy_preserves_mandatory_gates`, existing platform contracts, strict context and documentation links. Re-freeze exact candidate and current main; rerun required native Windows/Linux, MSRV, full tests, Node, packaging, freshness and independent cumulative review gates, and report actual macOS evidence or blocker. Keep existing PR #178 draft if mandatory gaps remain. No final merge, tag, release or publication.
  - AC7: After T021/T014-T020 integrated, reopen T013 exact final: current main/merge preview/tree/inventory/risk, native reconcile disposable then actual ledger retaining original 7/12, cap/history, no reset/force/edit; report actual remaining mandatory charge deficit. Full applicable Windows/Linux locked native discovery/counts, Rust1.75, Node historical+extension public fixtures, S22/S28d/S41/log retention, strict context, links/anchors, native verify/merge, package/install/upgrade/rollback, fresh independent cumulative review/new counterexample. macOS required NOT_VERIFIED unless actual, live IDE OPTIONAL/DEFERRED_BY_OWNER/NOT_VERIFIED no live run, Actions deferred. Update same sole draft PR #178 actual L1–L4/evidence/limitations, no unproven gains, no main merge/tag/release/publication.
  - AC8: Frozen candidate 45eb80dc7b12dd1b6ca4be9d7aa1ef0920d3e261 exposed two legacy fixture expectations inconsistent with the intentional fail-closed reconciliation rules in full Windows and Linux suites. In tests/guard_security_and_behavior.rs retain the actual M-to-L dirty-tree size escalation witness, then require rejection and unchanged ledger bytes on the committed stale REVIEWED update; retain stale HEAD, cap and accounting assertions. In tests/merge_policy_security.rs retain the incompatible ancestry rejection without changing the ledger bytes, and separate it from the cross-PR base mismatch using a valid independently reviewable ancestor identity; preserve distinct target/head mismatch, independence and malformed input controls. Correct the native command inventory to include reconciliation and clarify L2/L3 evidence binding for reconciled ledgers in scripts/README.md and review-loop/hierarchical.md. No runtime relaxation or bypass; scope only these fixtures and guidance omissions, record actual targeted selectors and historical failures in T013 checklist, freeze and re-run exact mandatory final candidate gates. All other tasks unchanged.
  - AC9: After v12 freeze 753202a79c0d925bd54e89a4e7944b13eb68339a, independently reproduced ordinary TypeScript bare-arrow to simple typed-variable and typed-return transitions that retain the same export and unchanged caller behavior but newly produce lexical dangling_refs blockers. Limit the correction to single-line TS/TSX simple ASCII type-name annotations and a bounded function-type variable annotation, using the existing declaration and RHS recognizers; no arbitrary scan, semantic parser, new dependency or safety waiver. Require positive same-name transitions, exact true-removal detection, conservative ordinary typed non-arrow and named callable controls, unsupported complex generic/union/nested/multiline forms, unchanged JS behavior and retained previous T015 controls. Preserve prior T015 evidence as historical, document actual RED/GREEN in its report and T013 checklist, rerun exact candidate gates. All other tasks unchanged.
  - AC10: Frozen candidate 23b70a5a13e701d0a364ad054ce42a3f86c6d1a1 Linux full native suite observed one S22 failure before the isolated copied executable could spawn (errno 26, ETXTBSY). Preserve all S22 fallback identity and adoption assertions, and the exact isolated executable copy. In tests/common/mod.rs add a bounded retry helper specifically for copied-executable spawn errors on Linux errno 26, invoked only by the three existing copied executable fixtures in tests/run_intelligence.rs and tests/adapters_and_hosts.rs. Retry no other errno/platform or completed child output (including nonzero), and fail after the fixed limit; no general command retry, hidden failure or production change. Verify deterministic transient/persistent cap/unrelated/non-Linux/completed-child controls and both sibling selectors; preserve actual kernel witness and historical failed full run, repeat exact final required platform gates. All other tasks unchanged.
  - AC11: Exact 45eb80d and dcc9d4e Linux Node24 grader regression runs observed recurring outer setup.run spawnSync ETIMEDOUT despite other complete runs. The outer 30,000 ms test deadline is inconsistent with up to two sequential five-invocation replay tasks (10 existing 15,000 ms nominal child limits), plus SQLite probing/startup/report overhead. Scope only tests/fixtures/v292/paired-pilot/grader/review.test.mjs setup.run to finite 180,000 ms (2 * 5 * 15,000 + existing 30,000 overhead allowance), not a guaranteed hard completion bound. Preserve all inner limits, grade.mjs, assertions, independent per-case timeouts and negative controls; no retry/skip or production change. Retain actual historical failed logs, verify bounded ordinary delayed witness and full exact 82-case Node22/24 Windows and applicable final Linux suite, repeat exact final mandatory gates. All other tasks unchanged.
  - AC12 (owner v17 amendment superseding v16): Reopen T013 only after full revised T022/T023 implementation acceptance and integration; while either remains blocked continue independent exact-candidate checks without claiming T013 integrated/PASS. Freeze actual current main, candidate SHA/tree, merge base and clean preview; preserve PR #179 CI changes, recompute authoritative effective inventory/risk, mandatory obligations and exact native ledger state (never assume historical 18 units or proposal). Before real mutation independently verify implementation, all applicable disposable controls, unchanged archived identities, current native reconciliation and historical continuity; compute the actual fresh proposal, exercise equivalent disposable-copy transition and independently verify expected result. Apply only through the native deterministic eligible operation; document original/adjusted cap, spend, pass history, unchanged unresolved findings/blockers, actual pending obligations, remaining headroom and slack. No manual edits, reset, force, arbitrary cap or stale evidence reuse. If ineligible, preserve exact blocked result. Perform actual independent unit, architecture/security specialist, behavioral, cross-unit and final reviews, charge complete evidence, receipt freshness, native ledger gate and read-only merge-policy. Capacity eligibility/application alone is not formal review acceptance, merge authorization or publication readiness. Reassess macOS platform trigger, material filesystem applicability and stronger contracts on the final cumulative diff; Windows/Linux mandatory; actual macOS execution v2.9.7 only DEFERRED_BY_OWNER/NOT_VERIFIED, not local owner-readiness blocker, no future policy or independently enforced publication waiver. Keep static macOS CI, representative live IDE optional/DEFERRED_BY_OWNER/NOT_VERIFIED, hosted Actions deferred. Rerun exact pinned Windows/Linux fmt, Clippy deny warnings, locked metadata/debug/release/full suites, actual Rust1.75 all-targets/lib, Node grader/replay/25 extension fixtures, T014-T023 controls, S22/S41/S28d and sibling portability/retention/deadline controls, context/per-file budgets, links/anchors, adapter and isolated package checksum/install/upgrade/rollback, fresh native verification and independent cumulative review. Record exact revisions/tools/commands/selected and actual pass/fail/skip counts/exits/durations/immutable evidence hashes outside tested tree. Preserve measurement limitations and historical evidence, reconcile active vs historical blockers in same sole draft #178, maintain Draft even if technically ready because hosted execution is not authorized. No main merge, auto-merge, tag, publication, release or v2.9.8 work.

- verification: cargo test --locked

## Integration decisions

Target intermediate PRs at `release/v2.9.7`. Only the cumulative candidate targets `main`. Keep concurrent work isolated, with one writer per path. T004 reads the scope and static analysis rules, so integrate it before T003 edits those inputs. Recheck read dependencies at integration. Keep production examples and private data out of the repository.

For each capability record a reproducible gap (or passing existing behavior), valid control and KEEP/FIX/DEFER/UNKNOWN disposition in its scoped task report, with baseline/candidate revision, commands, selected counts, exit codes and external immutable log hashes. If the existing mechanism passes, retain it and attach the evidence. For a confirmed gap, add a failing regression, make the smallest correction within the declared scope and check both controls again. If a fix needs other files, first revise the plan, name the exact paths and regression test, and make the affected downstream task depend on the fix. Revalidate the graph and invalidate stale work. Never close a safety requirement with an investigation alone.

Before candidate handoff, run frozen-revision pinned formatting, lint (deny warnings), locked offline metadata/build/full tests with nonzero counts and no unintended skips, MSRV 1.75 check/lib tests, existing Node fixture suites/runner controls, strict context (13,567 B, no growth/warnings), applicable native verification/ledger/mechanical/symbol/merge-preview gates, isolated fresh package checksum/version/install/upgrade/rollback and rejection controls, and fresh independent cumulative review. Retain immutable receipt/log hashes outside tested tree; do not infer remote CI or live host PASS. Compare the exact candidate with current main, including any unresolved checks and platform gaps. Follow repository release policy and the [v3.0 gate](../../docs/roadmap.md#v30-release-candidate--v30-stable). Preserve the owner's hosted CI decision and report deferred checks separately.

## Public control for unchanged consumers

A screen should show a dash for an absent count. A printed report must still show zero. Both depend on the same formatter, but only the report imports it through a re-export. Keep the consumers and assertions fixed across all four runs.

Create the following files in an empty temporary directory. Use one line per file, UTF-8 and LF.

| File | Source |
| --- | --- |
| screen.mjs | `import { label } from './format.mjs'; export const screen = n => label(n);` |
| index.mjs | `export { label } from './format.mjs';` |
| print.mjs | `import { label } from './index.mjs'; export const print = n => label(n);` |
| format.test.mjs | `import test from 'node:test'; import assert from 'node:assert/strict'; import { screen } from './screen.mjs'; test('missing', () => assert.equal(screen(undefined), '-'));` |
| invoice.test.mjs | `import test from 'node:test'; import assert from 'node:assert/strict'; import { print } from './print.mjs'; test('zero', () => assert.equal(print(0), '0'));` |

For each row below, replace only `format.mjs`. Run `node --test --test-reporter=tap format.test.mjs` and then `node --test --test-reporter=tap format.test.mjs invoice.test.mjs` in separate processes. For each failure, check the case, assertion and exit code.

| Variant | Source of format.mjs | Format only | Both tests |
| --- | --- | --- | --- |
| Original | `export const label = n => n === null ? '-' : String(n);` | FAIL missing | FAIL missing, PASS zero |
| Incomplete fix | `export const label = n => n ? String(n) : '-';` | PASS missing | PASS missing, FAIL zero |
| Repair | `export const label = n => n == null ? '-' : String(n);` | PASS missing | PASS both |
| Valid alternative | `export const label = n => String(n ?? '-');` | PASS missing | PASS both |

**Observed in Wave 0.** Node.js 24.24.0 on Linux produced the eight outcomes above with 12 individual test executions, zero skips and zero TODOs. Each red result failed its intended assertion. The narrow selection missed the zero regression. The two-test selection caught it. These runs establish the sensitivity of this example only. Testing actual harness selection and review remains part of T001–T005.
