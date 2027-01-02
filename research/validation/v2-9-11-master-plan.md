# v2.9.11 Master Plan — Adaptive Governance, Execution Efficiency & Developer Experience
- plan_id: v2911-adaptive-governance-dx
- version: 3
- source: Owner-approved v2.9.11 expanded campaign (13 Waves / 48 tasks), 2027-01-02; [roadmap](../../docs/roadmap.md#v2911--developer-experience--product-integration)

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
Baseline main `3b849e6f8e3dc87bd6a5c7330284b3f689573b74`, tree `78fb6cdb788bc8496dcac5c1a8e6db319ba4b830`, v2.9.10 tag/merge verified; actual release publication must be verified separately before baseline measurements/adoption. `release/v2.9.11`, one clean isolated Ship run, Parent single integration writer. Thirteen approved waves (Waves 1–8 original scope `T001`–`T023` + Waves 9–13 owner-authorized expansion `T024`–`T048`); implementation only for measured and independently reviewed bounded gaps. Local PC preferred for native tests, isolated independent read-only workers; no Codex CLI. Package version remains 2.9.10 throughout this development campaign; bumping package version, release pins, merge, tag and publication require separate owner release authorization. Each wave records actual candidate and evidence before next step; promptly commit scoped verified work.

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

### T024
- objective: Incremental review affected-scope resolution (Wave 9)
- depends_on: [T007,T008]
- scope: src/guard/scope.rs, src/guard/inventory.rs, tests/guard_security_and_behavior.rs, research/validation/v2-9-11-wave9-review-opt.md
- read_only_deps: src/guard/ledger.rs, review-loop/spec.md, research/validation/v2-9-11-review-invalidation.md
- reqs: REQ3, INV1, INV3, INV6
- acceptance_criteria:
  - AC1: Improve affected-scope resolution for incremental review (`diff-scope --prev-sha` / `review-inventory`) using explicit changed-file, symbol/contract, and test/config classification while strictly preserving conservative fallback on unknown/dynamic/policy/global deltas.
  - AC2: Positive isolated-delta tests prove unaffected units/paths are cleanly separated for advisory delta targeting; negative shared-contract/policy/unknown tests prove conservative widening.
- verification: cargo test --offline --locked --lib --test guard_security_and_behavior v2911_r04_
- owner: Wave 9 review-opt owner; independent reviewer; revert scoped diff only.

### T025
- objective: Review finding deduplication with root-cause provenance (Wave 9)
- depends_on: [T024]
- scope: src/guard/ledger.rs, tests/review_convergence_acceptance.rs, review-loop/convergence.md
- read_only_deps: review-loop/spec.md, review-loop/strategy.md
- reqs: REQ3, REQ6, INV1, INV3
- acceptance_criteria:
  - AC1: Support structured semantic finding deduplication (root cause + location/behavior identity, not title-only) while preserving reviewer provenance, severity, and reopen semantics on regression.
  - AC2: Positive dedup test merges duplicate reports of same root cause without losing provenance; negative tests keep distinct root causes separate and reopen fixed findings on regression.
- verification: cargo test --offline --locked --lib --test review_convergence_acceptance v2911_
- owner: Wave 9 review-opt owner; independent accounting reviewer.

### T026
- objective: Delta-only re-review after correction (Wave 9)
- depends_on: [T025]
- scope: review-loop/strategy.md, review-loop/convergence.md, tests/eval_contracts.rs
- read_only_deps: src/guard/scope.rs, src/guard/ledger.rs, review-loop/spec.md
- reqs: REQ3, REQ6, INV1, INV3, INV5
- acceptance_criteria:
  - AC1: Codify delta-only re-review routing (`diff-scope --prev-sha`) after targeted fixes so unchanged valid units are not unconditionally re-reviewed, while automatically widening on contract, boundary, shared-behavior, or unknown impact.
  - AC2: Preserve mandatory cumulative/final gate and verify via `eval_contracts` without growing always-on context.
- verification: cargo test --offline --locked --test eval_contracts
- owner: Wave 9 review-opt owner; independent review-quality reviewer.

### T027
- objective: Adaptive review termination criteria (Wave 9)
- depends_on: [T026]
- scope: review-loop/convergence.md, review-loop/strategy.md, tests/eval_contracts.rs
- read_only_deps: review-loop/hierarchical.md, review-loop/spec.md
- reqs: REQ6, INV1, INV3, INV5
- acceptance_criteria:
  - AC1: Clearly distinguish blocking defects/regressions from optional suggestions, style preferences, duplicates, and out-of-scope observations so review loops terminate cleanly once blocking items are resolved and verified.
  - AC2: Prevent dropping confirmed defects on iteration cap and require approach change/escalation on repeated unchanged findings.
- verification: cargo test --offline --locked --test eval_contracts
- owner: Wave 9 review-opt owner; independent review-quality reviewer.

### T028
- objective: Review Ledger consumption optimization (Wave 9)
- depends_on: [T025,T027]
- scope: src/guard/ledger.rs, tests/review_convergence_acceptance.rs, research/validation/v2-9-11-wave9-review-opt.md
- read_only_deps: review-loop/spec.md, src/guard/inventory.rs
- reqs: REQ3, REQ6, INV1, INV3, INV6
- acceptance_criteria:
  - AC1: Prevent accidental duplicate ledger charge consumption on identical-snapshot re-submissions (`--idempotent` or exact duplicate detection without mutating/erasing historical charges or bypassing mandatory charges).
  - AC2: Preserve exact accounting, capacity cap, archive immutability, and explicit-cap restriction; add positive idempotency and negative distinct-review charge tests.
- verification: cargo test --offline --locked --test review_convergence_acceptance v2911_
- owner: Wave 9 governance/ledger owner; independent accounting reviewer.

### T029
- objective: Impact-based test selection diagnostics for React/TS/Node/Vitest/Rust (Wave 10)
- depends_on: [T009,T010]
- scope: src/guard/scope.rs, tests/guard_security_and_behavior.rs, research/validation/v2-9-11-wave10-test-opt.md
- read_only_deps: src/guard/verify.rs, workflows/references/static-analysis.md
- reqs: REQ4, INV1, INV2, INV5, INV6
- acceptance_criteria:
  - AC1: Emit actionable `suggested_test_targets` / impact hints in `diff-scope` for changed Rust integration tests, Node/TS/React/Vitest files, and docs-only deltas while strictly preserving mandatory `FULL` on critical/manifest/contract/config/unknown changes.
  - AC2: Positive tests verify targeted test selection hints on isolated React/TS/Rust/docs diffs; negative tests verify mandatory `FULL` and conservative widening on shared contracts/manifests/unknown impact.
- verification: cargo test --offline --locked --lib --test guard_security_and_behavior -- v2911_w9_w10_ v2911_r04_r05_
- owner: Wave 10 test-opt owner; independent verification reviewer.

### T030
- objective: Test execution deduplication (Wave 10)
- depends_on: [T029]
- scope: src/guard/verify.rs, tests/native_core_behaviors.rs, research/validation/v2-9-11-wave10-test-opt.md
- read_only_deps: src/guard/scope.rs, workflows/references/static-analysis.md
- reqs: REQ4, INV1, INV2, INV6
- acceptance_criteria:
  - AC1: Audit and verify equivalent verification deduplication (`VerifyExecutionClaim`, `--reuse-from auto`, exact command/env/scope/required-case identity) and fix any reproducible duplicate-execution gap without allowing stale, subset-for-superset, or skipped-case reuse.
  - AC2: Positive equivalence & negative stale/subset/skipped tests pass cleanly.
- verification: cargo test --offline --locked --test native_core_behaviors --test guard_security_and_behavior -- v299_verification_tiers_preserve_scope_and_equivalent_execution v24_adaptive_verify_scope_recommendation_and_auto_reuse v299_t005_equivalent_execution_ownership_signal_barrier v292_required_case_proof_portable_b3_schema_and_disambiguation
- owner: Wave 10 test-opt owner; independent verification reviewer.

### T031
- objective: Dependency-aware parallel test execution planning (Wave 10)
- depends_on: [T030]
- scope: workflows/references/static-analysis.md, workflows/references/dispatch-naming.md, research/validation/v2-9-11-wave10-test-opt.md
- read_only_deps: src/guard/verify.rs, src/config.rs
- reqs: REQ4, INV2, INV4, INV5
- acceptance_criteria:
  - AC1: Document and enforce concrete Cargo single-invocation multi-target batching, target-lock avoidance, Windows/WSL2 isolated target-dir separation, and serial vs parallel test group classification.
  - AC2: Zero custom scheduler daemon; preserve child-process failure propagation and test isolation.
- verification: b3 context measure --strict
- owner: Wave 10 test-opt owner; independent reviewer.

### T032
- objective: Verification result reuse controls and negative proofs (Wave 10)
- depends_on: [T030]
- scope: tests/native_core_behaviors.rs, research/validation/v2-9-11-wave10-test-opt.md
- read_only_deps: src/guard/verify.rs, src/guard/scope.rs
- reqs: REQ4, INV1, INV2, INV6
- acceptance_criteria:
  - AC1: Verify legitimate reuse on unchanged inputs/command/env/coverage and prove invalidation on config, dependency, test, output, missing-receipt, stale-candidate, partial-coverage, and interrupted-execution negatives.
  - AC2: Reuse existing `b3-verify-v1` engine with zero new cache framework.
- verification: cargo test --offline --locked --test native_core_behaviors --test guard_security_and_behavior -- v2911_r09_t032_ adaptive_verify_reuse_scope_all_and_invalidation adaptive_verify_command_env_and_full_scope_hardening verify_run_reuse_interruption_write_failure_and_env_provenance v299_t012_explicit_parser_and_results_path_reuse_contract v292_required_case_proof_portable_b3_schema_and_disambiguation
- owner: Wave 10 test-opt owner; independent reviewer.

### T033
- objective: Resource-aware concurrency guidance and bounded defaults (Wave 10)
- depends_on: [T031,T032]
- scope: src/config.rs, tests/config_and_routing.rs, research/validation/v2-9-11-wave10-test-opt.md
- read_only_deps: workflows/references/static-analysis.md
- reqs: REQ4, INV2, INV5, INV6
- acceptance_criteria:
  - AC1: Verify bounded concurrency defaults (`parallel.max_concurrency`, `auto` resolution, conservative fallback when hardware unknown) and document measured resource-aware scheduling for Windows/WSL2 without OOM or lock contention.
  - AC2: Regression tests confirm `auto` and explicit bounds preserve compatibility and fail closed on invalid values.
- verification: cargo test --offline --locked --test config_and_routing
- owner: Wave 10 test-opt owner; independent reviewer.

### T034
- objective: Automatic continuation and blocker handling (Wave 11)
- depends_on: [T011,T012]
- scope: workflows/ship.md, workflows/references/ship-resume.md, research/validation/v2-9-11-wave11-execution.md
- read_only_deps: src/guard/runs.rs, src/guard/plan.rs
- reqs: REQ5, INV4, INV5
- acceptance_criteria:
  - AC1: Codify structured blocker classification (technical, missing-input, env, dependency, authz, reviewer, CI, governance, optional) and non-blocking continuation so eligible independent tasks continue while blocked dependents wait cleanly.
  - AC2: Preserve mandatory dependency ordering and never assume owner authorization; static context remains within cap.
- verification: b3 context measure --strict
- owner: Wave 11 execution-quality owner; independent reviewer.

### T035
- objective: Dependency-aware task scheduling across waves (Wave 11)
- depends_on: [T034]
- scope: src/guard/plan.rs, tests/plan_intelligence.rs, workflows/references/dispatch-naming.md
- read_only_deps: src/guard/runs.rs, workflows/ship.md
- reqs: REQ5, INV4, INV5
- acceptance_criteria:
  - AC1: Verify cross-wave eligible task selection (`plan-check` / `check-wave --partition`) allows independent tasks across waves to start as soon as their DAG prerequisites are met while preserving mandatory phase gates and disjoint file ownership.
  - AC2: Regression test proves cross-wave independent eligibility and blocked-dependent protection on a multi-wave DAG.
- verification: cargo test --offline --locked --test plan_intelligence --test guard_security_and_behavior -- single_independent_chains_diamonds_and_fan_graphs continuous_wave_abcde_release_with_active_and_verified_dirty_scope continuous_wave_cross_wave_
- owner: Wave 11 execution-quality owner; independent reviewer.

### T036
- objective: Scope creep prevention protocol (Wave 11)
- depends_on: [T034]
- scope: workflows/ship.md, workflows/feature-implementation.md, research/validation/v2-9-11-wave11-execution.md
- read_only_deps: rules/engineering-principles.md, docs/precedence.md
- reqs: REQ5, INV4, INV5
- acceptance_criteria:
  - AC1: Codify classification of mid-execution discoveries (required AC fix, direct regression, mandatory prerequisite, owner-authorized expansion vs optional improvement/future feature/unrelated cleanup) so optional refactors go to brief backlog instead of expanding scope.
  - AC2: Preserve zero always-on context growth (`<= 13,567 B`, 0 warnings).
- verification: b3 context measure --strict
- owner: Wave 11 execution-quality owner; independent reviewer.

### T037
- objective: Progress checkpoint and incremental push policy (Wave 11)
- depends_on: [T034]
- scope: workflows/ship.md, workflows/references/ship-resume.md, research/validation/v2-9-11-wave11-execution.md
- read_only_deps: workflows/references/pr-template.md
- reqs: REQ5, INV4, INV5
- acceptance_criteria:
  - AC1: Codify logical-milestone checkpoint and incremental push workflow (including pushing completed independent work while another task is blocked, verifying remote HEAD, and keeping local-only status honest when push is unauthorized).
  - AC2: Zero empty commits, zero force-push, zero unrelated dirty-file staging.
- verification: b3 context measure --strict
- owner: Wave 11 execution-quality owner; independent reviewer.

### T038
- objective: Evidence-based task completion enforcement (Wave 11)
- depends_on: [T034,T035]
- scope: workflows/ship.md, workflows/references/ship-templates.md, tests/eval_contracts.rs, research/validation/v2-9-11-wave11-execution.md
- read_only_deps: src/guard/runs.rs, rules/verification.md
- reqs: REQ1, REQ5, INV1, INV2, INV6
- acceptance_criteria:
  - AC1: Enforce strict separation of disposition vs delivery (`IMPLEMENTED`, `VERIFIED`, `REVIEWED`, `ACCEPTED`, `BLOCKED`, `DEFERRED`, `NOT_APPLICABLE`, `ALREADY_SUFFICIENT`, `NOT_DEMONSTRATED`) mapped cleanly onto existing native schema, requiring executed proof + controls for `ALREADY_SUFFICIENT` and forbidding `DONE` on missing evidence.
  - AC2: `eval_contracts` and `context measure --strict` pass with zero warnings.
- verification: cargo test --offline --locked --test eval_contracts
- owner: Wave 11 execution-quality owner; independent reviewer.

### T039
- objective: Stalled execution detection and recovery guidance (Wave 11)
- depends_on: [T034,T038]
- scope: review-loop/convergence.md, workflows/references/ship-resume.md, research/validation/v2-9-11-wave11-execution.md
- read_only_deps: src/guard/runs.rs, workflows/ship.md
- reqs: REQ5, REQ6, INV1, INV5
- acceptance_criteria:
  - AC1: Codify concrete stall signatures (repeating identical failed command, unchanged review finding, repeated planning without edits, repeated full suite without code delta) and deterministic recovery actions (identify signature, gather missing input, change approach, shrink repro, continue independent task, escalate when needed) with zero background daemon.
  - AC2: Preserve fail-closed verification (never drop tests or treat timeout as PASS).
- verification: b3 context measure --strict
- owner: Wave 11 execution-quality owner; independent reviewer.

### T040
- objective: Lightweight execution path for XS/S low-risk tasks (Wave 12)
- depends_on: [T013,T016]
- scope: workflows/feature-implementation.md, workflows/ship.md, research/validation/v2-9-11-wave12-lightweight-handover.md
- read_only_deps: src/guard/scope.rs, rules/engineering-principles.md
- reqs: REQ6, REQ7, INV1, INV5
- acceptance_criteria:
  - AC1: Streamline XS (implement → relevant verification) and S (brief plan → implement → targeted test → risk-based review) fast paths without requiring full Master Plan ceremonies, while strictly preserving automatic promotion on auth/authz, data integrity, shared API contracts, migrations, critical workflows, or release infra.
  - AC2: Verify high-risk small-LOC override remains enforced by native `diff-scope` / `review-inventory`.
- verification: b3 context measure --strict
- owner: Wave 12 lightweight/handover owner; independent reviewer.

### T041
- objective: Adaptive workflow selection routing (Wave 12)
- depends_on: [T040]
- scope: workflows/feature-implementation.md, workflows/references/context-routing.md, research/validation/v2-9-11-wave12-lightweight-handover.md
- read_only_deps: src/guard/scope.rs, src/config.rs
- reqs: REQ6, REQ7, INV5
- acceptance_criteria:
  - AC1: Define explicit XS/S/M/L/XL adaptive workflow routing matrix based on size, risk, module blast radius, and existing plan without requiring users to declare size manually, upgrading dynamically when newly discovered impact raises risk.
  - AC2: Preserve existing 14 commands and backward workflow compatibility.
- verification: b3 context measure --strict
- owner: Wave 12 lightweight/handover owner; independent reviewer.

### T042
- objective: Standardized cross-agent handover contract and native generator (Wave 12)
- depends_on: [T037,T038]
- scope: src/guard/runs.rs, tests/run_intelligence.rs, workflows/references/ship-resume.md, research/validation/v2-9-11-wave12-lightweight-handover.md
- read_only_deps: research/validation/v2-9-11-handover.md, workflows/references/ship-templates.md
- reqs: REQ7, INV1, INV4, INV5
- acceptance_criteria:
  - AC1: Enhance `b3 guard run-check --resume-packet` (existing native command, zero new command) to include portable cross-agent handover fields (branch, HEAD, run_id, completed/in-progress/remaining tasks, blockers, next eligible action, authorization boundary note) using shared Git/Markdown artifacts without relying on private conversation state or transferring host-specific approval.
  - AC2: Positive & negative tests in `tests/run_intelligence.rs` verify cross-agent resume packet fields, stale-HEAD detection, and non-transfer of host approval.
- verification: cargo test --offline --locked --test run_intelligence v2911_w12_
- owner: Wave 12 lightweight/handover owner; independent reviewer.

### T043
- objective: Resume from existing checkpoint across hosts/sessions (Wave 12)
- depends_on: [T042]
- scope: workflows/references/ship-resume.md, tests/run_intelligence.rs, research/validation/v2-9-11-wave12-lightweight-handover.md
- read_only_deps: src/guard/runs.rs, workflows/ship.md
- reqs: REQ7, INV1, INV4, INV5
- acceptance_criteria:
  - AC1: Verify deterministic resume across same-host new session, cross-host same branch, updated remote HEAD, missing local evidence, partial handover, interrupted task, invalidated dependency, and active ownership conflict without restarting the campaign or trusting stale checkpoints.
  - AC2: Regression tests cover stale-checkpoint and ownership-conflict fail-closed behavior.
- verification: cargo test --offline --locked --test run_intelligence v2911_w12_
- owner: Wave 12 lightweight/handover owner; independent reviewer.

### T044
- objective: Context loading optimization and progressive disclosure audit (Wave 12)
- depends_on: [T040,T041]
- scope: workflows/references/context-routing.md, research/validation/v2-9-11-wave12-lightweight-handover.md
- read_only_deps: src/context/mod.rs, tests/eval_contracts.rs
- reqs: REQ7, INV5, INV6
- acceptance_criteria:
  - AC1: Audit static always-on bytes (`<= 13,567 B`, 0 warnings), on-demand load slices, and progressive disclosure guidance so agents avoid whole-repo scans and repeated doc reads while preserving mandatory rules.
  - AC2: Report exact static byte measurements (`b3 context measure --strict`) without inferring runtime tokens.
- verification: b3 context measure --strict
- owner: Wave 12 lightweight/handover owner; independent reviewer.

### T045
- objective: Matched performance evaluation for expanded 13-Wave candidate (Wave 13)
- depends_on: [T028,T033,T039,T044]
- scope: research/validation/v2-9-11-before-after.md
- read_only_deps: research/validation/v2-9-11-baseline-measurements.md, research/validation/v2-9-11-wave9-review-opt.md, research/validation/v2-9-11-wave10-test-opt.md, research/validation/v2-9-11-wave11-execution.md, research/validation/v2-9-11-wave12-lightweight-handover.md
- reqs: REQ9, INV2, INV3, INV6
- acceptance_criteria:
  - AC1: Execute matched 5-repeat release-vs-release measurements comparing published v2.9.10 against final expanded v2.9.11 candidate across review optimization, test selection, portable installation, hook readiness, cross-agent handover resume-packet, and static context budget; record exact binary SHAs, mean/median/min/max/SD, counts, and honest hypothesis verdicts.
  - AC2: Independent reviewer recomputes all statistics from raw observations; zero fabricated claims or runtime token inferences.
- verification: git diff --check
- owner: Wave 13 evaluation owner; independent statistics reviewer.

### T046
- objective: Cross-workflow regression suite (Wave 13)
- depends_on: [T045]
- scope: tests/guard_security_and_behavior.rs, research/validation/v2-9-11-cross-workflow-regression.md
- read_only_deps: tests/review_convergence_acceptance.rs, tests/native_core_behaviors.rs, tests/run_intelligence.rs, tests/adapters_and_hosts.rs, tests/hook_integration.rs
- reqs: REQ9, INV1, INV2, INV3, INV4, INV5
- acceptance_criteria:
  - AC1: Verify integrated cross-workflow behavior across XS low-risk vs small high-risk, shared contract, delta re-review, dedup/reopen, blocked-task continuation, stale verification, cross-agent handover/resume, unknown-dependency fallback, and mandatory full release gate.
  - AC2: All targeted & integrated regression tests pass with zero unsafe reuse.
- verification: cargo test --offline --locked --lib --test guard_security_and_behavior --test review_convergence_acceptance --test run_intelligence --test native_core_behaviors -- v2911_w13_ v2911_w9_ v2911_r01_r02_ v2911_r07_ v2911_r08_ v2911_r09_t032_ v2911_w12_ f13_delta_manifest_lockfile_and_contract_changes_preserve_full_verify_scope v299_verification_tiers_preserve_scope_and_equivalent_execution
- owner: Wave 13 integration owner; independent reviewer.

### T047
- objective: Independent cumulative review and native Review Ledger reconciliation (Wave 13)
- depends_on: [T046]
- scope: research/validation/v2-9-11-completion.md, CHANGELOG.md, docs/roadmap.md
- read_only_deps: research/validation/v2-9-11-master-plan.md, research/validation/v2-9-11-before-after.md, research/validation/v2-9-11-cross-workflow-regression.md
- reqs: REQ9, INV1, INV2, INV3, INV4, INV5
- acceptance_criteria:
  - AC1: Reconcile native Review Ledger onto final expanded frozen code candidate (preserving all historical charges, using supported `adapt-capacity` if scope growth requires it, never resetting), complete genuine independent unit/specialist/cross-unit/final reviews, and pass `b3 guard review-ledger --action check` (`LEDGER_GATE_PASS`).
  - AC2: Reconcile all 48 tasks honestly separating implementation, confirmed existing capability, deferred, and not-demonstrated; sync `CHANGELOG.md` `[Unreleased]` and `docs/roadmap.md`.
- verification: b3 guard plan-check --plan-path research/validation/v2-9-11-master-plan.md
- owner: Parent integration owner + independent cumulative reviewers.

### T048
- objective: Exact final verification and release readiness handoff (Wave 13)
- depends_on: [T047]
- scope: research/validation/v2-9-11-final-verification.md
- read_only_deps: research/validation/v2-9-11-master-plan.md, research/validation/v2-9-11-completion.md, Cargo.toml, Cargo.lock
- reqs: REQ9, INV1, INV2, INV3, INV4, INV5, INV6
- acceptance_criteria:
  - AC1: Freeze final expanded code candidate, run full `cargo test --offline --locked`, MSRV `1.75.0` `--lib`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo build --release --offline --locked`, `b3 context measure --strict`, `plan-check`, `run-check`, and `review-ledger check`; record exact SHAs, counts, durations, and honest Linux/macOS hosted CI status (`WAITING_OWNER_READY_FOR_REVIEW` on Draft PR #193).
  - AC2: Update single Draft PR #193 with full 13-Wave / 48-task summary; no version bump, merge, tag, or release without separate owner authorization.
- verification: cargo test --offline --locked
- owner: Parent final verification + independent reviewers.

## Completion criteria
All authorized tasks have actual observed disposition and independent coverage, all required current gates actually pass or precise blocker/DEFERRED/UNKNOWN stated. Document measurable before/after effects with genuinely comparable evidence and zero demonstrated unsafe reuse. Preserve native ledger/accounting, old claims and evidence; no v2.9.10 exception inheritance. Current exact full verification/CI and native governance separate, no fake acceptance, single Draft PR, no merge/tag/release. v2.9.12 and distribution editions deferred.

## Plan changes
- v1: Owner-approved scope and independent read-only source audit; define eight waves, characterization-first adoption and actual evidence boundaries. No implementation or measured improvement presumed.
- v2: Owner-requested factual release-documentation correction after confirmed v2.9.10 publication; extend T001 write scope to the seven exact documentation files, preserving original global scope, all 23 task identities, original dependencies and semantic obligations. No inherited release exception or new implementation scope.

- v3: Owner-authorized scope expansion (2027-01-02) from 8 Waves / 23 tasks to 13 Waves / 48 tasks (`T024`–`T048` added across Waves 9–13: Review Loop Optimization, Test Execution Optimization, Agent Execution Quality, Lightweight Workflow & Handover, Final Evaluation & Release Readiness). Preserves `T001`–`T023`, all original requirements/invariants, and verified `OWNER-F01`–`OWNER-F05` remediation history; package version remains `2.9.10` and single Draft PR #193 remains in Draft pending owner authorization.

### FINAL OWNER REVIEW — F01–F05 (2027-01-02 remediation mapping; 23 tasks & contracts unchanged)

| ID | Priority | Related Task | Root Cause / Evidence | Affected Files | Required Correction & Acceptance Criteria | Verification Command | Status | Commit |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| F01 | P1 | T021 | `v2-9-11-before-after.md` lacked matched 5-repeat release-binary statistics (mean/median/min/max/SD, binary SHA-256, execution counts, independent recomputation). | `research/validation/v2-9-11-before-after.md` | Execute matched 5-repeat v2.9.10 vs v2.9.11 release-binary measurements on affected scenarios, preserve valid Wave 1 evidence, recompute stats via independent reviewer. | `git diff --check` | VERIFIED | `da95c6e` |
| F02 | P1 | T022 | Authoritative Ship run lacked `{RUN_DIR}/progress.md` (`RUN_BLOCKED`) and native Review Ledger (`review-loop/final/ledger.md`); T007 referenced `T002.verify`. | `research/validation/v2-9-11-completion.md` (+ `{RUN_DIR}/progress.md`, `{RUN_DIR}/review-loop/final/ledger.md`) | Reconcile `{RUN_DIR}/progress.md` via `run-check`, initialize & complete native Review Ledger with genuine independent unit/specialist/cross/final reviews, issue dedicated `T007.verify`. | `b3 guard plan-check --plan-path research/validation/v2-9-11-master-plan.md` | VERIFIED | containing commit |
| F03 | P2 | T016 | `verify_git_hooks` (`src/hook/install.rs:1633-1662`) aggregated `Some(bin)` across hooks; losing `B3_BIN=` in one hook while others remained valid falsely reported `effective=READY`. | `src/hook/install.rs`, `tests/hook_integration.rs` | Reproduce RED, inspect every required Git hook (`pre-commit`, `pre-push`, `pre-merge-commit`) independently, name failing hook in `effective=NOT_READY`, preserve `VERIFY_OK` RC 0, add table-driven regression tests. | `cargo test --offline --locked --test hook_integration v2911_f03_` | VERIFIED | `734479a` |
| F04 | P2 | T023 | Verified code candidate was `99adcb0` while PR HEAD was `f8e1398` (docs-only delta); after F03/F05 code edits, exact final full verification must run on frozen integrated candidate. | `research/validation/v2-9-11-final-verification.md` | Freeze integrated candidate post-F03/F05, run full `cargo test --offline --locked`, MSRV 1.75.0, `fmt`, `clippy`, release build, `context`, `plan-check`, `run-check`, `review-ledger check`, document platform/CI status honestly. | `cargo test --offline --locked` | VERIFIED | `da95c6e` + containing commit |
| F05 | P2 | T015, T016, T017 | Targeted regression coverage needed for genuine v2.9.10 legacy `.gitignore`, pointer precedence, post-migration reinstall, stale-local fallback, and expanded hook readiness matrix (dir/PATH/spaces/deleted-after-install). | `tests/adapters_and_hosts.rs`, `tests/hook_integration.rs` | Add focused, non-duplicate table-driven regression tests covering F05.1 portable installation matrix and F05.2 hook readiness matrix across supported hosts. | `cargo test --offline --locked --test adapters_and_hosts --test hook_integration` | VERIFIED | `734479a`, `3d13de0` |


### FINAL INDEPENDENT REVIEW REMEDIATION — R01–R06 (2027-01-02; 13 Waves / 48 Tasks preserved)

| ID | Priority | Related Tasks | Evidence / Confirmed Root Cause | Affected Files | Correction & Positive/Negative Verification | Verification Command | Independent Review | Status | Commit |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| R01 | P0 | T014, T028, T047, T048 | Root cause verified: `XL/4-unit -> XL/4-unit` hit intentional `spec.md:207` ceiling (`12 <= 12`, `NO_MATERIAL_SCOPE_GROWTH`) + missing reconcile headroom diagnostic. Added read-only `adaptive_headroom` diagnostic in `src/guard/ledger.rs`; on `aaa9543` genuine `XL -> XXL` growth (12 units) passed native `adapt-capacity` (`12 -> 32`, preserving all 10 historical passes) and achieved `LEDGER_GATE_PASS` (`24/32`, `0` deficit, zero Maintenance Exception). | `src/guard/ledger.rs`, `tests/review_convergence_acceptance.rs`, `research/validation/v2-9-11-completion.md` | Reconstructed full 10-pass archive history, added `adaptive_headroom` (`EXPLICIT_CAP_FIXED`/`NONE_WITHOUT_TIER_GROWTH`/`CHECK_CAPACITY_PROPOSAL`) + regression proof, completed native `adapt-capacity` (`12 -> 32`) + 14 genuine independent reviews → `LEDGER_GATE_PASS`. | `cargo test --offline --locked --test review_convergence_acceptance v2911_r01_r02_` | `b3-reviewer` ACCEPT; `b3-security-reviewer` ACCEPT | VERIFIED | `aaa9543` |
| R02 | P1 | T025, T026, T047 | Confirmed silent overwrite when two distinct defects shared local ID (`F001:OPEN React ...; F001:OPEN Missing API ...`) plus `R02-2` description-word status misclassification. | `src/guard/ledger.rs`, `tests/review_convergence_acceptance.rs` | Replaced ID-only map with ordered `Vec<FindingEntry>` + `(id, desc_norm)` matching, scoped `prev_fixed` reopen, `entry_status_is_unresolved` tag check, `REOPENED` downgrade protection, and full positive/negative regression matrix. | `cargo test --offline --locked --test review_convergence_acceptance v2911_` | `b3-reviewer` ACCEPT; `b3-security-reviewer` ACCEPT | VERIFIED | `aaa9543` |
| R03 | P0 | T024, T029, T030, T032, T035, T046, T048 | Audited all 48 tasks via `-- --list`; confirmed all 6 reported filters (`T024`, `T029`, `T030`, `T032`, `T035`, `T046`) matched 0 tests while `verify-run` accepted RC 0 with 0 executed tests. | `src/guard/verify.rs`, `research/validation/v2-9-11-master-plan.md`, `tests/guard_security_and_behavior.rs` | Added multi-segment `DetectedTestRunners` + `TestExecutionSummary` + `check_zero_test_execution` rejecting 0-executed / all-ignored / `--list` / `--no-run` / shell-wrapped bypasses as `UNPROVEN` (RC 1) while preserving multi-binary Cargo runs & non-test commands; fixed all 6 task filters (all match `>= 1` real test via `-- --list`). | `cargo test --offline --locked --test guard_security_and_behavior v2911_r03_` | `b3-reviewer` ACCEPT; `b3-security-reviewer` ACCEPT | VERIFIED | `aaa9543` |
| R04 | P2 | T024, T026, T027 | Confirmed `derive_delta_affected_modules` is lexical path grouping (zero Rust code consumers; `convergence.md:46` needed explicit advisory classification). | `src/guard/scope.rs`, `review-loop/convergence.md`, `tests/guard_security_and_behavior.rs` | Added additive `delta_review_hint=advisory_path_groups_only|widen_cumulative:<reason>` (incl. committed `--target-ref` `git cat-file -e` deletion check) and tightened `review-loop/convergence.md:46` so lexical path groups are explicitly advisory only. | `cargo test --offline --locked --lib --test guard_security_and_behavior v2911_r04_` | `b3-reviewer` ACCEPT; `b3-security-reviewer` ACCEPT | VERIFIED | `aaa9543` |
| R05 | P1 | T029, T031, T032, T033 | Confirmed `.test.ts`/`.test.tsx` hardcoded `vitest:` without runner detection, production React/TS files fell back to `full`, and JS/TS test configs were missing from `verify.rs` manifest escalation. | `src/guard/scope.rs`, `src/guard/verify.rs`, `tests/guard_security_and_behavior.rs` | Added zero-dep read-only `detect_js_test_runner_for_path` (`Vitest`/`Jest`/`NodeTest`/`UnknownOrAmbiguous`, bounded `.take(262_145)`, reparse/symlink & monorepo E2E fail-closed, strict token allowlist), emitted `vitest-related:`/`jest-related:` for prod files, added JS/TS test configs to `MANIFEST_*` in `verify.rs`. | `cargo test --offline --locked --lib --test guard_security_and_behavior v2911_r04_r05_` | `b3-reviewer` ACCEPT; `b3-security-reviewer` ACCEPT | VERIFIED | `aaa9543` |
| R06 | P2 | T045, T046, T047, T048 | Preserved `S1`–`S5` and executed practical matched evaluation `S6`–`S13` on `aaa9543` (`SHA-256: 6F845C26...`) vs published v2.9.10 (`5EB36963...`). | `research/validation/v2-9-11-before-after.md`, `research/validation/v2-9-11-completion.md`, `research/validation/v2-9-11-final-verification.md` | Measured `S6`–`S13` (`S10` `-14.86%` mean / `-14.03%` median batched Cargo speedup, `S8b` zero-test false-PASS elimination, `S7` collision preservation, `S9`/`S11`/`S12`/`S13`); independent `b3-reviewer` recomputed 30/30 stats exact match (`ACCEPT`). | `git diff --check` | `b3-reviewer` ACCEPT (30/30 stats) | VERIFIED | containing commit |


### FINAL INDEPENDENT REVIEW CORRECTIONS — R07–R09 (2027-01-02; 13 Waves / 48 Tasks preserved)

| ID | Priority | Related Tasks | Evidence / Confirmed Root Cause | Affected Files | Correction & Regression Coverage | Verification Command | Independent Review | Status | Commit |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| R07 | P1 | T025, T026, T047 | Confirmed in `src/guard/ledger.rs`: `is_word_prefix` silently collapsed distinct prefix-sharing findings (`F001:OPEN Missing validation` vs `... in payment service`), `for idx in matched_indices` allowed bare-ID `F001:FIXED` to bulk-mutate multiple distinct findings, and `prev_fixed` mis-reopened ambiguous/prefix findings. | `src/guard/ledger.rs`, `tests/review_convergence_acceptance.rs` | Removed `is_word_prefix`, precomputed order-independent per-ID `incoming_nonempty_descs` / `prev_all_descs` / `prev_fixed_descs`, replaced loop with single `matched_idx`, preserved exact duplicates, unambiguous single bare-ID updates, `FIXED->REOPENED`, `SEC-W12-1`, `R02-2`, and `--idempotent`. | `cargo test --offline --locked --lib --test review_convergence_acceptance v2911_r07_` | `b3-reviewer` ACCEPT; `b3-security-reviewer` ACCEPT | VERIFIED | `46285da` |
| R08 | P1 | T030, T032, T038, T046, T048 | Confirmed in `src/guard/verify.rs`: `DetectedTestRunners` used flat bools and `TestExecutionSummary` summed globally, allowing chained same-runner commands (`cargo test a && cargo test empty`, multi-Vitest, multi-Node, discovery + real) to mask 0-test invocations; Jest was suggested by `scope.rs` without verification runner/zero-test support. | `src/guard/verify.rs`, `tests/guard_security_and_behavior.rs`, `tests/adapters_and_hosts.rs` | Counted per-runner invocations + discovery flags (`--no-run`/`-- --list`/`vitest list`/`jest --listTests`), added POSIX shell keyword stripping (`if`/`then`/`else`/`do`/`!`/`time`), combined Unix shell flag unwrapping (`-ec`/`-xc`/`-elc`), `depth > 2` fail-closed `nested_shell_overflow`, package-runner `npm <flag> exec` / `npx -c` / `@version` support, Cargo `Finished`/`Running` bijection + `-q` fail-closed fallback, Node per-block state machine, per-runner Vitest/Jest CLI vs JSON attribution, additive `verify_gate_policy=r08-v1` rejecting pre-R08 multi-command/Jest/multiline receipts without breaking single-command v2.9.10 receipts; also wrapped copied-binary spawns in `adapters_and_hosts.rs` with `copied_executable_output` preventing Linux `ETXTBSY`. | `cargo test --offline --locked --lib --test guard_security_and_behavior v2911_r08_` | `b3-reviewer` ACCEPT (Iter 1 `F-R08-1`/`F-R08-2` fixed → Iter 2 ACCEPT); `b3-security-reviewer` ACCEPT (Iter 1 `SEC-R08-1`..`4` fixed → Iter 2 ACCEPT) | VERIFIED | `e6e8cfb` |
| R09 | P2 | T032, T046, T048 | Confirmed `T032` mapped to `v2911_r03_` (0/12 reuse items covered). Semantic audit of 10 affected tasks found `T032` (`UNRELATED_COVERAGE`) + 7 `PARTIAL_COVERAGE` (`T025`, `T028`, `T029`, `T030`, `T035`, `T038`, `T046`) and 2 narrow T032 CLI gaps (changed test input, dependency lockfile invalidation). | `research/validation/v2-9-11-master-plan.md`, `tests/native_core_behaviors.rs`, `tests/eval_contracts.rs` | Added `v2911_r09_t032_verification_reuse_controls_and_negative_proofs` + `v2911_r09_t038_evidence_based_completion_contract`, realigned `T025`/`T028`/`T029`/`T030`/`T032`/`T035`/`T046` verification commands to exact executed proofs. | `cargo test --offline --locked --test native_core_behaviors --test guard_security_and_behavior -- v2911_r09_t032_ adaptive_verify_reuse_scope_all_and_invalidation adaptive_verify_command_env_and_full_scope_hardening verify_run_reuse_interruption_write_failure_and_env_provenance v299_t012_explicit_parser_and_results_path_reuse_contract v292_required_case_proof_portable_b3_schema_and_disambiguation` | `b3-reviewer` ACCEPT | VERIFIED | `37cfceb` + containing commit |


### OWNER-AUTHORIZED OPTION C — PERMANENT LEDGER REMEDIATION (2027-01-02; 13 Waves / 48 Tasks preserved)

Owner officially authorized Option C to permanently resolve Review Ledger conservative blanket invalidation, adaptive mandatory-review capacity deadlocks on unchanged size classes, preflight diagnostics, and v2.9.10→v2.9.11 self-hosting compatibility within v2.9.11 (zero new Wave/task IDs, zero Maintenance Exception, zero historical charge loss).

| Pkg | Related Tasks | Confirmed Problem / Root Cause | Proposed Correction & Scope | Positive / Negative Controls | Independent Review | Status | Commit |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **C1** | T007, T011, T014 | Blanket `old_snapshot_tree != snapshot_tree => dependent_drift=true` (`src/guard/ledger.rs:6003`) invalidates all 12 units on any tree delta (`24/32`, `remaining=8`, `mandatory=14`, `deficit=6`, `NO_MATERIAL_SCOPE_GROWTH`); advisory code in `scope.rs:1748..3137` shifted `adaptive_policy_sha256` (`203dcb79...` → `4ef162c9...`). | Reproduce baseline across Scenarios A–J and PR #193 delta; document exact root causes & existing test compatibility boundaries. Scope: `research/validation/v2-9-11-ledger-remediation.md`. | All 15 existing `reconcile` / `capacity-proposal` tests audited & mapped. | Read-only C1/C4/C6 audit complete | VERIFIED | `3977252`, containing commit |
| **C2** | T007, T008, T024 | No deterministic dependency applicability witness existed on unit reviews; directory/extension heuristics are unsound (`src/adapters` and `src/hook` transitively import `src/guard` via inline `crate::` paths). | Add zero-dep deterministic witness module `src/guard/ledger/reconcile_dep.rs` + 4 validated additive `ledger.meta` witness keys (`reconcile_dep_witness_version=v1`, `_snapshot`, `_sha256`, `reconcile_unit_witnesses`) classifying `pure_doc`, single-crate `rust_module` (inline `crate::`/`$crate::`/`super::`/`mod`/`use`/`include_str!`/`include_bytes!` + closure-wide literal-reference guard), or fail-closed `unknown(<reason>)`. | Pos: isolated `pure_doc` & leaf `rust_module` closure hash stable; Neg: legacy ledgers lack witness (`missing_dependency_proof`), opaque macros/`#[path]`/`#[doc=include_str!]`/workspaces/non-Rust/`tests/`/`CARGO_BIN_EXE_*`/cross-module `impl` fail closed `unknown`. | `b3-reviewer` ACCEPT; `b3-security-reviewer` ACCEPT | VERIFIED | `7d02538`, `db3313b`, `db91a61` |
| **C3** | T007, T008, T011, T012, T026 | `reconcile_review_ledger` set `dependent_drift=true` unconditionally on any tree delta and lacked per-unit invalidation reason diagnostics. | Implement selective evidence reuse in `src/guard/ledger.rs` when `!global_drift` and valid v1 witness proves unchanged closure (preserving global triggers: manifest/build/contract/behavioral instruction/risk-noise/delete-or-rename-or-typechange/repartition/changed-macro-or-external-impl/crate-root/policy/working-tree/legacy-missing-proof; always refreshing `cross_unit`/`final_review`/`behavioral_coverage`); emit additive `reconcile_mode`, `directly_changed_units`, `dependency_affected_units`, `unknown_dependency_units`, `global_invalidation_reason`, `invalidation_reasons`. | Pos: W1 (`-83.3%`) & W2/W3 (`-50.0%`) selective reuse; Neg: W4/manifest/macro/repartition/legacy conservative invalidation, all 82+3 `review_convergence_acceptance` tests PASS. | `b3-reviewer` ACCEPT; `b3-security-reviewer` ACCEPT | VERIFIED | `7d02538`, `db3313b`, `db91a61` |
| **C4** | T013, T014, T028 | `capacity-proposal`/`adapt-capacity` only supported structural growth (`v1`), deadlocking legitimate mandatory remediation on unchanged size/units (`XXL/12 → XXL/12`, `deficit=6`). | Add bounded auditable `adaptive_transition=mandatory_v1` in `src/guard/ledger.rs` & optional `--proposal-sha256` pinning in `src/cli.rs`: grants exact `preserved_spent + mandatory_remaining` (`planning_slack=0`) ONLY when `adaptive_origin=default`, `!restricted`, `!exhausted`, no shared Bugbot, zero `explicit_passes` inflation, tracked candidate genuinely changed (`pre_rec_hash != post_rec_hash`), `deficit_now <= deficit_at_reconcile`, distinct `mandatory_candidate_hashes`, `mandatory_transitions < 2`, and `cap <= 2 * proposal_default_cap`. | Pos: unchanged-size legitimate remediation (`deficit > 0`) eligible & idempotent (`W5` `12->18`); Neg: explicit cap, idle/manual pass-burn (`EXPLICIT_PASS_INFLATION`), noise-only commit, duplicate candidate, 3rd transition (`MANDATORY_TRANSITION_LIMIT_REACHED`), ceiling exceeded, stale `--proposal-sha256`, exhausted/Bugbot all fail closed. | `b3-reviewer` ACCEPT; `b3-security-reviewer` ACCEPT | VERIFIED | `7d02538`, `db3313b`, `db91a61` |
| **C5** | T014, T027, T028, T038 | Capacity deficits and per-unit invalidation reasons were discovered late; `reconcile`/`capacity-proposal`/`check` lacked unified preflight fields. | Add shared `CapacityDiagnostics` helper in `src/guard/ledger.rs` emitting deduplicated `reviewed_applicable`, `invalidated_count`, `mandatory_remaining`, `remaining_after_mandatory`, `capacity_origin`, `headroom_status`, `available_action` (`ESCALATE_INELIGIBLE` on ineligible proposals), `transition_kind`, `max_remediation_cap`, `mandatory_transitions_used`; update `review-loop/spec.md`, `review-loop/hierarchical.md`, `docs/configuration.md`, `docs/roadmap.md`, `CHANGELOG.md` while keeping `always_on_total=13567 B`, `ship.md <= 9500 B`, `strategy.md <= 5200 B` (`0` warnings). | Pos: consistent preflight fields across all actions + `context measure --strict` `13,567 B` / `0` warnings; Neg: explicit/unknown/exhausted/shared-budget/ineligible actions fail closed. | `b3-reviewer` ACCEPT | VERIFIED | `7d02538`, `db3313b`, `db91a61` |
| **C6** | T008, T012, T047 | Advisory v2.9.11 code in `src/guard/scope.rs:1748..3137` shifted `include_str!("scope.rs")` in `adaptive_policy_hash`, breaking v2.9.11 self-hosting on v2.9.10 ledgers (`LEDGER_STALE`). | Extract purely advisory `diff-scope` presentation into `src/guard/ledger/scope_advisory.rs` (wired from `src/lib.rs`), restoring `src/guard/scope.rs` and `src/guard/inventory.rs` to exact v2.9.10 blobs (`0` bytes diff) — zero hash spoofing; add pinned `adaptive_policy_sha256` (`203dcb79...`) + `v1 -> mandatory_v1` archive-chain replay test; independently validate release candidate CLI (`e8f38d72...`) before authoritative transition. | Pos: exact `203dcb79...` policy match, `v1 -> mandatory_v1` archive replay + `diff-scope` advisory parity PASS; Neg: tampered witness/archive/origin/config drift still fails closed. | `b3-reviewer` ACCEPT; `b3-security-reviewer` ACCEPT | VERIFIED | `7d02538`, `db3313b`, `db91a61` |
| **C7** | T035, T045, T046 | Need comprehensive positive/negative regression matrix (A01–A18, B01–B12, C01–C20, D01–D10) and matched before/after measurements (v2.9.10 vs `ea0dd0f` vs Option C). | Added `v2911_c2_c3_*`, `v2911_c4_c5_*`, `v2911_c6_*` integration tests (`tests/review_convergence_acceptance.rs`) + unit tests (`src/guard/ledger/reconcile_dep.rs`, `src/guard/ledger.rs`); ran 5-repeat matched release-binary evaluation (`v2910` `5eb36963...` vs Option C `e8f38d72...`) across W1–W5 in `research/validation/v2-9-11-ledger-remediation.md`. | Pos/Neg: W1 `-83.3%`, W2/W3 `-50.0%` invalidated units, W4 100% conservative fallback, W5 deadlock eliminated (`12 -> 18`), 0 demonstrated unsafe reuse. | `b3-reviewer` ACCEPT; `b3-security-reviewer` ACCEPT | VERIFIED | `7d02538`, `db91a61`, containing commit |
| **C8** | T047, T048 | Authoritative PR #193 ledger (`24/32`, `deficit=6`) must be reconciled legitimately to `LEDGER_GATE_PASS` via validated candidate CLI, followed by full local verification and single green hosted CI run. | Freeze candidate on containing commit, run full local Windows + MSRV `1.75.0` + Clippy + fmt + context + plan-check gates, reconcile authoritative ledger via supported `mandatory_v1` transition (preserving all 24 historical charges), complete genuine independent reviews (`LEDGER_GATE_PASS`, zero Maintenance Exception), flip PR #193 Ready for Review, monitor single hosted CI run (7/7 PASS) and record exact URLs/SHAs in PR #193 & `{RUN_DIR}`. | Pos: `LEDGER_GATE_PASS`, 0 Maintenance Exception, 7/7 hosted CI PASS; Neg: no merge, version bump, tag, or release. | Final Cumulative `b3-reviewer` + `b3-security-reviewer` | VERIFIED (historical Phase 1 baseline `68544c1`, CI `#53309562425` 7/7 PASS) | `68544c1` |


### OWNER-AUTHORIZED OPTION C PHASE 2 — DURABLE REVIEW LEDGER REMEDIATION (C9–C16; 2027-01-02; 13 Waves / 48 Tasks preserved)

Owner officially authorized supplemental Option C Phase 2 remediation (`C9`–`C16`, mapped within existing `T001`–`T048`, zero new Wave/task IDs, zero Maintenance Exception, zero historical charge loss), superseding the former `MAX_MANDATORY_TRANSITIONS = 2` and zero-slack `mandatory_v1` restrictions while preserving the `2 * scope_default` numerical ceiling, review independence, mandatory coverage, and explicit owner caps.

| Pkg | Related Tasks | Confirmed Problem / Root Cause | Required Correction & Scope | Positive / Negative Controls | Independent Review | Status | Commit |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **C9** | T007, T011, T013, T014 | Zero-slack `mandatory_v1` (`new_cap = spent + mandatory_remaining`) left `0` planning headroom on `68544c1` (`39/39`, `1/2` transitions used); fixed `MAX_MANDATORY_TRANSITIONS = 2` deadlocked a 3rd legitimate remediation cycle (`B06` at `54 + 15 = 69 <= 70`); `reconcile` / `capacity-proposal` / `adapt-capacity` / `check` needed aligned reserve & lifecycle diagnostics. | Inspect complete ledger lifecycle, reproduce limitations A–H (exact zero-slack, fixed count=2, full-vs-exhausted, repeated cycles, over-invalidation, release bump, diagnostic drift, interrupted recovery), document evidence-backed root cause matrix in `research/validation/v2-9-11-ledger-remediation.md`. | Root cause matrix backed by executed fixtures (`workstream_b_sim.mjs` `B01`–`B06`, `workstream_a_repro.mjs`, `phase2_preflight_sim.cjs`, `phase2_benchmark.cjs`). | `b3-reviewer` + `b3-security-reviewer` ACCEPT | VERIFIED | `78aae9e`, containing commit |
| **C10** | T013, T014 | Fixed `MAX_MANDATORY_TRANSITIONS = 2` rejected legitimate 3rd, 4th, 5th, 10th same-tier remediations even when progress was genuine and numerical ceiling (`2 * scope_default`) had headroom. | Introduce backward-compatible `adaptive_transition=mandatory_v2` removing fixed transition-count cap as sole rejection reason while retaining full eligibility/provenance/anti-abuse checks and validating historical `mandatory_v1` archives under original rules (`src/guard/ledger.rs`). | Pos: 3rd/4th/5-cycle/10-cycle legitimate remediations succeed within ceiling (`v2911_c15_multicycle_*`, `W3`/`W5`/`W6`/`W8`); Neg: historical `mandatory_v1` archives never retroactively invalidated (`2x mandatory_v1 -> 3rd mandatory_v2` PASS); explicit cap/policy drift/exhausted/corruption rejected. | `b3-reviewer` ACCEPT (Iter 3); `b3-security-reviewer` ACCEPT (Iter 3) | VERIFIED | `78aae9e`, `6c6bfe5`, `8c36aac` |
| **C11** | T013, T014, T027 | Zero-slack allocation left `0` remaining capacity immediately after mandatory reviews, forcing an immediate new adaptation on the very next single-unit fix. | Implement integer-safe bounded planning reserve (`mandatory_floor = spent + mandatory_remaining`, `reserve = ceil(mandatory_remaining * 0.25) = (mandatory_remaining + 3) / 4`, `proposed_cap = min(remediation_ceiling, mandatory_floor + reserve)`) only when `deficit > 0`, retaining `remediation_ceiling = 2 * scope_default` and explicit `MANDATORY_CEILING_EXCEEDED` escalation when `mandatory_floor > ceiling`. | Pos: Examples A (`24+15+4=43`), B (`39+3+1=43`), C (`min(70,62+7+2)=70`), multiple fixes within existing reserve (`0` new adaptation in `v2911_c15_multicycle_*`); Neg: Example D (`68+5=73>70` escalates), sufficient cap allocates `0`. | `b3-reviewer` ACCEPT (Iter 3); `b3-security-reviewer` ACCEPT (Iter 3) | VERIFIED | `78aae9e`, `6c6bfe5`, `8c36aac` |
| **C12** | T014, T028, T039 | Removing fixed count=2 must not enable infinite loops, A→B→A oscillation, formatting-only churn, or no-progress pass consumption. | Track full reconciled candidate hashes & canonical Git `^{tree}` OIDs across archives for `CANDIDATE_OSCILLATION` (`A -> B -> A` & repeats, incl. `working_tree` & `--allow-empty`), reject formatting-only diffs via NUL-delimited `-z --no-renames` (`NO_PROGRESS_FORMATTING_ONLY`), zero-diff/noise commits (`NO_MATERIAL_SCOPE_GROWTH`), untouched `BLOCKED` unit (`NO_PROGRESS_UNRESOLVED_FINDING`), 3-strike stagnation with streak reset (`NO_PROGRESS_STAGNATION`), and `EXPLICIT_PASS_INFLATION`. | Pos: distinct defect fix, resolved finding, revised 2nd approach (`B10`), release bump eligible; Neg: duplicate candidate, A→B→A, empty commit, whitespace-only churn, noise commit, untouched blocked unit, 3-strike stagnation, manual pass inflation, EXHAUSTED, shared Bugbot blocked (`W7` `2/2` intentional stops). | `b3-reviewer` ACCEPT (Iter 3); `b3-security-reviewer` ACCEPT (Iter 3) | VERIFIED | `78aae9e`, `6c6bfe5`, `8c36aac` |
| **C13** | T007, T008, T011, T012 | Workstream A reproduction + Workstream C audit confirmed **FALSE REUSE** when crate root declared `#[path = "..."]` / `#[cfg_attr(..., path = "...")]` with both default and mapped files present, plus sibling `super::` blind spot, non-ancestor `#[path = "../a.rs"]` (`SEC-03`), ancestor `macro_rules!` (`R3`), and flat `local_types` shadowing (`SEC-02`). | Add token-aware `file_has_module_remap_or_macro_use` (`#[path]`, `#![path]`, `#[cfg_attr(..., path=...)]`, `#[macro_use]`, `#[macro_export]`, `macro_rules!`, `include!`), crate-wide `git grep -a -l -z` + `file_has_cross_dir_or_non_mod_path_remap`, `ancestor_module_containers`, and `brace_depth == 0` non-`#[cfg]` non-imported `local_types` (`src/guard/ledger/reconcile_dep.rs`), preserving standard Rust & pure-doc reuse. | Pos: standard Rust layout, subtree-local `*/mod.rs` unrelated sibling, and pure-doc still reuse (`v2911_c2_c3_*`, `v2911_wsa_*`); Neg: crate-root `#[path]`/`#[cfg_attr(..., path=...)]`, escaping `../a.rs`, ancestor `macro_rules!`, inner-fn shadowing conservatively invalidated (compiled `cargo test` repro + `v2911_c15_sec02_sec03_r3_*` PASS). | `b3-reviewer` ACCEPT (Iter 3); `b3-security-reviewer` ACCEPT (Iter 3) | VERIFIED | `78aae9e`, `6c6bfe5`, `8c36aac` |
| **C14** | T024, T026, T027, T028 | Diagnostics across `init`, `reconcile`, `capacity-proposal`, `adapt-capacity`, and `check` must expose consistent non-duplicate reserve/floor/ceiling/action/transition fields and maintain full backward compatibility with v2.9.10, `mandatory_v1`, and PR #193 `39/39` ledger. | Align `CapacityDiagnostics` & CLI outputs (`mandatory_floor`, `planning_reserve`, `planning_slack`, `remediation_ceiling`, `mandatory_transitions_used`, `progress_reason`, `available_action`); preserve byte-identical `scope.rs`/`inventory.rs` (`0` bytes diff vs `3b849e6f`), `adaptive_policy_sha256`, legacy v2.9.10 & `mandatory_v1` archive chains, interrupted recovery, and idempotency. | Pos: v2.9.10 ledger, disposable PR #193 `39/39 -> 58` copy, `2x mandatory_v1 -> 3rd mandatory_v2` chain, `v1 -> mandatory_v2` chain, interrupted reconcile/adapt recovery all PASS; Neg: tampered archive/witness/origin/stale digest fail closed. | `b3-reviewer` ACCEPT (Iter 3); `b3-security-reviewer` ACCEPT (Iter 3) | VERIFIED | `78aae9e`, `6c6bfe5`, `8c36aac` |
| **C15** | T035, T045, T046 | Need full Group A/B/C/D multi-cycle regression matrix (incl. 5-cycle & 10-cycle tests, updating obsolete 3rd-transition fixed-limit assertion) and 3-arm matched benchmark (`v2.9.10` vs Phase 1 `68544c1` vs Phase 2 candidate) across W1–W9. | Added unit tests (`ledger.rs`, `reconcile_dep.rs`) + CLI integration tests (`v2911_c15_multicycle_*`, `v2911_c15_convergence_*`, `v2911_c15_sec02_sec03_r3_*`, `v2911_wsa_*`) covering Groups A–D; executed 3-arm matched release-binary benchmark across `W1`–`W9` and recorded exact stats in `v2-9-11-ledger-remediation.md` & `v2-9-11-before-after.md`. | Pos: 5-cycle (`W5`) & 10-cycle (`W6`) PASS (`0` avoidable blocks), 3rd–5th transitions PASS, reserve reuse PASS; Neg: `W7` (`2/2` stops) & `W9` (`MANDATORY_CEILING_EXCEEDED`) fail closed. | `b3-reviewer` ACCEPT (Iter 3) | VERIFIED | `78aae9e`, `6c6bfe5`, `8c36aac`, containing commit |
| **C16** | T047, T048 | Validate revised Phase 2 release CLI on disposable copies of real PR #193 `39/39` ledger + release-only preflight simulation (Scenarios A–D), complete full local verification, reconcile authoritative PR #193 ledger to `LEDGER_GATE_PASS` with positive reserve, run 1 single hosted CI run, and sync PR #193 & docs. | Disposable PR #193 `39/39 -> 58` validation & Scenarios A–D completed; updated normative & validation docs (`always_on_total=13567 B`, `0` warnings, `eval_contracts` 39/39 PASS, `PLAN_OK: 48 tasks`); execute full local Windows + MSRV `1.75.0` verification, Final Cumulative independent review, authoritative PR #193 `mandatory_v2` reconciliation (`LEDGER_GATE_PASS` with positive reserve & 0 Maintenance Exception), Ready for Review, and 1 hosted CI run (7/7 PASS) on this frozen containing commit. | Pos: `LEDGER_GATE_PASS` with positive reserve & 0 Maintenance Exception, Scenarios A–D documented, 7/7 hosted CI PASS; Neg: no merge, authoritative version bump, tag, or release. | Final Cumulative `b3-reviewer` + `b3-security-reviewer` | IN_PROGRESS (executes on frozen containing commit) | containing commit |
