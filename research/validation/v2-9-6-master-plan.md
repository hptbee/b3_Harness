# v2.9.6 master plan — quality and release preparation
- plan_id: v296-quality-plan
- version: 4
- source: Wave 0 frozen baseline audit at 4d7d16e40e8de52fbcbfa4e5e7caa78927af77b5

## Original requirements
- REQ1: Calibrate quality measurement and retain independently adjudicated, revision-bound results.
- REQ2: Improve initial implementation quality and prevent escaped/recurring defects, using existing requirements, test and review mechanisms.
- REQ3: Reduce unnecessary corrective rounds without reducing confirmed-defect detection or weakening coverage.
- REQ4: Preserve host-neutral and dependency-free architecture, no default context growth, safety and compatibility.
- REQ5: Investigate maintainability, host and integrity gaps and conditional performance separately with reproducible evidence.

## Scope
After Wave 0 merges and the owner starts this campaign, execute the full graph through one open release/v2.9.6 → main PR. T001–T013 are the baseline mandatory inventory for v296-quality-plan; T014 is the separately promoted C08 task. Historical optimization IDs carry the v2.9.5 prefix. Cxx rows specify gates mapped below. Only investigation is committed where a production change depends on evidence. Detailed evidence: [audit](v2-9-6-wave0-audit.md), [quality](v2-9-6-quality-evaluation.md), [technical inventory](v2-9-6-maintainability-hosts.md), [Decision029](../decisions/decision-029-v2-9-6-quality-measurement-and-maintainability.md).

## Exclusions
No model-specific design, product secrets, new runtime dependencies/agent/command/role/schema, global feedback store, universal mandatory mutation or review, blanket structural rewrite, default-context increase, review/permission weakening, auto cap reset. No release version bump/publication or merge in Wave 0. Actions DEFERRED_BY_OWNER, not passed; native Unix/live host unknown. Preserve v3.0 Stable gate.

## Invariants
- INV1: Existing authorization, ownership, evidence freshness, required coverage, risk-triggered full review/verification and fail-closed behavior preserved.
- INV2: Grade exact frozen task/candidate/identity with independent bad/good witnesses; no answer-key leakage or unobserved PASS.
- INV3: No shared operational-file edits concurrently; independently review task revisions and cumulative integrated revision.
- INV4: No default-context growth, no new runtime architecture, no version-specific host/model dependency.

## Technical context
- canonical_checks: b3 context measure --strict
All listed additional checks, git diff --check, independent acceptance/negative witnesses and strict context are REQUIRED Parent integration gates for each applicable task, not optional suggestions. Record per-command rc, nonzero selected cases and exact revision-bound evidence; the primary machine verification field alone cannot certify all ACs. Targeted exact commands below are separate invocations: stop on nonzero, confirm nonzero intended test selection (Rust --exact one case; Node actual intended cases); shell command lists are prose, do not use semicolon chaining to mask earlier failures. Freeze baseline v2.9.5, capture actual host/capability only when observed. Preserve historical manifest arm labels vs A/B/C observation boundaries (not interchangeable). Native plan-check validates graph/structure only, not implementation authorization.

## Size and split check
- estimate: L
- risk: HIGH
- warning: split

## Tasks

### T001
- depends_on: []
- scope: tests/fixtures/v292/paired-pilot/grader/grade.mjs, tests/fixtures/v292/paired-pilot/grader/review.test.mjs
- read_only_deps: tests/fixtures/v292/paired-pilot/manifest.json, tests/fixtures/v292/paired-pilot/README.md, tests/eval_contracts.rs
- reqs: REQ1, REQ2, INV2, INV4
- acceptance_criteria:
  - AC1: Unchanged v1 manifest and eligible deterministic known-bad/good P05/P08 controls retain exact intended outcomes.
  - AC2: Independently malformed six freeze/isolation flags, alternating_order and grader_outside_worker_context (strict true; false, missing and truthy non-Boolean rejected), mandatory candidate_capture entries, required metrics/focus, known v1 IDs/category mapping, base SHA/version rejected; duplicate ID/unsafe path still reject with PAIRED_PILOT_INVALID.
  - AC3: SQLite environment_gap and manifest-only rows never qualify as executed pilot evidence; legitimate environment-gap classification remains allowed. Missing Node eligibility is preflight T002, not a Node-script claim.
