# v2.9.11 Master Plan — Adaptive Governance, Execution Efficiency & Developer Experience
- plan_id: v2911-adaptive-governance-dx
- version: 2
- source: Owner-approved v2.9.11 campaign, 2027-01-02; [roadmap](../../docs/roadmap.md#v2911--developer-experience--product-integration)

## Original requirements
- REQ1: Complete v2.9.10 handoff separately; fresh v2.9.11 campaign from verified current main, one cumulative Draft PR, no inherited exception or historical mutation.
- REQ2: Read-only governance/workflow baseline and reproducible paired measurements before changes; classify hard invariants, adaptive policy, engineering guidance, and actual vs hypothetical limitations.
- REQ3: Evaluate incremental review invalidation using existing native identity/coverage and independently provable dependency closure; no unsafe reuse.
- REQ4: Evaluate impact-based REUSE/LOCAL/BATCH/FULL without downgrading mandatory FULL or unproven closure.
- REQ5: Characterize and reduce unnecessary task invalidation without weakening contract/output/receipt/ownership or transitive dependency checks.
- REQ6: Improve existing risk-based review and budget planning where measured gaps exist; retain independence, mandatory coverage and charge history.
- REQ7: Separate machine-local installation paths from shared versioned policy, improve actionable CLI/hook readiness, preserve user data/JSON/exit codes and rollback.
- REQ8: Real React/TS/Node/Vitest producer-consumer evidence with existing runner-neutral schema; optional two-iteration preview, bounded existing recovery diagnostics only.
- REQ9: Matched baseline/candidate evaluation, independent review, actual exact candidate native/CI checks, honest limitations and one Draft PR only.

## Scope
Baseline main `3b849e6f8e3dc87bd6a5c7330284b3f689573b74`, tree `78fb6cdb788bc8496dcac5c1a8e6db319ba4b830`, v2.9.10 tag/merge verified; actual release publication must be verified separately before baseline measurements/adoption. `release/v2.9.11`, one clean isolated Ship run, Parent single integration writer. Eight approved waves; implementation only for measured and independently reviewed bounded gaps. Local PC preferred for native tests, isolated independent read-only workers; no Codex CLI. Package version remains 2.9.10 throughout this development campaign; bumping package version, release pins, merge, tag and publication require separate owner release authorization. Each wave records actual candidate and evidence before next step; promptly commit scoped verified work.

## Exclusions
No Controlled Campaign Supersession, cross-root Ledger migration, distributed authority, detached supervisor, general recovery architecture, agent runtime, global telemetry/cache, new benchmark platform, v2.9.12, B3 Lite/additional distribution, or speculative graph engine. No reset, old campaign reactivation, inherited Maintenance Exception, arbitrary cap increase, hidden test exclusion, merge/tag/release. No new command/skill/role/dependency unless separately demonstrated and owner scope permits; preserve 14 commands, zero Cargo dependencies, Rust MSRV1.75 and default context no growth. No rerun of prior 270 benchmark. Optional preview is not mandatory.

## Invariants
- INV1: Native proof and ownership must fail closed under uncertain identity, unsafe reuse, stale evidence, missing required coverage, unknown dependency impact, concurrency or incompatible schema; no fake PASS or state mutation to clear blockers.
- INV2: Preserve exact revision/command/environment/scope/required-case coverage, current mandatory FULL and platform gates, negative controls and historical failures; never infer actual tokens/cost from bytes.
- INV3: Preserve original accounting, blocker lineage, cap, independent review/specialist/cross/final coverage, and true review charges; no arbitrary cap increase or historic reset.
- INV4: Only one authoritative Ship lifecycle, one cumulative Draft PR; independent read-only or disjoint writes admitted through native checks; no shared state writers or destructive changes to unrelated user work.
- INV5: Preserve host-neutral semantics, supported backward compatibility, no new default context, user files and Git index; evidence-based adoption only.
- INV6: Freeze baseline cohorts and actual inputs before implementation; count all attempts and report unsupported/failed cases, exact commands/counts/durations; numerical targets are hypotheses, not pass gates.

## Shared contracts
Native inventory classification is an authority for mandatory coverage, not a dependency-closure proof; inventory relative-import grouping is heuristic. Preserve existing `b3-contract-v1` and supported ledger histories. Exact unchanged trees can reuse unit approval only under native conditions; fresh cross/final/behavioral/specialist obligations remain distinct. No AI-only downgrade, no heuristic-only reuse. External exception from v2.9.10 expires and is not inherited. Native review preflight computes fresh actual inventory and capacity, including mandatory independent units/cross/final and specialist obligations; explicit budget remains binding. Read-only baseline audit precedes implementation; use existing fixture mechanisms and reports, no new permanent platform. Canonical plan/ship/verification/review contracts govern actual execution and integration.

## Technical context
- canonical_checks: b3 guard plan-check --plan-path research/validation/v2-9-11-master-plan.md; b3 context measure --strict; cargo fmt --all -- --check; cargo clippy --offline --locked --all-targets -- -D warnings; cargo test --offline --locked
- baseline_status: NOT_RUN for v2.9.11; exact v2.9.10 CI and release evidence separate.
- expected static context: at most 13,567 B, zero warnings; runtime tokens UNKNOWN.
- toolchain: Rust 1.100.0 current, MSRV1.75, Node/Vitest actual toolchain recorded; six cargo/test threads initially, up to eight only after measured contention; full 45min timeout, no duplicate equivalent full run.

## Architecture
Existing guard modules, native inventory, task graph/fingerprint, receipts, review-loop and thin adapters remain single sources of truth. Separate baseline evidence, bounded implementation, candidate validation and final handoff. Prefer no new production behavior where existing contracts already satisfy cases; report `ALREADY_SUFFICIENT`, `NOT_DEMONSTRATED` or `DEFERRED` with real evidence. Serially own overlapping source/test files; safe independent tasks may be admitted in parallel after actual `run-check`/`check-wave --partition`. Existing `REUSE|LOCAL|BATCH|FULL` tiers only.

## Assumptions
Previous release publication, tagged workflow and assets are verified; capture the exact published executable identity for the actual baseline environment before measurements. Historical benchmarks are not re-executed or generalized. Genuine unavailable tool/host or dependency proof remains UNKNOWN, and independent work continues. User primary dirty branch is untouched.

## Risks
Unsafe approval reuse if heuristic imports are treated as proof; false localized verification if unchanged consumers or shared config omitted; task invalidation weakened by cosmetic semantic guesses; cap accounting drift; tracked pointer migration damages user index; unavailable Vitest or live IDE evidence misunderstood. Controls: complete native identity/witness or fallback, exact positive/negative/sibling checks, single writer, measured paired cohorts and independent reviewers; no new recovery architecture. Roll back only scoped verified implementation commits, retain all logs and original state.

## Size and split check
- estimate: XXL (~45f,~3500L,20a)
- risk: CRITICAL
- warning: split

## Tasks

### T001
- objective: Release handoff and plan/roadmap authority
- depends_on: []
- scope: research/validation/v2-9-11-master-plan.md, docs/roadmap.md, README.md, adapters/README.md, docs/ci-architecture.md, docs/system-lifecycle.md, CHANGELOG.md, docs/evaluation.md
- read_only_deps: AGENTS.md, docs/precedence.md, docs/configuration.md, workflows/ship.md, workflows/references/ship-templates.md
- reqs: REQ1, INV1, INV3, INV4
- acceptance_criteria:
  - AC1: Verify actual main/tag/release status and independently published binary checksum/version after publication; historical v2.9.10 native state untouched. Fresh local branch/worktree/state, baseline identities and actual dirty work preserved.
  - AC2: Validate this plan natively, independent plan review, roadmap version scope and exact release boundary; record prior limitations and checkpoint readback, initial inventory/capacity forecast before actual review init. Plan-only work allowed while old publication pending, no new feature implementation until handoff. Correct stale current release facts in the listed documentation while preserving historical evidence and all platform/authorization contracts.
- verification: b3 guard plan-check --plan-path research/validation/v2-9-11-master-plan.md
- owner: Parent; read-only reviewer; rollback only scoped plan/roadmap and factual release-documentation text, no historical mutation.

### T002
- objective: Ledger and review baseline
- depends_on: [T001]
- scope: research/validation/v2-9-11-ledger-baseline.md
- read_only_deps: src/guard/ledger.rs, src/guard/inventory.rs, src/guard/scope.rs, tests/review_convergence_acceptance.rs, review-loop/spec.md, review-loop/hierarchical.md, review-loop/convergence.md
- reqs: REQ2, REQ3, REQ6, INV1, INV3, INV6
- acceptance_criteria:
  - AC1: Actual baseline native reconciliation matrix: identical tree/head-only, unconsumed vs consumed docs, isolated/direct/transitive/shared contract, config/policy, graph drift, rename/delete, repartition, unknown; record reviewed units stale/retained, cross/final and actual remaining/charge history.
  - AC2: Run selected existing v297_reconcile_ controls and capacity/explicit limit/required shared cases in disposable repos; classify current conservative behavior, heuristic partition not closure, review depth/stagnation duplicate operations; record actual commands and observations, not speculative performance.
- verification: cargo test --offline --locked --test review_convergence_acceptance v297_reconcile_
- owner: Ledger audit owner; independent accounting reviewer; report-only rollback.

### T003
- objective: Verification baseline
- depends_on: [T001]
- scope: research/validation/v2-9-11-verification-baseline.md
- read_only_deps: src/guard/scope.rs, src/guard/verify.rs, tests/guard_security_and_behavior.rs, tests/native_core_behaviors.rs, workflows/references/static-analysis.md
- reqs: REQ2, REQ4, INV1, INV2, INV6
- acceptance_criteria:
  - AC1: Run deterministic scope/receipt cases: CSS/local React/hook+consumer, Node/TS utility, API/shared contracts/config/dependencies/migration/auth, multi-module and mechanical refactor. Native FULL triggers or unknown closure preserved; identical real command/environment/path/required-case proof for valid REUSE.
  - AC2: Record actual full vs scoped/batch command count, real case counts, unchanged consumer/oracle negative and timing; distinguish synthetic semantics from actual behavioral coverage.
- verification: cargo test --offline --locked --test native_core_behaviors v299_verification_tiers_preserve_scope_and_equivalent_execution
- owner: Verification audit owner; independent freshness reviewer; report-only.

### T004
- objective: Task reconciliation baseline
- depends_on: [T001]
- scope: research/validation/v2-9-11-reconciliation-baseline.md
- read_only_deps: src/guard/plan.rs, src/guard/runs.rs, src/guard/fingerprint.rs, tests/plan_intelligence.rs, tests/run_intelligence.rs, workflows/references/ship-resume.md
- reqs: REQ2, REQ5, INV1, INV2, INV6
- acceptance_criteria:
  - AC1: Run fixed diamond + independent node: version/title/Plan changes, formatting-only scope, AC/cmd/ownership/scope, explicit watched contract, added independent task, removed dependency, resume stale/active worker. Compare actual invalidated task IDs and receipts against expected affected set.
  - AC2: Preserve exact fingerprint schema and unknown/global conservative widen; record observed gap only.
- verification: cargo test --offline --locked --test run_intelligence s03_selective_transitive_invalidation_diamond_dag -- --exact
- owner: Planning audit owner; independent task reconciliation reviewer; report-only.

### T005
- objective: DX and command/context baseline
- depends_on: [T001]
- scope: research/validation/v2-9-11-dx-baseline.md
- read_only_deps: src/adapters/product.rs, src/fs.rs, src/config.rs, src/hook/mod.rs, tests/adapters_and_hosts.rs, tests/config_and_routing.rs, tests/hook_integration.rs, research/validation/v2-9-7-vitest-evidence.md, docs/roadmap.md
- reqs: REQ2, REQ7, REQ8, INV4, INV5, INV6
- acceptance_criteria:
  - AC1: Characterize actual two roots, `.b3/home` absolute pointer tracking, stale/missing binary, hook readiness, config precedence and rollback; record actual behavior and user preservation. Inspect proof schema and Vitest precedent; optional preview only.
  - AC2: Classify existing guidance/commands that are duplicate versus required; count actual invocation/context bytes in representative fixtures (not runtime tokens).
- verification: cargo test --offline --locked --test adapters_and_hosts product_attach_sync_smart_b3_home_and_model_preferences
- owner: DX audit owner; independent adapter reviewer; report-only.

### T006
- objective: Freeze paired measurement matrix
- depends_on: [T002,T003,T004,T005]
- scope: research/validation/v2-9-11-baseline-measurements.md
- read_only_deps: research/validation/v2-9-11-ledger-baseline.md, research/validation/v2-9-11-verification-baseline.md, research/validation/v2-9-11-reconciliation-baseline.md, research/validation/v2-9-11-dx-baseline.md, research/validation/v2-9-10-before-after.md
- reqs: REQ2, REQ9, INV2, INV6
- acceptance_criteria:
  - AC1: Freeze exact baseline binary/SHA/toolchain, fixture/source identity, commands, seed, independent oracle, counters and comparable environment before code edits; real baseline observations for all applicable user scenarios, at least five repeated timing observations when practical.
  - AC2: Record unknown/blocked cases and raw evidence hash, no new benchmark platform. Plan adoption only for actual gap, not target quota; independent measurement review.
- verification: git diff --check
- owner: Parent and independent evidence reviewer; report-only; raw private evidence retained.

### T007
- objective: Bounded incremental review invalidation
- depends_on: [T006]
- scope: src/guard/ledger.rs, tests/review_convergence_acceptance.rs, research/validation/v2-9-11-review-invalidation.md
- read_only_deps: src/guard/inventory.rs, src/guard/scope.rs, src/guard/verify.rs, review-loop/spec.md, research/validation/v2-9-11-baseline-measurements.md
- reqs: REQ3, INV1, INV2, INV3, INV6
- acceptance_criteria:
  - AC1: If independent completeness of bounded old/new dependency closure can be proven from actual native evidence, reuse only genuinely unaffected unit review; preserve exact old/new identity, blocker lineage, receipts, charge history. No dependency engine; partition heuristic, dynamic/config/manifest/asset/unknown paths, policy, delete/rename/repartition or absent witness remain conservative.
  - AC2: Add discriminating controls for all 12 owner scenarios using existing fixture style, unaffected positive vs direct/transitive consumer and unknown negatives; exact cross/final/specialist/behavioral freshness remains mandatory. If no proof, retain current behavior and document NOT_DEMONSTRATED.
- verification: cargo test --offline --locked --test review_convergence_acceptance v297_reconcile_
- owner: Single ledger writer; independent accounting/security review; revert adopted scoped commit, retain old state/evidence.

### T008
- objective: Review reuse behavioral/accounting audit
- depends_on: [T007]
- scope: research/validation/v2-9-11-review-reuse-controls.md
- read_only_deps: src/guard/ledger.rs, tests/review_convergence_acceptance.rs, research/validation/v2-9-11-review-invalidation.md
- reqs: REQ3, REQ9, INV1, INV3, INV6
- acceptance_criteria:
  - AC1: Independent exact installed candidate and baseline matrix: actual reusable/stale unit set, mandatory charges, blocker/receipt lineage, exact snapshot binding, final review still required; zero demonstrated unsafe reuse. Count actual charges and latency, no synthetic acceptance.
  - AC2: Verify old supported ledger compatibility and ordinary exact-cap/shared constraints; 50% reduction target only genuinely unaffected cohort, report actual.
- verification: cargo test --offline --locked --test review_convergence_acceptance v299_f07_findings_are_bound_to_review_snapshot
- owner: Independent native accounting reviewer; report-only rollback.

### T009
- objective: Proven bounded verification selection
- depends_on: [T006]
- scope: src/guard/scope.rs, tests/guard_security_and_behavior.rs, research/validation/v2-9-11-impact-verification.md
- read_only_deps: src/guard/inventory.rs, src/guard/verify.rs, workflows/references/static-analysis.md, tests/native_core_behaviors.rs, research/validation/v2-9-11-baseline-measurements.md
- reqs: REQ4, INV1, INV2, INV6
- acceptance_criteria:
  - AC1: Use actual evidence of closed behavior; improve existing tier selection only for reproduced avoidable full case. Critical, manifest/config/build/CI, contracts, behavioral instructions, unknown dynamic consumers and release policy mandatory FULL unchanged. Multi-component CSS or mechanical case not automatically safe.
  - AC2: Run matrix native hard FULL, scoped actual unchanged consumer/oracle negative, safe BATCH with required shared check; no new tier, no model-only downgrade. If no complete closure, retain FULL and report unsupported.
- verification: cargo test --offline --locked --test guard_security_and_behavior f13_delta_manifest_lockfile_and_contract_changes_preserve_full_verify_scope
- owner: Single scope writer; independent verification/security reviewer, revert only scoped adoption.

### T010
- objective: Proof-compatible verification reuse
- depends_on: [T009]
- scope: src/guard/verify.rs, tests/native_core_behaviors.rs, workflows/references/static-analysis.md, research/validation/v2-9-11-verify-reuse.md
- read_only_deps: src/guard/scope.rs, src/guard/inventory.rs, tests/guard_security_and_behavior.rs, research/validation/v2-9-11-impact-verification.md
- reqs: REQ4, INV1, INV2, INV6
- acceptance_criteria:
  - AC1: Use existing receipt checks and full≥batch≥scoped hierarchy. Only remove actual duplicate same-identity command after real closure/required-case/consumer evidence; changed source/config/command/env, stale receipt, missing case or inconclusive closure rejects reuse.
  - AC2: Positive fresh same-snapshot proof plus negative stale/wrong scope/relevant path/manifest/case, check true actual execution counts and full releases unaffected. Adopt only proved difference; otherwise report existing mechanism sufficient.
- verification: cargo test --offline --locked --test native_core_behaviors v299_verification_tiers_preserve_scope_and_equivalent_execution
- owner: Single verification writer; independent evidence review; rollback scoped code/guidance.

### T011
- objective: Bounded plan fingerprint/invalidation correction
- depends_on: [T006]
- scope: src/guard/plan.rs, tests/plan_intelligence.rs, research/validation/v2-9-11-task-invalidation.md
- read_only_deps: src/guard/fingerprint.rs, src/guard/runs.rs, tests/run_intelligence.rs, research/validation/v2-9-11-reconciliation-baseline.md
- reqs: REQ5, INV1, INV2, INV6
- acceptance_criteria:
  - AC1: Characterize existing contract/directed prerequisite closure; correct only reproducible noncontract prose/format over-invalidation with provable normalized identity; unchanged task evidence remains valid.
  - AC2: Material AC/cmd/ownership/scope/contract/consumer/dependency changes revoke affected results and true transitive prerequisites; unknown/global conservative invalidate; no fingerprint schema migration or guessing semantic equivalence, no new graph.
- verification: cargo test --offline --locked --test plan_intelligence selective_invalidation
- owner: Single plan writer; independent contract reviewer; revert scoped change, preserve existing fp format.

### T012
- objective: Native run reconciliation regression
- depends_on: [T011]
- scope: src/guard/runs.rs, tests/run_intelligence.rs, research/validation/v2-9-11-run-reconciliation.md
- read_only_deps: src/guard/plan.rs, src/guard/verify.rs, research/validation/v2-9-11-task-invalidation.md
- reqs: REQ5, INV1, INV2, INV4, INV6
- acceptance_criteria:
  - AC1: If consumer-specific gap remains, extend existing run-check reconciliation only. Validate actual affected/unaffected DAG sets on change, independent added task, removed dependency and resume; valid past receipt preserved only with current verified contract and dependencies.
  - AC2: Negative stale worker/receipt or ownership, actual invalidation and output readiness; no old claims/recovery feature or mutation. Record actual reductions vs baseline.
- verification: cargo test --offline --locked --test run_intelligence s03_selective_transitive_invalidation_diamond_dag -- --exact
- owner: One run writer; independent state reviewer; rollback scoped corrections.

### T013
- objective: Adaptive review depth and convergence
- depends_on: [T008,T010,T012]
- scope: review-loop/hierarchical.md, review-loop/convergence.md, review-loop/strategy.md, research/validation/v2-9-11-review-depth.md
- read_only_deps: src/guard/ledger.rs, src/guard/inventory.rs, tests/eval_contracts.rs, review-loop/spec.md, workflows/ship.md
- reqs: REQ6, INV1, INV3, INV5, INV6
- acceptance_criteria:
  - AC1: Audit risk-derived dispatch, dedup/root cause/stagnation and actual unchanged evidence re-review. Preserve full mandatory coverage and independences, CRITICAL comprehensive, HIGH triggered specialists; no new review contract or role. Adopt only observed redundant operation.
  - AC2: Actual low/medium/high/critical matrix, unchanged proof vs changed evidence, recurring finding and exhausted budget controls; report commands/reviews avoided and residual false blockers.
- verification: cargo test --offline --locked --test eval_contracts
- owner: Guidance writer; independent review quality reviewer; rollback scoped instructions.

### T014
- objective: Review budget feasibility and planning
- depends_on: [T013]
- scope: src/guard/ledger.rs, tests/review_convergence_acceptance.rs, research/validation/v2-9-11-budget.md
- read_only_deps: src/guard/inventory.rs, src/guard/scope.rs, src/config.rs, review-loop/spec.md
- reqs: REQ6, INV1, INV3, INV6
- acceptance_criteria:
  - AC1: Reuse existing capacity-feasibility, proposal and adaptive verified growth; improve only reproduced headroom/remaining mandatory obligation diagnostic gap. Explicit cap unchanged, no additive/repeated grants, no reset; genuine root-cause progress vs repeated opinion.
  - AC2: Exact cap/deficit/unknown shared coordination, explicit restrictions, material growth vs unchanged dispatch and exhausted negative; actual spent charges and headroom; no silent increase or success on exhaustion.
- verification: cargo test --offline --locked --test review_convergence_acceptance v297_adaptive_capacity
- owner: One ledger writer; independent accounting reviewer; rollback scoped diagnostic/behavior.

### T015
- objective: Portable installation policy and local pointer
- depends_on: [T006]
- scope: src/adapters/product.rs, src/fs.rs, tests/adapters_and_hosts.rs, docs/configuration.md, adapters/README.md, workflows/ship.md, research/validation/v2-9-11-installation.md
- read_only_deps: src/config.rs, tests/config_and_routing.rs, adapters/codex/README.md, adapters/antigravity/README.md
- reqs: REQ7, INV1, INV4, INV5
- acceptance_criteria:
  - AC1: Confirmed baseline absolute `.b3/home` tracked machine-local path. Evaluate smallest compatible local pointer/shared policy/version pin separation with exact origin and two distinct same-commit checkouts. Preserve legacy verified pointer reads, explicit/env precedence and relocation safety.
  - AC2: Tracked legacy pointer detected and actionable migration guidance (no silent index modification), actual before/after user/config/index bytes, missing/stale binary and invalid/reparse/UNC negatives, no schema unless demonstrated.
- verification: cargo test --offline --locked --test adapters_and_hosts product_attach_sync_smart_b3_home_and_model_preferences
- owner: Single install writer; independent adapter/filesystem reviewer; rollback scoped source/guidance without deleting user paths.

### T016
- objective: CLI and hook readiness diagnostics
- depends_on: [T015]
- scope: src/cli.rs, src/hook/mod.rs, src/hook/install.rs, tests/hook_integration.rs, tests/config_and_routing.rs, scripts/README.md, research/validation/v2-9-11-readiness.md
- read_only_deps: src/fs.rs, src/config.rs, src/adapters/product.rs
- reqs: REQ7, INV1, INV5
- acceptance_criteria:
  - AC1: Existing configured/installed/effective/live-verified states and exit codes/JSON remain stable. Improve only actual missing diagnostics and next steps in existing CLI/hook commands; stale binary, missing hook, unsupported host, invalid config and custom settings tested.
  - AC2: Dry-run and error preservation, explicit recovery/undo instructions; actual CLI verification distinct from live IDE NOT_VERIFIED. No new command or adapter fork.
- verification: cargo test --offline --locked --test hook_integration pr5_claude_precompact_unsupported_hosts_and_hook_status_matrix
- owner: CLI/hook writer; independent compatibility reviewer; revert scoped diagnostics.

### T017
- objective: Installation and upgrade lifecycle regression
- depends_on: [T016]
- scope: research/validation/v2-9-11-install-lifecycle.md
- read_only_deps: tests/bootstrap_lifecycle.rs, tests/adapters_and_hosts.rs, tests/config_and_routing.rs, tests/hook_integration.rs, scripts/bootstrap-b3.ps1, scripts/bootstrap-b3.sh
- reqs: REQ7, INV1, INV5
- acceptance_criteria:
  - AC1: Actual fresh, upgrade, rollback, wrong version/checksum/ownership, uninstall/undo with isolated roots; two pinned paths, preserve user files, config/index and supported Windows/Linux/macOS contract.
  - AC2: Record exact native bootstrap/adapter tests, installation limitations and negative controls, no actual user installation mutation.
- verification: cargo test --offline --locked --test bootstrap_lifecycle
- owner: Independent lifecycle tester; report-only.

### T018
- objective: Real Vitest producer/consumer proof
- depends_on: [T006]
- scope: tests/guard_security_and_behavior.rs, research/validation/v2-9-11-vitest-proof.md
- read_only_deps: src/guard/verify.rs, src/guard/test_proof.rs, research/validation/v2-9-7-vitest-evidence.md
- reqs: REQ8, INV1, INV2, INV5, INV6
- acceptance_criteria:
  - AC1: Use actual pinned Vitest and real React/TS/Node producer-consumer fixture outside production; intended failing assertion then corrected PASS, unchanged consumer, alternative valid implementation. Existing runner-neutral b3-test-results-v1 exact file/suite/case, no new adapter unless reproducible gap.
  - AC2: Negative stale, wrong source/ambiguous/duplicate/missing required/zero selected/skipped and valid alternative; actual command/runner version/raw evidence, no broad support claim. If runner unavailable, report BLOCKED, do not fabricate.
- verification: cargo test --offline --locked --test guard_security_and_behavior v292_required_case_proof_portable_b3_schema_and_disambiguation
- owner: Test proof owner; independent producer/consumer grader; rollback scoped fixture/report.

### T019
- objective: Optional spec–preview–review pilot
- depends_on: [T018]
- scope: research/validation/v2-9-11-preview-pilot.md
- read_only_deps: skills/engineering/specification-engineering/SKILL.md, workflows/feature-implementation.md, workflows/ship.md, research/validation/v2-9-11-vitest-proof.md
- reqs: REQ8, INV2, INV5, INV6
- acceptance_criteria:
  - AC1: Representative React UI or API contract, two optional previews tied to actual acceptance/revision, changed affected slice replan, negative state and unchanged consumer separately behavior-tested.
  - AC2: No mandatory preview/spec or new infrastructure; measure actual evidence and unknowns, adopt guidance only with proved benefit. If optional preview cannot be executed, complete this evaluation report with explicit DEFERRED/NOT_APPLICABLE and the concrete reason; no fabricated behavioral PASS and no block on independent required work.
- verification: git diff --check
- owner: Read-only pilot evaluator; independent grading, report-only.

### T020
- objective: Bounded recovery diagnostics evaluation
- depends_on: [T010,T017]
- scope: research/validation/v2-9-11-recovery-diagnostics.md
- read_only_deps: src/guard/verify.rs, src/guard/verify/recovery.rs, src/guard/runs.rs, tests/run_intelligence.rs, research/validation/v2-9-10-verification-recovery-outcome.md
- reqs: REQ8, INV1, INV2, INV5
- acceptance_criteria:
  - AC1: Disposable interrupted verification/lost-session/cancellation, synthetic sensitive data only, distinguish requested cancellation vs confirmed termination, partial proof rejects, cleanup and bounded/truncated output.
  - AC2: Document actual diagnostic gaps, use existing supported mechanisms, no new recovery architecture or legacy campaign reactivation. If an approved narrow correction demonstrably needed, replan scoped task with actual source and negative control before edit, not speculative.
- verification: cargo test --offline --locked --test run_intelligence v2910_f10_verify_recovery_status_is_read_only
- owner: Read-only diagnostic evaluator; independent reviewer; report-only.

### T021
- objective: Matched before/after evaluation
- depends_on: [T014,T017,T019,T020]
- scope: research/validation/v2-9-11-before-after.md
- read_only_deps: research/validation/v2-9-11-baseline-measurements.md, research/validation/v2-9-11-review-reuse-controls.md, research/validation/v2-9-11-impact-verification.md, research/validation/v2-9-11-run-reconciliation.md, research/validation/v2-9-11-budget.md, research/validation/v2-9-11-install-lifecycle.md
- reqs: REQ9, INV2, INV3, INV6
- acceptance_criteria:
  - AC1: Freeze exact baseline/candidate inputs and actual binary SHA, matched five repeats practical, mean/median/min/max/SD, actual commands/test/charge/invalidated/reused/full count, false blockers/missed defects and elapsed. Targets 50% review invalidation, 30% full, 50% task invalidation, 30% repeats only where valid denominators; no fabricated claims.
  - AC2: Zero unsafe reuse/required test omissions in controls; retain or reject adopted optimization based on actual data, independent recompute. Preserve historical attempts, no benchmark platform or token estimates.
- verification: git diff --check
- owner: Parent measurement writer; independent statistics/evidence reviewer; report-only.

### T022
- objective: Cumulative review and native task reconciliation
- depends_on: [T021]
- scope: research/validation/v2-9-11-completion.md, CHANGELOG.md, docs/roadmap.md
- read_only_deps: research/validation/v2-9-11-master-plan.md, research/validation/v2-9-11-before-after.md, review-loop/spec.md, workflows/ship.md
- reqs: REQ9, INV1, INV2, INV3, INV4, INV5
- acceptance_criteria:
  - AC1: Reconcile all task actual status using native current run-check, exact receipt/approach, preserve valid evidence, no exception. Native current inventory, preflight/ledger history/charges and required review units, specialists, cross/final actual independent. Fix only confirmed blocker/regression, no new scope.
  - AC2: Changelog unreleased actual delivered/deferred decisions, roadmap and evidence accuracy; no fabricated native PASS. Promptly commit/push and update single Draft PR.
- verification: b3 guard plan-check --plan-path research/validation/v2-9-11-master-plan.md
- owner: Parent integration owner plus independent cumulative specialists; scoped rollback only.

### T023
- objective: Exact final verification and Draft handoff
- depends_on: [T022]
- scope: research/validation/v2-9-11-final-verification.md
- read_only_deps: research/validation/v2-9-11-master-plan.md, research/validation/v2-9-11-completion.md, Cargo.toml, Cargo.lock, docs/roadmap.md
- reqs: REQ9, INV1, INV2, INV3, INV4, INV5, INV6
- acceptance_criteria:
  - AC1: Freeze exact committed candidate and current main/merge preview, native scope/plan/receipt/ledger and independent review, full locked native, fmt/Clippy/locked builds/MSRV, eval/Node/Vitest/adapter/context/mechanical/symbol/docs and required cross-platform CI under existing contract (Draft hosted jobs may be skipped; report precise blocker without toggling state absent owner instruction). Record true counts/exit/durations and evidence hashes; exact same input reuse only if valid.
  - AC2: Update one Draft PR and report technical/native governance/readiness, limitations and deferred items; no merge/tag/release. Current candidate proof stored outside tracked tree after freeze; no invented receipt or review.
- verification: cargo test --offline --locked
- owner: Parent final verification, independent reviewers; revert only confirmed scoped changes, retain failures.

## Completion criteria
All authorized tasks have actual observed disposition and independent coverage, all required current gates actually pass or precise blocker/DEFERRED/UNKNOWN stated. Document measurable before/after effects with genuinely comparable evidence and zero demonstrated unsafe reuse. Preserve native ledger/accounting, old claims and evidence; no v2.9.10 exception inheritance. Current exact full verification/CI and native governance separate, no fake acceptance, single Draft PR, no merge/tag/release. v2.9.12 and distribution editions deferred.

## Plan changes
- v1: Owner-approved scope and independent read-only source audit; define eight waves, characterization-first adoption and actual evidence boundaries. No implementation or measured improvement presumed.
- v2: Owner-requested factual release-documentation correction after confirmed v2.9.10 publication; extend T001 write scope to the seven exact documentation files, preserving original global scope, all 23 task identities, original dependencies and semantic obligations. No inherited release exception or new implementation scope.

- Handover checkpoint (2027-01-02; non-semantic status only, v2 contract unchanged): Owner stopped implementation and transferred orchestration to Antigravity. T001 was accepted in the prior native run; T002, T004 and T005 characterization reviewed but not accepted as campaign tasks; T003 Node proof reviewed and separate Windows Vitest supplement WIP; T006 not frozen or accepted; T007–T023 not started. See [handover](v2-9-11-handover.md) for exact evidence, blockers and next actions. No task/dependency/invariant amendment or release authorization.

### FINAL OWNER REVIEW — F01–F05 (2027-01-02 remediation mapping; 23 tasks & contracts unchanged)

| ID | Priority | Related Task | Root Cause / Evidence | Affected Files | Required Correction & Acceptance Criteria | Verification Command | Status | Commit |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| F01 | P1 | T021 | `v2-9-11-before-after.md` lacked matched 5-repeat release-binary statistics (mean/median/min/max/SD, binary SHA-256, execution counts, independent recomputation). | `research/validation/v2-9-11-before-after.md` | Execute matched 5-repeat v2.9.10 vs v2.9.11 release-binary measurements on affected scenarios, preserve valid Wave 1 evidence, recompute stats via independent reviewer. | `git diff --check` | VERIFIED | `da95c6e` |
| F02 | P1 | T022 | Authoritative Ship run lacked `{RUN_DIR}/progress.md` (`RUN_BLOCKED`) and native Review Ledger (`review-loop/final/ledger.md`); T007 referenced `T002.verify`. | `research/validation/v2-9-11-completion.md` (+ `{RUN_DIR}/progress.md`, `{RUN_DIR}/review-loop/final/ledger.md`) | Reconcile `{RUN_DIR}/progress.md` via `run-check`, initialize & complete native Review Ledger with genuine independent unit/specialist/cross/final reviews, issue dedicated `T007.verify`. | `b3 guard plan-check --plan-path research/validation/v2-9-11-master-plan.md` | VERIFIED | containing commit |
| F03 | P2 | T016 | `verify_git_hooks` (`src/hook/install.rs:1633-1662`) aggregated `Some(bin)` across hooks; losing `B3_BIN=` in one hook while others remained valid falsely reported `effective=READY`. | `src/hook/install.rs`, `tests/hook_integration.rs` | Reproduce RED, inspect every required Git hook (`pre-commit`, `pre-push`, `pre-merge-commit`) independently, name failing hook in `effective=NOT_READY`, preserve `VERIFY_OK` RC 0, add table-driven regression tests. | `cargo test --offline --locked --test hook_integration v2911_f03_` | VERIFIED | `734479a` |
| F04 | P2 | T023 | Verified code candidate was `99adcb0` while PR HEAD was `f8e1398` (docs-only delta); after F03/F05 code edits, exact final full verification must run on frozen integrated candidate. | `research/validation/v2-9-11-final-verification.md` | Freeze integrated candidate post-F03/F05, run full `cargo test --offline --locked`, MSRV 1.75.0, `fmt`, `clippy`, release build, `context`, `plan-check`, `run-check`, `review-ledger check`, document platform/CI status honestly. | `cargo test --offline --locked` | VERIFIED | `da95c6e` + containing commit |
| F05 | P2 | T015, T016, T017 | Targeted regression coverage needed for genuine v2.9.10 legacy `.gitignore`, pointer precedence, post-migration reinstall, stale-local fallback, and expanded hook readiness matrix (dir/PATH/spaces/deleted-after-install). | `tests/adapters_and_hosts.rs`, `tests/hook_integration.rs` | Add focused, non-duplicate table-driven regression tests covering F05.1 portable installation matrix and F05.2 hook readiness matrix across supported hosts. | `cargo test --offline --locked --test adapters_and_hosts --test hook_integration` | VERIFIED | `734479a`, `3d13de0` |
