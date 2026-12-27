# v2.9.7 master plan — Root Cause & Recurrence Prevention
- plan_id: v297-daily-workflows
- version: 1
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
- REQ7: Complete the [integrated audit](../../docs/roadmap.md#full-audit-and-real-world-validation) and prepare a revision-bound candidate.

## Exclusions

Keep the 14 existing slash commands, existing roles, thin adapters, zero new Cargo dependencies and current default context budget. Avoid automatic cleanup, mandatory external installations, persistent telemetry and a separate finding database. Leave readiness aggregation and profiling to v2.9.8, [OBS-01/02](v2-9-9-review-observations.md) and instruction audits to v2.9.9, and migration qualification to v3.0. Preserve the historical replay contract. No merge to main, release, tag or publication follows from this plan.

## Invariants
- INV1: Keep ownership, permissions, worktree isolation, exact-head checks, review independence, evidence freshness and existing verification requirements intact.
- INV2: Record missing, inconclusive or stale evidence explicitly. Never infer success from a zero exit alone, a skipped case or an unavailable host.
- INV3: Prefer project and host capabilities. Prove any gap before extending a guard. Preserve default context and existing CLI and receipt compatibility.

## Technical context
- canonical_checks: b3 context measure --strict

Run `b3 guard plan-check --plan-path research/validation/v2-9-7-master-plan.md` on the integrated revision before dispatch and after each plan revision. Validate dependency eligibility against the actual run state. The first task on a fresh run is T001. Each primary command below is one check. The behavioral cases in the acceptance criteria also require evidence. For Rust filters, require nonzero selection of the intended test. Run `git diff --check` and the applicable native guards at each integration.

## Size and split check
- estimate: L
- risk: HIGH
- warning: split

## Tasks

### T001
- depends_on: []
- scope: research/validation/v2-9-7-baseline.md
- read_only_deps: docs/roadmap.md, research/validation/v2-9-7-master-plan.md, research/validation/v2-9-6-pilot-results.md, scripts/README.md
- reqs: REQ1, REQ2, REQ3, REQ4, REQ5, REQ6, REQ7, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Freeze the comparison. Record the clean base, tools, host capabilities, context bytes, existing guard output and independently specified expectations for each P0 case. Run the four variants below and preserve actual selected cases and exit codes.
  - AC2: Record the baseline test selection before exposing the expected set to the selector. Add an unrelated same-name function and a dynamic import as separate controls. Measure missed consumers and unnecessary checks separately. Keep public cases outside any blind evaluation.
- verification: b3 context measure --strict

### T002
- depends_on: [T001@integrated]
- scope: docs/context-routing.md, tests/eval_contracts.rs
- read_only_deps: src/guard/symbol.rs, scripts/README.md
- reqs: REQ1, INV2, INV3
- acceptance_criteria:
  - AC1: Code Navigation. Use host definition and reference search when available. Trace the shared formatter through the re-export to both consumers and tests. Reject the unrelated namesake using file and symbol identity.
  - AC2: Repeat with only text search. Return compact path and line references, mark unconfirmed matches and distinguish tool unavailability from zero references. Extend only the routing path that misses the case.
- verification: cargo test --locked --test eval_contracts v2_4_adaptive_context_intelligence_contracts -- --exact

### T003
- depends_on: [T002@integrated, T004@integrated]
- scope: src/guard/scope.rs, src/guard/symbol.rs, src/guard/inventory.rs, workflows/references/static-analysis.md
- read_only_deps: src/guard/test_proof.rs, docs/context-routing.md
- reqs: REQ1, REQ2, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Change Impact & Test Selection. Use the project runner and registry to check the selection proposed by diff-scope and symbol-check, extending them only for proven gaps. Show why the unchanged print path and invoice test belong in the selection and the unrelated namesake does not. Run the broken and both valid variants.
  - AC2: Exercise shared contracts, dynamic paths and a config edit. Widen uncertain selections or report incomplete coverage. Keep inventory and diff-scope consistent. Never narrow mandatory full verification or treat a recommendation as execution.
- verification: cargo test --locked --lib guard::inventory::tests::f11_inventory_and_diff_scope_verify_scope_parity_matrix -- --exact

### T004
- depends_on: [T001@integrated]
- scope: src/guard/mechanical.rs, skills/engineering/code-review/references/review-quality.md
- read_only_deps: src/guard/scope.rs, workflows/references/static-analysis.md
- reqs: REQ3, INV1, INV3
- acceptance_criteria:
  - AC1: Diff Hygiene. In disposable copies compare an intentional edit with mixed formatting, LF/CRLF drift, generated output, unexpected API edits and lockfile churn. Identify affected paths and the reason for each warning.
  - AC2: Include legitimate lockfile and generated changes and pre-existing dirty work. Compare index and worktree before and after inspection. Preserve user bytes and existing blocking checks. A heuristic alone cannot authorize a revert.
- verification: cargo test --locked --lib guard::mechanical::tests::batch_matches_git_pathspec_for_case_rename_dir_transition_and_submodule -- --exact

### T005
- depends_on: [T003@integrated]
- scope: src/guard/ledger.rs, tests/review_convergence_acceptance.rs, review-loop/convergence.md
- read_only_deps: src/guard/inventory.rs, src/guard/scope.rs, review-loop/strategy.md
- reqs: REQ2, REQ4, INV1, INV2
- acceptance_criteria:
  - AC1: Delta Review. Compare the full initial review with a fix, a changed base and an unrelated edit. Reconcile open findings, affected callers, stale units and required rechecks using the previous SHA and current ledger.
  - AC2: Demonstrate the sibling regression and a clean correction. Preserve cumulative coverage, independent specialist and final checks, stale evidence rejection and charge accounting. No cap reset or blanket approval reuse.
- verification: cargo test --locked --test review_convergence_acceptance v295_ledger_full_scope_hash_parity_and_stale_controls -- --exact

### T006
- depends_on: [T001@integrated]
- scope: src/guard/verify.rs, skills/engineering/verification/SKILL.md
- read_only_deps: src/guard/test_proof.rs, src/guard/runs.rs
- reqs: REQ5, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Verification Diagnostics. Compare base and candidate with the same command, scope and environment. Distinguish new failures, existing failures, environment differences and unresolved causes. Reproduce each classification and retain raw evidence outside the tree.
  - AC2: Change one input at a time across command, source, manifest and environment. Explain reuse rejection and the affected rerun. Check an unchanged valid receipt. Keep sensitive values out of summaries and preserve exit and receipt contracts.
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
- scope: research/validation/v2-9-7-packet-portability.md
- read_only_deps: src/guard/packets.rs, src/guard/runs.rs
- reqs: REQ5, REQ6, INV1, INV2
- acceptance_criteria:
  - AC1: Locate the exact failing Windows resume-packet assertion from PR #148 by test identity and diagnostic. The helper test below checks trimming only. It cannot prove reproduction. Run it at short, ordinary and long temporary roots on the frozen baseline and current candidate. Record actual path lengths, packet bytes, trimming order and exit codes.
  - AC2: Separate expected optional excerpt trimming from lost required fields. Do not raise the budget, hide the failure with a shorter root or assume a fixture fix changes runtime behavior. Scope any confirmed fix and rerun at both extremes before closure.
- verification: cargo test --locked --lib guard::runs::tests::packet_helpers_dedup_trim_and_measure_fixed_point -- --exact

### T009
- depends_on: [T005@integrated, T007@integrated, T008@integrated]
- scope: skills/engineering/debugging/SKILL.md, research/validation/v2-9-7-regression-replay.md
- read_only_deps: review-loop/convergence.md, research/validation/v2-9-7-packet-portability.md, research/validation/v2-9-7-vitest-evidence.md
- reqs: REQ4, REQ5, REQ6, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Regression Replay. Match confirmed findings by violated invariant, trigger and cause. Distinguish duplicate reports, incomplete fixes and regressions after a verified fix. Check sibling paths immediately for severe defects or at the second independent occurrence.
  - AC2: Link the original failing revision, repaired revision and valid alternative to actual results. Reject a failure from the wrong assertion. Report counts only when comparable opportunities are unknown. Use scoped mutation probes only for disputed test sensitivity.
- verification: node --test tests/fixtures/v292/paired-pilot/grader/review.test.mjs

### T010
- depends_on: [T009@integrated]
- scope: research/validation/v2-9-7-integrated-audit.md
- read_only_deps: src/guard, review-loop, workflows/references, tests/reliability, docs/roadmap.md
- reqs: REQ2, REQ4, REQ5, REQ6, REQ7, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Audit the integrated changes since v2.9.1. Cover parsing and serialization, state transitions, stale identities, ledger recovery, retry and concurrency, worktree ownership, partial failures, changed PR head and merge policy. Exercise an interrupted resume and a harmless metadata change.
  - AC2: Trace an API change through wire data, unchanged consumer, error handling and rollback. Include conflicting contract versions and missing shared checks. Compare actual outcomes across affected layers. Resolve release blockers and rerun affected checks on the integrated head.
- verification: cargo test --locked --test merge_policy_security post_merge_integrity_github_and_local -- --exact

### T011
- depends_on: [T010@integrated]
- scope: research/validation/v2-9-7-field-results.md
- read_only_deps: docs/evaluation.md, docs/roadmap.md, research/validation/v2-9-7-baseline.md, research/validation/v2-9-7-integrated-audit.md
- reqs: REQ1, REQ2, REQ3, REQ4, REQ5, REQ6, REQ7, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Repeat the frozen controls and exercise representative multi-module UI, API and recovery work. Compare selections, missed consumers, escaped defects, corrective reviews and redundant checks. Record host and platform coverage separately for Cursor, Codex, Claude Code and Antigravity.
  - AC2: Distinguish live execution, local replay and adapter checks. For a blind comparison first prove isolation across all worker tools. Leave unavailable data unknown and exclude public controls from blind estimates. Record which changes to keep or revert and why.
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

### T013
- depends_on: [T012@integrated]
- scope: research/validation/v2-9-7-release-readiness.md
- read_only_deps: Cargo.toml, Cargo.lock, CHANGELOG.md, scripts/README.md, docs/roadmap.md
- reqs: REQ7, INV1, INV2, INV3
- acceptance_criteria:
  - AC1: Integrate a pending checklist first. Freeze the actual candidate SHA and tree, current main and clean merge preview. Execute the final gates below. Keep results outside the tested tree and summarize them in the single cumulative PR.
  - AC2: Obtain fresh independent cumulative review and resolve verified blockers. Repeat affected gates if either revision moves. Keep the PR draft for missing mandatory evidence. Leave merge, tag and publication to the owner.
- verification: cargo test --locked

## Integration decisions

Target intermediate PRs at `release/v2.9.7`. Only the cumulative candidate targets `main`. Keep concurrent work isolated, with one writer per path. T004 reads the scope and static analysis rules, so integrate it before T003 edits those inputs. Recheck read dependencies at integration. Keep production examples and private data out of the repository.

For each capability record a reproducible gap, a valid control and a disposition in the task evidence. If the existing mechanism passes, retain it and attach the evidence. For a confirmed gap, add a failing regression, make the smallest correction within the declared scope and check both controls again. If a fix needs other files, first revise the plan, name the exact paths and regression test, and make the affected downstream task depend on the fix. Revalidate the graph and invalidate stale work. Never close a safety requirement with an investigation alone.

Before candidate handoff, run pinned formatting, lint, locked build and full tests, MSRV checks, strict context, applicable native gates, isolated install, upgrade and rollback, and fresh independent review of the cumulative diff. Compare the exact candidate with current main, including any unresolved checks and platform gaps. Follow repository release policy and the [v3.0 gate](../../docs/roadmap.md#v30-release-candidate--v30-stable). Preserve the owner's hosted CI decision and report deferred checks separately.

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