- verification: node --test tests/fixtures/v292/paired-pilot/grader/review.test.mjs
Disposition READY on campaign start; Wave 1 evaluation-only, F01/F02. Owner: one evaluation worker; parent integrates. Use existing validator, validate actual v1 contract controls (not hardcode current source SHA as historical fixture base), freeze metadata, positive unchanged manifest, independent mutations against actual unmodified CLI in disposable fixture (target expected PAIRED_PILOT_INVALID, not any later nonzero error); no generalized schema framework. Existing v1 schema remains readable; if a legitimate historical variant conflicts, stop and specify compatibility rather than silently reject. Additional commands (each separate): `node tests/fixtures/v292/paired-pilot/grader/grade.mjs`; `cargo test --locked --test eval_contracts v292_build_method_required_case_and_paired_pilot_contracts -- --exact`. Assert exact executable P05/P08 result rows; don't treat metadata as live grade. Small complexity S, medium evaluation integrity risk. Independent test/oracle reviewer reviews before/after failures and fixture IDs. PR evaluation-integrity, rollback revert two-file commit, no production changes. Expected impact reliable baseline contract, no quantified quality gain.

### T002
- depends_on: [T001@integrated]
- scope: research/validation/v2-9-6-wave1-pilot-preflight.md
- read_only_deps: docs/evaluation.md, research/validation/v2-9-6-quality-evaluation.md, tests/fixtures/v292/paired-pilot/manifest.json, tests/fixtures/v292/paired-pilot/grader/grade.mjs, tests
- reqs: REQ1, REQ2, REQ3, REQ5, INV1, INV2
- acceptance_criteria:
  - AC1: Preflight report records exact baseline, grader hashes, executable P05/P08 outcomes and actual controls, unavailable Node/SQLite environments explicitly NOT_RUN/UNKNOWN and not successful deterministic replay rows.
  - AC2: Prepare eight fresh held-out task instances where isolation permits with known-bad, reference/alternate-correct and clean controls. Durable independent grader custody of frozen actual starter/spec/oracle/control bytes, access denial from worker roots and custodial SHA receipts; public report opaque hashes only. Retain and revalidate through C12, not discard; if custody unavailable mark blind execution blocked/UNKNOWN. Embargo held-out baseline grades from treatment selection until both arms locked, otherwise fresh holdouts. If isolation fails, retain only public controls and the failed prerequisite report. Continue independent work without a blind claim.
  - AC3: Distinguish public calibration vs blind holdout, reviewer-only frozen candidate vs independent implementation and end-to-end lifecycle, raw numerators and exposure.
  - AC4: Invariant-to-existing-exact-witness mapping for ledger/verify/runs and low-coupling config pilot, no blanket reorganization or duplicated unique regressions.
- verification: node tests/fixtures/v292/paired-pilot/grader/grade.mjs
READY on campaign start; Wave 1 characterization, F01/F05–F07/F11/F15. Owner evaluation lead, independent blinded oracle reviewer. Only report committed; temporary synthetic workspaces, sanitized metadata outside repo, no model trials or production changes/paid calls. Existing public fixtures calibrate, not hidden key; authoring disposable prototype and access design (eight target instances, not 125). Negative: known bad reason, omitted/misleading unrelated test, correct alternate, zero selected/environment gap, leaked key invalid. Pre-register actual live budget/host separately C12; no actual lift claim. Additional `node --test tests/fixtures/v292/paired-pilot/grader/review.test.mjs`; `b3 context measure --strict`; verify links/traceability and independent review of witness-map completeness, grader custody/holdout design and isolation, not merely public grader success. Small/medium complexity; rollback report revert and discard disposable worker copies only; preserve durable independently held grading artifacts and identity receipts until C12 concludes or explicit abandonment. PR pilot-preflight. Dependency T001 integrated; may run witnesses in bounded read-only parallel without modifying shared source.

### T003
- depends_on: [T006@integrated]
- scope: review-loop/strategy.md, tests/eval_contracts.rs
- read_only_deps: commands/b3-review-loop.md, adapters/command-skills, review-loop/spec.md, review-loop/hierarchical.md, skills/engineering/code-review/references/review-quality.md, tests/review_convergence_acceptance.rs
- reqs: REQ2, REQ3, REQ4, INV1, INV3, INV4
- acceptance_criteria:
  - AC1: Standalone XS/S/M qualifying HIGH/CRITICAL, final-required or required-Bugbot procedure explicitly initializes/updates/checks mandatory ledger with current unit status/receipt and freshly revision-bound coverage/independence/final evidence before PASS; use historical v2.9.5-T014 feasibility and exact-cap contract.
  - AC2: Genuine LOW optional ledger path retained; fresh equivalent evidence reused; no cap reset, new review type or weakened gate.
  - AC3: strategy LF byte cap 5200 and default context unchanged; command intent/actual route boundaries preserved.
- verification: cargo test --locked --test eval_contracts v2_9_review_effectiveness_and_deterministic_enforcement_contracts -- --exact
READY narrow guidance correction F17 after frozen calibration T002, operational guidance work not Wave 0. Replace existing text within cap; no new always-on instructions. Fresh independent reviewer evaluates small high-risk / low instruction-trigger / genuine low ledger-free / missing proof and clean valid proof. Additional `cargo test --locked --test review_convergence_acceptance v29_guidance_behavioral_coverage_and_final_review_gates -- --exact`, `cargo test --locked --test review_convergence_acceptance pr103_instruction_trigger_requires_independence_even_at_low_risk -- --exact`, `cargo test --locked --test review_convergence_acceptance v251_f03_fast_path_precommit_to_postcommit_finalize_and_delivery -- --exact`, strict context. Existing tests evidence deterministic boundary not live activation; negative contract mutation removing requirement fails targeted static test. Owner one review guidance worker, S/M/risk HIGH instructions (FULL scope, mandatory final, preflight charge capacity), PR small-ledger-parity, revert isolated. If strategy-only insufficient, stop/replan expanded scope and ensure wrapper parity. No automatic budget increase or legacy v2.9.5-T013 rewrite.

### T004
- depends_on: [T003@integrated]
- scope: skills/engineering/debugging/SKILL.md, tests/eval_contracts.rs
- read_only_deps: commands/b3-debug.md, workflows/references/dispatch-naming.md, review-loop/spec.md
- reqs: REQ2, REQ3, REQ4, INV1, INV3, INV4
- acceptance_criteria:
  - AC1: Direct skill and command risk-triggered independent specialist obligations match, HIGH/CRITICAL only as existing contract requires.
  - AC2: Small LOW fix does not gain new loop/specialist, bounded attempts unchanged; context cap 4000 and default total no growth.
- verification: cargo test --locked --test eval_contracts adaptive_implementation_and_debugging_contracts -- --exact
READY F04; sequential due to eval_contracts.rs overlap. Use existing debugging guidance and compact replacement rather than new generic gate. Mutate omission in disposable copy discriminates contract; independent risk reviewer verifies no universal dispatch or privilege changes. S/high-risk instruction contract, same full-scope/final capacity protections, strict context separate. PR debug-risk-parity, revert isolated.

### T005
- depends_on: [T004@integrated]
- scope: review-loop/hierarchical.md, tests/eval_contracts.rs
- read_only_deps: review-loop/strategy.md, agents/b3-reviewer.md, src/guard/inventory.rs, skills/engineering/code-review/references/review-quality.md
- reqs: REQ2, REQ3, REQ4, INV1, INV3, INV4
- acceptance_criteria:
  - AC1: L2 packet includes applicable existing ACs, perspectives, assigned behavioral dims and owner within existing reviewer ≤25L / fixer ≤20L caps. Parent reconciles every live inventory-required dimension at L3, permits N_A(reason) only where allowed, blocks missing/UNVERIFIED/disallowed N_A; no full PR broadcast or duplicated shared invariants.
  - AC2: Preserve risk/mandatory specialists, scoped receipts, cross-unit and anti-anchored final, unchanged context caps and no schema change.
- verification: cargo test --locked --test eval_contracts v2_9_review_effectiveness_and_deterministic_enforcement_contracts -- --exact
READY F03; operational guideline correction only after recorded calibration and sequential shared test ownership. Compact existing packet; not new fields or universal wider load. Negative omit required AC/dimension or disallowed N_A (HIGH/CRITICAL security/integrity), positive clean unit with permitted justified nonapplicability; contract mutation + existing `cargo test --locked --test review_convergence_acceptance v29_guidance_behavioral_coverage_and_final_review_gates -- --exact` and strict context. L/M or high-risk instructions (FULL scope/final); independent fresh cross-unit reviewer. PR coverage-handoff-parity; revert separate commit. Actual review improvement only demonstrated later in C12 with matched frozen baseline. No assumption static tokens or score proves host behavior.

### T006
- depends_on: [T002@integrated]
- scope: research/validation/v2-9-6-initial-quality.md
- read_only_deps: docs/evaluation.md, skills/engineering, tests
- reqs: REQ2, REQ3, INV1, INV2
- acceptance_criteria:
  - AC1: Wave 2. Use development cases only. Map requirement misses, existing behavior, affected and sibling paths, root cause, failure/retry/rollback and unrelated edits to observable first-attempt defects. Include a clean control and a regression test that fails on the defective implementation.
  - AC2: Separate A errors, B residuals and repair regressions. For each reproduced material gap, promote the smallest existing spec/build/test guidance or witness fix and recheck it before T011. Otherwise document KEEP or missing evidence. Never select fixes from embargoed grades.
- verification: b3 context measure --strict

### T007
- depends_on: [T005@integrated]
- scope: tests/eval_contracts.rs
- read_only_deps: commands, adapters/command-skills
- reqs: REQ3, REQ4, INV3
- acceptance_criteria:
  - AC1: Wave 4. Implement C04 across the twelve matching command pairs after reconfirming the inventory. Preserve intentional exceptions and metadata.
  - AC2: Show a changed stop or scope sentence fails the test and restored text passes. Investigate unexpected drift before freezing expectations.
- verification: cargo test --locked --test eval_contracts commands_and_command_skills_canonical_contracts -- --exact

### T008
- depends_on: [T002@integrated]
- scope: research/validation/v2-9-6-maintenance-evidence.md
- read_only_deps: src/config.rs, src/guard/ledger.rs, tests/config_and_routing.rs, tests/review_convergence_acceptance.rs
- reqs: REQ5, INV1, INV3
- acceptance_criteria:
  - AC1: Wave 5. Characterize both C06 and C07 with the exact controls below. Compare touched paths, coupling, branches and test isolation before and after disposable extraction.
  - AC2: Prioritize config if parity and locality improve. Decide ledger independently. Record measurements or a concrete reason to retain each implementation. Serialize ledger and cache mutations.
- verification: b3 context measure --strict

### T009
- depends_on: [T002@integrated]
- scope: research/validation/v2-9-6-host-evidence.md
- read_only_deps: adapters, src/context.rs, src/guard/scope.rs, tests
- reqs: REQ4, REQ5, INV1, INV4
- acceptance_criteria:
  - AC1: Waves 2 and 6. Exercise C03 risk equivalence, C08 H1 to H2 authorization changes and C11 available host/install checks. Try C05 on a confirmed case-sensitive target where available.
  - AC2: Record per-case controls and platform, distinguish simulated from live and unavailable from passed. Promote only verified gaps. Preserve existing approval boundaries.
- verification: b3 context measure --strict

### T010
- depends_on: [T002@integrated]
- scope: research/validation/v2-9-6-cache-evidence.md
- read_only_deps: src/guard/cache.rs, src/guard/verify.rs, tests/guard_security_and_behavior.rs
- reqs: REQ5, INV1, INV3
- acceptance_criteria:
  - AC1: Wave 7. Map each of the six Decision028 observation/freshness obligations for historical v2.9.5-T005 to a witness and result. Run C09 fault controls and repeat the controlled benchmark against the current integrated baseline.
  - AC2: Require correctness parity on all six and reproducible benefit before promotion. For HOLD, identify failing contract and counterexample or missing evidence. Keep historical v2.9.5-T004 deferred.
- verification: b3 context measure --strict

### T011
- depends_on: [T007@integrated, T008@integrated, T009@integrated, T010@integrated, T014@integrated]
- scope: research/validation/v2-9-6-pilot-results.md
- read_only_deps: research/validation/v2-9-6-quality-evaluation.md, research/validation/v2-9-6-wave1-pilot-preflight.md
- reqs: REQ1, REQ2, REQ3, INV2
- acceptance_criteria:
  - AC1: Wave 8. Join all promoted fixes. Execute C12 against frozen v2.9.5 and the locked candidate with the preregistered decision table. Report matched A, B and C outcomes, raw denominators, uncertainty and missing exposure.
  - AC2: If isolation, budget or host is unavailable, document the failed prerequisite, run feasible controls and mark affected outcomes UNKNOWN. Confirm remediation on fresh holdouts. Never claim gains from calibration alone.
- verification: b3 context measure --strict

### T012
- depends_on: [T011@integrated]
- scope: Cargo.toml, Cargo.lock, CHANGELOG.md
- read_only_deps: docs/roadmap.md
- reqs: REQ4, INV4
- acceptance_criteria:
  - AC1: Wave 9. Prepare 2.9.6 with an undated Unreleased entry covering only integrated changes. Preserve historical references and verify the lock diff has no unrelated dependency churn.
  - AC2: Check locked metadata, built binary and isolated package version. Revert this preparation commit independently if necessary.
- verification: cargo metadata --locked --no-deps --format-version 1

### T013
- depends_on: [T012@integrated]
- scope: research/validation/v2-9-6-release-readiness.md
- read_only_deps: Cargo.toml, Cargo.lock, CHANGELOG.md, .github/workflows
- reqs: REQ1, REQ4, REQ5, INV1, INV3
- acceptance_criteria:
  - AC1: Wave 9. Integrate a readiness checklist, then execute C13 on the resulting SHA. Run pinned fmt, Clippy with warnings denied, full locked suite, MSRV, scoped native gates, isolated packaging and strict context. Record selected counts, versions, exit codes and limitations outside the tested tree.
  - AC2: Fresh independent cumulative review against main. Resolve blockers and repeat affected gates after edits. Bind final evidence to the exact final head in the single version PR. Keep it draft for unresolved required evidence. Stop before merge or release.
- verification: cargo test --locked

### T014
- depends_on: [T009@integrated]
- scope: workflows/references/research-ship-gates.md, tests/merge_policy_security.rs
- read_only_deps: workflows/research-ship.md, src/guard/merge_policy.rs, research/validation/v2-9-6-host-evidence.md
- reqs: REQ4, REQ5, INV1, INV3, INV4
- acceptance_criteria:
  - AC1: Carry the exact authorized expected HEAD, approved target/base and canonical policy authority through host mutation and post-merge verification. Recheck target/base/authority and use a provider-supported expected-HEAD mutation precondition where available; if unavailable, block unattended mutation. Existing review/permission/CI policy gates and explicit human authorization remain unchanged.
  - AC2: Provider-free mock exact H1→H2 witness rejects stale expected H1 with head_sha_mismatch, actual H1/H2 matching cases pass, harmless metadata differences do not manufacture stale approval. Preserve optional unpinned post-merge query strictly as integration proof, never authorization. No real provider mutation, runtime flag/schema or auto-merge change.
  - AC3: On-demand guide remains within existing strict context budgets, no default total change; fresh independent review of exact contract, intended diagnostic and negative controls.
- verification: cargo test --locked --test merge_policy_security post_merge_integrity_github_and_local -- --exact
Promoted C08 (T009 [host evidence](v2-9-6-host-evidence.md), PR #134): the provider-free actual-H2 fixture passed unpinned incorporation, passed matching H2 and rejected explicitly stale H1 with exact diagnostic. The native guard already enforces supplied expected head; only the canonical host handoff documentation omits it. Minimal guidance/test correction rather than a competing snapshot/approval mechanism; no claim of actual unauthorized mutation. Independently review the targeted guide and exact mock before/after; also run separately `cargo test --locked --test merge_policy_security stacked_targets_and_base_sha_validation -- --exact`, `cargo test --locked --test merge_policy_security pr101sol_successful_check_requires_matching_head_sha -- --exact`, strict context and native ledger/final requirements as triggered. Preserve legacy unpinned query compatibility. Explicitly bounded to two files; no operational test overlap with T003–T007. PR expected-head-handoff, one revertable commit; high-risk instruction contract, independent final review, no blind widening. T011 must join this task before evaluation.

## Evidence gates and acceptance details

The rows below supplement mandatory tasks. C10 remains deferred. Apply the listed checks and controls to each corresponding task. Keep characterization in disposable copies. For a gated change, document the reproduced gap, alternative, exact scope, dependencies, acceptance tests and rollback in a new independently reviewed plan revision before dispatch. If the contract already holds, record KEEP. An unavailable environment yields UNKNOWN. Each implementation gets isolated rollback and fresh review on its exact revision.

| ID / finding / wave | Gate and minimal design; write/read scope | Acceptance, negative controls, exact checks; ownership, risk, dependencies/rollback |
| --- | --- | --- |
| C03 F05 wave 2 | characterize equivalent auth/stale state change neutral vs flagged paths; read scope.rs and risk guidance; only if verified gap, scope src/guard/scope.rs + tests/native_core_behaviors.rs OR compact existing guidance + tests/eval_contracts.rs; choose after diagnosis | identical true risk, low-risk negative guard, manual promotion still honored; `cargo test --locked --test eval_contracts adaptive_implementation_and_debugging_contracts -- --exact` plus new exact witness named at promotion; isolated risk worker, MED/HIGH; T002, after T003–T005 if shared test file; no universal keywords. |
| C04 F08 wave 4 | tests/eval_contracts.rs only, read all command/wrapper bodies; expand six to twelve currently equal, keep ship/review-loop exceptions and separate metadata | exact equality positive, mutated stop/scope sentence fails, intentional exceptions remain valid; `cargo test --locked --test eval_contracts commands_and_command_skills_canonical_contracts -- --exact`; test worker LOW/S after T005 (shared test). No generator. |
| C05 F10 wave 6 | known case-sensitive Windows/macOS witness first, read src/context.rs; if reproducible and shared semantics clear, src/context.rs + focused existing unit tests in same file | both distinct scopes resolved and individual fingerprint changes; ordinary alias/bridge negative; `cargo test --locked --lib context::tests::v27_instructions_fingerprint_memoized_resolution_and_override_detection -- --exact` + new exact witness; MED/HIGH platform risk, after T002; UNKNOWN if unavailable. |
| C06 F11 wave 5 | smallest maintenance pilot config route-get private helper, src/config.rs + tests/config_and_routing.rs, read cli.rs/lib.rs; only after observed locality and characterization | exact precedence/error/output JSON/non-JSON and warnings, nonroute fallback, host risk floor/capability/inherit unknown, unchanged files; preserve outer resolve once and separate personal inheritance resolution, no extra config/Git acquisitions; measurable route-only locality (not moving complexity); exact config_and_routing cases config_five_layer_precedence_and_sources_json, adaptive_routing_tiers_aliases_hosts_risk_floor_fallback_and_honesty, invocation_inherit_cli_validation_and_host_capability_fail_closed_checks, config_set_comment_preserving_atomic_lf_and_security_rejections (each `cargo test --locked --test config_and_routing <case> -- --exact`); maintainer MED, after T002; avoid new ConfigManager. |
| C07 F11 wave 5 stretch | ledger init-only extraction into private function in src/guard/ledger.rs + tests/review_convergence_acceptance.rs; read paths/verify/inventory/scope and locks; condition on independent ledger-specific locality benefit/characterization; C06 is sequencing checkpoint only, not semantic prerequisite; leave update/flush unchanged | exact error/status/stable serialized bytes (freeze or normalize only known volatile fields), lock lifetime/drop and snapshot retry, invalid flags/bad path precedence, init/force, publication failure/rollback, stale/cap/ownership negative, no extra locks/acquisitions; exact `cargo test --locked --test review_convergence_acceptance <case> -- --exact`: v245_review_target_and_snapshot_identity_a01_to_a08, v245_r03_atomic_dispatch_decisions_concurrency_and_budget_enforcement, v29_guidance_behavioral_coverage_and_final_review_gates, v295_ledger_full_scope_hash_parity_and_stale_controls; HIGH/M; no separate parallel ledger/verify/runs/path work. |
| C08 F12/F18 wave 6 (promoted as T014) | characterize authorization through host mutation, scoped fingerprints/ownership first; if H1→H2 gap reproducible, workflows/references/research-ship-gates.md and tests/eval_contracts.rs or tests/merge_policy_security.rs, no new snapshot/approval schema | authorized H1, advance to H2 rejects stale authorization and explicit --head-sha H1 after merge H2; exact H1 positive, irrelevant metadata retained; exact merge_policy_security: stacked_targets_and_base_sha_validation, post_merge_integrity_github_and_local, pr101sol_successful_check_requires_matching_head_sha; also run_intelligence s07_concurrent_dispatch_safety_immutability_and_snapshot_stability, s39_f06_ignored_config_verify_commit_run_check_resume_lifecycle, s35_hierarchical_local_instructions_in_task_and_resume_packets; each standalone `cargo test --locked --test <suite> <case> -- --exact`; HIGH, T002, after T005 if shared file. Existing selectors support characterization only, not authorization at mutation; require new provider-free exact H1/H2 negative and positive witness at promotion, no real merge tests. |
| C09 F13 wave 7 | v2.9.5-T005 contract only in disposable copies; read src/guard/cache.rs,verify.rs, Decision028; if proven and promoted, proposed cache.rs + focused existing tests/guard_security_and_behavior.rs; no production promotion by benchmark alone | equal canonical nonempty vs overlap/disjoint/empty and staged/dirty, deterministic HEAD/index/worktree drift or second-acquisition failure, independent comparisons/reason order/record identity unchanged, reuse ineligible; cargo test --locked --lib guard::cache::tests::context_cache_inspection_with_maps_matches_standalone -- --exact; post101_a10_cache_rejects_dirty_reversal_of_watched_commit; post101_a10_cache_preserves_unwatched_changes_across_check_maps_and_reuse (same prefix); cargo test --locked --test guard_security_and_behavior context_cache_reuse_from_boundaries_and_fallback -- --exact; new faults before promotion; HIGH, T002, no concurrent verify/cache refactor. |
| C10 F14 v2.9.7+ | v2.9.5-T004 DEFER, prove authoritative true/false vs missing/malformed/transient fallback and representative candidate distribution before design; read git.rs/cache.rs; candidate cache.rs and tests only later | ordered eligibility/first hit/error reason/path matching and failure equivalence, no material first/no/missing tail regression; same cache tests as C09 + new exact fault witnesses at promotion; HIGH, separate from C09; not recommended v2.9.6. |
| C11 F19 wave 6 | host/installed platform validation with explicit permissions, no product write; report research/validation/v2-9-6-host-evidence.md; read adapters, bootstrap, native tests | native exact selectors and host observation matrix from technical inventory, real platform fixture/binary/tag, dry-run vs executed, incompatible child or stale/unsupported blocks safe PASS, actual telemetry unknown; MED, after T002; no paid or unavailable host claims; no CI enable. |
| C12 F01/F05–F07/F15 wave 1/8 | mandatory paired evaluation attempt after both arms lock, with design frozen at T002 with embargoed grades/independent custody; if holdout used to choose treatment it becomes development data, use fresh matched unseen instances; primary first matched pair, repeats separately; report research/validation/v2-9-6-pilot-results.md; otherwise no new code. Independent graders, external private results not collected | control failure/good/alternate and clean cases, frozen prompt/host/mode/effort budgets; A vs independently graded A, same A reviewer trial, actual B/C capture separately; C synthetic not Bugbot. Use only authorized hosts and budget, raw counts and missing; no weakened coverage. Partition A misses vs B residuals and regression causes: if material A gap reproduced, promote smallest targeted existing spec/build/test guidance or discriminating witness via new independently reviewed plan, else NO_CHANGE/DEFER. No claim calibration alone improves initial quality. MED, separate worker isolated state; stop on leak or failed calibration. |
| C13 final integrated validation wave 9 | T013 covers the exact integrated version branch after T012. Capture a sanitized readiness record in the final PR body, with local raw logs outside the tree. | Recheck the candidate and merge preview against current main, preserve Stable gates and report unavailable environments. No main merge, tag or publication. |

## Roadmap and dependency graph

Waves 1–4 cover T001/T002 calibration, T006 first-pass diagnosis, T003 standalone review, T004 debugging, T005 handoff and T007 parity. T008–T010 can begin independent characterization after T002. T014 is eligible after T009 and must integrate before T011. T011 joins all tracks before T012/T013. Keep v2.9.7 deep structural and cross-layer validation and v3.0 RC same-home migration separate.

Parallelize read-only analysis, test design and isolated experiments in separate worktrees. One integration owner serializes edits to tests/eval_contracts.rs and refreshes evidence on the latest integrated SHA. Replan dependencies for promoted tasks so T011 cannot skip them. After treatment changes, invalidate affected results and repeat confirmation before preparation.

## Campaign authority and completion
Within the owner-delegated campaign, the parent may revise the plan, promote evidence-backed fixes within these boundaries, review, repair, push and merge intermediate PRs targeting release/v2.9.6 when canonical policy and required approvals permit. Recheck target, current head and gates on each merge. Preserve human-only approvals and branch protections. Do not enable auto-merge, edit policy to bypass checks, start paid trials or change Actions. Continue independent work through blockers. Record evidence and outstanding decisions in the campaign checkpoint.

Require fresh independent review, discriminating controls, no unresolved false PASS and preserved context caps. Apply v2.9.5-T014 ledger feasibility before init and respect exhaustion without resets. An UNKNOWN report can close an investigation only with documented attempts and missing prerequisites. It cannot clear a required safety gate. Open or update exactly one final PR into main and leave it open for the owner.

## Plan changes
Version 2: cross-review clarifies gates, evaluation custody, historical IDs, required exact integrated release verification and maintainability acceptance. No new native implementation tasks. All conditions outside native Tasks section; structural eligibility cannot authorize work. This historical entry is superseded by v3 for execution.

Version 3: R01/R08 mandate evaluation and outcome rules, R02 adds first-pass investigation, R03/R06 define delegated execution and parallel ownership, R04/R05 require maintenance and cache evidence, R07 adds preparation and final verification. Wave 0 receipts apply only to version 2. Re-run native plan-check before dispatch and after each revision.

Version 4: promote only C08 after the independent T009 provider-free witness and review (PR #134, 1ac452afb4cc45861687c1313ad755c883bbdd86), add T014 and make T011 depend on it. Original 13 mandatory tasks remain unchanged except T011 prerequisite; no production runtime changes or new permission mechanisms. C03/C05/C06/C07/C10 dispositions remain evidence-based; C09 and evaluation pending.
